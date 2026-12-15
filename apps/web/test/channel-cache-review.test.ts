import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { describe, it } from "node:test";
import type { ChatMessage, RoomSummary } from "@voxly/shared";
import { withLoadedHistory } from "../src/features/chat/useChatController.js";
import {
  channelsAreFresh,
  freshChannelsMs,
  landingRoom,
  lostRoomIds,
  type ServerChannels
} from "../src/lib/serverChannels.js";

const room = (id: string, kind: "text" | "voice" = "text") => ({ id, serverId: "s", kind, position: 0 }) as RoomSummary;
const channels = (...rooms: RoomSummary[]): ServerChannels => ({ rooms, categories: [], uncategorizedPosition: 0 });
const message = (id: string, sequence: number) =>
  ({
    id,
    sequence,
    roomId: "r",
    serverId: "s",
    body: id,
    reactionState: { version: 0, reactions: [] }
  }) as unknown as ChatMessage;

describe("the channel a switch opens", () => {
  it("prefers the remembered text channel, then the first text channel, then any channel", () => {
    assert.equal(landingRoom(channels(room("a"), room("b")), "b")?.id, "b");
    assert.equal(landingRoom(channels(room("v", "voice"), room("a")), "gone")?.id, "a");
    assert.equal(landingRoom(channels(room("v", "voice")), undefined)?.id, "v");
    assert.equal(landingRoom(channels(), undefined), undefined);
  });

  it("is the same choice for the click and for the history fetched ahead of it", () => {
    const controller = readFileSync("src/app/useWorkspaceController.ts", "utf8");
    assert.equal(controller.match(/landingRoom\(/g)?.length, 2);
    assert.doesNotMatch(controller, /resolveRememberedRoom/);
  });
});

describe("how long a stored channel list counts as current", () => {
  it("is fresh only inside the window, and never when it was not fetched", () => {
    assert.equal(channelsAreFresh(1_000, 1_000 + freshChannelsMs - 1), true);
    assert.equal(channelsAreFresh(1_000, 1_000 + freshChannelsMs), false);
    assert.equal(channelsAreFresh(undefined, 0), false);
  });
});

describe("channels a member can no longer see", () => {
  it("lists what disappeared from a Server's list", () => {
    assert.deepEqual(lostRoomIds(channels(room("a"), room("b")), channels(room("a"))), ["b"]);
    assert.deepEqual(lostRoomIds(channels(room("a")), undefined), ["a"]);
    assert.deepEqual(lostRoomIds(undefined, channels(room("a"))), []);
  });

  it("drops their history and preloads when access is revoked or a channel goes", () => {
    const controller = readFileSync("src/app/useWorkspaceController.ts", "utf8");
    const chat = readFileSync("src/features/chat/useChatController.ts", "utf8");
    const app = readFileSync("src/App.tsx", "utf8");
    assert.match(controller, /revokeAccess: \(serverId: string\) => \{\s*forgetServerChannels\(serverId\);/);
    assert.match(controller, /lostRoomIds\(channelsByServerRef\.current\[serverId\], channels\)/);
    assert.match(app, /workspace\.forgetRoomsRef\.current = chat\.forgetRooms;/);
    const forget = chat.slice(chat.indexOf("const forgetRooms"), chat.indexOf("return {\n    forgetRooms"));
    for (const held of [
      "preloadedRef",
      "setMessagesByRoom",
      "setContextByRoom",
      "setLoadedWatermarks",
      "setOutboxByRoom"
    ])
      assert.ok(forget.includes(held), `forgetRooms leaves ${held}`);
  });
});

describe("after a reconnect", () => {
  it("fetches every stored Server's list again, not only the viewed one", () => {
    const controller = readFileSync("src/app/useWorkspaceController.ts", "utf8");
    const reconnected = controller.slice(controller.indexOf("reconnected: () =>"), controller.indexOf("rolesChanged:"));
    assert.match(reconnected, /channelsFetchedAt\.current = \{\};/);
    assert.match(reconnected, /Object\.keys\(channelsByServerRef\.current\)/);
  });
});

describe("another Account's channels", () => {
  const controller = readFileSync("src/app/useWorkspaceController.ts", "utf8");

  it("are read only by the Account they were loaded for", () => {
    assert.match(controller, /channelsState\.accountId === accountId \? channelsState\.byServer : noServerChannels/);
  });

  it("are never handed back for a switch to navigate by", () => {
    assert.match(controller, /if \(accountIdRef\.current !== account\) return undefined;/);
    assert.match(controller, /const target = response && landingRoom\(/);
  });
});

describe("a refused Role change", () => {
  it("takes back only the guess, never a refresh that landed meanwhile", () => {
    const controller = readFileSync("src/app/useWorkspaceController.ts", "utf8");
    const update = controller.slice(controller.indexOf("updateRole: async"), controller.indexOf("reorderRoles:"));
    assert.match(update, /role === shown \? previous : role/);
  });

  it("keeps the guess when an answer arrives without the member's Roles", () => {
    const section = readFileSync("src/features/serverSettings/ServerMembersSection.tsx", "utf8");
    assert.doesNotMatch(section, /setHeld\(\(\) => user\.roleIds \?\? \[\]\)\)/);
    assert.match(section, /if \(user\.roleIds\) setHeld/);
  });
});

describe("a channel's history merged over what is held", () => {
  const keep = new Set<string>();
  const same = (item: ChatMessage) => item;

  it("takes the answer and keeps realtime arrivals newer than it", () => {
    const held = { r: [message("old", 1), message("live", 5)] };
    const merged = withLoadedHistory(
      held,
      "r",
      { messages: [message("a", 2), message("b", 3)], readThroughSequence: 3 } as never,
      keep,
      same
    );
    assert.deepEqual(
      merged.r?.map((item) => item.id),
      ["a", "b", "live"]
    );
  });

  it("leaves out messages deleted while the request was on its way", () => {
    const merged = withLoadedHistory(
      {},
      "r",
      { messages: [message("a", 1), message("b", 2)], readThroughSequence: 2 } as never,
      new Set(["a"]),
      same
    );
    assert.deepEqual(
      merged.r?.map((item) => item.id),
      ["b"]
    );
  });

  it("does not touch any other channel", () => {
    const other = [message("x", 1)];
    const merged = withLoadedHistory({ other }, "r", { messages: [], readThroughSequence: 0 } as never, keep, same);
    assert.equal(merged.other, other);
  });
});
