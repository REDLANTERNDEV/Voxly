import assert from "node:assert/strict";
import { describe, it } from "node:test";
import type { VisualTarget, VoiceSetVisualSubscriptionsAck } from "@voxly/shared";
import {
  diagnosticDisconnectReason,
  iceUsername,
  peerRouteKind,
  requestVisualSubscriptions,
  signalingGraceFor,
  voiceRecoveryRetryDelayMs,
  voiceRouteKind,
  voiceSignalingGraceMs
} from "../src/lib/voiceRecovery.js";
import type { VoxlySocket } from "../src/socket.js";

describe("voice recovery requests", () => {
  it("settles with the visual subscription acknowledgement", async () => {
    const targets: VisualTarget[] = [{ publisherUserId: "publisher", kind: "screen" }];
    const response: VoiceSetVisualSubscriptionsAck = { ok: true, targets };
    const socket = {
      emit: (_event: string, _request: unknown, ack: (value: VoiceSetVisualSubscriptionsAck) => void) => ack(response)
    } as unknown as VoxlySocket;

    assert.deepEqual(await requestVisualSubscriptions(socket, { roomId: "lobby", targets }, 25), response);
  });

  it("returns a deterministic timeout when the subscription ACK is lost", async () => {
    const socket = { emit: () => undefined } as unknown as VoxlySocket;

    assert.deepEqual(await requestVisualSubscriptions(socket, { roomId: "lobby", targets: [] }, 1), {
      ok: false,
      error: "timeout"
    });
  });

  it("uses a bounded delay between connected recovery attempts", () => {
    assert.equal(voiceRecoveryRetryDelayMs, 2_000);
  });

  it("holds peer media through an outage shorter than the server's seat hold", () => {
    // The server's RECONNECT_GRACE_MS (apps/server/src/voice.ts).
    const serverGrace = 15_000;
    // Closing sooner turns a blip into silence; holding longer than the server
    // republishes a share to watchers the server has already forgotten.
    assert.ok(voiceSignalingGraceMs >= 10_000);
    assert.ok(voiceSignalingGraceMs < serverGrace);
  });

  it("reports only Socket.IO's own disconnect reasons", () => {
    assert.equal(diagnosticDisconnectReason("ping timeout"), "ping timeout");
    assert.equal(diagnosticDisconnectReason("transport close"), "transport close");
    assert.equal(diagnosticDisconnectReason("192.0.2.1 refused"), "other");
    assert.equal(diagnosticDisconnectReason(undefined), "other");
  });

  it("gives no grace to a socket closed on purpose", () => {
    assert.equal(signalingGraceFor("io server disconnect"), 0);
    assert.equal(signalingGraceFor("io client disconnect"), 0);
    assert.equal(signalingGraceFor("ping timeout"), voiceSignalingGraceMs);
    assert.equal(signalingGraceFor("transport close"), voiceSignalingGraceMs);
  });
});

describe("which routes renewed TURN credentials reach", () => {
  const stats = (...entries: Record<string, unknown>[]) => ({
    getStats: async () => new Map(entries.map((entry, index) => [String(index), entry])) as unknown as RTCStatsReport
  });
  const route = (local: string, remote: string) =>
    stats(
      { id: "t", type: "transport", selectedCandidatePairId: "p" },
      { id: "p", type: "candidate-pair", state: "succeeded", localCandidateId: "l", remoteCandidateId: "r" },
      { id: "l", type: "local-candidate", candidateType: local },
      { id: "r", type: "remote-candidate", candidateType: remote }
    );

  it("tells a relayed route from a direct one", async () => {
    assert.equal(await peerRouteKind(route("relay", "srflx")), "relay");
    assert.equal(await peerRouteKind(route("srflx", "relay")), "relay");
    assert.equal(await peerRouteKind(route("host", "srflx")), "direct");
  });

  it("does not take a route it cannot read for a direct one", async () => {
    assert.equal(await peerRouteKind({ getStats: () => Promise.reject(new Error("closed")) }), "unknown");
    assert.equal(await peerRouteKind(stats()), "unknown");
    assert.equal(voiceRouteKind(undefined), "unknown");
    assert.equal(voiceRouteKind("mystery"), "unknown");
  });

  it("reads the ICE username a restart replaces", () => {
    assert.equal(iceUsername("v=0\r\na=ice-ufrag:abcd\r\na=ice-pwd:x\r\n"), "abcd");
    assert.equal(iceUsername("v=0\r\n"), null);
    assert.equal(iceUsername(undefined), null);
  });
});
