/**
 * Invites and access links: the two ways a person arrives at a server without
 * already having a session for it, and everything that decides whether a link
 * still admits anyone.
 *
 * They are one module because they are one flow with two credentials. An invite
 * is a bearer token an owner or a delegated inviter mints for whoever they hand
 * it to; an access link is a bearer token an owner mints for one member they
 * name. Both are stored only as hashes, both expire, both are revocable, and
 * both end in the same place: a membership activated and a session set. The
 * rules that keep them safe — a generic answer for every invalid link, capacity
 * counted and consumed inside the transaction that activates the membership —
 * would have to be restated in two modules if they were split.
 *
 * `POST /api/setup/owner/claim` is a different credential despite the name: it
 * is owner recovery, and `auth/ownerClaims.ts` owns it. Nothing here touches it.
 *
 * The `/api/owner/invites` routes live here rather than with the rest of the
 * owner panel because they are these same three operations with `defaultServerId`
 * substituted for a path parameter. Keeping them apart would give the capacity
 * ceiling and the active/inactive distinction two call sites in two modules, and
 * a change to either would have to be made in a file its author was not reading.
 *
 * This module registers its own routes; `app.ts` composes it and hands it a
 * `RouteContext`. See
 * `docs/adr/0013-route-modules-register-their-own-routes.md`.
 */

import type { DatabaseSync } from "node:sqlite";
import type { InviteLaunchState, InvitePreview } from "@voxly/shared";
import { z } from "zod";
import { audit } from "./audit.js";
import {
  authenticateHttp,
  clearSessionCookie,
  createSession,
  requireOwner,
  requireUser,
  setSessionCookie
} from "./auth/sessions.js";
import { createOpaqueToken, hashToken } from "./auth/tokens.js";
import { rejectBotTarget } from "./bots.js";
import { all, defaultServerId, one, run, type VoxlyDatabase } from "./db/database.js";
import {
  activateServerMembership,
  hasPermission,
  requireServerPermission,
  serverHeadcount,
  serverMembership,
  visiblyOnlineUserIds
} from "./members.js";
import { publishWelcomeNotice, writeWelcomeNotice } from "./messages.js";
import { createUser, nicknameSchema, publicUser, type UserRow } from "./users.js";
import { verifyTurnstile } from "./turnstile.js";
import {
  authenticatedWriteLimit,
  requireOwnedServer,
  requirePermittedServer,
  serverIdParam,
  unauthenticatedWriteLimit,
  userIdParam,
  type RouteContext
} from "./http.js";

/**
 * Resource ceilings.
 *
 * Voxly targets small private groups, so these are deliberately far above any
 * legitimate use and exist only to stop unbounded growth on a single-file SQLite
 * database. Tune them freely — nothing else depends on the exact values.
 */
const defaultInviteExpiryMinutes = 10080; // 7 days, when the caller omits an expiry
// Comfortably above the 56-entry preset matrix an owner can legitimately create
// (see the invite-preset test), while still bounding growth.
const maxActiveInvitesPerCreator = 200;

/**
 * What an owner may ask for when minting a link.
 *
 * Expiry and capacity are independent nullable limits, and each accepts only
 * its fixed list of values — an arbitrary number is not a compatibility
 * shortcut (`AGENTS.md`, Authentication and Sensitive Tokens).
 */
export const inviteBodySchema = z
  .object({
    label: z.string().trim().min(1).max(80),
    expiresInMinutes: z
      .union([
        z.literal(30),
        z.literal(60),
        z.literal(360),
        z.literal(720),
        z.literal(1440),
        z.literal(10080),
        z.literal(43200),
        z.null()
      ])
      .optional(),
    maxUses: z
      .union([z.literal(1), z.literal(5), z.literal(10), z.literal(25), z.literal(50), z.literal(100), z.null()])
      .optional()
  })
  .strict();

/** Access links are short-lived by design: a named member's way back in, not a standing credential. */
const accessLinkLifetimeMinutes = 15;

/**
 * An Invite is named either by its token or, after a browser handed it to the
 * desktop app, by that hand-off's public id (ADR-0036). Exactly one of the two.
 */
const inviteReferenceSchema = {
  inviteToken: z.string().min(24).optional(),
  inviteLaunchId: z.string().uuid().optional()
};
type InviteReference = { inviteToken?: string; inviteLaunchId?: string };

function hasOneReference(body: InviteReference) {
  return (body.inviteToken === undefined) !== (body.inviteLaunchId === undefined);
}

/** A hand-off is good for ten minutes and joins once; then it names nothing. */
const inviteLaunchLifetimeMs = 10 * 60_000;

/** The invite a reference names, or null. A spent or stale hand-off names nothing. */
function referencedInviteId(sqlite: DatabaseSync, reference: InviteReference, now = new Date().toISOString()) {
  if (reference.inviteToken !== undefined) {
    return (
      one<{ id: string }>(sqlite, "select id from invites where token_hash = ?", [hashToken(reference.inviteToken)])
        ?.id ?? null
    );
  }
  return (
    one<{ invite_id: string }>(
      sqlite,
      "select invite_id from invite_launches where id = ? and expires_at > ? and joined_at is null",
      [reference.inviteLaunchId ?? "", now]
    )?.invite_id ?? null
  );
}

export function registerInviteRoutes(context: RouteContext) {
  const { fastify, database, io, realtime, secureCookies, turnstile } = context;

  // Reading the list is when stale unused invites go (ADR-0034).
  function listInvites(serverId: string) {
    if (deleteUnusedPastInvites(database.sqlite, serverId) > 0) database.save();
    return serverInvites(database.sqlite, serverId);
  }

  fastify.post("/api/invites/accept", { config: unauthenticatedWriteLimit }, async (request, reply) => {
    const body = z
      .object({
        ...inviteReferenceSchema,
        nickname: nicknameSchema.optional(),
        turnstileToken: z.string().optional()
      })
      .parse(request.body);
    if (!hasOneReference(body)) return reply.code(400).send({ error: "invalid_request" });

    const authentication = authenticateHttp(database, request, reply, secureCookies);
    if (!authentication.ok && authentication.error === "session_reused") {
      return reply.code(401).send({ error: authentication.error });
    }
    const existingUser = authentication.ok ? authentication.user : null;

    if (!existingUser && turnstile?.enabled) {
      const ok = await verifyTurnstile(turnstile.secretKey, body.turnstileToken, turnstile.expectedHostname);
      if (!ok) {
        return reply.code(403).send({ error: "turnstile_failed" });
      }
    }

    if (!existingUser && !body.nickname) {
      return reply.code(400).send({ error: "nickname_required" });
    }

    let user: { id: string; nickname: string; role: "owner" | "member"; bannedAt: string | null };
    let serverId: string;
    let welcome: ReturnType<typeof writeWelcomeNotice>;
    database.sqlite.exec("begin immediate");
    try {
      const invite = one<{
        id: string;
        server_id: string;
        label: string;
        created_by_user_id: string;
        max_uses: number | null;
        expires_at: string | null;
        revoked_at: string | null;
      }>(
        database.sqlite,
        `select id, server_id, coalesce(label, '') as label, created_by_user_id, max_uses, expires_at, revoked_at
         from invites where id = ?`,
        [referencedInviteId(database.sqlite, body) ?? ""]
      );
      if (!invite || invite.revoked_at || isExpired(invite.expires_at)) {
        database.sqlite.exec("rollback");
        return reply.code(404).send({ error: "invite_invalid" });
      }

      const member = existingUser ? serverMembership(database.sqlite, invite.server_id, existingUser.id) : null;
      const priorUse = existingUser
        ? one<{ used_at: string }>(
            database.sqlite,
            "select used_at from invite_uses where invite_id = ? and user_id = ?",
            [invite.id, existingUser.id]
          )
        : null;
      if (member?.banned_at) {
        database.sqlite.exec("rollback");
        return reply.code(403).send({ error: "server_banned" });
      }
      if (member && !member.removed_at && priorUse) {
        database.sqlite.exec("rollback");
        return reply.code(409).send({ error: "already_server_member", serverId: invite.server_id });
      }
      if (priorUse) {
        database.sqlite.exec("rollback");
        return reply.code(404).send({ error: "invite_invalid" });
      }

      const usedCount = inviteUseCount(database.sqlite, invite.id);
      if (invite.max_uses !== null && usedCount >= invite.max_uses) {
        database.sqlite.exec("rollback");
        return reply.code(404).send({ error: "invite_invalid" });
      }
      if (member && !member.removed_at) {
        database.sqlite.exec("rollback");
        return reply.code(409).send({ error: "already_server_member", serverId: invite.server_id });
      }

      user = existingUser ?? createUser(database, body.nickname as string, "member");
      const now = new Date().toISOString();
      activateServerMembership(database, invite.server_id, user.id, "member", now);
      run(database.sqlite, "insert into invite_uses (invite_id, user_id, used_at) values (?, ?, ?)", [
        invite.id,
        user.id,
        now
      ]);
      run(
        database.sqlite,
        `update invites
         set used_by_user_id = coalesce(used_by_user_id, ?), used_at = coalesce(used_at, ?)
         where id = ?`,
        [user.id, now, invite.id]
      );
      serverId = invite.server_id;
      audit(database, user.id, "invite.used", invite.created_by_user_id, serverId, null, {
        name: invite.label,
        inviteId: invite.id
      });
      // A rejoin after a kick is a new arrival and is welcomed again. The Music
      // bot never joins through an invite, so it never is.
      welcome = writeWelcomeNotice(database.sqlite, serverId, user.id, now);
      // A hand-off joins once; the same transaction spends it.
      if (body.inviteLaunchId !== undefined) {
        run(database.sqlite, "update invite_launches set joined_at = ? where id = ?", [now, body.inviteLaunchId]);
      }
      database.sqlite.exec("commit");
    } catch (cause) {
      database.sqlite.exec("rollback");
      throw cause;
    }
    if (!user) throw new Error("invite acceptance completed without a user");
    database.save();
    await realtime.grantServerAccess(serverId, user.id);
    // Presence only covers who is connected, and a newcomer usually is not yet.
    // Without this, everyone already here lists them nowhere — not even as
    // offline — until they reload.
    io.to(`server:${serverId}`).emit("server:directoryChanged", { serverId });
    if (welcome) publishWelcomeNotice(io, welcome);
    // No Recovery code is minted here.
    //
    // Joining is not the moment to hand somebody a secret to look after: they
    // came to talk to their friends, they will click past it, and a code nobody
    // saved is worse than none because it looks like a safety net. The owner can
    // still issue a fresh invite for anybody who loses everything, so the
    // account is not stranded — and a member who wants the code can make one
    // from settings, where it is offered plainly.
    if (!existingUser) {
      const token = createSession(database, user.id, request.headers["user-agent"]);
      clearSessionCookie(reply, request.cookies);
      setSessionCookie(reply, token, secureCookies);
    }

    return reply.code(existingUser ? 200 : 201).send({ user: publicUser(user), serverId });
  });

  fastify.post("/api/invites/preview", { config: unauthenticatedWriteLimit }, async (request, reply) => {
    const body = z.object(inviteReferenceSchema).parse(request.body);
    if (!hasOneReference(body)) return reply.code(400).send({ error: "invalid_request" });
    // Joined to the server row rather than a name stored on the invite, so a
    // link minted before a rename still shows what the server is called now.
    const invite = one<{
      server_id: string;
      server_name: string;
      invite_id: string;
      max_uses: number | null;
      expires_at: string | null;
      revoked_at: string | null;
    }>(
      database.sqlite,
      `select servers.id as server_id, servers.name as server_name, invites.id as invite_id, invites.max_uses,
        invites.expires_at, invites.revoked_at
       from invites
       join servers on servers.id = invites.server_id
       where invites.id = ?`,
      [referencedInviteId(database.sqlite, body) ?? ""]
    );
    const usedCount = invite ? inviteUseCount(database.sqlite, invite.invite_id) : 0;
    if (
      !invite ||
      invite.revoked_at ||
      isExpired(invite.expires_at) ||
      (invite.max_uses !== null && usedCount >= invite.max_uses)
    ) {
      return reply.code(404).send({ error: "invite_invalid" });
    }
    // Counted only once the invite is known to be good: the holder of a valid
    // link was handed it on purpose, and an invalid one learns nothing (ADR-0036).
    const preview: InvitePreview = {
      serverName: invite.server_name,
      expiresAt: invite.expires_at,
      remainingUses: invite.max_uses === null ? null : invite.max_uses - usedCount,
      ...serverHeadcount(
        database.sqlite,
        invite.server_id,
        visiblyOnlineUserIds(database.sqlite, io.sockets.sockets.values())
      )
    };
    // The desktop app reading a hand-off is what tells the browser it opened.
    if (body.inviteLaunchId !== undefined) {
      run(database.sqlite, "update invite_launches set opened_at = coalesce(opened_at, ?) where id = ?", [
        new Date().toISOString(),
        body.inviteLaunchId
      ]);
      database.save();
    }
    return preview;
  });

  /**
   * A browser hands a valid Invite to the desktop app (ADR-0036). The app is
   * opened with `voxly://open?origin=…&launch=<id>`, so this id — never the
   * token — is all that leaves the browser, and the app joins as the Account it
   * already holds. Anyone holding the Invite could join with it anyway, so the
   * hand-off grants nothing the token did not.
   */
  fastify.post("/api/invite-launches", { config: unauthenticatedWriteLimit }, async (request, reply) => {
    const { inviteToken } = z.object({ inviteToken: z.string().min(24) }).parse(request.body);
    const inviteId = referencedInviteId(database.sqlite, { inviteToken });
    const invite = inviteId
      ? one<{ max_uses: number | null; expires_at: string | null; revoked_at: string | null }>(
          database.sqlite,
          "select max_uses, expires_at, revoked_at from invites where id = ?",
          [inviteId]
        )
      : null;
    if (
      !inviteId ||
      !invite ||
      invite.revoked_at ||
      isExpired(invite.expires_at) ||
      (invite.max_uses !== null && inviteUseCount(database.sqlite, inviteId) >= invite.max_uses)
    ) {
      return reply.code(404).send({ error: "invite_invalid" });
    }
    const now = Date.now();
    const id = crypto.randomUUID();
    run(database.sqlite, "delete from invite_launches where expires_at < ?", [
      new Date(now - 60 * 60_000).toISOString()
    ]);
    run(database.sqlite, "insert into invite_launches (id, invite_id, created_at, expires_at) values (?, ?, ?, ?)", [
      id,
      inviteId,
      new Date(now).toISOString(),
      new Date(now + inviteLaunchLifetimeMs).toISOString()
    ]);
    database.save();
    return reply.code(201).send({ id });
  });

  /**
   * Whether the desktop app picked a hand-off up. The browser polls this, so it
   * knows rather than guesses that the app opened. An id that is not a live
   * hand-off — a sign-in launch included — gets one generic answer.
   */
  fastify.get("/api/invite-launches/:launchId", async (request, reply) => {
    const { launchId } = z.object({ launchId: z.string().uuid() }).parse(request.params);
    const launch = one<{ opened_at: string | null; joined_at: string | null }>(
      database.sqlite,
      "select opened_at, joined_at from invite_launches where id = ? and expires_at > ?",
      [launchId, new Date().toISOString()]
    );
    if (!launch) return reply.code(404).send({ error: "invite_launch_invalid" });
    return {
      status: launch.joined_at ? "joined" : launch.opened_at ? "opened" : "waiting"
    } satisfies InviteLaunchState;
  });

  fastify.post("/api/servers/:serverId/invites", { config: authenticatedWriteLimit }, async (request, reply) => {
    // Spelled out rather than using a shared preamble: invite creation asks for
    // the Create invites Permission (ADR-0038), not membership or ownership.
    const user = requireUser(database, request, reply, secureCookies);
    if (!user) return;
    const { serverId } = z.object({ serverId: serverIdParam }).parse(request.params);
    const membership = requireServerPermission(database, serverId, user.id, "createInvites", reply);
    if (!membership) return;
    const body = inviteBodySchema.parse(request.body ?? {});
    // A never-expiring link is a standing credential. Create invites lets a
    // member add people; a permanent one takes Manage invites as well.
    if (body.expiresInMinutes === null && !hasPermission(database.sqlite, serverId, user.id, "manageInvites")) {
      return reply.code(403).send({ error: "invite_expiry_required" });
    }
    if (activeInviteCount(database.sqlite, serverId, user.id) >= maxActiveInvitesPerCreator) {
      return reply.code(409).send({ error: "invite_limit_reached" });
    }
    const invite = createInviteForServer(database, serverId, user.id, body);
    audit(database, user.id, "invite.created", null, serverId, null, {
      name: invite.label,
      inviteId: invite.id,
      maxUses: invite.maxUses,
      expiresAt: invite.expiresAt
    });
    database.save();
    return reply.code(201).send({ invite });
  });

  fastify.get("/api/servers/:serverId/invites", async (request, reply) => {
    const scope = requirePermittedServer(context, request, reply, "manageInvites");
    if (!scope) return;
    // The links that still admit someone, and who made each (ADR-0042). Who
    // joined with one is the Audit log's to say, so it is not sent here.
    return {
      invites: listInvites(scope.serverId)
        .filter((invite) => invite.inactiveSince === null)
        .map(({ id, label, createdBy, createdAt, expiresAt, maxUses, usedCount }) => ({
          id,
          label,
          createdBy,
          createdAt,
          expiresAt,
          maxUses,
          usedCount
        }))
    };
  });

  fastify.post("/api/servers/:serverId/invites/:inviteId/revoke", async (request, reply) => {
    const scope = requirePermittedServer(context, request, reply, "manageInvites", { inviteId: z.string().uuid() });
    if (!scope) return;
    const { user: actor, serverId, inviteId } = scope;
    const result = revokeServerInvite(database, serverId, inviteId, actor.id);
    if (result === "not_found") return reply.code(404).send({ error: "invite_not_found" });
    if (result === "inactive") return reply.code(409).send({ error: "invite_not_active" });
    return reply.code(204).send();
  });

  fastify.post("/api/servers/:serverId/members/:userId/access-links", async (request, reply) => {
    const scope = requireOwnedServer(context, request, reply, { userId: userIdParam });
    if (!scope) return;
    const { owner, serverId, userId } = scope;
    const member = serverMembership(database.sqlite, serverId, userId);
    if (!member || member.removed_at || member.banned_at) return reply.code(404).send({ error: "member_not_found" });
    if (rejectBotTarget(database, userId, reply)) return;
    const token = createOpaqueToken();
    const now = new Date();
    const nowIso = now.toISOString();
    const expiresAt = new Date(now.getTime() + accessLinkLifetimeMinutes * 60 * 1000).toISOString();
    // At most one active link per server/member pair: minting a replacement
    // retires whatever the owner handed out before, so an older message cannot
    // still let someone in. Consumed and revoked rows stay for the audit trail.
    run(
      database.sqlite,
      `update access_claims
       set revoked_at = ?
       where server_id = ?
         and user_id = ?
         and consumed_at is null
         and revoked_at is null
         and expires_at > ?`,
      [nowIso, serverId, userId, nowIso]
    );
    run(
      database.sqlite,
      "insert into access_claims (id, token_hash, user_id, server_id, created_by_user_id, created_at, expires_at) values (?, ?, ?, ?, ?, ?, ?)",
      [crypto.randomUUID(), hashToken(token), userId, serverId, owner.id, nowIso, expiresAt]
    );
    audit(database, owner.id, "access_link.created", userId, serverId);
    database.save();
    return reply.code(201).send({ token, expiresAt });
  });

  fastify.post("/api/access/claim", { config: unauthenticatedWriteLimit }, async (request, reply) => {
    const { token } = z.object({ token: z.string().min(24) }).parse(request.body);
    const claim = one<{
      id: string;
      user_id: string;
      server_id: string;
      expires_at: string;
      consumed_at: string | null;
      revoked_at: string | null;
    }>(
      database.sqlite,
      "select id, user_id, server_id, expires_at, consumed_at, revoked_at from access_claims where token_hash = ?",
      [hashToken(token)]
    );
    // Unknown, expired, consumed, revoked and orphaned all answer the same way;
    // which one it was is not the caller's to learn.
    if (!claim || claim.consumed_at || claim.revoked_at || isExpired(claim.expires_at))
      return reply.code(404).send({ error: "access_claim_invalid" });
    const user = one<UserRow>(database.sqlite, "select id, nickname, role, banned_at from users where id = ?", [
      claim.user_id
    ]);
    if (!user) return reply.code(404).send({ error: "access_claim_invalid" });
    run(database.sqlite, "update access_claims set consumed_at = ? where id = ?", [new Date().toISOString(), claim.id]);
    audit(database, user.id, "access_link.consumed", user.id);
    const sessionToken = createSession(database, user.id, request.headers["user-agent"]);
    clearSessionCookie(reply, request.cookies);
    setSessionCookie(reply, sessionToken, secureCookies);
    return reply.code(201).send({
      user: publicUser({ ...user, bannedAt: user.banned_at }),
      serverId: claim.server_id
    });
  });

  fastify.post("/api/owner/invites", { config: authenticatedWriteLimit }, async (request, reply) => {
    const owner = requireOwner(database, request, reply, secureCookies);
    if (!owner) {
      return;
    }
    if (activeInviteCount(database.sqlite, defaultServerId, owner.id) >= maxActiveInvitesPerCreator) {
      return reply.code(409).send({ error: "invite_limit_reached" });
    }
    const invite = createInviteForServer(
      database,
      defaultServerId,
      owner.id,
      inviteBodySchema.parse(request.body ?? {})
    );
    audit(database, owner.id, "invite.created", null, defaultServerId, null, {
      name: invite.label,
      inviteId: invite.id,
      maxUses: invite.maxUses,
      expiresAt: invite.expiresAt
    });
    database.save();
    return reply.code(201).send({ invite });
  });

  fastify.get("/api/owner/invites", async (request, reply) => {
    const owner = requireOwner(database, request, reply, secureCookies);
    if (!owner) {
      return;
    }

    return {
      invites: listInvites(defaultServerId)
    };
  });

  fastify.post("/api/owner/invites/:inviteId/revoke", async (request, reply) => {
    const owner = requireOwner(database, request, reply, secureCookies);
    if (!owner) {
      return;
    }
    const { inviteId } = z.object({ inviteId: z.string().uuid() }).parse(request.params);
    const result = revokeServerInvite(database, defaultServerId, inviteId, owner.id);
    if (result === "not_found") return reply.code(404).send({ error: "invite_not_found" });
    if (result === "inactive") return reply.code(409).send({ error: "invite_not_active" });
    return reply.code(204).send();
  });
}

export function createInviteForServer(
  database: VoxlyDatabase,
  serverId: string,
  createdByUserId: string,
  body: z.infer<typeof inviteBodySchema>
) {
  const token = createOpaqueToken();
  const id = crypto.randomUUID();
  const now = new Date();
  // An omitted expiry used to mean "never", which made every such link a
  // permanent account-creation credential — the opposite of how `maxUses`
  // defaults. Omission now means the bounded default; only an explicit `null`
  // from an owner produces a link that never expires.
  const expiresInMinutes = body.expiresInMinutes === undefined ? defaultInviteExpiryMinutes : body.expiresInMinutes;
  const expiresAt =
    expiresInMinutes === null ? null : new Date(now.getTime() + expiresInMinutes * 60 * 1000).toISOString();
  const maxUses = body.maxUses === undefined ? 1 : body.maxUses;
  run(
    database.sqlite,
    `insert into invites
      (id, server_id, token_hash, label, created_by_user_id, expires_at, max_uses, created_at)
     values (?, ?, ?, ?, ?, ?, ?, ?)`,
    [id, serverId, hashToken(token), body.label, createdByUserId, expiresAt, maxUses, now.toISOString()]
  );
  return { id, token, label: body.label, expiresAt, maxUses, usedCount: 0, serverId };
}

/**
 * A past invite nobody joined through records nothing, so it is deleted this
 * long after it stopped being active; one anybody joined through is the Invite
 * trail and is kept while its Server exists (ADR-0034).
 */
export const unusedPastInviteRetentionDays = 30;
const retentionMs = unusedPastInviteRetentionDays * 24 * 60 * 60 * 1000;

/** A person in the Invite trail, as the owners of one Server see them there. */
export type InviteTrailPerson = {
  userId: string;
  /** Null for a Deleted account: its former nickname is never shown (ADR-0017). */
  nickname: string | null;
  mentionCode: string | null;
  /** Kicked, banned and deleted stay distinct; no self-leave exists to add a fourth. */
  state: "active" | "kicked" | "banned" | "deleted";
};

type TrailPersonRow = {
  userId: string;
  deletedAt: string | null;
  nickname: string | null;
  mentionCode: string | null;
  bannedAt: string | null;
  removedAt: string | null;
  hasMembership: number;
};

// Expects `users` and `server_members` joined on the trail's Server.
const trailPersonColumns = `users.id as userId, users.deleted_at as deletedAt,
  case when users.deleted_at is null then coalesce(server_members.nickname, users.nickname) end as nickname,
  case when users.deleted_at is null then server_members.mention_code end as mentionCode,
  server_members.banned_at as bannedAt, server_members.removed_at as removedAt,
  server_members.user_id is not null as hasMembership`;

function trailPerson(row: TrailPersonRow): InviteTrailPerson {
  const deleted = Boolean(row.deletedAt);
  return {
    userId: row.userId,
    nickname: deleted ? null : row.nickname,
    mentionCode: deleted ? null : row.mentionCode,
    state: deleted ? "deleted" : row.bannedAt ? "banned" : row.removedAt || !row.hasMembership ? "kicked" : "active"
  };
}

function trailPersonById(sqlite: DatabaseSync, serverId: string, userId: string): InviteTrailPerson {
  const row = one<TrailPersonRow>(
    sqlite,
    `select ${trailPersonColumns}
     from users left join server_members on server_members.user_id = users.id and server_members.server_id = ?
     where users.id = ?`,
    [serverId, userId]
  );
  // An id that resolves to no account can name nobody, so it reads as deleted.
  return row ? trailPerson(row) : { userId, nickname: null, mentionCode: null, state: "deleted" };
}

/** When an invite stopped admitting anyone, or null while it still does. */
function inactiveSince(
  invite: { revokedAt: string | null; expiresAt: string | null; maxUses: number | null; usedCount: number },
  lastUsedAt: string | null,
  now: number
) {
  const ends = [
    invite.revokedAt,
    invite.expiresAt && Date.parse(invite.expiresAt) <= now ? invite.expiresAt : null,
    invite.maxUses !== null && invite.usedCount >= invite.maxUses ? lastUsedAt : null
  ].filter((value): value is string => value !== null);
  return ends.length ? ends.reduce((first, value) => (Date.parse(value) < Date.parse(first) ? value : first)) : null;
}

/**
 * Deletes a Server's past invites that nobody ever joined through, once they
 * have been inactive for the retention period. Runs when the list is read, so
 * no scheduled job exists to keep it honest. Returns how many it deleted.
 */
export function deleteUnusedPastInvites(sqlite: DatabaseSync, serverId: string, now = Date.now()) {
  const cutoff = new Date(now - retentionMs).toISOString();
  const result = sqlite
    .prepare(
      `delete from invites
       where server_id = ?
         and not exists (select 1 from invite_uses where invite_uses.invite_id = invites.id)
         and min(coalesce(revoked_at, expires_at), coalesce(expires_at, revoked_at)) <= ?`
    )
    .run(serverId, cutoff);
  return Number(result.changes);
}

export function serverInvites(sqlite: DatabaseSync, serverId: string, now = Date.now()) {
  const rows = all<{
    id: string;
    serverId: string;
    label: string;
    createdByUserId: string;
    usedByUserId: string | null;
    usedAt: string | null;
    expiresAt: string | null;
    revokedAt: string | null;
    maxUses: number | null;
    usedCount: number;
    createdAt: string;
  }>(
    sqlite,
    `select invites.id, invites.server_id as serverId, coalesce(invites.label, '') as label,
      invites.created_by_user_id as createdByUserId,
      invites.used_by_user_id as usedByUserId, invites.used_at as usedAt,
      invites.expires_at as expiresAt, invites.revoked_at as revokedAt,
      invites.max_uses as maxUses, count(invite_uses.user_id) as usedCount,
      invites.created_at as createdAt
     from invites
     left join invite_uses on invite_uses.invite_id = invites.id
     where invites.server_id = ?
     group by invites.id
     order by invites.created_at desc`,
    [serverId]
  );
  const uses = new Map<string, Array<InviteTrailPerson & { joinedAt: string }>>();
  for (const use of all<TrailPersonRow & { inviteId: string; joinedAt: string }>(
    sqlite,
    `select invite_uses.invite_id as inviteId, invite_uses.used_at as joinedAt, ${trailPersonColumns}
     from invite_uses
     join invites on invites.id = invite_uses.invite_id
     join users on users.id = invite_uses.user_id
     left join server_members on server_members.user_id = users.id and server_members.server_id = invites.server_id
     where invites.server_id = ?
     order by invite_uses.used_at desc`,
    [serverId]
  )) {
    const list = uses.get(use.inviteId) ?? [];
    list.push({ ...trailPerson(use), joinedAt: use.joinedAt });
    uses.set(use.inviteId, list);
  }
  const creators = new Map<string, InviteTrailPerson>();
  return rows.map((row) => {
    const trail = uses.get(row.id) ?? [];
    let createdBy = creators.get(row.createdByUserId);
    if (!createdBy) {
      createdBy = trailPersonById(sqlite, serverId, row.createdByUserId);
      creators.set(row.createdByUserId, createdBy);
    }
    return { ...row, createdBy, uses: trail, inactiveSince: inactiveSince(row, trail[0]?.joinedAt ?? null, now) };
  });
}

/**
 * How one Account is connected through Invites across every Server: the
 * Invite each Membership joined through, and the people its own Invites
 * brought in. The Installation owner's view alone (ADR-0034).
 */
export function accountInviteTrail(sqlite: DatabaseSync, userId: string) {
  const joined = new Map<string, { inviteId: string; label: string; joinedAt: string; inviter: InviteTrailPerson }>();
  for (const use of all<{ serverId: string; inviteId: string; label: string; joinedAt: string; createdBy: string }>(
    sqlite,
    `select invites.server_id as serverId, invites.id as inviteId, coalesce(invites.label, '') as label,
      invite_uses.used_at as joinedAt, invites.created_by_user_id as createdBy
     from invite_uses join invites on invites.id = invite_uses.invite_id
     where invite_uses.user_id = ?
     order by invite_uses.used_at desc`,
    [userId]
  )) {
    // The newest use is the one that let them in as they are now.
    if (joined.has(use.serverId)) continue;
    joined.set(use.serverId, {
      inviteId: use.inviteId,
      label: use.label,
      joinedAt: use.joinedAt,
      inviter: trailPersonById(sqlite, use.serverId, use.createdBy)
    });
  }
  const invited: Array<{
    serverId: string;
    serverName: string;
    people: Array<InviteTrailPerson & { joinedAt: string; inviteId: string; inviteLabel: string }>;
  }> = [];
  for (const use of all<
    TrailPersonRow & { serverId: string; serverName: string; inviteId: string; inviteLabel: string; joinedAt: string }
  >(
    sqlite,
    `select servers.id as serverId, servers.name as serverName, invites.id as inviteId,
      coalesce(invites.label, '') as inviteLabel, invite_uses.used_at as joinedAt, ${trailPersonColumns}
     from invites
     join servers on servers.id = invites.server_id
     join invite_uses on invite_uses.invite_id = invites.id
     join users on users.id = invite_uses.user_id
     left join server_members on server_members.user_id = users.id and server_members.server_id = invites.server_id
     where invites.created_by_user_id = ?
     order by servers.name asc, servers.id asc, invite_uses.used_at desc`,
    [userId]
  )) {
    let group = invited.at(-1);
    if (group?.serverId !== use.serverId) {
      group = { serverId: use.serverId, serverName: use.serverName, people: [] };
      invited.push(group);
    }
    group.people.push({
      ...trailPerson(use),
      joinedAt: use.joinedAt,
      inviteId: use.inviteId,
      inviteLabel: use.inviteLabel
    });
  }
  return { joined, invited };
}

function revokeServerInvite(database: VoxlyDatabase, serverId: string, inviteId: string, actorId: string) {
  const invite = one<{
    id: string;
    label: string;
    max_uses: number | null;
    expires_at: string | null;
    revoked_at: string | null;
  }>(
    database.sqlite,
    "select id, label, max_uses, expires_at, revoked_at from invites where id = ? and server_id = ?",
    [inviteId, serverId]
  );
  if (!invite) return "not_found" as const;
  const usedCount = inviteUseCount(database.sqlite, invite.id);
  if (invite.revoked_at || isExpired(invite.expires_at) || (invite.max_uses !== null && usedCount >= invite.max_uses)) {
    return "inactive" as const;
  }
  run(database.sqlite, "update invites set revoked_at = ? where id = ?", [new Date().toISOString(), inviteId]);
  audit(database, actorId, "invite.revoked", inviteId, serverId, null, { name: invite.label, inviteId });
  database.save();
  return "revoked" as const;
}

/**
 * Revoke the still-active invites a member issued on one server.
 *
 * Called when that member loses access or loses the invite grant — both of
 * which are membership moderation, so `app.ts` calls this back rather than the
 * routes moving here. Already-revoked and already-expired rows are left alone
 * so the audit trail keeps their original timestamps.
 */
export function revokeInvitesCreatedBy(database: VoxlyDatabase, serverId: string, userId: string, now: string) {
  run(
    database.sqlite,
    `update invites
     set revoked_at = ?
     where server_id = ?
       and created_by_user_id = ?
       and revoked_at is null
       and (expires_at is null or expires_at > ?)`,
    [now, serverId, userId, now]
  );
}

/** Invites a member has outstanding on one server: neither revoked nor expired. */
export function activeInviteCount(sqlite: DatabaseSync, serverId: string, createdByUserId: string) {
  return (
    one<{ count: number }>(
      sqlite,
      `select count(*) as count from invites
     where server_id = ? and created_by_user_id = ?
       and revoked_at is null
       and (expires_at is null or expires_at > ?)`,
      [serverId, createdByUserId, new Date().toISOString()]
    )?.count ?? 0
  );
}

/** One use per account, counted from `invite_uses` rather than the legacy first-use columns. */
export function inviteUseCount(sqlite: DatabaseSync, inviteId: string) {
  return (
    one<{ count: number }>(sqlite, "select count(*) as count from invite_uses where invite_id = ?", [inviteId])
      ?.count ?? 0
  );
}

/**
 * Whether a nullable deadline has passed. `null` is not a missing value here —
 * it is the deliberate "no limit" half of every nullable limit in this module.
 */
export function isExpired(value: string | null) {
  return value ? new Date(value).getTime() <= Date.now() : false;
}
