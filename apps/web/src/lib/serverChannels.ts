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
