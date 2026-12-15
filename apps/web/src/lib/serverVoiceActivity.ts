import type { VoiceSnapshot } from "@voxly/shared";
import type { ChannelsByServer, ServerChannels } from "./serverChannels.js";

/**
 * What a Server's icon in the workspace rail says about voice there: the
 * member is in one of its voice channels themself, or somebody else is.
 */
export type ServerVoiceActivity = "self" | "occupied";

/**
 * Reads one Server's voice state from the rosters the client holds. Only the
 * voice channels in the Server's own channel list count, so a roster left over
 * for a channel since deleted or turned Hidden never lights the badge; the
 * server never sends a Hidden channel's roster in the first place. A Bot alone
 * is not somebody in voice.
 */
export function serverVoiceActivity(
  channels: ServerChannels | undefined,
  snapshots: Readonly<Record<string, VoiceSnapshot>>,
  activeVoiceRoomId: string | null
): ServerVoiceActivity | null {
  if (!channels) return null;
  const voiceRooms = channels.rooms.filter((room) => room.kind === "voice");
  if (activeVoiceRoomId && voiceRooms.some((room) => room.id === activeVoiceRoomId)) return "self";
  const occupied = voiceRooms.some((room) => (snapshots[room.id]?.members ?? []).some((member) => !member.user.isBot));
  return occupied ? "occupied" : null;
}

/** `serverVoiceActivity` for every loaded Server, leaving out the quiet ones. */
export function serverVoiceActivities(
  channelsByServer: ChannelsByServer,
  snapshots: Readonly<Record<string, VoiceSnapshot>>,
  activeVoiceRoomId: string | null
): Record<string, ServerVoiceActivity> {
  const activities: Record<string, ServerVoiceActivity> = {};
  for (const [serverId, channels] of Object.entries(channelsByServer)) {
    const activity = serverVoiceActivity(channels, snapshots, activeVoiceRoomId);
    if (activity) activities[serverId] = activity;
  }
  return activities;
}
