import { afkRoomName } from "@voxly/shared";
import { DatabaseSync, type StatementSync } from "node:sqlite";
import { seedMissingServerRoles, splitMoveMembers } from "../roleSeeds.js";

type DbParam = string | number | bigint | Uint8Array | null;

export const defaultServerId = "the-basement";
export const defaultServerName = "The Basement";

export interface VoxlyDatabase {
  sqlite: DatabaseSync;
  save: () => void;
  close: () => void;
}

export async function openDatabase(databasePath: string): Promise<VoxlyDatabase> {
  const sqlite = new DatabaseSync(databasePath);

  migrate(sqlite);
  seedRooms(sqlite);
  seedAfkRooms(sqlite);
  seedMissingServerRoles(sqlite);
  splitMoveMembers(sqlite);
  logPastInviteJoins(sqlite);
  for (const row of all<{ server_id: string; user_id: string }>(
    sqlite,
    "select server_id, user_id from server_members where mention_code is null"
  )) {
    assignMentionCode(sqlite, row.server_id, row.user_id);
  }

  return {
    sqlite,
    save() {},
    close() {
      sqlite.close();
    }
  };
}

export function one<T extends Record<string, unknown>>(sqlite: DatabaseSync, sql: string, params: DbParam[] = []) {
  const rows = all<T>(sqlite, sql, params);
  return rows[0] ?? null;
}

export function all<T extends Record<string, unknown>>(sqlite: DatabaseSync, sql: string, params: DbParam[] = []) {
  return statement(sqlite, sql).all(...params) as T[];
}

export function run(sqlite: DatabaseSync, sql: string, params: DbParam[] = []) {
  statement(sqlite, sql).run(...params);
}

/**
 * Compiled statements, kept per connection and keyed by their SQL text. The
 * same few dozen statements run on every request, and compiling one costs more
 * than running it. SQLite recompiles a cached statement by itself after a
 * schema change, and `all`/`run` always read a statement to the end, so reuse
 * never meets one half-read. The bound is only a backstop: `in (?, ?, …)` lists
 * make one statement per list length, which is still a small, finite set.
 */
const statementCache = new WeakMap<DatabaseSync, Map<string, StatementSync>>();
const maxCachedStatements = 500;

function statement(sqlite: DatabaseSync, sql: string) {
  let cache = statementCache.get(sqlite);
  if (!cache) statementCache.set(sqlite, (cache = new Map()));
  let prepared = cache.get(sql);
  if (!prepared) {
    if (cache.size >= maxCachedStatements) cache.clear();
    prepared = sqlite.prepare(sql);
    cache.set(sql, prepared);
  }
  return prepared;
}

/** Persist once per Membership; retry collisions rather than deriving mutable prefixes. */
export function assignMentionCode(sqlite: DatabaseSync, serverId: string, userId: string) {
  if (
    one<{ mention_code: string | null }>(
      sqlite,
      "select mention_code from server_members where server_id = ? and user_id = ?",
      [serverId, userId]
    )?.mention_code
  )
    return;
  let code: string;
  do {
    code = crypto.randomUUID().replaceAll("-", "").slice(0, 6).toUpperCase();
  } while (
    one(sqlite, "select user_id from server_members where server_id = ? and mention_code = ?", [serverId, code])
  );
  run(
    sqlite,
    "update server_members set mention_code = ? where server_id = ? and user_id = ? and mention_code is null",
    [code, serverId, userId]
  );
}

export function dumpTables(sqlite: DatabaseSync) {
  return {
    servers: all(sqlite, "select * from servers"),
    serverMembers: all(sqlite, "select * from server_members"),
    users: all(sqlite, "select * from users"),
    invites: all(sqlite, "select * from invites"),
    inviteUses: all(sqlite, "select * from invite_uses"),
    sessions: all(sqlite, "select * from sessions"),
    categories: all(sqlite, "select * from categories"),
    rooms: all(sqlite, "select * from rooms"),
    messages: all(sqlite, "select * from messages"),
    ownerClaims: all(sqlite, "select * from owner_claims"),
    accessClaims: all(sqlite, "select * from access_claims"),
    auditEvents: all(sqlite, "select * from audit_events"),
    accountDeletionRequests: all(sqlite, "select * from account_deletion_requests"),
    roles: all(sqlite, "select * from roles"),
    memberRoles: all(sqlite, "select * from member_roles")
  };
}

/**
 * Writes the Audit log line for every Invite join made before joins were
 * logged (ADR-0042), dated when it happened. A join that already has its line
 * is skipped, so this is safe on every start.
 */
function logPastInviteJoins(sqlite: DatabaseSync) {
  sqlite.exec(`
    insert into audit_events (id, actor_user_id, action, target_user_id, server_id, created_at, details)
    select lower(hex(randomblob(16))), invite_uses.user_id, 'invite.used', invites.created_by_user_id,
      invites.server_id, invite_uses.used_at,
      json_object('name', coalesce(invites.label, ''), 'inviteId', invites.id)
    from invite_uses join invites on invites.id = invite_uses.invite_id
    where not exists (
      select 1 from audit_events logged
      where logged.server_id = invites.server_id
        and logged.action = 'invite.used'
        and logged.actor_user_id = invite_uses.user_id
        and json_extract(logged.details, '$.inviteId') = invites.id
    )
  `);
}

function migrate(sqlite: DatabaseSync) {
  const needsLegacyMembershipBackfill =
    one<{ count: number }>(
      sqlite,
      "select count(*) as count from sqlite_master where type = 'table' and name = 'server_members'"
    )?.count === 0;

  sqlite.exec(`
    create table if not exists users (
      id text primary key,
      nickname text not null,
      role text not null check (role in ('owner', 'member')),
      banned_at text
    );

    create table if not exists invites (
      id text primary key,
      token_hash text not null unique,
      label text,
      created_by_user_id text not null,
      used_by_user_id text,
      used_at text,
      expires_at text,
      revoked_at text,
      max_uses integer default 1,
      created_at text not null
    );

    create table if not exists invite_uses (
      invite_id text not null,
      user_id text not null,
      used_at text not null,
      primary key (invite_id, user_id)
    );

    create table if not exists sessions (
      id text primary key,
      token_hash text not null unique,
      user_id text not null,
      created_at text not null,
      expires_at text not null,
      revoked_at text,
      label text,
      last_seen_at text,
      token_issued_at text,
      origin text
    );

    create table if not exists device_links (
      id text primary key,
      token_hash text not null unique,
      user_id text not null,
      created_at text not null,
      expires_at text not null,
      consumed_at text,
      claim_token_hash text,
      claimed_at text,
      claim_label text,
      confirmation text,
      approved_at text,
      refused_at text,
      approved_session_id text
    );

    create table if not exists desktop_launches (
      id text primary key,
      user_id text not null,
      session_id text not null,
      origin text not null,
      expires_at text not null,
      authorization_id text unique,
      cancelled_at text
    );
    create index if not exists desktop_launches_expires on desktop_launches(expires_at);

    -- An Invite handed from a browser to the desktop app (ADR-0036): the
    -- voxly:// link carries only this id, never the Invite token.
    create table if not exists invite_launches (
      id text primary key,
      invite_id text not null,
      created_at text not null,
      expires_at text not null,
      opened_at text,
      joined_at text
    );
    create index if not exists invite_launches_expires on invite_launches(expires_at);

    create table if not exists desktop_authorizations (
      id text primary key,
      secret_hash text not null unique,
      origin text not null,
      label text not null,
      confirmation text not null,
      created_at text not null,
      expires_at text not null,
      approved_user_id text,
      approved_session_id text,
      approved_at text,
      refused_at text,
      cancelled_at text,
      consumed_at text
    );
    create index if not exists desktop_authorizations_expires on desktop_authorizations(expires_at);

    create table if not exists session_tokens (
      token_hash text primary key,
      session_id text not null,
      superseded_at text not null,
      replacement_seen_at text
    );

    create table if not exists recovery_codes (
      id text primary key,
      token_hash text not null unique,
      user_id text not null,
      created_at text not null,
      used_at text,
      replaced_at text
    );

    create table if not exists owner_claims (
      id text primary key,
      token_hash text not null unique,
      user_id text not null,
      created_at text not null,
      expires_at text not null,
      consumed_at text,
      revoked_at text
    );

    create table if not exists categories (
      id text primary key,
      server_id text not null,
      name text not null,
      position integer not null
    );

    create table if not exists rooms (
      id text primary key,
      server_id text,
      name text not null,
      kind text not null check (kind in ('text', 'voice')),
      position integer not null,
      is_afk integer not null default 0,
      category_id text references categories(id) on delete set null
    );

    create table if not exists messages (
      id text primary key,
      room_id text not null,
      user_id text not null,
      body text not null,
      created_at text not null,
      edited_at text,
      suppressed_embed_keys text not null default '[]',
      deleted_at text,
      deleted_by_user_id text,
      reply_to_message_id text
    );

    create table if not exists audit_events (
      id text primary key,
      actor_user_id text,
      action text not null,
      target_user_id text,
      created_at text not null
    );

    create table if not exists servers (
      id text primary key,
      name text not null,
      created_by_user_id text,
      created_at text not null,
      afk_timeout_minutes integer,
      uncategorized_position integer not null default 0
    );

    create table if not exists server_members (
      server_id text not null,
      user_id text not null,
      role text not null check (role in ('owner', 'member')),
      nickname text,
      banned_at text,
      removed_at text,
      moderator_muted integer not null default 0,
      moderator_deafened integer not null default 0,
      can_invite integer not null default 0,
      joined_at text not null,
      primary key (server_id, user_id)
    );

    create table if not exists access_claims (
      id text primary key,
      token_hash text not null unique,
      user_id text not null,
      server_id text not null,
      created_by_user_id text not null,
      created_at text not null,
      expires_at text not null,
      consumed_at text
    );

    create table if not exists account_deletion_requests (
      id text primary key,
      user_id text not null,
      status text not null check (status in ('pending', 'cancelled', 'rejected', 'approved')),
      requested_at text not null,
      resolved_at text,
      resolved_by_user_id text
    );

  `);

  addColumnIfMissing(sqlite, "users", "is_bot", "integer not null default 0");
  addColumnIfMissing(sqlite, "users", "deleted_at", "text");
  addColumnIfMissing(sqlite, "users", "deletion_source", "text");
  addColumnIfMissing(sqlite, "users", "presence_choice", "text not null default 'online'");
  addColumnIfMissing(sqlite, "users", "presence_choice_until", "text");
  addColumnIfMissing(sqlite, "invites", "revoked_at", "text");
  addColumnIfMissing(sqlite, "invites", "label", "text");
  addColumnIfMissing(sqlite, "messages", "edited_at", "text");
  addColumnIfMissing(sqlite, "messages", "suppressed_embed_keys", "text not null default '[]'");
  addColumnIfMissing(sqlite, "messages", "deleted_at", "text");
  addColumnIfMissing(sqlite, "messages", "deleted_by_user_id", "text");
  addColumnIfMissing(sqlite, "messages", "reply_to_message_id", "text");
  addColumnIfMissing(sqlite, "messages", "mentions", "text not null default '[]'");
  addColumnIfMissing(sqlite, "messages", "reaction_version", "integer not null default 0");
  addColumnIfMissing(sqlite, "messages", "pinned_at", "text");
  // Every existing row is an ordinary message; a Welcome notice is 'member_joined'
  // and a Pin notice 'message_pinned'.
  addColumnIfMissing(sqlite, "messages", "kind", "text not null default 'message'");
  addColumnIfMissing(sqlite, "server_members", "mention_code", "text");
  sqlite.exec(`
    create unique index if not exists idx_members_mention_code on server_members(server_id, mention_code) where mention_code is not null;
    create table if not exists message_reactions (
      message_id text not null references messages(id) on delete cascade,
      user_id text not null references users(id) on delete cascade,
      emoji text not null,
      primary key(message_id, user_id, emoji)
    );
  `);
  addColumnIfMissing(sqlite, "rooms", "server_id", "text");
  addColumnIfMissing(sqlite, "rooms", "is_afk", "integer not null default 0");
  addColumnIfMissing(sqlite, "rooms", "category_id", "text references categories(id) on delete set null");
  // Private channels (ADR-0037): every existing channel stays public.
  addColumnIfMissing(sqlite, "rooms", "is_private", "integer not null default 0");
  addColumnIfMissing(sqlite, "rooms", "listed", "integer not null default 0");
  addColumnIfMissing(sqlite, "servers", "afk_timeout_minutes", "integer");
  addColumnIfMissing(sqlite, "servers", "uncategorized_position", "integer not null default 0");
  // Welcome notices are on by default, existing servers included; no room means the top text channel.
  addColumnIfMissing(sqlite, "servers", "welcome_notices", "integer not null default 1");
  addColumnIfMissing(sqlite, "servers", "welcome_room_id", "text");
  addColumnIfMissing(sqlite, "invites", "server_id", "text");
  addColumnIfMissing(sqlite, "device_links", "approved_session_id", "text");
  addColumnIfMissing(sqlite, "invites", "max_uses", "integer default 1");
  addColumnIfMissing(sqlite, "audit_events", "server_id", "text");
  addColumnIfMissing(sqlite, "audit_events", "session_id", "text");
  // What an audit line touched, as JSON: a channel's name, a Role's, a move's
  // destination. Lines written before it have none and read as a bare action.
  addColumnIfMissing(sqlite, "audit_events", "details", "text");
  sqlite.exec("create index if not exists audit_events_server_time on audit_events (server_id, created_at)");
  addColumnIfMissing(sqlite, "access_claims", "revoked_at", "text");
  addColumnIfMissing(sqlite, "server_members", "nickname", "text");
  addColumnIfMissing(sqlite, "server_members", "moderator_muted", "integer not null default 0");
  addColumnIfMissing(sqlite, "server_members", "moderator_deafened", "integer not null default 0");
  addColumnIfMissing(sqlite, "server_members", "can_invite", "integer not null default 0");
  addColumnIfMissing(sqlite, "sessions", "label", "text");
  addColumnIfMissing(sqlite, "sessions", "last_seen_at", "text");
  addColumnIfMissing(sqlite, "sessions", "token_issued_at", "text");
  addColumnIfMissing(sqlite, "sessions", "origin", "text");
  const addedReplacementSeenAt = addColumnIfMissing(sqlite, "session_tokens", "replacement_seen_at", "text");
  addColumnIfMissing(sqlite, "session_tokens", "stale_rejected_at", "text");
  if (addedReplacementSeenAt) {
    // Rows written by an older release already used the strict reuse rule. Keep
    // that posture across an upgrade; only rotations created by the new
    // protocol start unconfirmed.
    run(sqlite, "update session_tokens set replacement_seen_at = superseded_at");
  }

  run(
    sqlite,
    `insert or ignore into invite_uses (invite_id, user_id, used_at)
     select id, used_by_user_id, used_at
     from invites
     where used_by_user_id is not null and used_at is not null`
  );

  sqlite.exec(`
    create table if not exists room_access (
      room_id text not null,
      user_id text not null,
      granted_by_user_id text,
      granted_at text not null,
      primary key (room_id, user_id)
    );
    create index if not exists idx_room_access_user
      on room_access (user_id);
  `);

  // Roles (ADR-0038). Additive: `server_members.can_invite` stays, unread, and
  // `servers.roles_seeded_at` marks a Server whose three Roles were made, so a
  // restart never makes them twice nor gives back a Davetçi someone deleted.
  addColumnIfMissing(sqlite, "servers", "roles_seeded_at", "text");
  // Marks a Server whose Voice moderation Roles were given Move members when
  // the two became separate Permissions (ADR-0041), so it happens once.
  addColumnIfMissing(sqlite, "servers", "move_members_split_at", "text");
  sqlite.exec(`
    create table if not exists roles (
      id text primary key,
      server_id text not null,
      name text,
      kind text check (kind in ('everyone', 'admin')),
      seed text check (seed in ('everyone', 'admin', 'recruiter')),
      color text,
      position integer not null,
      separate integer not null default 0,
      permissions text not null default '[]',
      created_at text not null
    );
    create unique index if not exists idx_roles_server_kind on roles (server_id, kind) where kind is not null;
    create index if not exists idx_roles_server_position on roles (server_id, position);
    create table if not exists member_roles (
      server_id text not null,
      user_id text not null,
      role_id text not null,
      granted_by_user_id text,
      granted_at text not null,
      primary key (role_id, user_id)
    );
    create index if not exists idx_member_roles_member on member_roles (server_id, user_id);
    -- Channel access by Role (ADR-0038), beside room_access's direct entries.
    create table if not exists room_access_roles (
      room_id text not null,
      role_id text not null,
      granted_by_user_id text,
      granted_at text not null,
      primary key (room_id, role_id)
    );
    create index if not exists idx_room_access_roles_role on room_access_roles (role_id);
  `);
  // Whether any member may Mention the Role; off until someone switches it on.
  addColumnIfMissing(sqlite, "roles", "mentionable", "integer not null default 0");

  sqlite.exec(`
    create index if not exists idx_sessions_user_live
      on sessions (user_id) where revoked_at is null;
    create index if not exists idx_server_members_user
      on server_members (user_id, banned_at, removed_at);
    create index if not exists idx_rooms_server_position
      on rooms (server_id, position);
    create index if not exists idx_rooms_category_position
      on rooms (category_id, position);
    create index if not exists idx_categories_server_position
      on categories (server_id, position);
    create index if not exists idx_invites_server_created
      on invites (server_id, created_at desc);
    create index if not exists idx_invite_uses_invite
      on invite_uses (invite_id, used_at);
    create index if not exists idx_messages_room_created
      on messages (room_id, created_at desc);
    create unique index if not exists idx_account_deletion_requests_pending
      on account_deletion_requests (user_id) where status = 'pending';
  `);

  const now = new Date().toISOString();
  const serverCount = one<{ count: number }>(sqlite, "select count(*) as count from servers")?.count ?? 0;
  if (serverCount === 0) {
    run(sqlite, "insert into servers (id, name, created_at) values (?, ?, ?)", [
      defaultServerId,
      defaultServerName,
      now
    ]);
  }

  const hasDefaultServer =
    (one<{ count: number }>(sqlite, "select count(*) as count from servers where id = ?", [defaultServerId])?.count ??
      0) > 0;
  if (hasDefaultServer) {
    run(sqlite, "update rooms set server_id = ? where server_id is null", [defaultServerId]);
    run(sqlite, "update invites set server_id = ? where server_id is null", [defaultServerId]);
    run(sqlite, "update audit_events set server_id = ? where server_id is null", [defaultServerId]);
    if (needsLegacyMembershipBackfill) {
      run(
        sqlite,
        `insert or ignore into server_members (server_id, user_id, role, banned_at, joined_at)
         select ?, id, role, banned_at, ? from users`,
        [defaultServerId, now]
      );
    }
  }
  migrateNotificationState(sqlite);
}

function seedRooms(sqlite: DatabaseSync) {
  const count = one<{ count: number }>(sqlite, "select count(*) as count from rooms")?.count ?? 0;
  if (count > 0) {
    return;
  }

  run(sqlite, "insert into rooms (id, server_id, name, kind, position) values (?, ?, ?, ?, ?)", [
    "general",
    defaultServerId,
    "general",
    "text",
    10
  ]);
  run(sqlite, "insert into rooms (id, server_id, name, kind, position) values (?, ?, ?, ?, ?)", [
    "lobby",
    defaultServerId,
    "Lobby",
    "voice",
    20
  ]);
}

/**
 * Every server gets an AFK room, existing ones included — a deployment that
 * upgrades into this feature would otherwise have nowhere to park idle members
 * until each owner created a room by hand.
 *
 * Servers that already have one are skipped, so this is safe to re-run and an
 * owner who deletes theirs is not given it back on the next restart.
 */
function seedAfkRooms(sqlite: DatabaseSync) {
  const servers = all<{ id: string }>(
    sqlite,
    `select servers.id as id from servers
     where not exists (
       select 1 from rooms
       where rooms.server_id = servers.id and rooms.is_afk = 1
     )`
  );
  for (const server of servers) {
    const position =
      one<{ position: number | null }>(sqlite, "select max(position) as position from rooms where server_id = ?", [
        server.id
      ])?.position ?? 0;
    run(sqlite, "insert into rooms (id, server_id, name, kind, position, is_afk) values (?, ?, ?, ?, ?, 1)", [
      `afk-${server.id}`,
      server.id,
      afkRoomName,
      "voice",
      position + 10
    ]);
  }
}

function addColumnIfMissing(sqlite: DatabaseSync, table: string, column: string, definition: string) {
  const columns = all<{ name: string }>(sqlite, `pragma table_info(${table})`);
  if (!columns.some((item) => item.name === column)) {
    sqlite.exec(`alter table ${table} add column ${column} ${definition}`);
    return true;
  }
  return false;
}

/** Backfill once, in the same transaction as introducing the read cursors. */
function migrateNotificationState(sqlite: DatabaseSync) {
  sqlite.exec("BEGIN IMMEDIATE");
  try {
    const introduced = addColumnIfMissing(sqlite, "messages", "sequence", "integer not null default 0");
    addColumnIfMissing(sqlite, "rooms", "message_sequence", "integer not null default 0");
    addColumnIfMissing(sqlite, "server_members", "message_notifications_muted", "integer not null default 0");
    addColumnIfMissing(sqlite, "server_members", "message_notifications_mute_until", "text");
    addColumnIfMissing(sqlite, "server_members", "message_notification_level", "text not null default 'all'");
    // A member's own setting for one channel: a level (null follows the Server) and a mute.
    sqlite.exec(`create table if not exists room_notification_settings (
      user_id text not null, room_id text not null, level text, muted integer not null default 0, mute_until text,
      primary key (user_id, room_id)
    );`);
    sqlite.exec(`create table if not exists room_read_cursors (
      user_id text not null, room_id text not null, last_read_sequence integer not null default 0,
      primary key (user_id, room_id)
    );`);
    if (introduced) {
      sqlite.exec(`with ordered as (
        select id, row_number() over (partition by room_id order by created_at, rowid) as sequence from messages
      ) update messages set sequence = (select sequence from ordered where ordered.id = messages.id);
      update rooms set message_sequence = coalesce((select max(sequence) from messages where room_id = rooms.id), 0);
      insert into room_read_cursors (user_id, room_id, last_read_sequence)
      select server_members.user_id, rooms.id, rooms.message_sequence from rooms
      join server_members on server_members.server_id = rooms.server_id where rooms.kind = 'text';`);
    }
    sqlite.exec(`create unique index if not exists idx_messages_room_sequence on messages(room_id, sequence) where sequence > 0;
      create index if not exists idx_room_read_cursors_room on room_read_cursors(room_id); COMMIT;`);
  } catch (error) {
    sqlite.exec("ROLLBACK");
    throw error;
  }
}
