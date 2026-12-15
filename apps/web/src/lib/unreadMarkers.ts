import type { ChatMessage, RoomUnreadState } from "@voxly/shared";

/**
 * Where a reader's unread run began when they arrived in a channel, and how
 * long it was. Taken before arriving marks the channel read, so the NEW
 * divider and the new-messages bar keep saying where the new messages began.
 */
export interface UnreadEntry {
  lastReadSequence: number;
  count: number;
}

export function unreadEntry(state: Pick<RoomUnreadState, "lastReadSequence" | "unreadCount">): UnreadEntry {
  return { lastReadSequence: state.lastReadSequence, count: state.unreadCount };
}

/**
 * Where the unread divider goes: before the first message past the read
 * cursor the channel had when the reader arrived, never before their own.
 * -1 when that message is not on the page.
 */
export function unreadDividerIndex(
  messages: ReadonlyArray<Pick<ChatMessage, "sequence" | "userId">>,
  lastReadSequence: number,
  userId: string
) {
  return messages.findIndex((message) => message.sequence > lastReadSequence && message.userId !== userId);
}

type UnreadBarKey = "chat.newMessagesCount" | "chat.newMessageSince" | "chat.newMessagesSince";

/**
 * The new-messages bar's words: "N new messages since <time>" when the first
 * unread message is on the page, so its time is known, otherwise only the count.
 */
export function unreadBarText(
  entry: UnreadEntry | null,
  since: string | null,
  t: (key: UnreadBarKey, values: Record<string, string | number>) => string
) {
  if (!entry) return "";
  if (since === null) return t("chat.newMessagesCount", { count: entry.count });
  return entry.count === 1
    ? t("chat.newMessageSince", { time: since })
    : t("chat.newMessagesSince", { count: entry.count, time: since });
}
