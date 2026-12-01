import type { Translate } from "../app/types.js";
import type { OwnerInvite } from "../types.js";

/** The invites that still admit someone; a timed one leaves the list as it runs out. */
export function activeInvites(invites: OwnerInvite[], now: number) {
  return invites.filter((invite) => invite.expiresAt === null || Date.parse(invite.expiresAt) > now);
}

/** Time left as a clock, with whole days in front of it: "00:29:41" or "6d 23:59:08". */
export function inviteCountdown(remainingMs: number, t: Translate) {
  const seconds = Math.max(0, Math.ceil(remainingMs / 1000));
  const two = (value: number) => String(value).padStart(2, "0");
  const clock = `${two(Math.floor(seconds / 3600) % 24)}:${two(Math.floor(seconds / 60) % 60)}:${two(seconds % 60)}`;
  const days = Math.floor(seconds / 86_400);
  return days > 0 ? t("invite.countdownDays", { days, clock }) : clock;
}
