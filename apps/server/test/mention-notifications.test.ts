import { cookieJar } from "./sessionCookies.js";
import assert from "node:assert/strict";
import { afterEach, beforeEach, describe, it } from "node:test";
import { mkdtemp, rm } from "node:fs/promises";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { createVoxlyApp, type VoxlyApp } from "../src/app.js";
import { all, one } from "../src/db/database.js";

const serverId = "the-basement";

describe("Mention counts and Notification levels", () => {
  let app: VoxlyApp, directory: string;
  beforeEach(async () => {
    directory = await mkdtemp(join(tmpdir(), "voxly-mention-notifications-"));
    app = await createVoxlyApp({
      databasePath: join(directory, "database.sqlite"),
      ownerBootstrapToken: "bootstrap-secret",
      allowHttpOwnerBootstrap: true,
      secureCookies: false
    });
  });
  afterEach(async () => {
    await app.close();
    await rm(directory, { recursive: true, force: true });
  });

  type Identity = { cookies: Record<string, string>; id: string };
  async function owner(): Promise<Identity> {
    const response = await app.server.inject({
      method: "POST",
      url: "/api/bootstrap/owner",
      payload: { bootstrapToken: "bootstrap-secret", nickname: "Owner" }
    });
    assert.equal(response.statusCode, 201);
    return { cookies: cookieJar(response), id: response.json().user.id as string };
  }
  async function member(by: Identity, nickname: string): Promise<Identity> {
    const invite = await app.server.inject({
      method: "POST",
      url: "/api/owner/invites",
      cookies: by.cookies,
      payload: { label: nickname }
    });
    const response = await app.server.inject({
      method: "POST",
      url: "/api/invites/accept",
      payload: { inviteToken: invite.json().invite.token, nickname }
    });
    assert.equal(response.statusCode, 201);
    return { cookies: cookieJar(response), id: response.json().user.id as string };
  }
  function recruiterId() {
    return one<{ id: string }>(app.sqlite, "select id from roles where server_id = ? and seed = 'recruiter'", [
      serverId
    ])!.id;
  }
  function send(who: Identity, body: string, mentions: unknown[] = [], roomId = "general") {
    return app.server.inject({
      method: "POST",
      url: `/api/rooms/${roomId}/messages`,
      cookies: who.cookies,
      payload: { body, mentions }
    });
  }
  function roleMention(roleId: string, label = "@Recruiter") {
    return { body: `${label} look`, mentions: [{ kind: "role", roleId, start: 0, end: label.length }] };
  }
  async function general(who: Identity, roomId = "general") {
    const response = await app.server.inject({ method: "GET", url: "/api/notifications", cookies: who.cookies });
    assert.equal(response.statusCode, 200);
    const server = response.json().servers.find((entry: { serverId: string }) => entry.serverId === serverId);
    return { server, room: server.rooms.find((room: { roomId: string }) => room.roomId === roomId) };
  }
  async function giveRecruiter(by: Identity, to: Identity) {
    const give = await app.server.inject({
      method: "PUT",
      url: `/api/servers/${serverId}/members/${to.id}/roles/${recruiterId()}`,
      cookies: by.cookies
    });
    assert.ok(give.statusCode < 300);
  }
  async function privateChannel(by: Identity, name: string, listed: boolean, userIds: string[]) {
    const created = await app.server.inject({
      method: "POST",
      url: `/api/servers/${serverId}/rooms`,
      cookies: by.cookies,
      payload: { name, kind: "text", access: { isPrivate: true, listed, userIds, roleIds: [] } }
    });
    assert.equal(created.statusCode, 201);
    return created.json().room.id as string;
  }
  /** Who each stored Mention of a channel's messages reaches, in send order. */
  function recipientsIn(roomId: string) {
    return all<{ mentions: string }>(
      app.sqlite,
      "select mentions from messages where room_id = ? and mentions != '[]' order by sequence",
      [roomId]
    ).map((row) => (JSON.parse(row.mentions) as Array<{ recipientIds: string[] }>).map((m) => m.recipientIds.sort()));
  }

  it("counts only messages whose frozen recipients include the reader", async () => {
    const o = await owner();
    const holder = await member(o, "Holder");
    const other = await member(o, "Other");
    const give = await app.server.inject({
      method: "PUT",
      url: `/api/servers/${serverId}/members/${holder.id}/roles/${recruiterId()}`,
      cookies: o.cookies
    });
    assert.ok(give.statusCode < 300);

    assert.equal((await send(o, "plain words")).statusCode, 201);
    assert.equal((await send(o, "@everyone hi", [{ kind: "everyone", start: 0, end: 9 }])).statusCode, 201);
    // Nobody has a socket here, so @here reaches nobody.
    assert.equal((await send(o, "@here hi", [{ kind: "here", start: 0, end: 5 }])).statusCode, 201);
    const { body, mentions } = roleMention(recruiterId());
    assert.equal((await send(o, body, mentions)).statusCode, 201);
    // The reader's own Mentions never count for them.
    assert.equal((await send(holder, "@everyone mine", [{ kind: "everyone", start: 0, end: 9 }])).statusCode, 201);

    const holderState = (await general(holder)).room;
    // Four from the owner and Other's Welcome notice; none of them is a Mention but two.
    assert.equal(holderState.unreadCount, 5);
    assert.equal(holderState.mentionCount, 2);
    const otherState = (await general(other)).room;
    assert.equal(otherState.unreadCount, 5);
    assert.equal(otherState.mentionCount, 2);
  });

  it("lets anyone Mention a mentionable Role and only Manage roles holders the others", async () => {
    const o = await owner();
    const plain = await member(o, "Plain");
    const { body, mentions } = roleMention(recruiterId());
    assert.equal((await send(plain, body, mentions)).statusCode, 400);
    assert.equal((await send(o, body, mentions)).statusCode, 201);

    const everyone = one<{ id: string }>(app.sqlite, "select id from roles where server_id = ? and kind = 'everyone'", [
      serverId
    ])!.id;
    const asEveryone = roleMention(everyone, "@everyone");
    assert.equal((await send(o, asEveryone.body, asEveryone.mentions)).statusCode, 400);

    const toggle = await app.server.inject({
      method: "PATCH",
      url: `/api/servers/${serverId}/roles/${recruiterId()}`,
      cookies: o.cookies,
      payload: { mentionable: true }
    });
    assert.equal(toggle.statusCode, 200);
    assert.equal(toggle.json().role.mentionable, true);
    assert.equal((await send(plain, body, mentions)).statusCode, 201);
  });

  it("caps Role Mentions at five a message", async () => {
    const o = await owner();
    const id = recruiterId();
    const labels = Array.from({ length: 6 }, () => "@Recruiter");
    const body = labels.join(" ");
    const mentions = labels.map((label, index) => ({
      kind: "role",
      roleId: id,
      start: index * (label.length + 1),
      end: index * (label.length + 1) + label.length
    }));
    assert.equal((await send(o, body, mentions)).statusCode, 400);
    assert.equal((await send(o, labels.slice(0, 5).join(" "), mentions.slice(0, 5))).statusCode, 201);
  });

  it("keeps a member's channel level and mute apart from their Server's", async () => {
    const o = await owner();
    const m = await member(o, "Member");
    const unauthenticated = await app.server.inject({
      method: "PATCH",
      url: "/api/rooms/general/notification-settings",
      payload: { level: "mentions" }
    });
    assert.equal(unauthenticated.statusCode, 401);

    const set = await app.server.inject({
      method: "PATCH",
      url: "/api/rooms/general/notification-settings",
      cookies: m.cookies,
      payload: { level: "mentions", mute: { mode: "timed", durationMinutes: 60 } }
    });
    assert.equal(set.statusCode, 200);
    let { server, room } = await general(m);
    assert.equal(room.level, "mentions");
    assert.equal(room.mute.mode, "until");
    assert.equal(server.level, "all");
    assert.equal(server.mute.mode, "enabled");
    // The owner's own view of the channel is untouched.
    assert.equal((await general(o)).room.level, "server");

    const voiceRoom = one<{ id: string }>(app.sqlite, "select id from rooms where server_id = ? and kind = 'voice'", [
      serverId
    ])!.id;
    const voice = await app.server.inject({
      method: "PATCH",
      url: `/api/rooms/${voiceRoom}/notification-settings`,
      cookies: m.cookies,
      payload: { level: "nothing" }
    });
    assert.equal(voice.statusCode, 404);

    const serverLevel = await app.server.inject({
      method: "PATCH",
      url: `/api/servers/${serverId}/notification-settings`,
      cookies: m.cookies,
      payload: { level: "nothing" }
    });
    assert.equal(serverLevel.statusCode, 200);
    // The original bare mute shape still works and leaves the level alone.
    const bare = await app.server.inject({
      method: "PATCH",
      url: `/api/servers/${serverId}/notification-settings`,
      cookies: m.cookies,
      payload: { mode: "indefinite" }
    });
    assert.equal(bare.statusCode, 200);
    ({ server } = await general(m));
    assert.equal(server.level, "nothing");
    assert.equal(server.mute.mode, "indefinite");

    const follow = await app.server.inject({
      method: "PATCH",
      url: "/api/rooms/general/notification-settings",
      cookies: m.cookies,
      payload: { level: "server", mute: { mode: "enabled" } }
    });
    assert.equal(follow.statusCode, 200);
    ({ room } = await general(m));
    assert.equal(room.level, "server");
    assert.equal(room.mute.mode, "enabled");
  });
  it("holds a Role Mention's label to the Role's name, in any language a client words it", async () => {
    const o = await owner();
    const id = recruiterId();
    const forged = roleMention(id, "@Anything");
    assert.equal((await send(o, forged.body, forged.mentions)).statusCode, 400);
    const turkish = roleMention(id, "@Davetçi");
    assert.equal((await send(o, turkish.body, turkish.mentions)).statusCode, 201);
    const rename = await app.server.inject({
      method: "PATCH",
      url: `/api/servers/${serverId}/roles/${id}`,
      cookies: o.cookies,
      payload: { name: "Crew" }
    });
    assert.equal(rename.statusCode, 200);
    const stale = roleMention(id, "@Recruiter");
    assert.equal((await send(o, stale.body, stale.mentions)).statusCode, 400);
    const named = roleMention(id, "@Crew");
    assert.equal((await send(o, named.body, named.mentions)).statusCode, 201);
  });

  it("does not let a member without Manage roles make a Role mentionable", async () => {
    const o = await owner();
    const plain = await member(o, "Plain");
    const toggle = await app.server.inject({
      method: "PATCH",
      url: `/api/servers/${serverId}/roles/${recruiterId()}`,
      cookies: plain.cookies,
      payload: { mentionable: true }
    });
    assert.equal(toggle.statusCode, 403);
    assert.equal(
      one<{ mentionable: number }>(app.sqlite, "select mentionable from roles where id = ?", [recruiterId()])!
        .mentionable,
      0
    );
  });

  it("reaches only the Role holders who can enter a Hidden channel", async () => {
    const o = await owner();
    const inside = await member(o, "Inside");
    const outside = await member(o, "Outside");
    await giveRecruiter(o, inside);
    await giveRecruiter(o, outside);
    const den = await privateChannel(o, "den", false, [inside.id]);
    const { body, mentions } = roleMention(recruiterId());
    assert.equal((await send(o, body, mentions, den)).statusCode, 201);
    assert.deepEqual(recipientsIn(den), [[[inside.id]]]);
    assert.equal((await general(inside, den)).room.mentionCount, 1);
    assert.equal((await general(outside, den)).room, undefined);

    // Channel settings answer a channel the caller cannot see as if it did not exist.
    const hidden = await app.server.inject({
      method: "PATCH",
      url: `/api/rooms/${den}/notification-settings`,
      cookies: outside.cookies,
      payload: { level: "nothing" }
    });
    assert.equal(hidden.statusCode, 404);
  });

  it("reaches every reader of a Listed channel, entrant or not", async () => {
    const o = await owner();
    const inside = await member(o, "Inside");
    const reader = await member(o, "Reader");
    await giveRecruiter(o, inside);
    await giveRecruiter(o, reader);
    const news = await privateChannel(o, "news", true, [inside.id]);
    const { body, mentions } = roleMention(recruiterId());
    assert.equal((await send(o, body, mentions, news)).statusCode, 201);
    assert.equal((await send(o, "@everyone read", [{ kind: "everyone", start: 0, end: 9 }], news)).statusCode, 201);
    const [[role], [everyone]] = recipientsIn(news);
    assert.deepEqual(role, [inside.id, reader.id].sort());
    assert.ok(everyone.includes(reader.id));
    assert.equal((await general(reader, news)).room.mentionCount, 2);

    // A reader who cannot enter may still set how a channel they read notifies them.
    const set = await app.server.inject({
      method: "PATCH",
      url: `/api/rooms/${news}/notification-settings`,
      cookies: reader.cookies,
      payload: { level: "mentions" }
    });
    assert.equal(set.statusCode, 200);
  });

  it("drops deleted messages from the Mention count and clears it on read", async () => {
    const o = await owner();
    const m = await member(o, "Member");
    const first = await send(o, "@everyone one", [{ kind: "everyone", start: 0, end: 9 }]);
    const second = await send(o, "@everyone two", [{ kind: "everyone", start: 0, end: 9 }]);
    assert.equal((await general(m)).room.mentionCount, 2);

    const deleted = await app.server.inject({
      method: "DELETE",
      url: `/api/rooms/general/messages/${first.json().message.id as string}`,
      cookies: o.cookies
    });
    assert.equal(deleted.statusCode, 204);
    assert.equal((await general(m)).room.mentionCount, 1);

    const read = await app.server.inject({
      method: "PUT",
      url: "/api/rooms/general/read-state",
      cookies: m.cookies,
      payload: { throughSequence: second.json().message.sequence as number }
    });
    assert.equal(read.statusCode, 200);
    const { room } = await general(m);
    assert.equal(room.mentionCount, 0);
    assert.equal(room.unreadCount, 0);
  });
});
