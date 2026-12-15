import assert from "node:assert/strict";
import { describe, it } from "node:test";
import type { VisualTarget, VoiceSetVisualSubscriptionsAck } from "@voxly/shared";
import {
  diagnosticDisconnectReason,
  requestVisualSubscriptions,
  signalingGraceFor,
  voiceRecoveryRetryDelayMs,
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
