import type { VisualTarget, VoiceSetVisualSubscriptionsAck } from "@voxly/shared";
import type { VoxlySocket } from "../socket.js";

export const voiceRecoveryRetryDelayMs = 2_000;
export const visualSubscriptionTimeoutMs = 5_000;
/**
 * How long a signaling outage leaves live peer media alone. Media is
 * peer-to-peer and usually survives a dropped socket untouched, so tearing it
 * down at once turned every brief blip into silence and a closed share. Kept
 * inside the server's 15-second seat hold (`RECONNECT_GRACE_MS`) so a member
 * who comes back in time finds the same room, the same peers and the same
 * watchers.
 */
export const voiceSignalingGraceMs = 12_000;

/** Socket.IO's own disconnect reasons; anything else is reported as "other". */
const socketDisconnectReasons = new Set([
  "io server disconnect",
  "io client disconnect",
  "ping timeout",
  "transport close",
  "transport error",
  "parse error"
]);

/**
 * A socket the server or this client closed on purpose (sign-out elsewhere, a
 * revoked Device, a kick) is not a network blip and will not reconnect on its
 * own, so its media gets no grace at all.
 */
export function signalingGraceFor(reason: unknown) {
  return reason === "io server disconnect" || reason === "io client disconnect" ? 0 : voiceSignalingGraceMs;
}

export function diagnosticDisconnectReason(reason: unknown) {
  return typeof reason === "string" && socketDisconnectReasons.has(reason) ? reason : "other";
}

export interface VisualSubscriptionRequest {
  roomId: string;
  targets: VisualTarget[];
}

export type VisualSubscriptionResult = VoiceSetVisualSubscriptionsAck | { ok: false; error: "timeout" };

export function requestVisualSubscriptions(
  socket: VoxlySocket,
  request: VisualSubscriptionRequest,
  timeoutMs = visualSubscriptionTimeoutMs
): Promise<VisualSubscriptionResult> {
  return new Promise((resolve) => {
    let settled = false;
    const finish = (result: VisualSubscriptionResult) => {
      if (settled) return;
      settled = true;
      clearTimeout(timeout);
      resolve(result);
    };
    const timeout = setTimeout(() => finish({ ok: false, error: "timeout" }), timeoutMs);
    socket.emit("voice:setVisualSubscriptions", request, (response) => finish(response));
  });
}
