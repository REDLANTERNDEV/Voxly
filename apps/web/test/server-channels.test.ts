import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { describe, it } from "node:test";
import type { CategorySummary, RoomSummary } from "@voxly/shared";
import {
  channelName,
  forgetChannels,
  storeChannels,
  updateChannels,
  type ChannelsByServer
} from "../src/lib/serverChannels.js";

const room = (id: string, serverId: string, position = 0) => ({ id, serverId, position }) as unknown as RoomSummary;
const category = (id: string, serverId: string) => ({ id, serverId, position: 0 }) as unknown as CategorySummary;

describe("channels kept per Server", () => {
  it("names a channel on any loaded Server, and nothing that is not loaded", () => {
    const rooms = [{ ...room("b1", "b"), name: "Studio" }];
    const channels = storeChannels({}, "b", { rooms, categories: [], uncategorizedPosition: 0 });
    assert.equal(channelName(channels, "b1"), "Studio");
    assert.equal(channelName(channels, "a1"), undefined);
  });

  it("stores each Server's list under its own key and keeps the others", () => {
    let channels: ChannelsByServer = {};
    channels = storeChannels(channels, "a", { rooms: [room("a1", "a")], categories: [], uncategorizedPosition: 0 });
    channels = storeChannels(channels, "b", { rooms: [room("b1", "b")], categories: [], uncategorizedPosition: 2 });
    assert.deepEqual(
      channels.a?.rooms.map((item) => item.id),
      ["a1"]
    );
    assert.deepEqual(
      channels.b?.rooms.map((item) => item.id),
      ["b1"]
    );
    assert.equal(channels.b?.uncategorizedPosition, 2);
  });

  it("never files one Server's channels under another", () => {
    const channels = storeChannels({}, "a", {
      rooms: [room("a1", "a"), room("b1", "b")],
      categories: [category("ca", "a"), category("cb", "b")],
      uncategorizedPosition: 0
    });
    assert.deepEqual(
      channels.a?.rooms.map((item) => item.id),
      ["a1"]
    );
    assert.deepEqual(
      channels.a?.categories.map((item) => item.id),
      ["ca"]
    );
  });

  it("replaces a stored list wholesale when a fresh copy arrives", () => {
    const before = storeChannels({}, "a", { rooms: [room("a1", "a")], categories: [], uncategorizedPosition: 0 });
    const after = storeChannels(before, "a", { rooms: [room("a2", "a")], categories: [], uncategorizedPosition: 0 });
    assert.deepEqual(
      after.a?.rooms.map((item) => item.id),
      ["a2"]
    );
  });

  it("patches a Server that is not being viewed without touching the viewed one", () => {
    const viewed = { rooms: [room("a1", "a")], categories: [], uncategorizedPosition: 0 };
    const start = storeChannels(storeChannels({}, "a", viewed), "b", {
      rooms: [room("b1", "b")],
      categories: [],
      uncategorizedPosition: 0
    });
    const next = updateChannels(start, "b", (channels) => ({
      ...channels,
      rooms: [...channels.rooms, room("b2", "b", 1)]
    }));
    assert.deepEqual(
      next.b?.rooms.map((item) => item.id),
      ["b1", "b2"]
    );
    assert.equal(next.a, start.a);
  });

  it("does not make a Server that never loaded look loaded", () => {
    const next = updateChannels({}, "a", (channels) => ({ ...channels, rooms: [room("a1", "a")] }));
    assert.equal(next.a, undefined);
  });

  it("forgets a Server the member no longer belongs to", () => {
    const start = storeChannels({}, "a", { rooms: [room("a1", "a")], categories: [], uncategorizedPosition: 0 });
    assert.equal(forgetChannels(start, "a").a, undefined);
    assert.equal(forgetChannels(start, "missing"), start);
  });
});

describe("server switching", () => {
  const controller = readFileSync("src/app/useWorkspaceController.ts", "utf8");
  const routes = readFileSync("src/app/AppRoutes.tsx", "utf8");

  it("switches to a Server it has seen without waiting on the network", () => {
    const select = controller.slice(controller.indexOf("selectServer:"), controller.indexOf("createServer:"));
    assert.match(select, /channelsByServerRef\.current\[serverId\]\s*\?\?\s*\(await refreshRooms\(serverId\)\)/);
  });

  it("is ready as soon as the viewed Server's channels are in memory", () => {
    assert.match(controller, /workspaceReady:\s*serverListReady\s*&&\s*activeChannels\s*!==\s*undefined/);
  });

  it("forgets every stored channel list when the Account changes", () => {
    assert.match(controller, /update\(state\.accountId === account \? state\.byServer : \{\}\)/);
    assert.match(controller, /accountIdRef\.current\s*!==\s*account/);
  });

  it("keeps the shell on screen once a workspace has been drawn", () => {
    assert.ok(routes.indexOf("if (waitInShell && shellProps)") > 0);
    assert.ok(
      routes.indexOf("if (waitInShell && shellProps)") <
        routes.indexOf("if (user && workspaceRoute && !workspaceReady) return renderSurface(<AppShellSkeleton")
    );
  });

  it("does not reload a room's history when only the channel list was refreshed", () => {
    const chat = readFileSync("src/features/chat/useChatController.ts", "utf8");
    assert.match(chat, /\}, \[currentRoomId, currentRoomKind, route, user\]\);/);
  });
});
