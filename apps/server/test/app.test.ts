import { cookieJar, sessionToken as tokenFromCookies } from "./sessionCookies.js";
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { DatabaseSync } from "node:sqlite";
import assert from "node:assert/strict";
import { afterEach, beforeEach, describe, it } from "node:test";
import {
  afkRoomName,
  DEFAULT_AFK_TIMEOUT_MINUTES,
  musicBotNickname,
  replyExcerptMaxLength,
  serverPermissions
} from "@voxly/shared";
import { createVoxlyApp, type VoxlyApp } from "../src/app.js";
import { hashToken } from "../src/auth/tokens.js";
import { createOwnerClaim, createOwnerLoginClaim } from "../src/auth/ownerClaims.js";
import { defaultServerId, one, openDatabase, run } from "../src/db/database.js";
import { retiredBotSessionBatch, retiredBotSessionPauseMs, retiredBotSessionSteps } from "../src/bots.js";
import { createRtcConfigProvider } from "../src/rtcConfig.js";

const closedApps = new WeakSet<VoxlyApp>();

async function closeTestApp(app: VoxlyApp) {
  if (closedApps.has(app)) return;
  await app.close();
  closedApps.add(app);
}

describe("Voxly HTTP MVP", () => {
  let app: VoxlyApp;

  beforeEach(async () => {
    app = await createVoxlyApp({
      databasePath: ":memory:",
      ownerBootstrapToken: "bootstrap-secret",
      allowHttpOwnerBootstrap: true,
      secureCookies: false,
      publicUrl: "https://voxly.example.com"
    });
  });

  afterEach(async () => {
    await closeTestApp(app);
  });

  it("migrates legacy SQLite data into the default server without discarding it", async () => {
    const databaseDir = await mkdtemp(join(tmpdir(), "voxly-legacy-migration-"));
    const databasePath = join(databaseDir, "voxly.sqlite");
    const legacy = new DatabaseSync(databasePath);
    legacy.exec(`
      create table users (id text primary key, nickname text not null, role text not null, banned_at text);
      create table invites (id text primary key, token_hash text not null unique, label text, created_by_user_id text not null, used_by_user_id text, used_at text, expires_at text, revoked_at text, created_at text not null);
      create table rooms (id text primary key, name text not null, kind text not null, position integer not null);
      create table messages (id text primary key, room_id text not null, user_id text not null, body text not null, created_at text not null, edited_at text, deleted_at text, deleted_by_user_id text);
      create table sessions (id text primary key, token_hash text not null unique, user_id text not null, created_at text not null, expires_at text not null, revoked_at text);
      create table owner_claims (id text primary key, token_hash text not null unique, user_id text not null, created_at text not null, expires_at text not null, consumed_at text);
      create table access_claims (id text primary key, token_hash text not null unique, user_id text not null, server_id text not null, created_by_user_id text not null, created_at text not null, expires_at text not null, consumed_at text);
      create table audit_events (id text primary key, actor_user_id text, action text not null, target_user_id text, created_at text not null);
    `);
    legacy.prepare("insert into users values (?, ?, ?, ?)").run("owner", "Red Lantern", "owner", null);
    legacy.prepare("insert into rooms values (?, ?, ?, ?)").run("history", "history", "text", 50);
    legacy
      .prepare("insert into messages values (?, ?, ?, ?, ?, ?, ?, ?)")
      .run("before", "history", "owner", "from before notices", "2026-01-01T00:00:00.000Z", null, null, null);
    legacy
      .prepare("insert into invites values (?, ?, ?, ?, ?, ?, ?, ?, ?)")
      .run(
        "invite",
        "legacy-token-hash",
        "Legacy",
        "owner",
        "owner",
        "2026-01-01T00:00:00.000Z",
        null,
        null,
        "2026-01-01T00:00:00.000Z"
      );
    legacy.close();

    const migrated = await openDatabase(databasePath);
    try {
      const tables = migrated.sqlite;
      const server = tables.prepare("select id, name from servers where id = ?").get(defaultServerId) as {
        id: string;
        name: string;
      };
      assert.equal(server.id, defaultServerId);
      assert.equal(server.name, "The Basement");
      assert.equal(
        tables.prepare("select server_id from rooms where id = 'history'").get()?.server_id,
        defaultServerId
      );
      assert.equal(tables.prepare("select category_id from rooms where id = 'history'").get()?.category_id, null);
      assert.ok(tables.prepare("select name from sqlite_master where type = 'table' and name = 'categories'").get());
      assert.equal(
        tables.prepare("select server_id from invites where id = 'invite'").get()?.server_id,
        defaultServerId
      );
      const membership = tables.prepare("select server_id, role from server_members where user_id = 'owner'").get() as {
        server_id: string;
        role: string;
      };
      assert.equal(membership.server_id, defaultServerId);
      assert.equal(membership.role, "owner");
      const memberColumns = tables
        .prepare("pragma table_info(server_members)")
        .all()
        .map((column) => (column as { name: string }).name);
      assert.ok(memberColumns.includes("nickname"));
      assert.ok(memberColumns.includes("moderator_muted"));
      assert.ok(memberColumns.includes("moderator_deafened"));
      assert.equal(tables.prepare("select nickname from server_members where user_id = 'owner'").get()?.nickname, null);
      // Every existing message stays an ordinary one, and Welcome notices start on.
      assert.equal(tables.prepare("select kind from messages where id = 'before'").get()?.kind, "message");
      assert.deepEqual(
        { ...tables.prepare("select welcome_notices, welcome_room_id from servers where id = ?").get(defaultServerId) },
        { welcome_notices: 1, welcome_room_id: null }
      );
      const indexNames = [...tables.prepare("select name from sqlite_master where type = 'index'").all()].map(
        (index) => (index as { name: string }).name
      );
      for (const indexName of [
        "idx_server_members_user",
        "idx_rooms_server_position",
        "idx_rooms_category_position",
        "idx_categories_server_position",
        "idx_invites_server_created",
        "idx_messages_room_created"
      ]) {
        assert.ok(indexNames.includes(indexName));
      }
      const accessClaimColumns = tables
        .prepare("pragma table_info(access_claims)")
        .all()
        .map((column) => (column as { name: string }).name);
      assert.ok(accessClaimColumns.includes("revoked_at"));
      const userColumns = tables
        .prepare("pragma table_info(users)")
        .all()
        .map((column) => (column as { name: string }).name);
      assert.ok(userColumns.includes("deleted_at"));
      assert.ok(userColumns.includes("deletion_source"));
      const messageColumns = tables
        .prepare("pragma table_info(messages)")
        .all()
        .map((column) => (column as { name: string }).name);
      assert.ok(messageColumns.includes("suppressed_embed_keys"));
      assert.equal(tables.prepare("select max_uses from invites where id = 'invite'").get()?.max_uses, 1);
      assert.ok(tables.prepare("select name from sqlite_master where type = 'table' and name = 'invite_uses'").get());
      assert.ok(
        tables
          .prepare("select name from sqlite_master where type = 'table' and name = 'account_deletion_requests'")
          .get()
      );
      assert.ok(indexNames.includes("idx_account_deletion_requests_pending"));
      assert.equal(
        tables.prepare("select user_id from invite_uses where invite_id = 'invite'").get()?.user_id,
        "owner"
      );
    } finally {
      migrated.close();
      await rm(databaseDir, { force: true, recursive: true });
    }
  });

  it("migrates retired token delivery state once without confirming new rotations", async () => {
    const databaseDir = await mkdtemp(join(tmpdir(), "voxly-session-token-migration-"));
    const databasePath = join(databaseDir, "voxly.sqlite");
    const legacy = new DatabaseSync(databasePath);
    const retiredAt = "2026-01-01T00:00:00.000Z";
    legacy.exec(`
      create table session_tokens (
        token_hash text primary key,
        session_id text not null,
        superseded_at text not null
      );
    `);
    legacy.prepare("insert into session_tokens values (?, ?, ?)").run("legacy", "session", retiredAt);
    legacy.close();

    const migrated = await openDatabase(databasePath);
    migrated.sqlite
      .prepare(
        "insert into session_tokens (token_hash, session_id, superseded_at, replacement_seen_at) values (?, ?, ?, null)"
      )
      .run("new", "session", retiredAt);
    assert.equal(
      migrated.sqlite.prepare("select replacement_seen_at from session_tokens where token_hash = 'legacy'").get()
        ?.replacement_seen_at,
      retiredAt
    );
    migrated.close();

    const reopened = await openDatabase(databasePath);
    try {
      assert.equal(
        reopened.sqlite.prepare("select replacement_seen_at from session_tokens where token_hash = 'new'").get()
          ?.replacement_seen_at,
        null
      );
    } finally {
      reopened.close();
      await rm(databaseDir, { force: true, recursive: true });
    }
  });

  it("does not recreate a deleted default server when another server remains", async () => {
    const databaseDir = await mkdtemp(join(tmpdir(), "voxly-deleted-default-"));
    const databasePath = join(databaseDir, "voxly.sqlite");
    const initial = await openDatabase(databasePath);
    let initialClosed = false;

    try {
      run(initial.sqlite, "insert into servers (id, name, created_at) values (?, ?, ?)", [
        "remaining",
        "Remaining",
        new Date().toISOString()
      ]);
      run(initial.sqlite, "insert into rooms (id, server_id, name, kind, position) values (?, ?, ?, ?, ?)", [
        "remaining-general",
        "remaining",
        "general",
        "text",
        10
      ]);
      run(initial.sqlite, "delete from rooms where server_id = ?", [defaultServerId]);
      run(initial.sqlite, "delete from server_members where server_id = ?", [defaultServerId]);
      run(initial.sqlite, "delete from servers where id = ?", [defaultServerId]);
      initial.close();
      initialClosed = true;

      const reopened = await openDatabase(databasePath);
      try {
        assert.equal(
          one<{ count: number }>(reopened.sqlite, "select count(*) as count from servers where id = ?", [
            defaultServerId
          ])?.count,
          0
        );
        assert.equal(
          one<{ count: number }>(reopened.sqlite, "select count(*) as count from servers where id = 'remaining'")
            ?.count,
          1
        );
      } finally {
        reopened.close();
      }
    } finally {
      if (!initialClosed) initial.close();
      await rm(databaseDir, { force: true, recursive: true });
    }
  });

  it("does not add modern server members to the default server after restart", async () => {
    const databaseDir = await mkdtemp(join(tmpdir(), "voxly-membership-restart-"));
    const databasePath = join(databaseDir, "voxly.sqlite");
    const initial = await openDatabase(databasePath);
    let initialClosed = false;

    try {
      const now = new Date().toISOString();
      run(initial.sqlite, "insert into users (id, nickname, role) values (?, ?, ?)", [
        "second-member",
        "Second member",
        "member"
      ]);
      run(initial.sqlite, "insert into servers (id, name, created_at) values (?, ?, ?)", [
        "second-server",
        "Second server",
        now
      ]);
      run(initial.sqlite, "insert into server_members (server_id, user_id, role, joined_at) values (?, ?, ?, ?)", [
        "second-server",
        "second-member",
        "member",
        now
      ]);
      initial.close();
      initialClosed = true;

      const reopened = await openDatabase(databasePath);
      try {
        assert.equal(
          one<{ count: number }>(
            reopened.sqlite,
            "select count(*) as count from server_members where server_id = ? and user_id = ?",
            [defaultServerId, "second-member"]
          )?.count,
          0
        );
        assert.equal(
          one<{ count: number }>(
            reopened.sqlite,
            "select count(*) as count from server_members where server_id = ? and user_id = ?",
            ["second-server", "second-member"]
          )?.count,
          1
        );
      } finally {
        reopened.close();
      }
    } finally {
      if (!initialClosed) initial.close();
      await rm(databaseDir, { force: true, recursive: true });
    }
  });

  it("bootstraps the first owner and sets a session cookie", async () => {
    const response = await app.server.inject({
      method: "POST",
      url: "/api/bootstrap/owner",
      payload: { bootstrapToken: "bootstrap-secret", nickname: "Red Lantern" }
    });

    assert.equal(response.statusCode, 201);
    assert.match(response.cookies.find((cookie) => cookie.value)!.name, /^voxly_session_[a-f0-9]{64}$/);
    assert.equal(response.cookies.find((cookie) => cookie.value)?.httpOnly, true);
    assert.equal(response.cookies.find((cookie) => cookie.value)?.sameSite, "Lax");

    const body = response.json();
    assert.equal(body.user.nickname, "Red Lantern");
    assert.equal(body.user.role, "owner");
  });

  it("keeps HTTP owner bootstrap disabled unless explicitly enabled", async () => {
    const lockedApp = await createVoxlyApp({
      databasePath: ":memory:",
      ownerBootstrapToken: "bootstrap-secret",
      secureCookies: false
    });

    try {
      const response = await lockedApp.server.inject({
        method: "POST",
        url: "/api/bootstrap/owner",
        payload: { bootstrapToken: "bootstrap-secret", nickname: "Red Lantern" }
      });

      assert.equal(response.statusCode, 404);
      const tables = lockedApp.dumpTables() as { users: Array<{ role: string }> };
      assert.deepEqual(
        tables.users.filter((user) => user.role === "owner"),
        []
      );
    } finally {
      await lockedApp.close();
    }
  });

  it("exchanges a shell-created owner claim once without storing the raw token", async () => {
    await closeTestApp(app);
    const databaseDir = await mkdtemp(join(tmpdir(), "voxly-owner-claim-"));
    const databasePath = join(databaseDir, "voxly.sqlite");
    const claim = await createOwnerClaim({
      databasePath,
      nickname: "Red Lantern",
      baseUrl: "http://127.0.0.1:3000"
    });
    app = await createVoxlyApp({
      databasePath,
      secureCookies: false
    });

    try {
      assert.equal(claim.url.includes(claim.token), true);
      assert.equal(JSON.stringify(app.dumpTables()).includes(claim.token), false);

      const response = await app.server.inject({
        method: "POST",
        url: "/api/setup/owner/claim",
        payload: { claimToken: claim.token }
      });

      assert.equal(response.statusCode, 201);
      assert.match(response.cookies.find((cookie) => cookie.value)!.name, /^voxly_session_[a-f0-9]{64}$/);
      assert.equal(response.json().user.role, "owner");

      const reuseResponse = await app.server.inject({
        method: "POST",
        url: "/api/setup/owner/claim",
        payload: { claimToken: claim.token }
      });
      assert.equal(reuseResponse.statusCode, 404);
    } finally {
      await closeTestApp(app);
      await rm(databaseDir, { force: true, recursive: true });
    }
  });

  it("sees owner claims created while the app process is already running", async () => {
    const databaseDir = await mkdtemp(join(tmpdir(), "voxly-live-owner-claim-"));
    const databasePath = join(databaseDir, "voxly.sqlite");
    const liveApp = await createVoxlyApp({
      databasePath,
      secureCookies: false
    });

    try {
      const claim = await createOwnerClaim({
        databasePath,
        nickname: "Red Lantern",
        baseUrl: "http://127.0.0.1:3000"
      });

      const response = await liveApp.server.inject({
        method: "POST",
        url: "/api/setup/owner/claim",
        payload: { claimToken: claim.token }
      });

      assert.equal(response.statusCode, 201);
      assert.equal(response.json().user.role, "owner");
    } finally {
      await liveApp.close();
      await rm(databaseDir, { force: true, recursive: true });
    }
  });

  it("rejects expired owner claim tokens", async () => {
    await closeTestApp(app);
    const databaseDir = await mkdtemp(join(tmpdir(), "voxly-expired-owner-"));
    const databasePath = join(databaseDir, "voxly.sqlite");
    const claim = await createOwnerClaim({
      databasePath,
      nickname: "Red Lantern",
      baseUrl: "http://127.0.0.1:3000",
      expiresInMinutes: -1
    });
    app = await createVoxlyApp({
      databasePath,
      secureCookies: false
    });

    try {
      const response = await app.server.inject({
        method: "POST",
        url: "/api/setup/owner/claim",
        payload: { claimToken: claim.token }
      });

      assert.equal(response.statusCode, 404);
      assert.equal(response.cookies.length, 0);
    } finally {
      await closeTestApp(app);
      await rm(databaseDir, { force: true, recursive: true });
    }
  });

  it("creates a shell-only login claim for an existing owner without adding another owner", async () => {
    await closeTestApp(app);
    const databaseDir = await mkdtemp(join(tmpdir(), "voxly-owner-login-"));
    const databasePath = join(databaseDir, "voxly.sqlite");
    const firstClaim = await createOwnerClaim({
      databasePath,
      nickname: "Red Lantern",
      baseUrl: "http://127.0.0.1:3000"
    });
    const loginClaim = await createOwnerLoginClaim({
      databasePath,
      baseUrl: "http://127.0.0.1:3000"
    });
    app = await createVoxlyApp({
      databasePath,
      secureCookies: false
    });

    try {
      assert.notEqual(loginClaim.token, firstClaim.token);
      assert.equal(loginClaim.user.id, firstClaim.user.id);

      const response = await app.server.inject({
        method: "POST",
        url: "/api/setup/owner/claim",
        payload: { claimToken: loginClaim.token }
      });

      assert.equal(response.statusCode, 201);
      assert.equal(response.json().user.nickname, "Red Lantern");

      const tables = app.dumpTables() as { users: Array<{ role: string }> };
      assert.equal(tables.users.filter((user) => user.role === "owner").length, 1);
    } finally {
      await closeTestApp(app);
      await rm(databaseDir, { force: true, recursive: true });
    }
  });

  it("stores invite and session tokens only as hashes", async () => {
    const owner = await bootstrapOwner(app);

    const inviteResponse = await app.server.inject({
      method: "POST",
      url: "/api/owner/invites",
      cookies: owner.cookies,
      payload: { label: "Mert invite" }
    });
    assert.equal(inviteResponse.statusCode, 201);

    const inviteToken = inviteResponse.json().invite.token as string;
    const tablesAfterInvite = app.dumpTables() as { invites: Array<{ token_hash: string }> };
    assert.ok(tablesAfterInvite.invites.some((invite) => invite.token_hash === hashToken(inviteToken)));
    assert.equal(JSON.stringify(tablesAfterInvite).includes(inviteToken), false);

    const acceptResponse = await app.server.inject({
      method: "POST",
      url: "/api/invites/accept",
      payload: { inviteToken, nickname: "Mert" }
    });
    assert.equal(acceptResponse.statusCode, 201);

    const sessionCookie = acceptResponse.cookies.find(
      (cookie: { name: string; value: string }) => cookie.name.startsWith("voxly_session_") && cookie.value
    );
    assert.equal(typeof sessionCookie?.value, "string");
    assert.equal(JSON.stringify(app.dumpTables()).includes(sessionCookie?.value ?? ""), false);
  });

  it("refreshes active session expiry on authenticated requests", async () => {
    const owner = await bootstrapOwner(app);
    const soon = new Date(Date.now() + 24 * 60 * 60 * 1000).toISOString();
    run(app.sqlite, "update sessions set expires_at = ? where token_hash = ?", [
      soon,
      hashToken(tokenFromCookies(owner.cookies))
    ]);

    const firstResponse = await app.server.inject({
      method: "GET",
      url: "/api/me",
      cookies: owner.cookies
    });
    assert.equal(firstResponse.statusCode, 200);

    const sessionCookie = firstResponse.cookies.find(
      (cookie: { name: string; value: string }) => cookie.name.startsWith("voxly_session_") && cookie.value
    );
    assert.match(sessionCookie!.name, /^voxly_session_[a-f0-9]{64}$/);
    assert.ok(sessionCookie?.expires instanceof Date);

    const session = one<{ expires_at: string }>(app.sqlite, "select expires_at from sessions where token_hash = ?", [
      hashToken(tokenFromCookies(owner.cookies))
    ]);
    assert.ok(session);
    assert.ok(new Date(session.expires_at).getTime() > new Date(soon).getTime());
  });

  it("blocks banned users even when they still have a session cookie", async () => {
    const owner = await bootstrapOwner(app);
    const member = await acceptInvite(app, owner.cookies, "Ada");

    const banResponse = await app.server.inject({
      method: "POST",
      url: `/api/owner/users/${member.user.id}/ban`,
      cookies: owner.cookies
    });
    assert.equal(banResponse.statusCode, 204);

    const meResponse = await app.server.inject({
      method: "GET",
      url: "/api/me",
      cookies: member.cookies
    });
    assert.equal(meResponse.statusCode, 401);
  });

  it("lets owners inspect users, invites, sessions and revoke a session", async () => {
    const owner = await bootstrapOwner(app);
    const member = await acceptInvite(app, owner.cookies, "Selin");

    const usersResponse = await app.server.inject({
      method: "GET",
      url: "/api/owner/users",
      cookies: owner.cookies
    });
    assert.equal(usersResponse.statusCode, 200);
    assert.ok(usersResponse.json().users.some((user: { nickname: string }) => user.nickname === "Selin"));

    const invitesResponse = await app.server.inject({
      method: "GET",
      url: "/api/owner/invites",
      cookies: owner.cookies
    });
    assert.equal(invitesResponse.statusCode, 200);
    assert.equal(JSON.stringify(invitesResponse.json()).includes("token"), false);
    assert.ok(invitesResponse.json().invites.every((invite: { label: string }) => typeof invite.label === "string"));

    const sessionsResponse = await app.server.inject({
      method: "GET",
      url: "/api/owner/sessions",
      cookies: owner.cookies
    });
    assert.equal(sessionsResponse.statusCode, 200);
    const memberSession = sessionsResponse
      .json()
      .sessions.find((session: { userId: string }) => session.userId === member.user.id);
    assert.ok(memberSession);

    const revokeResponse = await app.server.inject({
      method: "POST",
      url: `/api/owner/sessions/${memberSession.id}/revoke`,
      cookies: owner.cookies
    });
    assert.equal(revokeResponse.statusCode, 204);

    const meResponse = await app.server.inject({
      method: "GET",
      url: "/api/me",
      cookies: member.cookies
    });
    assert.equal(meResponse.statusCode, 401);
  });

  it("lets owners create expiring invites and revoke them before use", async () => {
    const owner = await bootstrapOwner(app);

    const createResponse = await app.server.inject({
      method: "POST",
      url: "/api/owner/invites",
      cookies: owner.cookies,
      payload: { expiresInMinutes: 60, label: "Jules" }
    });
    assert.equal(createResponse.statusCode, 201);
    assert.equal(createResponse.json().invite.label, "Jules");
    assert.equal(typeof createResponse.json().invite.expiresAt, "string");
    const inviteId = createResponse.json().invite.id;
    const inviteToken = createResponse.json().invite.token;

    const revokeResponse = await app.server.inject({
      method: "POST",
      url: `/api/owner/invites/${inviteId}/revoke`,
      cookies: owner.cookies
    });
    assert.equal(revokeResponse.statusCode, 204);

    const invitesResponse = await app.server.inject({
      method: "GET",
      url: "/api/owner/invites",
      cookies: owner.cookies
    });
    const invite = invitesResponse.json().invites.find((item: { id: string }) => item.id === inviteId);
    assert.equal(typeof invite.revokedAt, "string");
    assert.equal(JSON.stringify(invitesResponse.json()).includes(inviteToken), false);

    const acceptResponse = await app.server.inject({
      method: "POST",
      url: "/api/invites/accept",
      payload: { inviteToken, nickname: "Jules" }
    });
    assert.equal(acceptResponse.statusCode, 404);
  });

  it("creates independently limited invites and consumes each account once", async () => {
    const owner = await bootstrapOwner(app);
    const created = await app.server.inject({
      method: "POST",
      url: `/api/servers/${defaultServerId}/invites`,
      cookies: owner.cookies,
      payload: { label: "Squad", expiresInMinutes: 30, maxUses: 5 }
    });

    assert.equal(created.statusCode, 201);
    assert.equal(created.json().invite.maxUses, 5);
    assert.equal(created.json().invite.usedCount, 0);
    assert.equal(new Date(created.json().invite.expiresAt).getTime() - Date.now() <= 30 * 60 * 1000, true);

    const inviteToken = created.json().invite.token as string;
    for (const nickname of ["Ada", "Ece"]) {
      const accepted = await app.server.inject({
        method: "POST",
        url: "/api/invites/accept",
        payload: { inviteToken, nickname }
      });
      assert.equal(accepted.statusCode, 201);
    }

    const listed = await app.server.inject({
      method: "GET",
      url: `/api/servers/${defaultServerId}/invites`,
      cookies: owner.cookies
    });
    const invite = listed.json().invites.find((item: { id: string }) => item.id === created.json().invite.id);
    assert.equal(invite.usedCount, 2);
    assert.equal(invite.maxUses, 5);

    const preview = await app.server.inject({
      method: "POST",
      url: "/api/invites/preview",
      payload: { inviteToken }
    });
    assert.deepEqual(preview.json(), {
      serverName: "The Basement",
      expiresAt: created.json().invite.expiresAt,
      remainingUses: 3,
      // The owner and the two who joined; the server's Music bot is not a person.
      memberCount: 3,
      onlineCount: 0
    });
  });

  it("hands an Invite to the desktop app by a public id and joins it once as the app's Account", async () => {
    const owner = await bootstrapOwner(app);
    const member = await acceptInvite(app, owner.cookies, "Ayse");
    const created = await app.server.inject({
      method: "POST",
      url: "/api/servers",
      cookies: owner.cookies,
      payload: { name: "Night Owls" }
    });
    const serverId = created.json().server.id as string;
    const invite = await app.server.inject({
      method: "POST",
      url: `/api/servers/${serverId}/invites`,
      cookies: owner.cookies,
      payload: { label: "handoff", expiresInMinutes: 1440, maxUses: 5 }
    });
    const inviteToken = invite.json().invite.token as string;

    // The browser, with no session, starts the hand-off and holds only its id.
    const launch = await app.server.inject({ method: "POST", url: "/api/invite-launches", payload: { inviteToken } });
    assert.equal(launch.statusCode, 201);
    const launchId = launch.json().id as string;
    assert.deepEqual(Object.keys(launch.json()), ["id"]);
    const status = async () =>
      (await app.server.inject({ method: "GET", url: `/api/invite-launches/${launchId}` })).json();
    assert.deepEqual(await status(), { status: "waiting" });

    // The app reads the card by the id, which is how the browser learns it opened.
    const preview = await app.server.inject({
      method: "POST",
      url: "/api/invites/preview",
      payload: { inviteLaunchId: launchId }
    });
    assert.equal(preview.json().serverName, "Night Owls");
    assert.deepEqual(await status(), { status: "opened" });

    const usersBefore = app.sqlite.prepare("select count(*) as count from users").get() as { count: number };
    const accepted = await app.server.inject({
      method: "POST",
      url: "/api/invites/accept",
      cookies: member.cookies,
      payload: { inviteLaunchId: launchId }
    });
    assert.equal(accepted.statusCode, 200);
    assert.equal(accepted.json().user.id, member.user.id);
    assert.equal(accepted.json().serverId, serverId);
    const usersAfter = app.sqlite.prepare("select count(*) as count from users").get() as { count: number };
    assert.equal(usersAfter.count, usersBefore.count);
    assert.deepEqual(await status(), { status: "joined" });

    // Spent: the id names nothing any more, for anybody.
    const again = await app.server.inject({
      method: "POST",
      url: "/api/invites/accept",
      cookies: owner.cookies,
      payload: { inviteLaunchId: launchId }
    });
    assert.equal(again.statusCode, 404);
    assert.deepEqual(again.json(), { error: "invite_invalid" });
  });

  it("refuses a hand-off for a bad Invite and answers an unknown id generically", async () => {
    const owner = await bootstrapOwner(app);
    const bad = await app.server.inject({
      method: "POST",
      url: "/api/invite-launches",
      payload: { inviteToken: "x".repeat(43) }
    });
    assert.equal(bad.statusCode, 404);
    assert.deepEqual(bad.json(), { error: "invite_invalid" });
    const unknown = await app.server.inject({
      method: "GET",
      url: "/api/invite-launches/6576e4b7-9209-47f9-9d0b-4f5ad3f6e284"
    });
    assert.equal(unknown.statusCode, 404);
    assert.deepEqual(unknown.json(), { error: "invite_launch_invalid" });
    const invite = await app.server.inject({
      method: "POST",
      url: "/api/owner/invites",
      cookies: owner.cookies,
      payload: { label: "both" }
    });
    const both = await app.server.inject({
      method: "POST",
      url: "/api/invites/preview",
      payload: { inviteToken: invite.json().invite.token, inviteLaunchId: "6576e4b7-9209-47f9-9d0b-4f5ad3f6e284" }
    });
    assert.equal(both.statusCode, 400);
  });

  it("validates every invite preset and supports unlimited combinations", async () => {
    const owner = await bootstrapOwner(app);
    for (const expiresInMinutes of [30, 60, 360, 720, 1440, 10080, 43200, null]) {
      for (const maxUses of [1, 5, 10, 25, 50, 100, null]) {
        const response = await app.server.inject({
          method: "POST",
          url: `/api/servers/${defaultServerId}/invites`,
          cookies: owner.cookies,
          payload: { label: `${expiresInMinutes}-${maxUses}`, expiresInMinutes, maxUses }
        });
        assert.equal(response.statusCode, 201);
        assert.equal(response.json().invite.maxUses, maxUses);
        assert.equal(response.json().invite.expiresAt === null, expiresInMinutes === null);
      }
    }

    for (const payload of [
      { label: "Bad expiry", expiresInMinutes: 31, maxUses: 1 },
      { label: "Bad uses", expiresInMinutes: 30, maxUses: 2 },
      { label: "Legacy expiry", expiresInHours: 2, maxUses: 1 },
      { label: "Mixed expiry", expiresInMinutes: 60, expiresInHours: 1, maxUses: 1 }
    ]) {
      const response = await app.server.inject({
        method: "POST",
        url: `/api/servers/${defaultServerId}/invites`,
        cookies: owner.cookies,
        payload
      });
      assert.equal(response.statusCode, 400);
    }
  });

  it("revokes partially used invites and serializes the final available use", async () => {
    const owner = await bootstrapOwner(app);
    const partial = await app.server.inject({
      method: "POST",
      url: `/api/servers/${defaultServerId}/invites`,
      cookies: owner.cookies,
      payload: { label: "Partial", expiresInMinutes: null, maxUses: 5 }
    });
    await app.server.inject({
      method: "POST",
      url: "/api/invites/accept",
      payload: { inviteToken: partial.json().invite.token, nickname: "First" }
    });
    const revoked = await app.server.inject({
      method: "POST",
      url: `/api/servers/${defaultServerId}/invites/${partial.json().invite.id}/revoke`,
      cookies: owner.cookies
    });
    assert.equal(revoked.statusCode, 204);

    const finalUse = await app.server.inject({
      method: "POST",
      url: `/api/servers/${defaultServerId}/invites`,
      cookies: owner.cookies,
      payload: { label: "Final", expiresInMinutes: null, maxUses: 1 }
    });
    const attempts = await Promise.all(
      ["Winner A", "Winner B"].map((nickname) =>
        app.server.inject({
          method: "POST",
          url: "/api/invites/accept",
          payload: { inviteToken: finalUse.json().invite.token, nickname }
        })
      )
    );
    assert.deepEqual(attempts.map((response) => response.statusCode).sort(), [201, 404]);
    const count = one<{ count: number }>(app.sqlite, "select count(*) as count from invite_uses where invite_id = ?", [
      finalUse.json().invite.id
    ]);
    assert.equal(count?.count, 1);
  });

  it("persists owner voice moderation and prevents members from changing it", async () => {
    const owner = await bootstrapOwner(app);
    const member = await acceptInvite(app, owner.cookies, "Persistent mute");

    const updated = await app.server.inject({
      method: "PATCH",
      url: `/api/servers/${defaultServerId}/members/${member.user.id}/voice-moderation`,
      cookies: owner.cookies,
      payload: { muted: true, deafened: true }
    });
    assert.equal(updated.statusCode, 200);
    assert.deepEqual(updated.json(), { moderation: { muted: true, deafened: true } });
    const persisted = one<{ moderator_muted: number; moderator_deafened: number }>(
      app.sqlite,
      "select moderator_muted, moderator_deafened from server_members where server_id = ? and user_id = ?",
      [defaultServerId, member.user.id]
    );
    assert.equal(persisted?.moderator_muted, 1);
    assert.equal(persisted?.moderator_deafened, 1);

    const memberForbidden = await app.server.inject({
      method: "PATCH",
      url: `/api/servers/${defaultServerId}/members/${member.user.id}/voice-moderation`,
      cookies: member.cookies,
      payload: { muted: false }
    });
    assert.equal(memberForbidden.statusCode, 403);

    const empty = await app.server.inject({
      method: "PATCH",
      url: `/api/servers/${defaultServerId}/members/${member.user.id}/voice-moderation`,
      cookies: owner.cookies,
      payload: {}
    });
    assert.equal(empty.statusCode, 400);

    const forbidden = await app.server.inject({
      method: "PATCH",
      url: `/api/servers/${defaultServerId}/members/${owner.user.id}/voice-moderation`,
      cookies: owner.cookies,
      payload: { muted: true }
    });
    assert.equal(forbidden.statusCode, 409);

    const members = await app.server.inject({
      method: "GET",
      url: `/api/servers/${defaultServerId}/members`,
      cookies: owner.cookies
    });
    const stored = members.json().members.find((item: { id: string }) => item.id === member.user.id);
    assert.deepEqual(stored.moderation, { muted: true, deafened: true });
  });

  it("keeps owner voice moderation across an application restart", async () => {
    const databaseDir = await mkdtemp(join(tmpdir(), "voxly-voice-moderation-"));
    const databasePath = join(databaseDir, "voxly.sqlite");
    let persistent = await createVoxlyApp({
      databasePath,
      ownerBootstrapToken: "bootstrap-secret",
      allowHttpOwnerBootstrap: true,
      secureCookies: false
    });
    try {
      const owner = await bootstrapOwner(persistent);
      const member = await acceptInvite(persistent, owner.cookies, "Restarted member");
      await persistent.server.inject({
        method: "PATCH",
        url: `/api/servers/${defaultServerId}/members/${member.user.id}/voice-moderation`,
        cookies: owner.cookies,
        payload: { muted: true, deafened: true }
      });
      await persistent.close();
      persistent = await createVoxlyApp({ databasePath, secureCookies: false });
      const members = await persistent.server.inject({
        method: "GET",
        url: `/api/servers/${defaultServerId}/members`,
        cookies: owner.cookies
      });
      const stored = members.json().members.find((item: { id: string }) => item.id === member.user.id);
      assert.deepEqual(stored.moderation, { muted: true, deafened: true });
    } finally {
      await persistent.close();
      await rm(databaseDir, { force: true, recursive: true });
    }
  });

  it("keeps TURN credentials out of public config", async () => {
    const response = await app.server.inject({
      method: "GET",
      url: "/api/config"
    });

    assert.equal(response.statusCode, 200);
    assert.equal(response.json().publicUrl, "https://voxly.example.com");
    assert.equal("rtc" in response.json(), false);
    assert.equal(response.json().turnstile, null);
  });

  it("states its contract version to anyone, before a sign-in", async () => {
    const response = await app.server.inject({ method: "GET", url: "/api/config" });
    assert.equal(response.json().contractVersion, 1);
  });

  it("returns user-scoped RTC config only to authenticated users", async () => {
    const rtcApp = await createVoxlyApp({
      databasePath: ":memory:",
      ownerBootstrapToken: "bootstrap-secret",
      allowHttpOwnerBootstrap: true,
      secureCookies: false,
      rtc: createRtcConfigProvider({
        TURN_REALM: "turn.voxly.example",
        TURN_STATIC_AUTH_SECRET: "0123456789abcdef0123456789abcdef",
        TURN_CREDENTIAL_TTL_SECONDS: "3600"
      })
    });
    try {
      const unauthorized = await rtcApp.server.inject({ method: "GET", url: "/api/rtc/config" });
      assert.equal(unauthorized.statusCode, 401);

      const owner = await bootstrapOwner(rtcApp);
      const response = await rtcApp.server.inject({
        method: "GET",
        url: "/api/rtc/config",
        cookies: owner.cookies
      });
      assert.equal(response.statusCode, 200);
      assert.equal(typeof response.json().expiresAt, "number");
      const turn = response.json().iceServers.find((server: { username?: string }) => server.username);
      assert.match(turn.username, new RegExp(`^[0-9]+:${owner.user.id}$`));
      assert.equal(typeof turn.credential, "string");
    } finally {
      await rtcApp.close();
    }
  });

  it("publishes only the public Turnstile site key", async () => {
    const turnstileApp = await createVoxlyApp({
      databasePath: ":memory:",
      secureCookies: false,
      turnstile: { enabled: true, siteKey: "0x4AAAA-site-key", secretKey: "private-secret" }
    });

    try {
      const response = await turnstileApp.server.inject({ method: "GET", url: "/api/config" });
      assert.deepEqual(response.json().turnstile, { siteKey: "0x4AAAA-site-key" });
      assert.equal(response.body.includes("private-secret"), false);
    } finally {
      await turnstileApp.close();
    }
  });

  it("requires invite labels and reports revoke conflicts", async () => {
    const owner = await bootstrapOwner(app);

    const missingLabel = await app.server.inject({
      method: "POST",
      url: "/api/owner/invites",
      cookies: owner.cookies,
      payload: { expiresInMinutes: 60 }
    });
    assert.equal(missingLabel.statusCode, 400);

    const inviteResponse = await app.server.inject({
      method: "POST",
      url: "/api/owner/invites",
      cookies: owner.cookies,
      payload: { label: "Ada" }
    });
    assert.equal(inviteResponse.statusCode, 201);

    const inviteId = inviteResponse.json().invite.id;
    const inviteToken = inviteResponse.json().invite.token;
    const memberResponse = await app.server.inject({
      method: "POST",
      url: "/api/invites/accept",
      payload: { inviteToken, nickname: "Ada" }
    });
    assert.equal(memberResponse.statusCode, 201);

    const usedRevoke = await app.server.inject({
      method: "POST",
      url: `/api/owner/invites/${inviteId}/revoke`,
      cookies: owner.cookies
    });
    assert.equal(usedRevoke.statusCode, 409);

    const missingRevoke = await app.server.inject({
      method: "POST",
      url: "/api/owner/invites/00000000-0000-4000-8000-000000000000/revoke",
      cookies: owner.cookies
    });
    assert.equal(missingRevoke.statusCode, 404);
  });

  it("persists text messages in text rooms only", async () => {
    const owner = await bootstrapOwner(app);
    const member = await acceptInvite(app, owner.cookies, "Deniz");

    const roomsResponse = await app.server.inject({
      method: "GET",
      url: "/api/rooms",
      cookies: member.cookies
    });
    assert.equal(roomsResponse.statusCode, 200);
    const rooms = roomsResponse.json().rooms as Array<{ id: string; kind: string }>;
    const textRoom = rooms.find((room) => room.kind === "text");
    const voiceRoom = rooms.find((room) => room.kind === "voice");

    const messageResponse = await app.server.inject({
      method: "POST",
      url: `/api/rooms/${textRoom?.id}/messages`,
      cookies: member.cookies,
      payload: { body: "oyuna giriyorum" }
    });
    assert.equal(messageResponse.statusCode, 201);

    const voiceMessageResponse = await app.server.inject({
      method: "POST",
      url: `/api/rooms/${voiceRoom?.id}/messages`,
      cookies: member.cookies,
      payload: { body: "olmamalı" }
    });
    assert.equal(voiceMessageResponse.statusCode, 400);

    const historyResponse = await app.server.inject({
      method: "GET",
      url: `/api/rooms/${textRoom?.id}/messages`,
      cookies: member.cookies
    });
    // Deniz's Welcome notice is in this history too; it has its own tests.
    const messages = historyResponse.json().messages.filter((message: { kind: string }) => message.kind === "message");
    assert.equal(messages.length, 1);
    assert.equal(messages[0].body, "oyuna giriyorum");
    assert.equal(messages[0].nickname, "Deniz");
    assert.equal(messages[0].editedAt, null);
    assert.deepEqual(messages[0].suppressedEmbedKeys, []);
  });

  it("resolves a reply's quote at read time so an edit and a rename both follow", async () => {
    const owner = await bootstrapOwner(app);
    const member = await acceptInvite(app, owner.cookies, "Deniz");
    const original = await app.server.inject({
      method: "POST",
      url: "/api/rooms/general/messages",
      cookies: member.cookies,
      payload: { body: "the original" }
    });
    const originalId = original.json().message.id as string;

    const answer = await app.server.inject({
      method: "POST",
      url: "/api/rooms/general/messages",
      cookies: owner.cookies,
      payload: { body: "the answer", replyToMessageId: originalId }
    });
    assert.equal(answer.statusCode, 201);
    assert.equal(answer.json().message.replyToMessageId, originalId);
    assert.equal(answer.json().message.replyTo.body, "the original");
    assert.equal(answer.json().message.replyTo.nickname, "Deniz");

    const edited = await app.server.inject({
      method: "PATCH",
      url: `/api/rooms/general/messages/${originalId}`,
      cookies: member.cookies,
      payload: { body: "the original, corrected" }
    });
    assert.equal(edited.statusCode, 200);

    const history = await app.server.inject({
      method: "GET",
      url: "/api/rooms/general/messages",
      cookies: owner.cookies
    });
    const reply = history.json().messages.find((message: { body: string }) => message.body === "the answer");
    assert.equal(reply.replyTo.body, "the original, corrected", "the quote is not a copy taken at write time");
  });

  it("keeps a reply readable after its target is deleted", async () => {
    const owner = await bootstrapOwner(app);
    const member = await acceptInvite(app, owner.cookies, "Deniz");
    const original = await app.server.inject({
      method: "POST",
      url: "/api/rooms/general/messages",
      cookies: member.cookies,
      payload: { body: "the original" }
    });
    const originalId = original.json().message.id as string;
    await app.server.inject({
      method: "POST",
      url: "/api/rooms/general/messages",
      cookies: owner.cookies,
      payload: { body: "the answer", replyToMessageId: originalId }
    });

    const deleted = await app.server.inject({
      method: "DELETE",
      url: `/api/rooms/general/messages/${originalId}`,
      cookies: member.cookies
    });
    assert.equal(deleted.statusCode, 204);

    const history = await app.server.inject({
      method: "GET",
      url: "/api/rooms/general/messages",
      cookies: owner.cookies
    });
    const reply = history.json().messages.find((message: { body: string }) => message.body === "the answer");
    // The reply survives; only its excerpt goes. The two fields together are
    // what let the client say the original was deleted.
    assert.equal(reply.replyToMessageId, originalId);
    assert.equal(reply.replyTo, null);
  });

  it("refuses to quote a message from another room", async () => {
    const owner = await bootstrapOwner(app);
    const created = await app.server.inject({
      method: "POST",
      url: "/api/servers/the-basement/rooms",
      cookies: owner.cookies,
      payload: { name: "second", kind: "text" }
    });
    const otherRoomId = created.json().room.id as string;
    const elsewhere = await app.server.inject({
      method: "POST",
      url: `/api/rooms/${otherRoomId}/messages`,
      cookies: owner.cookies,
      payload: { body: "not visible from general" }
    });
    const elsewhereId = elsewhere.json().message.id as string;

    const crossRoom = await app.server.inject({
      method: "POST",
      url: "/api/rooms/general/messages",
      cookies: owner.cookies,
      payload: { body: "quoting across rooms", replyToMessageId: elsewhereId }
    });

    assert.equal(crossRoom.statusCode, 404);
    assert.equal(crossRoom.json().error, "reply_target_not_found");
  });

  it("trims a quoted excerpt instead of echoing the whole message", async () => {
    const owner = await bootstrapOwner(app);
    const long = await app.server.inject({
      method: "POST",
      url: "/api/rooms/general/messages",
      cookies: owner.cookies,
      payload: { body: "x".repeat(2000) }
    });
    const answer = await app.server.inject({
      method: "POST",
      url: "/api/rooms/general/messages",
      cookies: owner.cookies,
      payload: { body: "short answer", replyToMessageId: long.json().message.id }
    });

    assert.ok(answer.json().message.replyTo.body.length <= replyExcerptMaxLength + 1);
  });

  it("leaves an ordinary message with no reply fields set", async () => {
    const owner = await bootstrapOwner(app);
    const created = await app.server.inject({
      method: "POST",
      url: "/api/rooms/general/messages",
      cookies: owner.cookies,
      payload: { body: "plain" }
    });

    assert.equal(created.json().message.replyToMessageId, null);
    assert.equal(created.json().message.replyTo, null);
  });

  it("gives every server an AFK room and a default timeout", async () => {
    const owner = await bootstrapOwner(app);
    const created = await app.server.inject({
      method: "POST",
      url: "/api/servers",
      cookies: owner.cookies,
      payload: { name: "Fresh" }
    });
    const serverId = created.json().server.id as string;

    const rooms = await app.server.inject({
      method: "GET",
      url: `/api/servers/${serverId}/rooms`,
      cookies: owner.cookies
    });
    const afkRooms = rooms.json().rooms.filter((room: { isAfk: boolean }) => room.isAfk);
    assert.equal(afkRooms.length, 1, "exactly one AFK room per server");
    assert.equal(afkRooms[0].kind, "voice");

    const servers = await app.server.inject({ method: "GET", url: "/api/servers", cookies: owner.cookies });
    const fresh = servers.json().servers.find((server: { id: string }) => server.id === serverId);
    assert.equal(fresh.afkTimeoutMinutes, DEFAULT_AFK_TIMEOUT_MINUTES);
  });

  it("lets the owner create empty categories, rename them, and delete them without deleting rooms or messages", async () => {
    const owner = await bootstrapOwner(app);
    const member = await acceptInvite(app, owner.cookies, "Category member");
    const created = await app.server.inject({
      method: "POST",
      url: "/api/servers/the-basement/categories",
      cookies: owner.cookies,
      payload: { name: "  Planning  " }
    });
    assert.equal(created.statusCode, 201);
    const category = created.json().category as { id: string; name: string; position: number; serverId: string };
    assert.deepEqual(category, { id: category.id, serverId: "the-basement", name: "Planning", position: 10 });

    const second = await app.server.inject({
      method: "POST",
      url: "/api/servers/the-basement/categories",
      cookies: owner.cookies,
      payload: { name: "Empty category" }
    });
    assert.equal(second.statusCode, 201, "empty categories are valid");

    const roomCreated = await app.server.inject({
      method: "POST",
      url: "/api/servers/the-basement/rooms",
      cookies: owner.cookies,
      payload: { name: "planning", kind: "text", categoryId: category.id }
    });
    assert.equal(roomCreated.statusCode, 201);
    const roomId = roomCreated.json().room.id as string;
    const messageCreated = await app.server.inject({
      method: "POST",
      url: `/api/rooms/${roomId}/messages`,
      cookies: owner.cookies,
      payload: { body: "Keep this message" }
    });
    assert.equal(messageCreated.statusCode, 201);

    const listed = await app.server.inject({
      method: "GET",
      url: "/api/servers/the-basement/rooms",
      cookies: member.cookies
    });
    assert.equal(listed.statusCode, 200);
    assert.ok(listed.json().categories.some((item: { id: string }) => item.id === category.id));
    assert.equal(listed.json().rooms.find((room: { id: string }) => room.id === roomId).categoryId, category.id);

    const renamed = await app.server.inject({
      method: "PATCH",
      url: `/api/servers/the-basement/categories/${category.id}`,
      cookies: owner.cookies,
      payload: { name: "  Roadmap  " }
    });
    assert.equal(renamed.statusCode, 200);
    assert.equal(renamed.json().category.name, "Roadmap");

    const memberCreate = await app.server.inject({
      method: "POST",
      url: "/api/servers/the-basement/categories",
      cookies: member.cookies,
      payload: { name: "Member category" }
    });
    assert.equal(memberCreate.statusCode, 403);
    const memberRename = await app.server.inject({
      method: "PATCH",
      url: `/api/servers/the-basement/categories/${category.id}`,
      cookies: member.cookies,
      payload: { name: "Not allowed" }
    });
    assert.equal(memberRename.statusCode, 403);
    const memberDelete = await app.server.inject({
      method: "DELETE",
      url: `/api/servers/the-basement/categories/${category.id}`,
      cookies: member.cookies
    });
    assert.equal(memberDelete.statusCode, 403);

    const deleted = await app.server.inject({
      method: "DELETE",
      url: `/api/servers/the-basement/categories/${category.id}`,
      cookies: owner.cookies
    });
    assert.equal(deleted.statusCode, 204);
    const afterDelete = await app.server.inject({
      method: "GET",
      url: "/api/servers/the-basement/rooms",
      cookies: member.cookies
    });
    assert.equal(afterDelete.json().rooms.find((room: { id: string }) => room.id === roomId).categoryId, null);
    assert.ok(afterDelete.json().rooms.some((room: { id: string }) => room.id === roomId));
    assert.ok(!afterDelete.json().categories.some((item: { id: string }) => item.id === category.id));
    const history = await app.server.inject({
      method: "GET",
      url: `/api/rooms/${roomId}/messages`,
      cookies: member.cookies
    });
    assert.equal(history.json().messages[0].body, "Keep this message");
  });

  it("validates full room and category layouts atomically before saving", async () => {
    const owner = await bootstrapOwner(app);
    const member = await acceptInvite(app, owner.cookies, "Layout member");
    const makeCategory = async (name: string) => {
      const response = await app.server.inject({
        method: "POST",
        url: "/api/servers/the-basement/categories",
        cookies: owner.cookies,
        payload: { name }
      });
      assert.equal(response.statusCode, 201);
      return response.json().category as { id: string };
    };
    const firstCategory = await makeCategory("Text and voice");
    const secondCategory = await makeCategory("Empty");
    const makeRoom = async (name: string, kind: "text" | "voice", categoryId: string) => {
      const response = await app.server.inject({
        method: "POST",
        url: "/api/servers/the-basement/rooms",
        cookies: owner.cookies,
        payload: { name, kind, categoryId }
      });
      assert.equal(response.statusCode, 201);
      return response.json().room as { id: string };
    };
    const textRoom = await makeRoom("notes", "text", firstCategory.id);
    const voiceRoom = await makeRoom("hangout", "voice", firstCategory.id);
    const foreignServer = await app.server.inject({
      method: "POST",
      url: "/api/servers",
      cookies: owner.cookies,
      payload: { name: "Elsewhere" }
    });
    const foreignServerId = foreignServer.json().server.id as string;
    const foreignCategoryResponse = await app.server.inject({
      method: "POST",
      url: `/api/servers/${foreignServerId}/categories`,
      cookies: owner.cookies,
      payload: { name: "Foreign category" }
    });
    const foreignCategoryId = foreignCategoryResponse.json().category.id as string;
    const foreignRoomResponse = await app.server.inject({
      method: "POST",
      url: `/api/servers/${foreignServerId}/rooms`,
      cookies: owner.cookies,
      payload: { name: "foreign room", kind: "text" }
    });
    const foreignRoomId = foreignRoomResponse.json().room.id as string;

    const roomsResponse = await app.server.inject({
      method: "GET",
      url: "/api/servers/the-basement/rooms",
      cookies: owner.cookies
    });
    const rooms = roomsResponse.json().rooms as Array<{ id: string }>;
    const fullLayout = {
      groups: [
        {
          categoryId: null,
          roomIds: rooms.filter((room) => room.id !== textRoom.id && room.id !== voiceRoom.id).map((room) => room.id)
        },
        { categoryId: firstCategory.id, roomIds: [textRoom.id, voiceRoom.id] },
        { categoryId: secondCategory.id, roomIds: [] }
      ]
    };
    const applied = await app.server.inject({
      method: "PATCH",
      url: "/api/servers/the-basement/layout",
      cookies: owner.cookies,
      payload: fullLayout
    });
    assert.equal(applied.statusCode, 200);
    assert.equal(
      applied.json().rooms.find((room: { id: string }) => room.id === textRoom.id).categoryId,
      firstCategory.id
    );
    assert.equal(
      applied.json().rooms.find((room: { id: string }) => room.id === voiceRoom.id).categoryId,
      firstCategory.id
    );
    assert.equal(
      applied.json().categories.find((category: { id: string }) => category.id === secondCategory.id).position,
      20
    );

    const snapshot = (response: { json: () => any }) => ({
      rooms: response.json().rooms.map((room: { id: string; categoryId: string | null; position: number }) => ({
        id: room.id,
        categoryId: room.categoryId,
        position: room.position
      })),
      categories: response.json().categories.map((category: { id: string; position: number }) => ({
        id: category.id,
        position: category.position
      })),
      uncategorizedPosition: response.json().uncategorizedPosition
    });
    const before = snapshot(applied);
    const invalidLayouts = [
      {
        ...fullLayout,
        groups: fullLayout.groups.map((group, index) =>
          index === 0 ? { ...group, roomIds: group.roomIds.slice(1) } : group
        )
      },
      {
        ...fullLayout,
        groups: fullLayout.groups.map((group, index) =>
          index === 0 ? { ...group, roomIds: [...group.roomIds, group.roomIds[0]!] } : group
        )
      },
      {
        ...fullLayout,
        groups: fullLayout.groups.map((group, index) =>
          index === 0
            ? { ...group, roomIds: group.roomIds.map((id, roomIndex) => (roomIndex === 0 ? foreignRoomId : id)) }
            : group
        )
      },
      {
        ...fullLayout,
        groups: [
          fullLayout.groups[0]!,
          { categoryId: firstCategory.id, roomIds: [] },
          { categoryId: firstCategory.id, roomIds: [] }
        ]
      },
      {
        ...fullLayout,
        groups: [
          fullLayout.groups[0]!,
          { categoryId: firstCategory.id, roomIds: [] },
          { categoryId: foreignCategoryId, roomIds: [] }
        ]
      },
      { ...fullLayout, groups: fullLayout.groups.filter((group) => group.categoryId !== null) },
      { ...fullLayout, groups: [{ categoryId: null, roomIds: [] }, ...fullLayout.groups] }
    ];
    for (const layout of invalidLayouts) {
      const rejected = await app.server.inject({
        method: "PATCH",
        url: "/api/servers/the-basement/layout",
        cookies: owner.cookies,
        payload: layout
      });
      assert.equal(rejected.statusCode, 400);
      assert.equal(rejected.json().error, "invalid_room_layout");
      const current = await app.server.inject({
        method: "GET",
        url: "/api/servers/the-basement/rooms",
        cookies: owner.cookies
      });
      assert.deepEqual(snapshot(current), before, "a rejected layout leaves every position and assignment intact");
    }

    const memberLayout = await app.server.inject({
      method: "PATCH",
      url: "/api/servers/the-basement/layout",
      cookies: member.cookies,
      payload: fullLayout
    });
    assert.equal(memberLayout.statusCode, 403);

    const movedUncategorized = await app.server.inject({
      method: "PATCH",
      url: "/api/servers/the-basement/layout",
      cookies: owner.cookies,
      payload: { groups: [fullLayout.groups[1], fullLayout.groups[0], fullLayout.groups[2]] }
    });
    assert.equal(movedUncategorized.statusCode, 200);
    assert.equal(movedUncategorized.json().uncategorizedPosition, 10);
    assert.equal(
      movedUncategorized.json().categories.find((category: { id: string }) => category.id === firstCategory.id)
        .position,
      0
    );
    const reloadedLayout = await app.server.inject({
      method: "GET",
      url: "/api/servers/the-basement/rooms",
      cookies: owner.cookies
    });
    assert.equal(reloadedLayout.json().uncategorizedPosition, 10, "group order is stored for later room-list reads");
  });

  it("lets the owner choose the AFK timeout and refuses values off the list", async () => {
    const owner = await bootstrapOwner(app);
    const member = await acceptInvite(app, owner.cookies, "Deniz");

    const accepted = await app.server.inject({
      method: "PATCH",
      url: "/api/servers/the-basement/afk",
      cookies: owner.cookies,
      payload: { afkTimeoutMinutes: 15 }
    });
    assert.equal(accepted.statusCode, 200);

    const rejected = await app.server.inject({
      method: "PATCH",
      url: "/api/servers/the-basement/afk",
      cookies: owner.cookies,
      payload: { afkTimeoutMinutes: 7 }
    });
    assert.equal(rejected.statusCode, 400);

    // Every member runs their own idle clock, so all of them read the setting.
    const asMember = await app.server.inject({ method: "GET", url: "/api/servers", cookies: member.cookies });
    assert.equal(asMember.json().servers[0].afkTimeoutMinutes, 15);

    const forbidden = await app.server.inject({
      method: "PATCH",
      url: "/api/servers/the-basement/afk",
      cookies: member.cookies,
      payload: { afkTimeoutMinutes: 30 }
    });
    assert.ok(forbidden.statusCode === 403 || forbidden.statusCode === 401);
  });

  it("keeps the chosen AFK timeout across a restart", async () => {
    const owner = await bootstrapOwner(app);
    await app.server.inject({
      method: "PATCH",
      url: "/api/servers/the-basement/afk",
      cookies: owner.cookies,
      payload: { afkTimeoutMinutes: 240 }
    });

    const stored = one<{ afk_timeout_minutes: number }>(
      app.sqlite,
      "select afk_timeout_minutes from servers where id = ?",
      ["the-basement"]
    );
    assert.equal(stored?.afk_timeout_minutes, 240);
  });

  it("lets message authors and server owners suppress individual embeds", async () => {
    const owner = await bootstrapOwner(app);
    const author = await acceptInvite(app, owner.cookies, "Author");
    const otherMember = await acceptInvite(app, owner.cookies, "Other member");
    const created = await app.server.inject({
      method: "POST",
      url: "/api/rooms/general/messages",
      cookies: author.cookies,
      payload: { body: "https://youtu.be/dQw4w9WgXcQ https://x.com/user/status/123" }
    });
    const messageId = created.json().message.id as string;
    assert.deepEqual(created.json().message.suppressedEmbedKeys, []);

    const forbidden = await app.server.inject({
      method: "PATCH",
      url: `/api/rooms/general/messages/${messageId}/embeds`,
      cookies: otherMember.cookies,
      payload: { embedKey: "youtube:dQw4w9WgXcQ" }
    });
    assert.equal(forbidden.statusCode, 403);

    const authorSuppressed = await app.server.inject({
      method: "PATCH",
      url: `/api/rooms/general/messages/${messageId}/embeds`,
      cookies: author.cookies,
      payload: { embedKey: "youtube:dQw4w9WgXcQ" }
    });
    assert.equal(authorSuppressed.statusCode, 200);
    assert.deepEqual(authorSuppressed.json().message.suppressedEmbedKeys, ["youtube:dQw4w9WgXcQ"]);

    const ownerSuppressed = await app.server.inject({
      method: "PATCH",
      url: `/api/rooms/general/messages/${messageId}/embeds`,
      cookies: owner.cookies,
      payload: { embedKey: "x:123" }
    });
    assert.equal(ownerSuppressed.statusCode, 200);
    assert.deepEqual(ownerSuppressed.json().message.suppressedEmbedKeys, ["youtube:dQw4w9WgXcQ", "x:123"]);

    const history = await app.server.inject({
      method: "GET",
      url: "/api/rooms/general/messages",
      cookies: author.cookies
    });
    assert.deepEqual(
      history.json().messages.filter((message: { kind: string }) => message.kind === "message")[0].suppressedEmbedKeys,
      ["youtube:dQw4w9WgXcQ", "x:123"]
    );
  });

  it("lets members delete their own messages", async () => {
    const owner = await bootstrapOwner(app);
    const member = await acceptInvite(app, owner.cookies, "Deniz");

    const messageResponse = await app.server.inject({
      method: "POST",
      url: "/api/rooms/general/messages",
      cookies: member.cookies,
      payload: { body: "sil beni" }
    });
    assert.equal(messageResponse.statusCode, 201);
    const messageId = messageResponse.json().message.id;

    const deleteResponse = await app.server.inject({
      method: "DELETE",
      url: `/api/rooms/general/messages/${messageId}`,
      cookies: member.cookies
    });
    assert.equal(deleteResponse.statusCode, 204);

    const historyResponse = await app.server.inject({
      method: "GET",
      url: "/api/rooms/general/messages",
      cookies: member.cookies
    });
    assert.equal(
      historyResponse.json().messages.some((message: { id: string }) => message.id === messageId),
      false
    );
  });

  it("limits message history and supports owner/member moderation rules", async () => {
    const owner = await bootstrapOwner(app);
    const member = await acceptInvite(app, owner.cookies, "Deniz");
    const secondMember = await acceptInvite(app, owner.cookies, "Ece");

    for (let index = 0; index < 105; index += 1) {
      const response = await app.server.inject({
        method: "POST",
        url: "/api/rooms/general/messages",
        cookies: member.cookies,
        payload: { body: `message ${index}` }
      });
      assert.equal(response.statusCode, 201);
    }

    const defaultHistory = await app.server.inject({
      method: "GET",
      url: "/api/rooms/general/messages",
      cookies: member.cookies
    });
    assert.equal(defaultHistory.statusCode, 200);
    assert.equal(defaultHistory.json().messages.length, 100);
    assert.equal(defaultHistory.json().messages[0].body, "message 5");

    const limitedHistory = await app.server.inject({
      method: "GET",
      url: "/api/rooms/general/messages?limit=3",
      cookies: member.cookies
    });
    assert.equal(limitedHistory.json().messages.length, 3);

    const firstMessage = limitedHistory.json().messages[0];
    const editResponse = await app.server.inject({
      method: "PATCH",
      url: `/api/rooms/general/messages/${firstMessage.id}`,
      cookies: member.cookies,
      payload: { body: "edited message" }
    });
    assert.equal(editResponse.statusCode, 200);
    assert.equal(editResponse.json().message.body, "edited message");
    assert.equal(typeof editResponse.json().message.editedAt, "string");

    const ownerEditResponse = await app.server.inject({
      method: "PATCH",
      url: `/api/rooms/general/messages/${firstMessage.id}`,
      cookies: owner.cookies,
      payload: { body: "owner edit attempt" }
    });
    assert.equal(ownerEditResponse.statusCode, 403);

    const otherDeleteResponse = await app.server.inject({
      method: "DELETE",
      url: `/api/rooms/general/messages/${firstMessage.id}`,
      cookies: secondMember.cookies
    });
    assert.equal(otherDeleteResponse.statusCode, 403);

    const ownerDeleteResponse = await app.server.inject({
      method: "DELETE",
      url: `/api/rooms/general/messages/${firstMessage.id}`,
      cookies: owner.cookies
    });
    assert.equal(ownerDeleteResponse.statusCode, 204);

    const afterDeleteHistory = await app.server.inject({
      method: "GET",
      url: "/api/rooms/general/messages?limit=200",
      cookies: member.cookies
    });
    assert.equal(
      afterDeleteHistory.json().messages.some((message: { id: string }) => message.id === firstMessage.id),
      false
    );
  });

  it("scopes channels, invites, memberships, and bans to a server", async () => {
    const owner = await bootstrapOwner(app);
    const firstMember = await acceptInvite(app, owner.cookies, "Ada");

    const createdServer = await app.server.inject({
      method: "POST",
      url: "/api/servers",
      cookies: owner.cookies,
      payload: { name: "Friday Games" }
    });
    assert.equal(createdServer.statusCode, 201);
    const server = createdServer.json().server as { id: string; name: string };
    assert.equal(server.name, "Friday Games");

    const channel = await app.server.inject({
      method: "POST",
      url: `/api/servers/${server.id}/rooms`,
      cookies: owner.cookies,
      payload: { name: "raids", kind: "voice" }
    });
    assert.equal(channel.statusCode, 201);
    assert.equal(channel.json().room.serverId, server.id);

    const invite = await app.server.inject({
      method: "POST",
      url: `/api/servers/${server.id}/invites`,
      cookies: owner.cookies,
      payload: { label: "Ada Friday invite", expiresInMinutes: 1440 }
    });
    assert.equal(invite.statusCode, 201);
    const usersBeforeSecondMembership = (app.dumpTables().users as unknown[]).length;
    const sessionsBeforeSecondMembership = (app.dumpTables().sessions as unknown[]).length;

    const joinedExistingAccount = await app.server.inject({
      method: "POST",
      url: "/api/invites/accept",
      cookies: firstMember.cookies,
      payload: { inviteToken: invite.json().invite.token }
    });
    assert.equal(joinedExistingAccount.statusCode, 200);
    assert.equal(joinedExistingAccount.json().user.id, firstMember.user.id);
    assert.equal(joinedExistingAccount.headers["set-cookie"], undefined);
    assert.equal((app.dumpTables().users as unknown[]).length, usersBeforeSecondMembership);
    assert.equal((app.dumpTables().sessions as unknown[]).length, sessionsBeforeSecondMembership);

    const servers = await app.server.inject({
      method: "GET",
      url: "/api/servers",
      cookies: firstMember.cookies
    });
    assert.equal(servers.statusCode, 200);
    assert.ok(servers.json().servers.some((item: { id: string }) => item.id === server.id));

    const ban = await app.server.inject({
      method: "POST",
      url: `/api/servers/${server.id}/members/${firstMember.user.id}/ban`,
      cookies: owner.cookies
    });
    assert.equal(ban.statusCode, 204);

    const inaccessibleRooms = await app.server.inject({
      method: "GET",
      url: `/api/servers/${server.id}/rooms`,
      cookies: firstMember.cookies
    });
    assert.equal(inaccessibleRooms.statusCode, 403);

    const defaultRoomsRemainAvailable = await app.server.inject({
      method: "GET",
      url: "/api/rooms",
      cookies: firstMember.cookies
    });
    assert.equal(defaultRoomsRemainAvailable.statusCode, 200);
  });

  it("renames a server for current members and resolves valid invites with the latest name", async () => {
    const owner = await bootstrapOwner(app);
    const createdServer = await app.server.inject({
      method: "POST",
      url: "/api/servers",
      cookies: owner.cookies,
      payload: { name: "Friday Games" }
    });
    const serverId = createdServer.json().server.id as string;
    const memberInvite = await app.server.inject({
      method: "POST",
      url: `/api/servers/${serverId}/invites`,
      cookies: owner.cookies,
      payload: { label: "Member invite", expiresInMinutes: 1440 }
    });
    const memberResponse = await app.server.inject({
      method: "POST",
      url: "/api/invites/accept",
      payload: { inviteToken: memberInvite.json().invite.token, nickname: "Ada" }
    });
    const memberCookies = cookieJar(memberResponse);
    const previewInvite = await app.server.inject({
      method: "POST",
      url: `/api/servers/${serverId}/invites`,
      cookies: owner.cookies,
      payload: { label: "Later invite", expiresInMinutes: 1440 }
    });
    const inviteToken = previewInvite.json().invite.token as string;

    const beforeRename = await app.server.inject({
      method: "POST",
      url: "/api/invites/preview",
      payload: { inviteToken }
    });
    assert.equal(beforeRename.statusCode, 200);
    assert.equal(beforeRename.json().serverName, "Friday Games");
    assert.equal(beforeRename.json().remainingUses, 1);
    assert.equal(typeof beforeRename.json().expiresAt, "string");

    const forbiddenRename = await app.server.inject({
      method: "PATCH",
      url: `/api/servers/${serverId}`,
      cookies: memberCookies,
      payload: { name: "Member rename" }
    });
    assert.equal(forbiddenRename.statusCode, 403);

    const renamed = await app.server.inject({
      method: "PATCH",
      url: `/api/servers/${serverId}`,
      cookies: owner.cookies,
      payload: { name: "Onyx Lounge" }
    });
    assert.equal(renamed.statusCode, 200);
    assert.deepEqual(renamed.json(), {
      server: { id: serverId, name: "Onyx Lounge", role: "owner", permissions: [...serverPermissions], rank: 3 }
    });

    const afterRename = await app.server.inject({
      method: "POST",
      url: "/api/invites/preview",
      payload: { inviteToken }
    });
    assert.equal(afterRename.statusCode, 200);
    assert.equal(afterRename.json().serverName, "Onyx Lounge");
    assert.equal(afterRename.json().remainingUses, 1);

    const memberServers = await app.server.inject({
      method: "GET",
      url: "/api/servers",
      cookies: memberCookies
    });
    assert.equal(
      memberServers.json().servers.find((server: { id: string; name: string }) => server.id === serverId)?.name,
      "Onyx Lounge"
    );

    const invalidPreview = await app.server.inject({
      method: "POST",
      url: "/api/invites/preview",
      payload: { inviteToken: "x".repeat(24) }
    });
    assert.equal(invalidPreview.statusCode, 404);
    assert.deepEqual(invalidPreview.json(), { error: "invite_invalid" });
  });

  it("exposes an active member directory without owner moderation fields", async () => {
    const owner = await bootstrapOwner(app);
    const member = await acceptInvite(app, owner.cookies, "Ada");
    const outsider = await acceptInvite(app, owner.cookies, "Ece");
    const createdServer = await app.server.inject({
      method: "POST",
      url: "/api/servers",
      cookies: owner.cookies,
      payload: { name: "Friday Games" }
    });
    const serverId = createdServer.json().server.id as string;
    const invite = await app.server.inject({
      method: "POST",
      url: `/api/servers/${serverId}/invites`,
      cookies: owner.cookies,
      payload: { label: "Ada directory test", expiresInMinutes: 1440 }
    });
    await app.server.inject({
      method: "POST",
      url: "/api/invites/accept",
      cookies: member.cookies,
      payload: { inviteToken: invite.json().invite.token }
    });

    const visibleToMember = await app.server.inject({
      method: "GET",
      url: `/api/servers/${serverId}/directory`,
      cookies: member.cookies
    });
    assert.equal(visibleToMember.statusCode, 200);
    const directoryKeys = ["isBot", "mentionCode", "nickname", "role", "roleIds", "userId"];
    assert.deepEqual(
      visibleToMember.json().members.map((entry: Record<string, unknown>) => Object.keys(entry).sort()),
      [directoryKeys, directoryKeys, directoryKeys]
    );
    assert.deepEqual(
      visibleToMember.json().members.map((entry: { nickname: string }) => entry.nickname),
      ["Ada", musicBotNickname, owner.user.nickname]
    );
    assert.deepEqual(
      visibleToMember
        .json()
        .members.filter((entry: { isBot: boolean }) => entry.isBot)
        .map((entry: { nickname: string }) => entry.nickname),
      [musicBotNickname]
    );

    const hiddenFromOutsider = await app.server.inject({
      method: "GET",
      url: `/api/servers/${serverId}/directory`,
      cookies: outsider.cookies
    });
    assert.equal(hiddenFromOutsider.statusCode, 403);

    await app.server.inject({
      method: "POST",
      url: `/api/servers/${serverId}/members/${member.user.id}/ban`,
      cookies: owner.cookies
    });
    const afterBan = await app.server.inject({
      method: "GET",
      url: `/api/servers/${serverId}/directory`,
      cookies: owner.cookies
    });
    assert.deepEqual(
      afterBan.json().members.map((entry: { nickname: string }) => entry.nickname),
      [musicBotNickname, owner.user.nickname]
    );
  });

  it("lets Davetçi create invites without delegating invite management", async () => {
    const owner = await bootstrapOwner(app);
    const member = await acceptInvite(app, owner.cookies, "Ada");
    const serverId = defaultServerId;

    const beforeGrant = await app.server.inject({
      method: "POST",
      url: `/api/servers/${serverId}/invites`,
      cookies: member.cookies,
      payload: { label: "Member attempt" }
    });
    assert.equal(beforeGrant.statusCode, 403);

    assert.equal((await setRecruiter(app, member.cookies, member.user.id, true)).statusCode, 403);
    const granted = await setRecruiter(app, owner.cookies, member.user.id, true);
    assert.equal(granted.statusCode, 200);
    assert.equal(granted.json().user.roleIds.length, 1);

    const memberServers = await app.server.inject({
      method: "GET",
      url: "/api/servers",
      cookies: member.cookies
    });
    assert.deepEqual(memberServers.json().servers.find((entry: { id: string }) => entry.id === serverId)?.permissions, [
      "createInvites"
    ]);

    const delegatedInvite = await app.server.inject({
      method: "POST",
      url: `/api/servers/${serverId}/invites`,
      cookies: member.cookies,
      payload: { label: "Friend of Ada" }
    });
    assert.equal(delegatedInvite.statusCode, 201);

    const joined = await app.server.inject({
      method: "POST",
      url: "/api/invites/accept",
      payload: { inviteToken: delegatedInvite.json().invite.token, nickname: "Ece" }
    });
    assert.equal(joined.statusCode, 201);

    // Creating a link is delegated; auditing and undoing links are not.
    const listAttempt = await app.server.inject({
      method: "GET",
      url: `/api/servers/${serverId}/invites`,
      cookies: member.cookies
    });
    assert.equal(listAttempt.statusCode, 403);
    const revokeAttempt = await app.server.inject({
      method: "POST",
      url: `/api/servers/${serverId}/invites/${delegatedInvite.json().invite.id}/revoke`,
      cookies: member.cookies
    });
    assert.equal(revokeAttempt.statusCode, 403);

    const revoked = await setRecruiter(app, owner.cookies, member.user.id, false);
    assert.equal(revoked.statusCode, 200);
    assert.deepEqual(revoked.json().user.roleIds, []);

    const afterRevoke = await app.server.inject({
      method: "POST",
      url: `/api/servers/${serverId}/invites`,
      cookies: member.cookies,
      payload: { label: "Second attempt" }
    });
    assert.equal(afterRevoke.statusCode, 403);
  });

  it("drops Davetçi when a delegated member loses access", async () => {
    const owner = await bootstrapOwner(app);
    const member = await acceptInvite(app, owner.cookies, "Ada");
    const serverId = defaultServerId;

    await setRecruiter(app, owner.cookies, member.user.id, true);
    await app.server.inject({
      method: "POST",
      url: `/api/servers/${serverId}/members/${member.user.id}/kick`,
      cookies: owner.cookies
    });

    const rejoinInvite = await app.server.inject({
      method: "POST",
      url: "/api/owner/invites",
      cookies: owner.cookies,
      payload: { label: "Ada returns" }
    });
    await app.server.inject({
      method: "POST",
      url: "/api/invites/accept",
      cookies: member.cookies,
      payload: { inviteToken: rejoinInvite.json().invite.token }
    });

    const afterRejoin = await app.server.inject({
      method: "POST",
      url: `/api/servers/${serverId}/invites`,
      cookies: member.cookies,
      payload: { label: "Should be denied" }
    });
    assert.equal(afterRejoin.statusCode, 403);
  });

  it("keeps owner-managed nicknames scoped to one server and current in messages", async () => {
    const owner = await bootstrapOwner(app);
    const member = await acceptInvite(app, owner.cookies, "Ece");
    const createdServer = await app.server.inject({
      method: "POST",
      url: "/api/servers",
      cookies: owner.cookies,
      payload: { name: "Friday Games" }
    });
    const secondServerId = createdServer.json().server.id as string;
    const invite = await app.server.inject({
      method: "POST",
      url: `/api/servers/${secondServerId}/invites`,
      cookies: owner.cookies,
      payload: { label: "Ece Friday", expiresInMinutes: 1440 }
    });
    await app.server.inject({
      method: "POST",
      url: "/api/invites/accept",
      cookies: member.cookies,
      payload: { inviteToken: invite.json().invite.token }
    });

    const createdMessage = await app.server.inject({
      method: "POST",
      url: "/api/rooms/general/messages",
      cookies: member.cookies,
      payload: { body: "before rename" }
    });
    assert.equal(createdMessage.statusCode, 201);

    const renamed = await app.server.inject({
      method: "PATCH",
      url: `/api/servers/${defaultServerId}/members/${member.user.id}/nickname`,
      cookies: owner.cookies,
      payload: { nickname: "  Basement Ece  " }
    });
    assert.equal(renamed.statusCode, 200);
    assert.equal(renamed.json().user.nickname, "Basement Ece");

    const defaultDirectory = await app.server.inject({
      method: "GET",
      url: `/api/servers/${defaultServerId}/directory`,
      cookies: member.cookies
    });
    assert.equal(
      defaultDirectory.json().members.find((user: { userId: string }) => user.userId === member.user.id).nickname,
      "Basement Ece"
    );

    const secondDirectory = await app.server.inject({
      method: "GET",
      url: `/api/servers/${secondServerId}/directory`,
      cookies: member.cookies
    });
    assert.equal(
      secondDirectory.json().members.find((user: { userId: string }) => user.userId === member.user.id).nickname,
      "Ece"
    );

    const history = await app.server.inject({
      method: "GET",
      url: "/api/rooms/general/messages",
      cookies: member.cookies
    });
    assert.equal(history.json().messages[0].nickname, "Basement Ece");

    const edited = await app.server.inject({
      method: "PATCH",
      url: `/api/rooms/general/messages/${createdMessage.json().message.id}`,
      cookies: member.cookies,
      payload: { body: "after rename" }
    });
    assert.equal(edited.statusCode, 200);
    assert.equal(edited.json().message.nickname, "Basement Ece");

    // Changed deliberately: what a member is called is theirs. Needing to ask
    // the owner to change your own name is the kind of small indignity that
    // makes a private group feel like somebody else's property.
    const renamedSelf = await app.server.inject({
      method: "PATCH",
      url: `/api/servers/${defaultServerId}/members/${member.user.id}/nickname`,
      cookies: member.cookies,
      payload: { nickname: "Ece Herself" }
    });
    assert.equal(renamedSelf.statusCode, 200);
    assert.equal(renamedSelf.json().user.nickname, "Ece Herself");

    // Renaming *somebody else* is still moderation, and still the owner's.
    const renamedOwner = await app.server.inject({
      method: "PATCH",
      url: `/api/servers/${defaultServerId}/members/${owner.user.id}/nickname`,
      cookies: member.cookies,
      payload: { nickname: "Not allowed" }
    });
    assert.equal(renamedOwner.statusCode, 403);

    const invalid = await app.server.inject({
      method: "PATCH",
      url: `/api/servers/${defaultServerId}/members/${member.user.id}/nickname`,
      cookies: owner.cookies,
      payload: { nickname: "x" }
    });
    assert.equal(invalid.statusCode, 400);

    const ownerRenamed = await app.server.inject({
      method: "PATCH",
      url: `/api/servers/${defaultServerId}/members/${owner.user.id}/nickname`,
      cookies: owner.cookies,
      payload: { nickname: "Basement Owner" }
    });
    assert.equal(ownerRenamed.statusCode, 200);
    assert.equal(ownerRenamed.json().user.nickname, "Basement Owner");

    await app.server.inject({
      method: "POST",
      url: `/api/servers/${defaultServerId}/members/${member.user.id}/kick`,
      cookies: owner.cookies
    });
    const removed = await app.server.inject({
      method: "PATCH",
      url: `/api/servers/${defaultServerId}/members/${member.user.id}/nickname`,
      cookies: owner.cookies,
      payload: { nickname: "Removed Ece" }
    });
    assert.equal(removed.statusCode, 404);
  });

  it("clears a server nickname back to the account nickname and lists each caller's own override", async () => {
    const owner = await bootstrapOwner(app);
    const member = await acceptInvite(app, owner.cookies, "Ece");
    const nicknameUrl = `/api/servers/${defaultServerId}/members/${member.user.id}/nickname`;
    const ownServer = async (cookies: typeof member.cookies) =>
      (await app.server.inject({ method: "GET", url: "/api/servers", cookies }))
        .json()
        .servers.find((server: { id: string }) => server.id === defaultServerId) as {
        nickname: string | null;
        mentionCode: string | null;
      };

    const unset = await ownServer(member.cookies);
    assert.equal(unset.nickname, null);
    assert.match(unset.mentionCode ?? "", /\S/);

    const renamed = await app.server.inject({
      method: "PATCH",
      url: nicknameUrl,
      cookies: member.cookies,
      payload: { nickname: "Basement Ece" }
    });
    assert.equal(renamed.statusCode, 200);
    assert.equal((await ownServer(member.cookies)).nickname, "Basement Ece");
    // The list reports the caller's own Membership, never somebody else's.
    assert.equal((await ownServer(owner.cookies)).nickname, null);

    // Clearing is said with null; an empty string is still malformed.
    const empty = await app.server.inject({
      method: "PATCH",
      url: nicknameUrl,
      cookies: member.cookies,
      payload: { nickname: "" }
    });
    assert.equal(empty.statusCode, 400);

    const cleared = await app.server.inject({
      method: "PATCH",
      url: nicknameUrl,
      cookies: member.cookies,
      payload: { nickname: null }
    });
    assert.equal(cleared.statusCode, 200);
    assert.equal(cleared.json().user.nickname, "Ece");
    assert.equal((await ownServer(member.cookies)).nickname, null);
    const directory = await app.server.inject({
      method: "GET",
      url: `/api/servers/${defaultServerId}/directory`,
      cookies: member.cookies
    });
    assert.equal(
      directory.json().members.find((user: { userId: string }) => user.userId === member.user.id).nickname,
      "Ece"
    );

    // An owner may clear an ordinary member's override too, as they may set one.
    await app.server.inject({
      method: "PATCH",
      url: nicknameUrl,
      cookies: member.cookies,
      payload: { nickname: "Ece Again" }
    });
    const ownerCleared = await app.server.inject({
      method: "PATCH",
      url: nicknameUrl,
      cookies: owner.cookies,
      payload: { nickname: null }
    });
    assert.equal(ownerCleared.statusCode, 200);
    assert.equal(ownerCleared.json().user.nickname, "Ece");

    // A member still cannot clear somebody else's.
    const memberClearsOwner = await app.server.inject({
      method: "PATCH",
      url: `/api/servers/${defaultServerId}/members/${owner.user.id}/nickname`,
      cookies: member.cookies,
      payload: { nickname: null }
    });
    assert.equal(memberClearsOwner.statusCode, 403);
  });

  it("keeps the first membership when an existing user accepts a second server invite", async () => {
    const owner = await bootstrapOwner(app);
    const member = await acceptInvite(app, owner.cookies, "Ada");
    const createdServer = await app.server.inject({
      method: "POST",
      url: "/api/servers",
      cookies: owner.cookies,
      payload: { name: "Friday Games" }
    });
    const secondServerId = createdServer.json().server.id as string;
    const secondServerInvite = await app.server.inject({
      method: "POST",
      url: `/api/servers/${secondServerId}/invites`,
      cookies: owner.cookies,
      payload: { label: "Ada second server", expiresInMinutes: 1440 }
    });

    const joined = await app.server.inject({
      method: "POST",
      url: "/api/invites/accept",
      cookies: member.cookies,
      payload: { inviteToken: secondServerInvite.json().invite.token }
    });
    assert.equal(joined.statusCode, 200);
    assert.equal(joined.json().serverId, secondServerId);

    const visibleServers = await app.server.inject({
      method: "GET",
      url: "/api/servers",
      cookies: member.cookies
    });
    assert.equal(visibleServers.statusCode, 200);
    assert.deepEqual(
      visibleServers
        .json()
        .servers.map((server: { id: string }) => server.id)
        .sort(),
      [defaultServerId, secondServerId].sort()
    );

    const memberships = (app.dumpTables().serverMembers as Array<{ server_id: string; user_id: string }>)
      .filter((membership) => membership.user_id === member.user.id)
      .map((membership) => membership.server_id)
      .sort();
    assert.deepEqual(memberships, [defaultServerId, secondServerId].sort());
  });

  it("keeps a server invite unused when the current user is already an active member", async () => {
    const owner = await bootstrapOwner(app);
    const member = await acceptInvite(app, owner.cookies, "Ada");
    const createdServer = await app.server.inject({
      method: "POST",
      url: "/api/servers",
      cookies: owner.cookies,
      payload: { name: "Friday Games" }
    });
    const serverId = createdServer.json().server.id as string;

    const firstInvite = await app.server.inject({
      method: "POST",
      url: `/api/servers/${serverId}/invites`,
      cookies: owner.cookies,
      payload: { label: "Ada first invite", expiresInMinutes: 1440 }
    });
    const firstJoin = await app.server.inject({
      method: "POST",
      url: "/api/invites/accept",
      cookies: member.cookies,
      payload: { inviteToken: firstInvite.json().invite.token }
    });
    assert.equal(firstJoin.statusCode, 200);

    const duplicateInvite = await app.server.inject({
      method: "POST",
      url: `/api/servers/${serverId}/invites`,
      cookies: owner.cookies,
      payload: { label: "Ada duplicate invite", expiresInMinutes: 1440 }
    });
    const duplicateJoin = await app.server.inject({
      method: "POST",
      url: "/api/invites/accept",
      cookies: member.cookies,
      payload: { inviteToken: duplicateInvite.json().invite.token }
    });

    assert.equal(duplicateJoin.statusCode, 409);
    assert.deepEqual(duplicateJoin.json(), { error: "already_server_member", serverId });
    const storedInvites = app.dumpTables().invites as Array<{ id: string; used_at: string | null }>;
    const storedInvite = storedInvites.find((invite) => invite.id === duplicateInvite.json().invite.id);
    assert.ok(storedInvite);
    assert.equal(storedInvite.used_at, null);
  });

  it("lets a kicked member rejoin with an invite but keeps banned-member invites unused", async () => {
    const owner = await bootstrapOwner(app);
    const member = await acceptInvite(app, owner.cookies, "Ece");
    const createdServer = await app.server.inject({
      method: "POST",
      url: "/api/servers",
      cookies: owner.cookies,
      payload: { name: "Weekend Crew" }
    });
    const serverId = createdServer.json().server.id as string;
    const createInvite = (label: string) =>
      app.server.inject({
        method: "POST",
        url: `/api/servers/${serverId}/invites`,
        cookies: owner.cookies,
        payload: { label, expiresInMinutes: 1440 }
      });

    const initialInvite = await createInvite("Initial membership");
    await app.server.inject({
      method: "POST",
      url: "/api/invites/accept",
      cookies: member.cookies,
      payload: { inviteToken: initialInvite.json().invite.token }
    });
    const kicked = await app.server.inject({
      method: "POST",
      url: `/api/servers/${serverId}/members/${member.user.id}/kick`,
      cookies: owner.cookies
    });
    assert.equal(kicked.statusCode, 204);
    const afterKick = await app.server.inject({
      method: "GET",
      url: `/api/servers/${serverId}/members`,
      cookies: owner.cookies
    });
    assert.equal(afterKick.statusCode, 200);
    assert.equal(
      afterKick.json().members.some((entry: { id: string }) => entry.id === member.user.id),
      false
    );

    const rejoinInvite = await createInvite("Rejoin after kick");
    const rejoin = await app.server.inject({
      method: "POST",
      url: "/api/invites/accept",
      cookies: member.cookies,
      payload: { inviteToken: rejoinInvite.json().invite.token }
    });
    assert.equal(rejoin.statusCode, 200);

    const banned = await app.server.inject({
      method: "POST",
      url: `/api/servers/${serverId}/members/${member.user.id}/ban`,
      cookies: owner.cookies
    });
    assert.equal(banned.statusCode, 204);
    const afterBan = await app.server.inject({
      method: "GET",
      url: `/api/servers/${serverId}/members`,
      cookies: owner.cookies
    });
    assert.equal(afterBan.statusCode, 200);
    assert.equal(
      afterBan.json().members.some((entry: { id: string }) => entry.id === member.user.id),
      true
    );
    const bannedInvite = await createInvite("Must remain unused");
    const bannedJoin = await app.server.inject({
      method: "POST",
      url: "/api/invites/accept",
      cookies: member.cookies,
      payload: { inviteToken: bannedInvite.json().invite.token }
    });
    assert.equal(bannedJoin.statusCode, 403);
    assert.deepEqual(bannedJoin.json(), { error: "server_banned" });
    const storedInvites = app.dumpTables().invites as Array<{ id: string; used_at: string | null }>;
    assert.equal(storedInvites.find((invite) => invite.id === bannedInvite.json().invite.id)?.used_at, null);
  });

  it("replaces one-time member access links without exposing their tokens", async () => {
    const owner = await bootstrapOwner(app);
    const member = await acceptInvite(app, owner.cookies, "Mehmet");
    const defaultServer = (
      await app.server.inject({
        method: "GET",
        url: "/api/servers",
        cookies: owner.cookies
      })
    ).json().servers[0] as { id: string };

    const createAccessLink = () =>
      app.server.inject({
        method: "POST",
        url: `/api/servers/${defaultServer.id}/members/${member.user.id}/access-links`,
        cookies: owner.cookies
      });
    const claim = (token: string) =>
      app.server.inject({
        method: "POST",
        url: "/api/access/claim",
        payload: { token }
      });

    const first = await createAccessLink();
    const second = await createAccessLink();
    assert.equal(first.statusCode, 201);
    assert.equal(second.statusCode, 201);
    const firstToken = first.json().token as string;
    const secondToken = second.json().token as string;

    const firstClaim = await claim(firstToken);
    assert.equal(firstClaim.statusCode, 404);
    assert.deepEqual(firstClaim.json(), { error: "access_claim_invalid" });

    const secondClaim = await claim(secondToken);
    assert.equal(secondClaim.statusCode, 201);
    assert.equal(secondClaim.json().user.id, member.user.id);
    assert.equal(secondClaim.json().serverId, defaultServer.id);

    const reused = await claim(secondToken);
    assert.equal(reused.statusCode, 404);

    const claims = app.dumpTables().accessClaims as Array<{
      revoked_at: string | null;
      consumed_at: string | null;
    }>;
    assert.equal(claims.filter((entry) => entry.revoked_at).length, 1);
    assert.equal(claims.filter((entry) => entry.consumed_at).length, 1);
    assert.equal(JSON.stringify(claims).includes(firstToken), false);
    assert.equal(JSON.stringify(claims).includes(secondToken), false);
  });

  it("seeds every server with exactly one AFK voice room", async () => {
    const owner = await bootstrapOwner(app);
    const created = await app.server.inject({
      method: "POST",
      url: "/api/servers",
      cookies: owner.cookies,
      payload: { name: "Second" }
    });
    const secondServerId = created.json().server.id as string;

    for (const serverId of [defaultServerId, secondServerId]) {
      const response = await app.server.inject({
        method: "GET",
        url: `/api/servers/${serverId}/rooms`,
        cookies: owner.cookies
      });
      const afkRooms = response.json().rooms.filter((room: { isAfk: boolean }) => room.isAfk);
      assert.equal(afkRooms.length, 1, `${serverId} has exactly one AFK room`);
      assert.equal(afkRooms[0].kind, "voice");
      assert.equal(afkRooms[0].name, afkRoomName);
    }
  });

  it("backfills an AFK room into a database that predates the feature", async () => {
    // The column is additive, so an upgraded deployment arrives with servers
    // that have nowhere to park idle members until this runs.
    const directory = await mkdtemp(join(tmpdir(), "voxly-afk-"));
    const databasePath = join(directory, "legacy.sqlite");
    try {
      const legacy = new DatabaseSync(databasePath);
      legacy.exec(`
        create table servers (id text primary key, name text not null, created_by_user_id text, created_at text not null);
        create table rooms (id text primary key, server_id text, name text not null, kind text not null check (kind in ('text', 'voice')), position integer not null);
        insert into servers (id, name, created_at) values ('legacy-server', 'Legacy', '2020-01-01T00:00:00.000Z');
        insert into rooms (id, server_id, name, kind, position) values ('legacy-general', 'legacy-server', 'general', 'text', 10);
      `);
      legacy.close();

      const upgraded = await openDatabase(databasePath);
      const afkRooms = upgraded.sqlite
        .prepare("select id, kind from rooms where server_id = 'legacy-server' and is_afk = 1")
        .all() as Array<{ id: string; kind: string }>;
      assert.equal(afkRooms.length, 1);
      assert.equal(afkRooms[0].kind, "voice");

      // Re-opening must not hand out a second one.
      upgraded.close();
      const reopened = await openDatabase(databasePath);
      const afterRestart = reopened.sqlite
        .prepare("select count(*) as count from rooms where server_id = 'legacy-server' and is_afk = 1")
        .get() as { count: number };
      assert.equal(afterRestart.count, 1);
      reopened.close();
    } finally {
      await rm(directory, { recursive: true, force: true });
    }
  });

  it("does not restore an AFK room the owner deliberately deleted", async () => {
    const owner = await bootstrapOwner(app);
    const rooms = await app.server.inject({
      method: "GET",
      url: `/api/servers/${defaultServerId}/rooms`,
      cookies: owner.cookies
    });
    const afkRoomId = rooms.json().rooms.find((room: { isAfk: boolean }) => room.isAfk).id as string;

    const deleted = await app.server.inject({
      method: "DELETE",
      url: `/api/servers/${defaultServerId}/rooms/${afkRoomId}`,
      cookies: owner.cookies
    });
    assert.equal(deleted.statusCode, 204);

    const after = await app.server.inject({
      method: "GET",
      url: `/api/servers/${defaultServerId}/rooms`,
      cookies: owner.cookies
    });
    assert.equal(
      after.json().rooms.some((room: { isAfk: boolean }) => room.isAfk),
      false
    );
  });

  it("gives every server its own Music bot account", async () => {
    const owner = await bootstrapOwner(app);
    const created = await app.server.inject({
      method: "POST",
      url: "/api/servers",
      cookies: owner.cookies,
      payload: { name: "Second" }
    });
    const secondServerId = created.json().server.id as string;

    const botsByServer = new Map<string, Array<{ userId: string; nickname: string }>>();
    for (const serverId of [defaultServerId, secondServerId]) {
      const directory = await app.server.inject({
        method: "GET",
        url: `/api/servers/${serverId}/directory`,
        cookies: owner.cookies
      });
      botsByServer.set(
        serverId,
        directory.json().members.filter((member: { isBot: boolean }) => member.isBot)
      );
    }

    for (const [serverId, bots] of botsByServer) {
      assert.equal(bots.length, 1, `${serverId} has exactly one Music bot`);
      assert.equal(bots[0].nickname, musicBotNickname);
    }
    assert.notEqual(
      botsByServer.get(defaultServerId)?.[0].userId,
      botsByServer.get(secondServerId)?.[0].userId,
      "each server gets its own account rather than sharing one"
    );
  });

  it("backfills a Music bot into a database that predates the feature", async () => {
    // The column is additive, so an upgraded deployment arrives with servers
    // whose members list has no bot in it until this runs.
    const directory = await mkdtemp(join(tmpdir(), "voxly-bot-backfill-"));
    const databasePath = join(directory, "legacy.sqlite");
    try {
      const legacy = new DatabaseSync(databasePath);
      legacy.exec(`
        create table users (id text primary key, nickname text not null, role text not null, banned_at text);
        create table servers (id text primary key, name text not null, created_by_user_id text, created_at text not null);
        insert into servers (id, name, created_at) values ('legacy-server', 'Legacy', '2020-01-01T00:00:00.000Z');
      `);
      legacy.close();

      const upgraded = await createVoxlyApp({ databasePath, secureCookies: false });
      const botCount = () =>
        (
          upgraded.sqlite
            .prepare(
              `select count(*) as count from server_members
          join users on users.id = server_members.user_id
          where server_members.server_id = 'legacy-server' and users.is_bot = 1`
            )
            .get() as { count: number }
        ).count;
      assert.equal(botCount(), 1);
      await upgraded.close();

      // Re-opening must not hand out a second one.
      const restarted = await createVoxlyApp({ databasePath, secureCookies: false });
      assert.equal(
        (
          restarted.sqlite
            .prepare(
              `select count(*) as count from server_members
          join users on users.id = server_members.user_id
          where server_members.server_id = 'legacy-server' and users.is_bot = 1`
            )
            .get() as { count: number }
        ).count,
        1
      );
      await restarted.close();
    } finally {
      await rm(directory, { recursive: true, force: true });
    }
  });

  it("does not offer the owner moderation actions that presuppose a person", async () => {
    const owner = await bootstrapOwner(app);
    const directory = await app.server.inject({
      method: "GET",
      url: `/api/servers/${defaultServerId}/directory`,
      cookies: owner.cookies
    });
    const botId = directory.json().members.find((member: { isBot: boolean }) => member.isBot).userId as string;

    for (const request of [
      { method: "POST" as const, url: `/api/servers/${defaultServerId}/members/${botId}/kick` },
      { method: "POST" as const, url: `/api/servers/${defaultServerId}/members/${botId}/ban` },
      { method: "POST" as const, url: `/api/servers/${defaultServerId}/members/${botId}/access-links` },
      // A move is the newest of these and the least obvious. It is refused
      // because the bot goes where it is summoned and nowhere else: the
      // arriving half would put it in a room nobody in that room asked for it,
      // and the leaving half would destroy an evening's Queue from a menu entry
      // that says nothing about destroying anything. ADR-0010.
      {
        method: "POST" as const,
        url: `/api/servers/${defaultServerId}/voice/members/${botId}/move`,
        payload: { roomId: `afk-${defaultServerId}` }
      }
    ]) {
      const response = await app.server.inject({ ...request, cookies: owner.cookies });
      assert.equal(response.statusCode, 409, `${request.method} ${request.url}`);
      assert.equal(response.json().error, "cannot_moderate_bot");
    }

    // The global ban is the one with no undo: the only unban clears a server
    // membership, not `users.banned_at`, and seeding will not replace an account
    // whose membership row survives. A bot banned here would be unrecoverable.
    const globallyBanned = await app.server.inject({
      method: "POST",
      url: `/api/owner/users/${botId}/ban`,
      cookies: owner.cookies
    });
    assert.equal(globallyBanned.statusCode, 409);
    assert.equal(globallyBanned.json().error, "cannot_moderate_bot");
    assert.equal(
      (app.sqlite.prepare("select banned_at from users where id = ?").get(botId) as { banned_at: string | null })
        .banned_at,
      null
    );

    // The bot is still an ordinary member of the room it plays in, so the voice
    // controls an owner would reach for during a call keep working.
    const muted = await app.server.inject({
      method: "PATCH",
      url: `/api/servers/${defaultServerId}/members/${botId}/voice-moderation`,
      cookies: owner.cookies,
      payload: { muted: true }
    });
    assert.equal(muted.statusCode, 200);
    assert.deepEqual(muted.json().moderation, { muted: true, deafened: false });

    const stillListed = await app.server.inject({
      method: "GET",
      url: `/api/servers/${defaultServerId}/directory`,
      cookies: owner.cookies
    });
    assert.equal(
      stillListed.json().members.some((member: { userId: string }) => member.userId === botId),
      true
    );
  });

  it("treats the AFK room as an ordinary room the owner may rename", async () => {
    const owner = await bootstrapOwner(app);
    const rooms = await app.server.inject({
      method: "GET",
      url: `/api/servers/${defaultServerId}/rooms`,
      cookies: owner.cookies
    });
    const afkRoom = rooms.json().rooms.find((room: { isAfk: boolean }) => room.isAfk);

    // Ordinary rooms created afterwards must not inherit the flag.
    const plain = await app.server.inject({
      method: "POST",
      url: `/api/servers/${defaultServerId}/rooms`,
      cookies: owner.cookies,
      payload: { name: "another", kind: "voice" }
    });
    assert.equal(plain.json().room.isAfk, false);
    assert.equal(afkRoom.isAfk, true);
  });

  it("lets only owners delete non-final channels and removes their messages", async () => {
    const owner = await bootstrapOwner(app);
    const member = await acceptInvite(app, owner.cookies, "Ada");
    const created = await app.server.inject({
      method: "POST",
      url: `/api/servers/${defaultServerId}/rooms`,
      cookies: owner.cookies,
      payload: { name: "temporary", kind: "text" }
    });
    const roomId = created.json().room.id as string;
    await app.server.inject({
      method: "POST",
      url: `/api/rooms/${roomId}/messages`,
      cookies: owner.cookies,
      payload: { body: "delete with channel" }
    });

    const forbidden = await app.server.inject({
      method: "DELETE",
      url: `/api/servers/${defaultServerId}/rooms/${roomId}`,
      cookies: member.cookies
    });
    assert.equal(forbidden.statusCode, 403);

    const deleted = await app.server.inject({
      method: "DELETE",
      url: `/api/servers/${defaultServerId}/rooms/${roomId}`,
      cookies: owner.cookies
    });
    assert.equal(deleted.statusCode, 204);
    assert.equal(
      (app.dumpTables().rooms as Array<{ id: string }>).some((room) => room.id === roomId),
      false
    );
    assert.equal(
      (app.dumpTables().messages as Array<{ room_id: string }>).some((message) => message.room_id === roomId),
      false
    );

    const lobbyDelete = await app.server.inject({
      method: "DELETE",
      url: `/api/servers/${defaultServerId}/rooms/lobby`,
      cookies: owner.cookies
    });
    assert.equal(lobbyDelete.statusCode, 204);
    // The AFK room is an ordinary room and counts towards the floor like any
    // other, so it has to go before `general` becomes the last one.
    const afkRoom = (app.dumpTables().rooms as Array<{ id: string; server_id: string; is_afk: number }>).find(
      (room) => room.server_id === defaultServerId && room.is_afk === 1
    );
    assert.ok(afkRoom, "every server is seeded with an AFK room");
    const afkDelete = await app.server.inject({
      method: "DELETE",
      url: `/api/servers/${defaultServerId}/rooms/${afkRoom.id}`,
      cookies: owner.cookies
    });
    assert.equal(afkDelete.statusCode, 204);

    const lastRoom = await app.server.inject({
      method: "DELETE",
      url: `/api/servers/${defaultServerId}/rooms/general`,
      cookies: owner.cookies
    });
    assert.equal(lastRoom.statusCode, 409);
    assert.deepEqual(lastRoom.json(), { error: "last_room" });
  });

  it("deletes a server atomically while preserving global identities and audit history", async () => {
    const owner = await bootstrapOwner(app);
    const member = await acceptInvite(app, owner.cookies, "Ada");
    const created = await app.server.inject({
      method: "POST",
      url: "/api/servers",
      cookies: owner.cookies,
      payload: { name: "Disposable server" }
    });
    const serverId = created.json().server.id as string;
    const invite = await app.server.inject({
      method: "POST",
      url: `/api/servers/${serverId}/invites`,
      cookies: owner.cookies,
      payload: { label: "Ada disposable", expiresInMinutes: 60 }
    });
    await app.server.inject({
      method: "POST",
      url: "/api/invites/accept",
      cookies: member.cookies,
      payload: { inviteToken: invite.json().invite.token }
    });
    await app.server.inject({
      method: "POST",
      url: `/api/servers/${serverId}/members/${member.user.id}/access-links`,
      cookies: owner.cookies
    });
    const rooms = (
      await app.server.inject({
        method: "GET",
        url: `/api/servers/${serverId}/rooms`,
        cookies: owner.cookies
      })
    ).json().rooms as Array<{ id: string; kind: string }>;
    const textRoom = rooms.find((room) => room.kind === "text");
    assert.ok(textRoom);
    await app.server.inject({
      method: "POST",
      url: `/api/rooms/${textRoom.id}/messages`,
      cookies: owner.cookies,
      payload: { body: "cascade me" }
    });
    const usersBefore = (app.dumpTables().users as unknown[]).length;
    const sessionsBefore = (app.dumpTables().sessions as unknown[]).length;

    const forbidden = await app.server.inject({
      method: "DELETE",
      url: `/api/servers/${serverId}`,
      cookies: member.cookies
    });
    assert.equal(forbidden.statusCode, 403);

    const deleted = await app.server.inject({
      method: "DELETE",
      url: `/api/servers/${serverId}`,
      cookies: owner.cookies
    });
    assert.equal(deleted.statusCode, 204);
    const tables = app.dumpTables();
    assert.equal(
      (tables.servers as Array<{ id: string }>).some((server) => server.id === serverId),
      false
    );
    assert.equal(
      (tables.rooms as Array<{ server_id: string }>).some((room) => room.server_id === serverId),
      false
    );
    assert.equal(
      (tables.serverMembers as Array<{ server_id: string }>).some((membership) => membership.server_id === serverId),
      false
    );
    assert.equal(
      (tables.invites as Array<{ server_id: string }>).some((entry) => entry.server_id === serverId),
      false
    );
    assert.equal(
      (tables.accessClaims as Array<{ server_id: string }>).some((entry) => entry.server_id === serverId),
      false
    );
    assert.equal(
      (tables.messages as Array<{ room_id: string }>).some((message) =>
        rooms.some((room) => room.id === message.room_id)
      ),
      false
    );
    assert.equal((tables.users as unknown[]).length, usersBefore);
    assert.equal((tables.sessions as unknown[]).length, sessionsBefore);
    assert.ok(
      (tables.auditEvents as Array<{ action: string; server_id: string }>).some(
        (event) => event.action === "server.deleted" && event.server_id === serverId
      )
    );

    const lastServer = await app.server.inject({
      method: "DELETE",
      url: `/api/servers/${defaultServerId}`,
      cookies: owner.cookies
    });
    assert.equal(lastServer.statusCode, 409);
    assert.deepEqual(lastServer.json(), { error: "last_owner_server" });
  });

  it("allows deletion when the owner still has active member access elsewhere", async () => {
    const owner = await bootstrapOwner(app);
    const created = await app.server.inject({
      method: "POST",
      url: "/api/servers",
      cookies: owner.cookies,
      payload: { name: "Owned server" }
    });
    const ownedServerId = created.json().server.id as string;
    run(app.sqlite, "update server_members set role = 'member' where server_id = ? and user_id = ?", [
      defaultServerId,
      owner.user.id
    ]);

    const deleted = await app.server.inject({
      method: "DELETE",
      url: `/api/servers/${ownedServerId}`,
      cookies: owner.cookies
    });

    assert.equal(deleted.statusCode, 204);
  });
});

describe("Voxly static web serving", () => {
  it("serves a versioned React build with update-safe cache headers", async () => {
    const webDistPath = await mkdtemp(join(tmpdir(), "voxly-web-"));
    await mkdir(join(webDistPath, "assets"));
    await writeFile(
      join(webDistPath, "index.html"),
      '<!doctype html><title>Voxly web</title><script type="module" src="/assets/index-build123.js"></script>'
    );
    await writeFile(join(webDistPath, "assets", "index-build123.js"), "console.log('Voxly')");
    const staticApp = await createVoxlyApp({
      databasePath: ":memory:",
      ownerBootstrapToken: "bootstrap-secret",
      secureCookies: false,
      webDistPath
    });

    try {
      const response = await staticApp.server.inject({
        method: "GET",
        url: "/app/text/general"
      });
      assert.equal(response.statusCode, 200);
      assert.equal(response.body.includes("Voxly web"), true);
      assert.match(response.headers["cache-control"] as string, /no-cache/);

      const config = await staticApp.server.inject({ method: "GET", url: "/api/config" });
      assert.equal(config.json().clientVersion, "/assets/index-build123.js");
      assert.equal(config.headers["cache-control"], "no-store");

      const asset = await staticApp.server.inject({ method: "GET", url: "/assets/index-build123.js" });
      assert.equal(asset.statusCode, 200);
      assert.match(asset.headers["cache-control"] as string, /max-age=31536000/);
      assert.match(asset.headers["cache-control"] as string, /immutable/);
    } finally {
      await staticApp.close();
      await rm(webDistPath, { force: true, recursive: true });
    }
  });
});

describe("Voxly invite lifecycle hardening", () => {
  let app: VoxlyApp;

  beforeEach(async () => {
    app = await createVoxlyApp({
      databasePath: ":memory:",
      ownerBootstrapToken: "bootstrap-secret",
      allowHttpOwnerBootstrap: true,
      secureCookies: false
    });
  });

  afterEach(async () => {
    await app.close();
  });

  async function grantInviter(ownerCookies: Record<string, string>, userId: string) {
    const response = await setRecruiter(app, ownerCookies, userId, true);
    assert.equal(response.statusCode, 200);
  }

  async function createInviteAs(cookies: Record<string, string>, label: string) {
    const response = await app.server.inject({
      method: "POST",
      url: `/api/servers/${defaultServerId}/invites`,
      cookies,
      payload: { label, expiresInMinutes: 1440, maxUses: null }
    });
    assert.equal(response.statusCode, 201);
    return response.json().invite as { id: string; token: string };
  }

  async function acceptAs(token: string, nickname: string) {
    return app.server.inject({
      method: "POST",
      url: "/api/invites/accept",
      payload: { inviteToken: token, nickname }
    });
  }

  it("revokes invites a member created once they are kicked", async () => {
    const owner = await bootstrapOwner(app);
    const member = await acceptInvite(app, owner.cookies, "Mallory");
    await grantInviter(owner.cookies, member.user.id);
    const invite = await createInviteAs(member.cookies, "Mallory link");

    const kick = await app.server.inject({
      method: "POST",
      url: `/api/servers/${defaultServerId}/members/${member.user.id}/kick`,
      cookies: owner.cookies
    });
    assert.equal(kick.statusCode, 204);

    // Without this, the kicked member replays their own surviving link and
    // clears their `removed_at`, undoing the kick unilaterally.
    const rejoin = await acceptAs(invite.token, "Mallory");
    assert.equal(rejoin.statusCode, 404);

    const stranger = await acceptAs(invite.token, "Stranger");
    assert.equal(stranger.statusCode, 404);
  });

  it("revokes invites a member created once they are banned", async () => {
    const owner = await bootstrapOwner(app);
    const member = await acceptInvite(app, owner.cookies, "Mallory");
    await grantInviter(owner.cookies, member.user.id);
    const invite = await createInviteAs(member.cookies, "Mallory link");

    const ban = await app.server.inject({
      method: "POST",
      url: `/api/servers/${defaultServerId}/members/${member.user.id}/ban`,
      cookies: owner.cookies
    });
    assert.equal(ban.statusCode, 204);

    // A ban binds to a user id and identities are free, so a surviving link
    // would let the banned member return under a fresh nickname.
    const freshIdentity = await acceptAs(invite.token, "Mallory2");
    assert.equal(freshIdentity.statusCode, 404);
  });

  it("revokes invites a member created when their invite permission is withdrawn", async () => {
    const owner = await bootstrapOwner(app);
    const member = await acceptInvite(app, owner.cookies, "Mallory");
    await grantInviter(owner.cookies, member.user.id);
    const invite = await createInviteAs(member.cookies, "Mallory link");

    const revoke = await setRecruiter(app, owner.cookies, member.user.id, false);
    assert.equal(revoke.statusCode, 200);

    const accepted = await acceptAs(invite.token, "Stranger");
    assert.equal(accepted.statusCode, 404);
  });

  it("defaults an omitted expiry to a bounded window instead of never", async () => {
    const owner = await bootstrapOwner(app);
    const response = await app.server.inject({
      method: "POST",
      url: `/api/servers/${defaultServerId}/invites`,
      cookies: owner.cookies,
      payload: { label: "No expiry supplied" }
    });
    assert.equal(response.statusCode, 201);
    const { expiresAt } = response.json().invite;
    assert.equal(typeof expiresAt, "string");
    assert.ok(new Date(expiresAt).getTime() > Date.now());
  });

  it("lets only owners mint a never-expiring invite", async () => {
    const owner = await bootstrapOwner(app);
    const member = await acceptInvite(app, owner.cookies, "Mallory");
    await grantInviter(owner.cookies, member.user.id);

    const delegated = await app.server.inject({
      method: "POST",
      url: `/api/servers/${defaultServerId}/invites`,
      cookies: member.cookies,
      payload: { label: "Forever", expiresInMinutes: null, maxUses: null }
    });
    assert.equal(delegated.statusCode, 403);
    assert.equal(delegated.json().error, "invite_expiry_required");

    const byOwner = await app.server.inject({
      method: "POST",
      url: `/api/servers/${defaultServerId}/invites`,
      cookies: owner.cookies,
      payload: { label: "Forever", expiresInMinutes: null, maxUses: null }
    });
    assert.equal(byOwner.statusCode, 201);
    assert.equal(byOwner.json().invite.expiresAt, null);
  });
});

describe("music bot credentials", () => {
  const botToken = "test-bot-token-that-is-long-enough";

  async function createAppWithBot() {
    return createVoxlyApp({ databasePath: ":memory:", secureCookies: false, bot: { token: botToken } });
  }

  it("does not register the exchange at all when no credential is configured", async () => {
    const app = await createVoxlyApp({ databasePath: ":memory:", secureCookies: false });
    try {
      const response = await app.server.inject({
        method: "POST",
        url: "/api/bot/sessions",
        headers: { authorization: `Bearer ${botToken}` }
      });

      assert.equal(response.statusCode, 404);
    } finally {
      await app.close();
    }
  });

  it("refuses a missing, malformed, or wrong credential without saying which", async () => {
    const app = await createAppWithBot();
    try {
      for (const headers of [
        {},
        { authorization: botToken },
        { authorization: `Basic ${botToken}` },
        { authorization: "Bearer wrong-token-that-is-also-long-enough" }
      ]) {
        const response = await app.server.inject({ method: "POST", url: "/api/bot/sessions", headers });

        assert.equal(response.statusCode, 401, JSON.stringify(headers));
        assert.deepEqual(response.json(), { error: "unauthorized" });
      }
    } finally {
      await app.close();
    }
  });

  it("hands the bot one ordinary session per account, usable with no human step", async () => {
    const app = await createAppWithBot();
    try {
      const response = await app.server.inject({
        method: "POST",
        url: "/api/bot/sessions",
        headers: { authorization: `Bearer ${botToken}` }
      });

      assert.equal(response.statusCode, 201);
      const body = response.json() as {
        cookieName: string;
        sessions: Array<{ serverId: string; userId: string; nickname: string; token: string; expiresAt: string }>;
      };
      assert.equal(body.sessions.length, 1);
      const [session] = body.sessions;
      assert.equal(session.serverId, defaultServerId);
      assert.equal(session.nickname, musicBotNickname);

      // The point of the exchange: what comes back is an ordinary session, so
      // the bot needs no second authentication path anywhere else.
      const identified = await app.server.inject({
        method: "GET",
        url: "/api/me",
        cookies: { [body.cookieName]: session.token }
      });
      assert.equal(identified.statusCode, 200);
      assert.equal(identified.json().user.id, session.userId);
      assert.equal(identified.json().user.nickname, musicBotNickname);
    } finally {
      await app.close();
    }
  });

  it("covers servers created after the bot process started", async () => {
    const app = await createVoxlyApp({
      databasePath: ":memory:",
      ownerBootstrapToken: "bootstrap-secret",
      allowHttpOwnerBootstrap: true,
      secureCookies: false,
      bot: { token: botToken }
    });
    try {
      const owner = await bootstrapOwner(app);
      await app.server.inject({
        method: "POST",
        url: "/api/servers",
        cookies: owner.cookies,
        payload: { name: "Later" }
      });

      const response = await app.server.inject({
        method: "POST",
        url: "/api/bot/sessions",
        headers: { authorization: `Bearer ${botToken}` }
      });

      assert.equal(response.json().sessions.length, 2);
    } finally {
      await app.close();
    }
  });

  it("deletes retired bot sessions in small steps and leaves a person's alone", async (t) => {
    const app = await createAppWithBot();
    t.mock.timers.enable({ apis: ["setTimeout"] });
    try {
      const { sqlite } = app;
      const exchange = () =>
        app.server.inject({
          method: "POST",
          url: "/api/bot/sessions",
          headers: { authorization: `Bearer ${botToken}` }
        });
      const count = (userId: string) =>
        (sqlite.prepare("select count(*) as n from sessions where user_id = ?").get(userId) as { n: number }).n;
      const botId = (await exchange()).json().sessions[0].userId as string;
      sqlite.prepare("insert into users (id, nickname, role) values ('person', 'Person', 'member')").run();
      const insert = sqlite.prepare(
        "insert into sessions (id, token_hash, user_id, created_at, expires_at, revoked_at) values (?, ?, ?, ?, ?, ?)"
      );
      const then = "2026-01-01T00:00:00.000Z";
      const perExchange = retiredBotSessionBatch * retiredBotSessionSteps;
      insert.run("person-old", "person-old", "person", then, then, then);
      for (let index = 0; index < perExchange + 5; index += 1) {
        insert.run(`old-${index}`, `old-${index}`, botId, then, then, then);
      }

      // One live session, and the one this exchange retires.
      const before = perExchange + 5 + 2;
      const step = () => t.mock.timers.tick(retiredBotSessionPauseMs);
      assert.equal((await exchange()).statusCode, 201);
      assert.equal(count(botId), before, "the exchange itself deletes nothing");
      step();
      assert.equal(count(botId), before - retiredBotSessionBatch);
      for (let index = 0; index < retiredBotSessionSteps + 5; index += 1) step();
      assert.equal(count(botId), before - perExchange, "one exchange allows a fixed number of steps");
      assert.equal((await exchange()).statusCode, 201);
      step();
      assert.equal(count(botId), 1);
      assert.equal(count("person"), 1);
    } finally {
      await app.close();
    }
  });

  it("finds an account's live sessions through an index", async () => {
    const app = await createAppWithBot();
    try {
      const plan = app.sqlite
        .prepare("explain query plan update sessions set revoked_at = ? where user_id = ? and revoked_at is null")
        .all("now", "user");
      assert.match(JSON.stringify(plan), /idx_sessions_user_live/);
    } finally {
      await app.close();
    }
  });

  it("retires the credential it replaced, so only one bot session is ever live", async () => {
    const app = await createAppWithBot();
    try {
      const exchange = async () =>
        (
          await app.server.inject({
            method: "POST",
            url: "/api/bot/sessions",
            headers: { authorization: `Bearer ${botToken}` }
          })
        ).json() as { cookieName: string; sessions: Array<{ token: string }> };

      const first = await exchange();
      const second = await exchange();

      const withOldToken = await app.server.inject({
        method: "GET",
        url: "/api/me",
        cookies: { [first.cookieName]: first.sessions[0].token }
      });
      assert.equal(withOldToken.statusCode, 401);
      const withNewToken = await app.server.inject({
        method: "GET",
        url: "/api/me",
        cookies: { [second.cookieName]: second.sessions[0].token }
      });
      assert.equal(withNewToken.statusCode, 200);
    } finally {
      await app.close();
    }
  });
});

/** Gives or removes the seeded Davetçi Role, which holds Create invites. */
async function setRecruiter(app: VoxlyApp, cookies: Record<string, string>, userId: string, give: boolean) {
  const role = one<{ id: string }>(app.sqlite, "select id from roles where server_id = ? and seed = 'recruiter'", [
    defaultServerId
  ])!;
  return app.server.inject({
    method: give ? "PUT" : "DELETE",
    url: `/api/servers/${defaultServerId}/members/${userId}/roles/${role.id}`,
    cookies
  });
}

async function bootstrapOwner(app: VoxlyApp) {
  const response = await app.server.inject({
    method: "POST",
    url: "/api/bootstrap/owner",
    payload: { bootstrapToken: "bootstrap-secret", nickname: "Owner" }
  });

  return {
    user: response.json().user,
    cookies: cookieJar(response)
  };
}

async function acceptInvite(app: VoxlyApp, ownerCookies: Record<string, string>, nickname: string) {
  const inviteResponse = await app.server.inject({
    method: "POST",
    url: "/api/owner/invites",
    cookies: ownerCookies,
    payload: { label: `${nickname} invite` }
  });

  const response = await app.server.inject({
    method: "POST",
    url: "/api/invites/accept",
    payload: { inviteToken: inviteResponse.json().invite.token, nickname }
  });

  return {
    user: response.json().user,
    cookies: cookieJar(response)
  };
}
