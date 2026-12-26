import type { VoiceSnapshot } from "@voxly/shared";

/**
 * Whether the voice channel on screen is the call this Device is in, as the
 * server's snapshot confirms it.
 *
 * The call area draws the call buttons, streams and speaking rings only when it
 * is, and the Music window offers nothing until it is.
 */
export function isViewingOwnCall(
  viewedRoomId: string | null | undefined,
  activeVoiceRoomId: string | null | undefined,
  snapshot: Pick<VoiceSnapshot, "viewerInVoiceRoom" | "members"> | undefined,
  userId: string
): boolean {
  return Boolean(
    viewedRoomId &&
    activeVoiceRoomId === viewedRoomId &&
    snapshot?.viewerInVoiceRoom &&
    snapshot.members.some((member) => member.user.userId === userId)
  );
}
