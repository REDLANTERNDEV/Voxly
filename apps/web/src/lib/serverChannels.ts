import type { CategorySummary, RoomSummary } from "@voxly/shared";

/** One Server's channel list, exactly as `GET /api/servers/:id/rooms` answered it. */
export interface ServerChannels {
  rooms: RoomSummary[];
  categories: CategorySummary[];
  uncategorizedPosition: number;
}

/**
 * Every Server's channel list the client has seen this session, keyed by Server.
 * Kept per Server rather than for the viewed one alone so switching back to a
 * Server draws at once from memory while a fresh copy is fetched behind it. A
 * Server that is absent has never loaded, which is the only time a switch
 * shows a loading state.
 */
export type ChannelsByServer = Readonly<Record<string, ServerChannels>>;

export const noChannels: ServerChannels = { rooms: [], categories: [], uncategorizedPosition: 0 };

/** A channel's name wherever it lives, not only on the viewed Server. */
export function channelName(channels: ChannelsByServer, roomId: string): string | undefined {
  for (const { rooms } of Object.values(channels)) {
    const room = rooms.find((candidate) => candidate.id === roomId);
    if (room) return room.name;
  }
  return undefined;
}

export function storeChannels(current: ChannelsByServer, serverId: string, next: ServerChannels): ChannelsByServer {
  return {
    ...current,
    [serverId]: {
      // A Server's list only ever holds that Server's channels, whatever answered.
      rooms: next.rooms.filter((room) => room.serverId === serverId),
      categories: next.categories.filter((category) => category.serverId === serverId),
      uncategorizedPosition: next.uncategorizedPosition
    }
  };
}

/**
 * Changes one Server's list in place, as an acknowledged rename or creation
 * does. A Server that has not loaded is left alone: patching an empty list
 * would make it look loaded with one channel in it.
 */
export function updateChannels(
  current: ChannelsByServer,
  serverId: string,
  update: (channels: ServerChannels) => ServerChannels
): ChannelsByServer {
  const channels = current[serverId];
  return channels ? storeChannels(current, serverId, update(channels)) : current;
}

export function forgetChannels(current: ChannelsByServer, serverId: string): ChannelsByServer {
  if (!(serverId in current)) return current;
  const next = { ...current };
  delete next[serverId];
  return next;
}

/**
 * The channel a switch to a Server opens: the text channel last read there,
 * else its first text channel, else its first channel of any kind. One choice
 * shared by the click, by the history fetched ahead of it, and by leaving the
 * owner panel.
 */
export function landingRoom(channels: Pick<ServerChannels, "rooms">, rememberedTextRoomId: string | undefined) {
  const text = channels.rooms.filter((room) => room.kind === "text");
  return text.find((room) => room.id === rememberedTextRoomId) ?? text[0] ?? channels.rooms[0];
}

/** How long a stored list counts as current without asking again. */
export const freshChannelsMs = 10_000;

export function channelsAreFresh(fetchedAt: number | undefined, now: number) {
  return fetchedAt !== undefined && now - fetchedAt < freshChannelsMs;
}

/**
 * Channels a member could see before and cannot now: deleted, turned Hidden,
 * or the whole Server gone. Whatever the client holds for them is dropped.
 */
export function lostRoomIds(before: ServerChannels | undefined, after: ServerChannels | undefined) {
  if (!before) return [];
  const kept = new Set((after?.rooms ?? []).map((room) => room.id));
  return before.rooms.filter((room) => !kept.has(room.id)).map((room) => room.id);
}
