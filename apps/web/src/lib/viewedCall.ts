import type { VoiceSnapshot } from "@voxly/shared";

/**
 * Whether the voice room on screen is the call this Device is in, as the
 * server's snapshot confirms it.
 *
 * The call area and the account card both ask this one question: the call area
 * draws the call buttons when it is true and the card draws them when it is
 * not, so two answers would show Leave twice or nowhere.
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
