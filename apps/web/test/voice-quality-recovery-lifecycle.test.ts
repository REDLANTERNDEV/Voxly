import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { describe, it } from "node:test";
import ts from "typescript";
import { nextCallStart } from "../src/lib/callLength.js";
import { VoiceQualityController } from "../src/lib/voiceQualityController.js";
import { credentialRestartUnproven, iceUsername } from "../src/lib/voiceRecovery.js";
import { createInitialVoiceControls } from "../src/lib/voiceControls.js";
import { effectiveVoiceMediaState } from "../src/lib/voiceMedia.js";
import {
  advancePeerRecovery,
  initialPeerRecoveryState,
  isPeerConnectionReady,
  voicePeerConnectionTimeoutMs,
  type PeerRecoveryState
} from "../src/lib/voicePeerRecovery.js";

// Execute the hook's actual callbacks with controlled peer/timer boundaries.
// These tests cover the orchestration that state-machine-only tests missed.
function callback(name: string, dependencies: Record<string, unknown>, match: "first" | "last" = "last") {
  const source = readFileSync("src/lib/useVoiceMedia.ts", "utf8");
  const file = ts.createSourceFile("useVoiceMedia.ts", source, ts.ScriptTarget.Latest, true);
  let expression = "";
  function visit(node: ts.Node) {
    if (match === "first" && expression) return;
    if (
      ts.isVariableDeclaration(node) &&
      node.name.getText(file) === name &&
      node.initializer &&
      ts.isCallExpression(node.initializer)
    ) {
      expression = node.initializer.arguments[0].getText(file);
    }
    if (ts.isBinaryExpression(node) && node.left.getText(file) === name) expression = node.right.getText(file);
    ts.forEachChild(node, visit);
  }
  visit(file);
  assert.ok(expression, `${name} must remain a callable hook boundary`);
  const compiled = ts.transpile(`const callback = ${expression};`, { target: ts.ScriptTarget.ES2022 });
  return new Function(...Object.keys(dependencies), `${compiled}; return callback;`)(
    ...Object.values(dependencies)
  ) as (...args: unknown[]) => void;
}

// resendUnsentSignals sends kept offers through the real resendLocalOffer.
function withResendLocalOffer(dependencies: Record<string, unknown>) {
  return { ...dependencies, resendLocalOffer: callback("resendLocalOffer", dependencies) };
}

function harness() {
  const peer = {
    connectionState: "connected",
    iceConnectionState: "connected",
    currentLocalDescription: { sdp: "v=0\r\na=ice-ufrag:before\r\n" }
  };
  const peersRef = { current: new Map<string, unknown>([["member", peer]]) };
  const peerRecoveryStatesRef = { current: new Map<string, PeerRecoveryState>() };
  const peerConnectionTimeoutsRef = { current: new Map<string, number>() };
  const timers = new Map<number, () => void>();
  let sequence = 0;
  let requests = 0;
  let rebuilds = 0;
  const mediaRequests: string[] = [];
  const dependencies = {
    voiceDiagnostics: { record: () => undefined },
    iceUsername,
    credentialRestartUnproven,
    credentialRestartsRef: { current: new Map<string, unknown>() },
    peersRef,
    peerRecoveryStatesRef,
    peerConnectionTimeoutsRef,
    peer,
    peerUserId: "member",
    peerGeneration: 1,
    peerRecoveryTimersRef: { current: new Map<string, number>() },
    ensurePeer: () => peer,
    advancePeerRecovery,
    initialPeerRecoveryState,
    voicePeerConnectionTimeoutMs,
    isPeerConnectionReady,
    peerGenerationsRef: { current: new Map([["member", 1]]) },
    isCurrentPeer: (id: string, expected: unknown) => peersRef.current.get(id) === expected,
    setPeerConnectionStates: () => undefined,
    requestPeerRecovery: (_id: string, _peer: unknown, mode = "restart") => {
      requests += 1;
      mediaRequests.push(mode);
      return true;
    },
    schedulePeerRecovery: () => {
      rebuilds += 1;
    },
    window: {
      setTimeout: (fn: () => void) => {
        timers.set(++sequence, fn);
        return sequence;
      },
      clearTimeout: (id: number) => {
        timers.delete(id);
      }
    }
  };
  return {
    peer,
    peersRef,
    peerRecoveryStatesRef,
    timers,
    dependencies,
    mediaRequests,
    recover: callback("recoverPeer", dependencies),
    get requests() {
      return requests;
    },
    get rebuilds() {
      return rebuilds;
    },
    expire() {
      for (const [id, fn] of [...timers]) {
        timers.delete(id);
        fn();
      }
    }
  };
}

describe("TURN credential renewal", () => {
  function refresh(route: () => Promise<"relay" | "direct" | "unknown">) {
    const recovered: unknown[][] = [];
    const configured: unknown[] = [];
    const peer = {
      connectionState: "connected",
      setConfiguration: (configuration: unknown) => configured.push(configuration)
    };
    const run = callback("refreshIceServers", {
      appliedIceServersRef: { current: [] },
      roomRef: { current: "room" },
      peersRef: { current: new Map([["member", peer]]) },
      voiceDiagnostics: { record: () => undefined },
      setError: () => assert.fail("the configuration applies"),
      peerRouteKind: route,
      recoverPeer: (...args: unknown[]) => recovered.push(args)
    });
    return { peer, run, recovered, configured };
  }
  const settle = () => new Promise((resolve) => setImmediate(resolve));

  for (const [label, route, expected] of [
    ["restarts a relayed route", "relay", 1],
    ["leaves a direct route alone", "direct", 0],
    ["restarts a route it cannot classify", "unknown", 1]
  ] as const) {
    it(label, async () => {
      const h = refresh(async () => route);
      h.run([{ urls: "turn:new" }]);
      await settle();
      assert.equal(h.configured.length, 1, "every connection takes the new servers");
      assert.equal(h.recovered.length, expected);
      if (expected) assert.deepEqual(h.recovered[0], ["member", undefined, "credentials"]);
    });
  }

  // Renewed credentials restart a route that still carries audio, and the
  // restart settles only on its new ICE username. Showing "Reconnecting" over
  // working audio for up to the restart deadline was a regression.
  it("keeps a working pair shown as connected while its credentials restart", () => {
    const h = harness();
    const shown: unknown[] = [];
    const recover = callback("recoverPeer", {
      ...h.dependencies,
      setPeerConnectionStates: (update: unknown) => shown.push(update)
    });
    recover("member", undefined, "credentials");
    assert.equal(h.requests, 1, "the route restarts");
    assert.deepEqual(shown, []);
  });

  it("does nothing when only the callback is new", async () => {
    const servers = [{ urls: "turn:same" }];
    const h = refresh(async () => "relay");
    h.run(servers);
    await settle();
    h.run(servers);
    await settle();
    assert.equal(h.configured.length, 1);
    assert.equal(h.recovered.length, 1);
  });

  it("leaves a connection that is still negotiating to the new servers", async () => {
    const h = refresh(async () => "unknown");
    h.peer.connectionState = "connecting";
    h.run([{ urls: "turn:new" }]);
    await settle();
    assert.equal(h.recovered.length, 0);
  });

  it("rebuilds when the restart for new credentials never happens", () => {
    const h = harness();
    h.recover("member", undefined, "credentials");
    h.expire();
    assert.equal(h.rebuilds, 1, "a connected route on the old ICE session still holds the old credentials");
  });

  it("settles once the restart has replaced the ICE session", () => {
    const h = harness();
    h.recover("member", undefined, "credentials");
    h.peer.currentLocalDescription = { sdp: "v=0\r\na=ice-ufrag:after\r\n" };
    h.expire();
    assert.equal(h.rebuilds, 0);
  });

  for (const event of ["peer.oniceconnectionstatechange", "peer.onconnectionstatechange"]) {
    it(`does not settle on ${event} before the restart replaces the ICE session`, () => {
      const h = harness();
      h.recover("member", undefined, "credentials");
      callback(event, h.dependencies)();
      assert.equal(h.peerRecoveryStatesRef.current.get("member")?.phase, "restarting");
      assert.equal(h.timers.size, 1, "the restart deadline still runs");
      h.expire();
      assert.equal(h.rebuilds, 1);
    });

    it(`settles on ${event} once the restart has replaced the ICE session`, () => {
      const h = harness();
      h.recover("member", undefined, "credentials");
      h.peer.currentLocalDescription = { sdp: "v=0\r\na=ice-ufrag:after\r\n" };
      callback(event, h.dependencies)();
      assert.notEqual(h.peerRecoveryStatesRef.current.get("member")?.phase, "restarting");
      h.expire();
      assert.equal(h.rebuilds, 0);
    });
  }

  it("settles a connected transport recovery without asking for a new session", () => {
    const h = harness();
    h.recover("member");
    h.expire();
    assert.equal(h.rebuilds, 0);
  });
});

describe("connected peer audio recovery", () => {
  it("asks the remote sender to rebuild when an offerer's inbound audio stalls", () => {
    const peer = { restartIce: () => assert.fail("ICE restart cannot restore a stalled remote sender") };
    const signals: unknown[] = [];
    const request = callback("requestPeerRecovery", {
      signalsHeldRef: { current: false },
      socket: { connected: true, emit: (_event: string, payload: unknown) => signals.push(payload) },
      roomRef: { current: "room" },
      userIdRef: { current: "a" },
      peerGenerationsRef: { current: new Map([["b", 1]]) },
      isCurrentPeer: () => true,
      shouldInitiatePeerConnection: () => true,
      sendOffer: () => assert.fail("an ICE-only offer leaves the remote sender untouched"),
      schedulePeerRecoveryRef: { current: () => undefined }
    });
    request("b", peer, "media");
    assert.deepEqual(signals, [{ roomId: "room", toUserId: "b", signal: { type: "recovery-request" } }]);
  });

  it("asks the offerer for an ICE restart, not a rebuild, when an answerer loses its route", () => {
    const signals: unknown[] = [];
    const request = callback("requestPeerRecovery", {
      signalsHeldRef: { current: false },
      socket: { connected: true, emit: (_event: string, payload: unknown) => signals.push(payload) },
      roomRef: { current: "room" },
      userIdRef: { current: "b" },
      peerGenerationsRef: { current: new Map([["a", 1]]) },
      isCurrentPeer: () => true,
      shouldInitiatePeerConnection: () => false,
      sendOffer: () => assert.fail("an answerer never offers"),
      schedulePeerRecoveryRef: { current: () => undefined }
    });
    const peer = { restartIce: () => assert.fail("an answerer cannot restart on its own") };
    request("a", peer, "restart");
    request("a", peer, "rebuild");
    request("a", peer, "media");
    assert.deepEqual(
      signals.map((payload) => (payload as { signal: { type: string } }).signal.type),
      ["ice-restart-request", "recovery-request", "recovery-request"],
      "a replaced or stalled connection still asks for a rebuild"
    );
  });

  it("restarts ICE in place when an offerer loses its route", async () => {
    let restarts = 0;
    let offers = 0;
    const signals: unknown[] = [];
    const request = callback("requestPeerRecovery", {
      signalsHeldRef: { current: false },
      socket: { connected: true, emit: (_event: string, payload: unknown) => signals.push(payload) },
      roomRef: { current: "room" },
      userIdRef: { current: "a" },
      peerGenerationsRef: { current: new Map([["b", 1]]) },
      isCurrentPeer: () => true,
      shouldInitiatePeerConnection: () => true,
      sendOffer: async () => {
        offers += 1;
      },
      schedulePeerRecoveryRef: { current: () => undefined }
    });
    request("b", {
      restartIce: () => {
        restarts += 1;
      }
    });
    await Promise.resolve();
    assert.equal(restarts, 1);
    assert.equal(offers, 1);
    assert.deepEqual(signals, []);
  });

  it("does not treat ICE connectivity as a completed media connection", () => {
    assert.equal(isPeerConnectionReady("connecting"), false);
    assert.equal(isPeerConnectionReady("connected"), true);
  });

  it("rebuilds a still-degraded connected peer when the recovery deadline expires", () => {
    const h = harness();
    h.recover("member", h.peer);
    h.recover("member", h.peer);
    assert.equal(h.requests, 1, "recovery remains single-flight");
    assert.deepEqual(h.mediaRequests, ["media"], "quality recovery requests fresh remote media");
    h.expire();
    assert.equal(h.rebuilds, 1, "connected transport is not proof of recovered audio");
  });

  it("finishes on clean audio without requiring an ICE state change and permits later recovery", () => {
    const h = harness();
    h.recover("member", h.peer);
    callback("confirmPeerAudioRecovered", h.dependencies)("member", h.peer);
    assert.equal(h.peerRecoveryStatesRef.current.get("member")?.phase, "stable");
    h.expire();
    assert.equal(h.rebuilds, 0);
    h.recover("member", h.peer);
    assert.equal(h.requests, 2);
  });

  it("cancels the media deadline when stalled audio resumes under continuing loss", async () => {
    const h = harness();
    let resumed = false;
    const peer = Object.assign(h.peer, {
      getStats: async () =>
        new Map([
          [
            "mic",
            {
              id: "mic",
              type: "inbound-rtp",
              kind: "audio",
              trackIdentifier: "mic",
              packetsReceived: resumed ? 85 : 50,
              packetsLost: resumed ? 15 : 0,
              concealedSamples: resumed ? 9600 : 0,
              silentConcealedSamples: 0,
              jitterBufferEmittedCount: resumed ? 96000 : 48000,
              jitterBufferDelay: resumed ? 3840 : 1920,
              removedSamplesForAcceleration: 0,
              insertedSamplesForDeceleration: 0
            }
          ]
        ])
    }) as unknown as RTCPeerConnection;
    const controller = new VoiceQualityController(() => [
      { userId: "member", peer, expectingAudio: true, microphoneTrackIds: ["mic"] }
    ]);
    await controller.sample();
    await controller.sample();
    const stalled = await controller.sample();
    assert.equal(stalled?.recoveryRequests.length, 1);
    for (const request of stalled?.recoveryRequests ?? []) h.recover(request.peerUserId, request.peer);
    assert.equal(h.requests, 1);
    resumed = true;
    const progress = await controller.sample();
    assert.equal(progress?.grade, "breaking", "loss remains visible after the stall clears");
    assert.equal(progress?.clearPeers.length, 1);
    const confirm = callback("confirmPeerAudioRecovered", h.dependencies);
    for (const entry of progress?.clearPeers ?? []) confirm(entry.userId, entry.peer);
    h.expire();
    assert.equal(h.rebuilds, 0, "the expired recovery deadline must not interrupt resumed audio");
    assert.equal(h.peerRecoveryStatesRef.current.get("member")?.phase, "stable");
    controller.dispose();
  });

  it("ignores stale quality requests and clear readings after peer replacement", () => {
    const h = harness();
    h.peersRef.current.set("member", {});
    h.recover("member", h.peer);
    assert.equal(h.requests, 0);
    callback("confirmPeerAudioRecovered", h.dependencies)("member", h.peer);
    assert.equal(h.peerRecoveryStatesRef.current.size, 0);
  });

  it("ignores a recovery deadline after the peer leaves", () => {
    const h = harness();
    h.recover("member", h.peer);
    h.peersRef.current.delete("member");
    h.expire();
    assert.equal(h.rebuilds, 0);
  });
});

describe("recovery event ordering", () => {
  it("keeps the initial deadline alive when ICE wins the race with DTLS", () => {
    const h = harness();
    h.peer.connectionState = "connecting";
    h.dependencies.peerConnectionTimeoutsRef.current.set("member", 99);
    callback("peer.oniceconnectionstatechange", h.dependencies)();
    assert.equal(h.dependencies.peerConnectionTimeoutsRef.current.get("member"), 99);
  });

  for (const event of ["peer.onconnectionstatechange", "peer.oniceconnectionstatechange"]) {
    it(`keeps the audio deadline alive through ${event}`, () => {
      const h = harness();
      h.recover("member", h.peer);
      callback(event, h.dependencies)();
      assert.equal(h.peerRecoveryStatesRef.current.get("member")?.phase, "restarting");
      assert.equal(h.timers.size, 1);
      h.expire();
      assert.equal(h.rebuilds, 1);
    });
  }

  it("settles a connected remote transport request without waiting for local audio", () => {
    const h = harness();
    h.recover("member");
    assert.deepEqual(h.mediaRequests, ["restart"], "transport recovery keeps the ICE path");
    callback("confirmPeerAudioRecovered", h.dependencies)("member", h.peer);
    assert.equal(h.peerRecoveryStatesRef.current.get("member")?.phase, "restarting");
    h.expire();
    assert.equal(h.rebuilds, 0);
    assert.equal(h.peerRecoveryStatesRef.current.get("member")?.phase, "stable");
    h.recover("member");
    assert.equal(h.requests, 2);
  });

  it("does not confirm audio recovery while transport is disconnected", () => {
    const h = harness();
    h.recover("member", h.peer);
    h.peer.connectionState = "disconnected";
    callback("confirmPeerAudioRecovered", h.dependencies)("member", h.peer);
    assert.equal(h.peerRecoveryStatesRef.current.get("member")?.phase, "restarting");
    h.expire();
    assert.equal(h.rebuilds, 1);
  });
});

describe("recovery cancellation", () => {
  it("a stale deadline cannot rebuild a replacement peer", () => {
    const h = harness();
    h.recover("member", h.peer);
    h.peersRef.current.set("member", {});
    h.expire();
    assert.equal(h.rebuilds, 0);
  });

  it("does not send a recovery request after the member leaves", () => {
    const h = harness();
    h.peersRef.current.delete("member");
    h.recover("member", h.peer);
    assert.equal(h.requests, 0);
    assert.equal(h.timers.size, 0);
  });
});

describe("initial negotiation and media instance lifecycle", () => {
  it("rebuilds an answerer when its remote listener requests media recovery", async () => {
    const peer = {};
    let rebuilds = 0;
    const handle = callback("handleSignal", {
      voiceDiagnostics: { record: () => undefined },
      remoteMediaInstancesRef: { current: new Map() },
      ensurePeer: () => peer,
      peerGenerationsRef: { current: new Map([["a", 1]]) },
      isCurrentPeer: () => true,
      isRtcRecoveryRequest: (signal: { type: string }) => signal.type === "recovery-request",
      userIdRef: { current: "b" },
      shouldInitiatePeerConnection: (a: string, b: string) => a < b,
      schedulePeerRecovery: () => {
        rebuilds++;
      }
    });
    await handle({ fromUserId: "a", signal: { type: "recovery-request" } });
    assert.equal(rebuilds, 1);
  });

  for (const [label, selfId, expected] of [
    ["restarts the route as the offerer", "a", 1],
    ["leaves the route to the offerer as the answerer", "c", 0]
  ] as const) {
    it(`${label} when asked for an ICE restart`, async () => {
      const peer = {};
      const recovered: string[] = [];
      const handle = callback("handleSignal", {
        voiceDiagnostics: { record: () => undefined },
        remoteMediaInstancesRef: { current: new Map() },
        ensurePeer: () => peer,
        peerGenerationsRef: { current: new Map([["b", 1]]) },
        isCurrentPeer: () => true,
        isRtcRecoveryRequest: (signal: { type: string }) => signal.type === "recovery-request",
        isRtcIceRestartRequest: (signal: { type: string }) => signal.type === "ice-restart-request",
        userIdRef: { current: selfId },
        shouldInitiatePeerConnection: (a: string, b: string) => a < b,
        schedulePeerRecovery: () => assert.fail("a restart request never rebuilds"),
        recoverPeer: (id: string) => recovered.push(id),
        resendLocalOffer: () => false
      });
      await handle({ fromUserId: "b", signal: { type: "ice-restart-request" } });
      assert.equal(recovered.length, expected);
    });
  }

  // The server keeps a dropped member's seat, so an offer sent to it during the
  // outage is acknowledged and delivered nowhere. Its restart request on return
  // is then the only sign the offer was lost.
  it("resends an unanswered restart offer when asked for an ICE restart", async () => {
    const peer = { signalingState: "have-local-offer", localDescription: { type: "offer", sdp: "restart-offer" } };
    const resent: unknown[] = [];
    const handle = callback("handleSignal", {
      voiceDiagnostics: { record: () => undefined },
      remoteMediaInstancesRef: { current: new Map() },
      ensurePeer: () => peer,
      peerGenerationsRef: { current: new Map([["b", 1]]) },
      isCurrentPeer: () => true,
      isRtcRecoveryRequest: (signal: { type: string }) => signal.type === "recovery-request",
      isRtcIceRestartRequest: (signal: { type: string }) => signal.type === "ice-restart-request",
      userIdRef: { current: "a" },
      shouldInitiatePeerConnection: (a: string, b: string) => a < b,
      schedulePeerRecovery: () => assert.fail("a restart request never rebuilds"),
      recoverPeer: () => undefined,
      resendLocalOffer: (id: string, connection: typeof peer) => {
        resent.push(id);
        return connection.signalingState === "have-local-offer";
      }
    });
    await handle({ fromUserId: "b", signal: { type: "ice-restart-request" } });
    assert.deepEqual(resent, ["b"]);
  });

  // A resent offer can be answered twice when the request crossed the first
  // answer. The second answer reaches a connection already stable; applying it
  // threw and showed the member a signalling error.
  it("drops an answer that arrives after the offer was already answered", async () => {
    let applied = 0;
    const peer = {
      signalingState: "stable",
      setRemoteDescription: async () => {
        applied++;
        throw new DOMException("Called in wrong state: stable", "InvalidStateError");
      }
    };
    const handle = callback("handleSignal", {
      voiceDiagnostics: { record: () => undefined },
      remoteMediaInstancesRef: { current: new Map() },
      ensurePeer: () => peer,
      peerGenerationsRef: { current: new Map([["b", 1]]) },
      isCurrentPeer: () => true,
      isRtcRecoveryRequest: () => false,
      isRtcIceRestartRequest: () => false,
      ignoredOfferPeersRef: { current: new Set() },
      rememberRemoteStreamKinds: () => undefined
    });
    await handle({ fromUserId: "b", signal: { type: "answer", sdp: "late-answer" } });
    assert.equal(applied, 0);
  });

  // The unanswered offer may be an ordinary renegotiation (a camera turned on),
  // not a restart. Resending it alone left the asking side's lost route as it
  // was until its own deadline rebuilt the connection.
  it("still restarts ICE when the unanswered offer was not a restart", async () => {
    const peer = { signalingState: "have-local-offer", localDescription: { type: "offer", sdp: "renegotiation" } };
    const steps: string[] = [];
    const handle = callback("handleSignal", {
      voiceDiagnostics: { record: () => undefined },
      remoteMediaInstancesRef: { current: new Map() },
      ensurePeer: () => peer,
      peerGenerationsRef: { current: new Map([["b", 1]]) },
      isCurrentPeer: () => true,
      isRtcRecoveryRequest: () => false,
      isRtcIceRestartRequest: (signal: { type: string }) => signal.type === "ice-restart-request",
      userIdRef: { current: "a" },
      shouldInitiatePeerConnection: (a: string, b: string) => a < b,
      schedulePeerRecovery: () => assert.fail("a restart request never rebuilds"),
      recoverPeer: () => steps.push("restart"),
      resendLocalOffer: () => {
        steps.push("resend");
        return true;
      }
    });
    await handle({ fromUserId: "b", signal: { type: "ice-restart-request" } });
    assert.deepEqual(steps, ["resend", "restart"]);
  });

  for (const [label, signalingState, held, expected] of [
    ["sends an unanswered offer again", "have-local-offer", false, "sent"],
    ["keeps an unanswered offer while signals are held", "have-local-offer", true, "kept"],
    ["leaves an answered offer alone", "stable", false, "none"]
  ] as const) {
    it(`${label}`, () => {
      const peer = { signalingState, localDescription: { type: "offer", sdp: "restart-offer" } };
      const signals: unknown[] = [];
      const unsentSignalsRef = { current: new Map<string, unknown>() };
      const resend = callback("resendLocalOffer", {
        socket: { connected: true, emit: (_event: string, payload: unknown) => signals.push(payload) },
        signalsHeldRef: { current: held },
        unsentSignalsRef,
        roomRef: { current: "room" },
        localStreamDescriptors: () => []
      }) as unknown as (id: string, connection: unknown) => boolean;
      assert.equal(resend("b", peer), expected !== "none");
      assert.deepEqual(
        signals,
        expected === "sent"
          ? [{ roomId: "room", toUserId: "b", signal: { type: "offer", sdp: "restart-offer", streams: [] } }]
          : []
      );
      assert.equal(unsentSignalsRef.current.size, expected === "kept" ? 1 : 0);
    });
  }

  it("offers a peer created by an early candidate exactly once", () => {
    const peer = {};
    const offeredPeersRef = { current: new Set<unknown>() };
    let offers = 0;
    const offer = callback("ensureInitialOffer", {
      userIdRef: { current: "a" },
      offeredPeersRef,
      makingOfferPeersRef: { current: new Set() },
      shouldInitiatePeerConnection: (a: string, b: string) => a < b,
      sendOffer: async (_id: string, connection: unknown) => {
        offers++;
        offeredPeersRef.current.add(connection);
      },
      setError: () => assert.fail("unexpected offer error")
    });
    // The candidate handler already created this peer before the snapshot.
    offer("b", peer);
    offer("b", peer);
    assert.equal(offers, 1);
  });

  it("replaces the remote connection on reload, but not on repeated snapshots", () => {
    const peersRef = { current: new Map<string, object>([["member", {}]]) };
    const remoteMediaInstancesRef = { current: new Map([["member", "old"]]) };
    let removals = 0;
    let offers = 0;
    const apply = callback("applyVoiceSnapshot", {
      roomRef: { current: "room" },
      userIdRef: { current: "self" },
      syncScreenRecoveryRef: { current: () => undefined },
      peersRef,
      remoteMediaInstancesRef,
      voiceSnapshotsRef: { current: {} },
      setVoiceSnapshots: () => undefined,
      callStartsRef: { current: {} },
      setCallStarts: () => undefined,
      nextCallStart,
      setRemoteStreams: () => undefined,
      peerRecoveryTimersRef: { current: new Map() },
      activeVoiceMemberUserIdsRef: { current: new Set() },
      visualTargetsRef: { current: [] },
      staleVoicePeerUserIds: (tracked: Set<string>, active: Set<string>) =>
        [...tracked].filter((id) => !active.has(id)),
      removePeer: (id: string, options: { preserveVisualSubscriptions?: boolean }) => {
        assert.equal(options.preserveVisualSubscriptions, true);
        removals++;
        peersRef.current.delete(id);
      },
      ensurePeer: (id: string) => {
        if (!peersRef.current.has(id)) peersRef.current.set(id, {});
        return peersRef.current.get(id);
      },
      ensureInitialOffer: () => {
        offers++;
      }
    });
    const snapshot = (mediaInstanceId: string) => ({
      roomId: "room",
      viewerInVoiceRoom: true,
      members: [{ user: { userId: "member" }, media: {}, mediaInstanceId }]
    });
    apply(snapshot("old"));
    assert.equal(removals, 0);
    const old = peersRef.current.get("member");
    apply(snapshot("new"));
    assert.equal(removals, 1);
    assert.notEqual(peersRef.current.get("member"), old);
    apply(snapshot("new"));
    assert.equal(removals, 1);
    assert.equal(offers, 3);
  });

  it("discards signals from a replaced media instance before touching a peer", async () => {
    const handle = callback("handleSignal", {
      remoteMediaInstancesRef: { current: new Map([["member", "new"]]) },
      ensurePeer: () => assert.fail("stale signal must not touch the replacement")
    });
    await handle({ fromUserId: "member", mediaInstanceId: "old", signal: { type: "offer", sdp: "stale" } });
  });
});

// socket.io flushes what was emitted offline on reconnect, before the rejoin,
// and the server refuses a signal from a socket not yet back in the voice room.
// So a restart started during an outage reached nobody, and its pair waited for
// the restart deadline to rebuild.
describe("recovery signals during a signaling outage", () => {
  function offline() {
    const signals: unknown[] = [];
    const socket = { connected: false, emit: (_event: string, payload: unknown) => signals.push(payload) };
    const unsentSignalsRef = { current: new Map<string, { peer: unknown; type: string }>() };
    return { signals, socket, unsentSignalsRef };
  }

  it("keeps a restart request for the rejoin instead of sending it into the outage", () => {
    const { signals, socket, unsentSignalsRef } = offline();
    const request = callback("requestPeerRecovery", {
      signalsHeldRef: { current: false },
      socket,
      unsentSignalsRef,
      roomRef: { current: "room" },
      userIdRef: { current: "b" },
      peerGenerationsRef: { current: new Map([["a", 1]]) },
      isCurrentPeer: () => true,
      shouldInitiatePeerConnection: () => false,
      sendOffer: () => assert.fail("an answerer never offers"),
      schedulePeerRecoveryRef: { current: () => undefined }
    });
    const peer = {};
    request("a", peer, "restart");
    assert.deepEqual(signals, []);
    assert.deepEqual([...unsentSignalsRef.current], [["a", { peer, type: "ice-restart-request" }]]);
  });

  it("keeps an offer for the rejoin instead of sending it into the outage", async () => {
    const { signals, socket, unsentSignalsRef } = offline();
    const peer = {
      signalingState: "stable" as string,
      localDescription: null as null | { type: string; sdp: string },
      createOffer: async () => ({ type: "offer", sdp: "restart-offer" }),
      setLocalDescription: async (description: { type: string; sdp: string }) => {
        peer.localDescription = description;
        peer.signalingState = "have-local-offer";
      }
    };
    const sendOffer = callback("sendOffer", {
      signalsHeldRef: { current: false },
      socket,
      unsentSignalsRef,
      roomRef: { current: "room" },
      peerGenerationsRef: { current: new Map([["a", 1]]) },
      isCurrentPeer: () => true,
      makingOfferPeersRef: { current: new Set() },
      pendingOfferPeersRef: { current: new Set() },
      offerGenerationsRef: { current: new Map() },
      offeredPeersRef: { current: new Set() },
      ensureOfferableAudioSection: () => undefined,
      localStreamDescriptors: () => []
    }) as unknown as (id: string, peer: unknown) => Promise<void>;
    await sendOffer("a", peer);
    assert.equal(peer.signalingState, "have-local-offer");
    assert.deepEqual(signals, []);
    assert.deepEqual([...unsentSignalsRef.current], [["a", { peer, type: "offer" }]]);
  });

  it("sends what the outage kept once the rejoin lands, only to the same connection", () => {
    const signals: unknown[] = [];
    const waiting = { signalingState: "have-local-offer", localDescription: { type: "offer", sdp: "restart-offer" } };
    const answered = { signalingState: "stable", localDescription: { type: "offer", sdp: "old" } };
    const asking = {};
    const replaced = {};
    const peersRef = {
      current: new Map<string, unknown>([
        ["waiting", waiting],
        ["answered", answered],
        ["asking", asking],
        ["replaced", {}]
      ])
    };
    const unsentSignalsRef = {
      current: new Map<string, { peer: unknown; type: string }>([
        ["waiting", { peer: waiting, type: "offer" }],
        ["answered", { peer: answered, type: "offer" }],
        ["asking", { peer: asking, type: "ice-restart-request" }],
        ["replaced", { peer: replaced, type: "recovery-request" }]
      ])
    };
    const resend = callback(
      "resendUnsentSignals",
      withResendLocalOffer({
        signalsHeldRef: { current: false },
        socket: { connected: true, emit: (_event: string, payload: unknown) => signals.push(payload) },
        roomRef: { current: "room" },
        peersRef,
        unsentSignalsRef,
        localStreamDescriptors: () => []
      })
    );
    resend();
    assert.deepEqual(signals, [
      { roomId: "room", toUserId: "waiting", signal: { type: "offer", sdp: "restart-offer", streams: [] } },
      { roomId: "room", toUserId: "asking", signal: { type: "ice-restart-request" } }
    ]);
    assert.equal(unsentSignalsRef.current.size, 0);
    resend();
    assert.equal(signals.length, 2, "each kept signal goes once");
  });

  // The server takes signals once the rejoin is acknowledged. Waiting for the
  // visual subscriptions too held every signal through a 2 s retry whenever a
  // watched share ended during the outage.
  it("sends them once the rejoin lands, before the subscriptions are restored", () => {
    const source = readFileSync("src/lib/useVoiceMedia.ts", "utf8");
    const recovery =
      /const\s+attemptRecovery\s*=\s*async\s*\(\s*\)\s*=>\s*\{([\s\S]*?)\n\s*\}\s*;\s*const\s+onConnect/.exec(
        source
      )?.[1] ?? "";
    const joined = recovery.search(/voiceError\.restoreVoice/);
    const resent = recovery.search(/resendUnsentSignalsRef\.current\(\s*\)/);
    const subscribing = recovery.search(/setVisualSubscriptions\(/);
    assert.notEqual(joined, -1);
    assert.notEqual(resent, -1, "a successful rejoin sends what the outage kept");
    assert.ok(joined < resent, "nothing goes before the server has taken the rejoin");
    assert.ok(resent < subscribing, "a failed subscription restore does not hold signals");
  });
});

describe("a restart request the offerer never acts on", () => {
  it("escalates from the ICE restart request to a rebuild request", () => {
    const signals: string[] = [];
    const h = harness();
    h.peer.connectionState = "disconnected";
    const requestDependencies = {
      socket: {
        connected: true,
        emit: (_event: string, payload: { signal: { type: string } }) => signals.push(payload.signal.type)
      },
      unsentSignalsRef: { current: new Map() },
      signalsHeldRef: { current: false },
      roomRef: { current: "room" },
      userIdRef: { current: "b" },
      peerGenerationsRef: { current: new Map([["member", 1]]) },
      isCurrentPeer: () => true,
      shouldInitiatePeerConnection: () => false,
      sendOffer: () => assert.fail("an answerer never offers"),
      schedulePeerRecoveryRef: { current: () => undefined }
    };
    const requestPeerRecovery = callback("requestPeerRecovery", requestDependencies);
    // The first assignment; the effect's cleanup assigns a no-op after it.
    const rebuild = callback("recoverPeerRef.current", { ensurePeer: () => h.peer, requestPeerRecovery }, "first");
    const rebuildEvents: string[] = [];
    const recover = callback("recoverPeer", {
      ...h.dependencies,
      requestPeerRecovery,
      // What the scheduled rebuild does once its backoff ends.
      schedulePeerRecovery: (id: string, _peer: unknown, event: { type: string }) => {
        rebuildEvents.push(event.type);
        rebuild(id);
      }
    });

    recover("member");
    assert.deepEqual(signals, ["ice-restart-request"]);
    // The offerer ignores it (an older client, or the bot mid-offer); the route
    // never comes back, and the restart deadline expires.
    h.expire();
    assert.deepEqual(rebuildEvents, ["restart_failed"]);
    assert.deepEqual(signals, ["ice-restart-request", "recovery-request"]);
  });
});

// The socket is back before the rejoin is: until the server has the socket in
// the voice room again it refuses every signal, so the outage's hold lasts
// until the rejoin lands, not until the socket reconnects.
describe("recovery signals between reconnect and rejoin", () => {
  it("keeps a request while the rejoin is still in flight", () => {
    const signals: unknown[] = [];
    const unsentSignalsRef = { current: new Map<string, unknown>() };
    const request = callback("requestPeerRecovery", {
      socket: { connected: true, emit: (_event: string, payload: unknown) => signals.push(payload) },
      signalsHeldRef: { current: true },
      unsentSignalsRef,
      roomRef: { current: "room" },
      userIdRef: { current: "b" },
      peerGenerationsRef: { current: new Map([["a", 1]]) },
      isCurrentPeer: () => true,
      shouldInitiatePeerConnection: () => false,
      sendOffer: () => assert.fail("an answerer never offers"),
      schedulePeerRecoveryRef: { current: () => undefined }
    });
    request("a", {}, "restart");
    assert.deepEqual(signals, []);
    assert.equal(unsentSignalsRef.current.size, 1);
  });

  it("keeps an offer while the rejoin is still in flight", async () => {
    const signals: unknown[] = [];
    const unsentSignalsRef = { current: new Map<string, unknown>() };
    const peer = {
      signalingState: "stable" as string,
      localDescription: null as null | { type: string; sdp: string },
      createOffer: async () => ({ type: "offer", sdp: "offer" }),
      setLocalDescription: async (description: { type: string; sdp: string }) => {
        peer.localDescription = description;
        peer.signalingState = "have-local-offer";
      }
    };
    const sendOffer = callback("sendOffer", {
      socket: { connected: true, emit: (_event: string, payload: unknown) => signals.push(payload) },
      signalsHeldRef: { current: true },
      unsentSignalsRef,
      roomRef: { current: "room" },
      peerGenerationsRef: { current: new Map([["a", 1]]) },
      isCurrentPeer: () => true,
      makingOfferPeersRef: { current: new Set() },
      pendingOfferPeersRef: { current: new Set() },
      offerGenerationsRef: { current: new Map() },
      offeredPeersRef: { current: new Set() },
      ensureOfferableAudioSection: () => undefined,
      localStreamDescriptors: () => []
    }) as unknown as (id: string, peer: unknown) => Promise<void>;
    await sendOffer("a", peer);
    assert.deepEqual(signals, []);
    assert.equal(unsentSignalsRef.current.size, 1);
  });

  it("lifts the hold when the rejoin sends what it kept", () => {
    const signals: unknown[] = [];
    const asking = {};
    const signalsHeldRef = { current: true };
    callback(
      "resendUnsentSignals",
      withResendLocalOffer({
        socket: { connected: true, emit: (_event: string, payload: unknown) => signals.push(payload) },
        signalsHeldRef,
        roomRef: { current: "room" },
        peersRef: { current: new Map([["asking", asking]]) },
        unsentSignalsRef: { current: new Map([["asking", { peer: asking, type: "ice-restart-request" }]]) },
        localStreamDescriptors: () => []
      })
    )();
    assert.equal(signalsHeldRef.current, false);
    assert.equal(signals.length, 1);
  });

  it("holds from the disconnect, and a leave or a new join lifts it", () => {
    const source = readFileSync("src/lib/useVoiceMedia.ts", "utf8");
    const body = (start: RegExp, end: RegExp) => {
      const from = source.search(start);
      assert.notEqual(from, -1, String(start));
      const rest = source.slice(from);
      const to = rest.slice(1).search(end);
      return to === -1 ? rest : rest.slice(0, to + 1);
    };
    const disconnect = body(/const\s+onDisconnect\s*=/, /socket\.on\(\s*"connect"/);
    assert.ok(
      disconnect.search(/signalsHeldRef\.current\s*=\s*true/) >
        disconnect.search(/if\s*\(\s*!roomRef\.current\s*\)\s*return/),
      "a disconnect in a call holds signals"
    );
    const leave = body(/const\s+leave\s*=\s*useCallback/, /\n\s*const\s+\w+\s*=\s*useCallback/);
    assert.match(leave, /signalsHeldRef\.current\s*=\s*false/);
    const join = body(/const\s+join\s*=\s*useCallback/, /\n\s*const\s+\w+\s*=\s*useCallback/);
    const joined = join.search(/roomRef\.current\s*=\s*roomId/);
    const lifted = join.search(/signalsHeldRef\.current\s*=\s*false/);
    assert.notEqual(lifted, -1, "a successful join puts the socket in the room");
    assert.ok(joined < lifted);
  });

  it("forgets kept signals and credential restarts with the connections", () => {
    const unsentSignalsRef = { current: new Map([["a", {}]]) };
    const credentialRestartsRef = { current: new Map([["a", {}]]) };
    const ref = () => ({ current: new Map() });
    const set = () => ({ current: new Set() });
    callback("closePeers", {
      peersRef: { current: new Map() },
      voiceDiagnostics: { record: () => undefined },
      screenQualityOwner: { clear: () => undefined },
      peerOwner: { clear: () => undefined },
      mediaInstanceIdRef: { current: "instance" },
      remoteMediaInstancesRef: ref(),
      offeredPeersRef: set(),
      remoteStreamKindsRef: ref(),
      viewerVisualSubscriptionsRef: ref(),
      makingOfferPeersRef: set(),
      offerGenerationsRef: ref(),
      pendingOfferPeersRef: set(),
      peerGenerationsRef: ref(),
      peerRecoveryStatesRef: ref(),
      peerRecoveryTimersRef: ref(),
      peerConnectionTimeoutsRef: ref(),
      activeVoiceMemberUserIdsRef: set(),
      pendingCandidatesRef: ref(),
      ignoredOfferPeersRef: set(),
      unsentSignalsRef,
      credentialRestartsRef,
      setRemoteStreams: () => undefined,
      setPeerConnectionStates: () => undefined,
      window: { clearTimeout: () => undefined }
    })();
    assert.equal(unsentSignalsRef.current.size, 0);
    assert.equal(credentialRestartsRef.current.size, 0);
  });
});

// `join` is also how a member switches channels: it moves them without a
// leave. A share is published to the room it was started in, so it must not
// follow the member into another one.
describe("a channel switch", () => {
  function inRoom(joined: boolean) {
    const track = (kind: string) => ({ kind, enabled: true, readyState: "live" });
    const stream = (kind: string) => {
      const tracks = [track(kind)];
      return {
        getAudioTracks: () => (kind === "audio" ? tracks : []),
        getVideoTracks: () => (kind === "video" ? tracks : [])
      };
    };
    const localStreamsRef = {
      current: { mic: stream("audio"), camera: stream("video"), screen: stream("video") } as Record<string, unknown>
    };
    const controlsRef = {
      current: {
        ...createInitialVoiceControls(),
        camera: { on: true, enabled: true },
        screenShare: { on: true, enabled: true }
      }
    };
    const sentMedia: Record<string, boolean>[] = [];
    const stopped: string[] = [];
    const steps: string[] = [];
    let shownControls: unknown = null;
    const roomRef = { current: "room-a" as string | null };
    const join = callback("join", {
      microphoneRecoveryRef: { current: null },
      socket: { connected: true, emit: (event: string) => steps.push(event) },
      user: { id: "self" },
      setError: () => undefined,
      pendingJoin: { run: (run: () => unknown) => run() },
      pendingCaptures: { run: (run: () => unknown) => run() },
      controlsRef,
      localStreamsRef,
      joinAttemptRef: { current: 0 },
      desktopMicrophone: {
        resetHolds: () => undefined,
        apply: () => undefined,
        acceptedControl: (_m: boolean, on: boolean) => on
      },
      desktopMicrophoneTransitionRef: { current: 0 },
      afkRoomIdsRef: { current: [] },
      moderationRef: { current: { muted: false, deafened: false } },
      mediaInstanceIdRef: { current: "instance" },
      effectiveVoiceMediaState,
      requestVoiceJoin: async (_socket: unknown, request: { media: Record<string, boolean> }) => {
        sentMedia.push(request.media);
        return joined
          ? { ok: true, state: { media: request.media, moderation: { muted: false, deafened: false } } }
          : { ok: false };
      },
      microphoneOnBeforeModerationMuteRef: { current: true },
      setVoiceModeration: () => undefined,
      microphoneEnabledRef: { current: true },
      microphoneOnBeforeDeafenRef: { current: true },
      deafenTransitionRef: { current: 0 },
      voiceDiagnostics: { begin: () => undefined },
      roomRef,
      signalsHeldRef: { current: false },
      unsentSignalsRef: { current: new Map() },
      setControls: (controls: unknown) => {
        shownControls = controls;
      },
      setActiveRoomId: () => undefined,
      stopStream: (kind: string) => {
        stopped.push(kind);
        steps.push(`stop ${kind}`);
        delete localStreamsRef.current[kind];
      },
      micLockedByRoom: () => false,
      activateMicrophoneInput: () => undefined,
      applyVoiceSnapshot: () => undefined,
      setVisualSubscriptions: async () => ({ ok: true }),
      persistVoiceResume: () => undefined
    }) as unknown as (roomId: string) => Promise<boolean>;
    return {
      join,
      sentMedia,
      stopped,
      steps,
      localStreamsRef,
      roomRef,
      get shownControls() {
        return shownControls as { camera: { on: boolean }; screenShare: { on: boolean } } | null;
      }
    };
  }

  it("stops camera and screen when the member moves to another channel", async () => {
    const h = inRoom(true);
    assert.equal(await h.join("room-b"), true);
    assert.equal(h.sentMedia[0].screen, false, "the new room never hears of the old share");
    assert.equal(h.sentMedia[0].camera, false);
    assert.deepEqual([...h.stopped].sort(), ["camera", "screen"]);
    assert.equal(h.shownControls?.screenShare.on, false);
    assert.equal(h.shownControls?.camera.on, false);
  });

  // The new channel's peers are made from its snapshot, offering whatever is
  // still in the local streams. Stopped after that, the old share would be
  // offered to them first.
  it("stops the share before asking for the new channel's snapshot", async () => {
    const h = inRoom(true);
    await h.join("room-b");
    const at = (step: string) => {
      const index = h.steps.indexOf(step);
      assert.notEqual(index, -1, step);
      return index;
    };
    assert.ok(at("stop camera") < at("voice:snapshot"));
    assert.ok(at("stop screen") < at("voice:snapshot"));
  });

  it("keeps the share when the switch is refused, since the member stays where it is", async () => {
    const h = inRoom(false);
    assert.equal(await h.join("room-b"), false);
    assert.deepEqual(h.stopped, []);
    assert.ok(h.localStreamsRef.current.screen);
  });

  it("keeps the share when joining the room the member is already in", async () => {
    const h = inRoom(true);
    assert.equal(await h.join("room-a"), true);
    assert.equal(h.sentMedia[0].screen, true);
    assert.deepEqual(h.stopped, []);
  });
});
