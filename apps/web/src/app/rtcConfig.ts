import type { RtcConfigResponse } from "../types.js";

export const rtcConfigRetryMs = 10_000;
export const rtcConfigCheckMs = 30_000;
const refreshLeadMs = 5 * 60_000;
const refreshFloorMs = 60_000;
const publicStunRtcConfig: RtcConfigResponse = {
  iceServers: [{ urls: "stun:stun.l.google.com:19302" }],
  expiresAt: null
};

export function rtcConfigAfterFetchFailure(current: RtcConfigResponse, hasSuccessfulConfig: boolean) {
  return hasSuccessfulConfig ? current : publicStunRtcConfig;
}

/**
 * Runs `refresh` once, five minutes before the credentials expire.
 *
 * A single long timer is not enough: it stops while the computer sleeps, so a
 * Device that woke up kept offering expired TURN credentials until the rest of
 * the wait had passed. The due time is therefore compared with the clock, both
 * at a short interval and at the moments a page comes back to life.
 */
export function scheduleRtcConfigRefresh(expiresAt: number, refresh: () => void, target: EventTarget = window) {
  const dueAt = Math.max(Date.now() + refreshFloorMs, expiresAt * 1000 - refreshLeadMs);
  // `visibilitychange` is sent to the document and bubbles up to the window.
  const wakeEvents = ["visibilitychange", "focus", "online", "pageshow"];
  const check = () => {
    if (Date.now() < dueAt) return;
    cancel();
    refresh();
  };
  const timer = setInterval(check, rtcConfigCheckMs);
  for (const event of wakeEvents) target.addEventListener(event, check);
  function cancel() {
    clearInterval(timer);
    for (const event of wakeEvents) target.removeEventListener(event, check);
  }
  return cancel;
}
