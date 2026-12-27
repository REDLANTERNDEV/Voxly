import type { PresenceUser } from "@voxly/shared";

/**
 * Mention on a Profile card. The card belongs to the app chrome and the Draft
 * to the text channel on screen, so the request crosses as an event and the
 * composer inserts it exactly as the Mention picker would.
 */
export const composerMentionEvent = "voxly:composer-mention";

/**
 * Where that Mention goes: the last selection, inside the Draft as it is now.
 * Sending empties the field without moving the selection it remembers, and a
 * Mention placed past the end is dropped as one that no longer fits its text.
 */
export function mentionSelection(selection: { start: number; end: number }, length: number) {
  return { from: Math.min(selection.start, length), to: Math.min(selection.end, length) };
}

export function requestComposerMention(member: PresenceUser) {
  window.dispatchEvent(new CustomEvent<PresenceUser>(composerMentionEvent, { detail: member }));
}
