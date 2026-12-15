import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { describe, it } from "node:test";
import ts from "typescript";
import { nextCallStart } from "../src/lib/callLength.js";
import { VoiceQualityController } from "../src/lib/voiceQualityController.js";
import { iceUsername } from "../src/lib/voiceRecovery.js";
import {
  advancePeerRecovery,
  initialPeerRecoveryState,
  isPeerConnectionReady,
  voicePeerConnectionTimeoutMs,
  type PeerRecoveryState
} from "../src/lib/voicePeerRecovery.js";

// Execute the hook's actual callbacks with controlled peer/timer boundaries.
// These tests cover the orchestration that state-machine-only tests missed.
function callback(name: string, dependencies: Record<string, unknown>) {
  const source = readFileSync("src/lib/useVoiceMedia.ts", "utf8");
  const file = ts.createSourceFile("useVoiceMedia.ts", source, ts.ScriptTarget.Latest, true);
  let expression = "";
  function visit(node: ts.Node) {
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
        recoverPeer: (id: string) => recovered.push(id)
      });
      await handle({ fromUserId: "b", signal: { type: "ice-restart-request" } });
      assert.equal(recovered.length, expected);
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
    const resend = callback("resendUnsentSignals", {
      socket: { connected: true, emit: (_event: string, payload: unknown) => signals.push(payload) },
      roomRef: { current: "room" },
      peersRef,
      unsentSignalsRef,
      localStreamDescriptors: () => []
    });
    resend();
    assert.deepEqual(signals, [
      { roomId: "room", toUserId: "waiting", signal: { type: "offer", sdp: "restart-offer", streams: [] } },
      { roomId: "room", toUserId: "asking", signal: { type: "ice-restart-request" } }
    ]);
    assert.equal(unsentSignalsRef.current.size, 0);
    resend();
    assert.equal(signals.length, 2, "each kept signal goes once");
  });

  it("sends them only after the rejoin and its subscriptions succeed", () => {
    const source = readFileSync("src/lib/useVoiceMedia.ts", "utf8");
    const recovery =
      /const\s+attemptRecovery\s*=\s*async\s*\(\s*\)\s*=>\s*\{([\s\S]*?)\n\s*\}\s*;\s*const\s+onConnect/.exec(
        source
      )?.[1] ?? "";
    const subscribed = recovery.indexOf("restoreStream");
    const resent = recovery.indexOf("resendUnsentSignalsRef.current()");
    assert.notEqual(resent, -1, "a successful rejoin sends what the outage kept");
    assert.ok(subscribed < resent);
  });
});
