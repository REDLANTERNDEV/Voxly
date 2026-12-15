import type { VisualTarget, VoiceSetVisualSubscriptionsAck } from "@voxly/shared";
import type { VoxlySocket } from "../socket.js";
import { readVoiceTransport } from "./voiceQuality.js";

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

/** A route's kind as far as TURN credentials are concerned; only `direct` may skip them. */
export function voiceRouteKind(candidateType: string | null | undefined): "relay" | "direct" | "unknown" {
  if (candidateType === "relay") return "relay";
  if (candidateType === "host" || candidateType === "srflx" || candidateType === "prflx") return "direct";
  return "unknown";
}

/** Reads the connection's selected route; a report that cannot be read is `unknown`. */
export async function peerRouteKind(peer: Pick<RTCPeerConnection, "getStats">) {
  try {
    const report: Record<string, unknown>[] = [];
    (await peer.getStats()).forEach((value) => report.push(value as Record<string, unknown>));
    return voiceRouteKind(readVoiceTransport(report).candidateType);
  } catch {
    return "unknown" as const;
  }
}

/** The session's ICE username fragment; an ICE restart is the only thing that changes it. */
export function iceUsername(sdp: string | null | undefined) {
  return (sdp && /^a=ice-ufrag:(\S+)/m.exec(sdp)?.[1]) || null;
}

/** A restart begun for renewed TURN credentials, and the ICE username it must replace. */
export interface CredentialRestart {
  peer: object;
  usernameBefore: string | null;
}

/**
 * Whether a credentials restart on this connection has yet to replace its ICE
 * session. Until it has, a connected route still holds the old credentials, so
 * nothing may settle the restart: only the new session proves it happened.
 */
export function credentialRestartUnproven(
  restart: CredentialRestart | undefined,
  peer: { currentLocalDescription?: { sdp?: string } | null }
) {
  return Boolean(
    restart &&
    restart.peer === peer &&
    restart.usernameBefore !== null &&
    iceUsername(peer.currentLocalDescription?.sdp) === restart.usernameBefore
  );
}
