import type {
  ChatMessage,
  NotificationLevel,
  NotificationStateResponse,
  RoomUnreadState,
  ServerNotificationMute,
  ServerNotificationState
} from "@voxly/shared";
import { isMentioned } from "./chatInteractions.js";

function muteActive(mute: ServerNotificationMute | undefined, now: number) {
  return mute?.mode === "indefinite" || (mute?.mode === "until" && Date.parse(mute.until) > now);
}

export function serverNotificationsMuted(state: ServerNotificationState | undefined, now = Date.now()) {
  return muteActive(state?.mute, now);
}

/** Whether this one channel is muted by its own setting, not counting its Server's. */
export function roomOwnMute(room: RoomUnreadState | undefined, now = Date.now()) {
  return muteActive(room?.mute, now);
}

/** The level a channel works by: its own, or its Server's when it follows the Server. */
export function effectiveLevel(
  room: RoomUnreadState | undefined,
  server: ServerNotificationState | undefined
): NotificationLevel {
  const own = room?.level;
  return own && own !== "server" ? own : (server?.level ?? "all");
}

/** A channel is muted when it or its Server is. */
export function roomMuted(
  room: RoomUnreadState | undefined,
  server: ServerNotificationState | undefined,
  now = Date.now()
) {
  return roomOwnMute(room, now) || serverNotificationsMuted(server, now);
}

/**
 * What a channel row shows. The unread marker is for ordinary messages and a
 * mute hides it; the number is Mentions only, and gets through a mute. Only
 * the level `nothing` hides the number.
 */
export interface RoomIndicator {
  unread: boolean;
  mentions: number;
  muted: boolean;
}

export function roomIndicator(
  room: RoomUnreadState | undefined,
  server: ServerNotificationState | undefined,
  now = Date.now()
): RoomIndicator {
  const muted = roomMuted(room, server, now);
  return {
    unread: Boolean(room?.unreadCount) && !muted,
    mentions: effectiveLevel(room, server) === "nothing" ? 0 : (room?.mentionCount ?? 0),
    muted
  };
}

/** What a Server's icon shows: a pill for unread messages and a number for Mentions. */
export function serverIndicator(state: ServerNotificationState | undefined, now = Date.now()) {
  const rooms = (state?.rooms ?? []).map((room) => roomIndicator(room, state, now));
  return {
    pill: rooms.some((room) => room.unread),
    mentions: rooms.reduce((total, room) => total + room.mentions, 0)
  };
}

export function unreadBadge(count: number) {
  return count > 9 ? "9+" : String(count);
}

/** Every visible channel's indicator, keyed by channel. */
export function roomIndicators(snapshot: NotificationStateResponse | null, now = Date.now()) {
  return Object.fromEntries(
    snapshot?.servers.flatMap((server) =>
      server.rooms.map((room) => [room.roomId, roomIndicator(room, server, now)])
    ) ?? []
  ) as Record<string, RoomIndicator>;
}

/** Each channel's notification state as the server reported it, keyed by channel. */
export function roomStates(snapshot: NotificationStateResponse | null) {
  return Object.fromEntries(
    snapshot?.servers.flatMap((server) => server.rooms.map((room) => [room.roomId, room])) ?? []
  ) as Record<string, RoomUnreadState>;
}

/**
 * Whether a new message may sound and raise a desktop alert. A Mention of the
 * listener always may unless the level is `nothing`; anything else only at
 * `all` and in a channel that is not muted. Do Not Disturb and the Welcome
 * notice are gated before this.
 */
export function notifyFor(
  message: Pick<ChatMessage, "mentions" | "userId" | "roomId">,
  server: ServerNotificationState | undefined,
  userId: string,
  now = Date.now()
) {
  if (!server) return false;
  const room = server.rooms.find((candidate) => candidate.roomId === message.roomId);
  const level = effectiveLevel(room, server);
  if (level === "nothing") return false;
  if (isMentioned(message, userId)) return true;
  return level === "all" && !roomMuted(room, server, now);
}

export function canMarkRoomRead(input: { loaded: boolean; visible: boolean; focused: boolean }) {
  return input.loaded && input.visible && input.focused;
}
