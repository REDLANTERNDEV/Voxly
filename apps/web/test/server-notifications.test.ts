import assert from "node:assert/strict";
import { describe, it } from "node:test";
import type { ChatMessage, RoomUnreadState, ServerNotificationState } from "@voxly/shared";
import {
  canMarkRoomRead,
  effectiveLevel,
  notifyFor,
  roomIndicator,
  roomIndicators,
  serverIndicator,
  serverNotificationsMuted,
  unreadBadge
} from "../src/lib/serverNotifications.js";

const room = (overrides: Partial<RoomUnreadState> = {}): RoomUnreadState => ({
  roomId: "a1",
  unreadCount: 0,
  mentionCount: 0,
  lastReadSequence: 0,
  latestSequence: 0,
  level: "server",
  mute: { mode: "enabled" },
  ...overrides
});
const server = (
  rooms: RoomUnreadState[],
  overrides: Partial<ServerNotificationState> = {}
): ServerNotificationState => ({
  serverId: "a",
  mute: { mode: "enabled" },
  level: "all",
  rooms,
  ...overrides
});
const mention = (recipientIds: string[]): ChatMessage["mentions"][number] => ({
  kind: "everyone",
  id: "m",
  start: 0,
  end: 9,
  nickname: "",
  mentionCode: "",
  authorDeleted: false,
  recipientIds
});

describe("Server notification presentation", () => {
  it("numbers only Mentions and shows a pill for any other unread message", () => {
    const state = server([
      room({ roomId: "a1", unreadCount: 8, mentionCount: 0 }),
      room({ roomId: "a2", unreadCount: 3, mentionCount: 11 })
    ]);
    assert.deepEqual(serverIndicator(state), { pill: true, mentions: 11 });
    assert.deepEqual(serverIndicator(server([room({ unreadCount: 2 })])), { pill: true, mentions: 0 });
    assert.deepEqual(serverIndicator(server([room()])), { pill: false, mentions: 0 });
    assert.equal(unreadBadge(11), "9+");
    assert.equal(unreadBadge(9), "9");
  });

  it("lets a Mention through a mute but hides the unread marker until it expires", () => {
    const until = "2026-01-01T00:00:00Z";
    const muted = server([room({ unreadCount: 4, mentionCount: 1 })], { mute: { mode: "until", until } });
    assert.deepEqual(serverIndicator(muted, Date.parse(until) - 1), { pill: false, mentions: 1 });
    assert.deepEqual(serverIndicator(muted, Date.parse(until)), { pill: true, mentions: 1 });
    assert.equal(serverNotificationsMuted({ ...muted, mute: { mode: "indefinite" } }), true);

    const channelMuted = room({ unreadCount: 4, mentionCount: 2, mute: { mode: "indefinite" } });
    assert.deepEqual(roomIndicator(channelMuted, server([channelMuted])), { unread: false, mentions: 2, muted: true });
  });

  it("follows the Server's level unless the channel has its own, and Nothing hides the number", () => {
    const quiet = room({ unreadCount: 1, mentionCount: 3, level: "nothing" });
    assert.equal(effectiveLevel(quiet, server([quiet])), "nothing");
    assert.equal(roomIndicator(quiet, server([quiet])).mentions, 0);
    const follows = room({ mentionCount: 3 });
    assert.equal(effectiveLevel(follows, server([follows], { level: "mentions" })), "mentions");
    assert.deepEqual(roomIndicators({ serverTime: "now", servers: [server([quiet])] }), {
      a1: { unread: true, mentions: 0, muted: false }
    });
  });

  it("sounds every message at All, only Mentions at Only mentions, and nothing at Nothing", () => {
    const plain = { roomId: "a1", userId: "other", mentions: [] };
    const mentioned = { roomId: "a1", userId: "other", mentions: [mention(["me"])] };
    const at = (level: RoomUnreadState["level"], extra: Partial<ServerNotificationState> = {}) =>
      server([room({ level })], extra);
    assert.equal(notifyFor(plain, at("all"), "me"), true);
    assert.equal(notifyFor(plain, at("mentions"), "me"), false);
    assert.equal(notifyFor(mentioned, at("mentions"), "me"), true);
    assert.equal(notifyFor(mentioned, at("nothing"), "me"), false);
    assert.equal(notifyFor(plain, at("server", { level: "mentions" }), "me"), false);
    // A mute silences ordinary messages, never a Mention.
    const muted = at("all", { mute: { mode: "indefinite" } });
    assert.equal(notifyFor(plain, muted, "me"), false);
    assert.equal(notifyFor(mentioned, muted, "me"), true);
    assert.equal(notifyFor(plain, undefined, "me"), false);
  });

  it("does not mark background or failed histories as read", () => {
    for (const input of [
      { loaded: false, visible: true, focused: true },
      { loaded: true, visible: false, focused: true },
      { loaded: true, visible: true, focused: false }
    ])
      assert.equal(canMarkRoomRead(input), false);
    assert.equal(canMarkRoomRead({ loaded: true, visible: true, focused: true }), true);
  });
});
