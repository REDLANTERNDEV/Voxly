import cookie from "@fastify/cookie";
import helmet from "@fastify/helmet";
import rateLimit from "@fastify/rate-limit";
import staticPlugin from "@fastify/static";
import Fastify, { type FastifyInstance, type FastifyRequest } from "fastify";
import { Server } from "socket.io";
import { z } from "zod";
import {
  contractVersion,
  isPresenceChoiceRequest,
  memberSettingsPermissions,
  type ClientToServerEvents,
  type ContractStatement,
  type HealthResponse,
  type CurrentUserResponse,
  type PresenceUser,
  type RtcConfigResponse,
  type ServerToClientEvents
} from "@voxly/shared";
import type { DatabaseSync } from "node:sqlite";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import type { AnalyticsConfig } from "./analytics.js";
import { audit, auditRoom } from "./audit.js";
import { registerAuditLogRoutes } from "./auditLog.js";
import {
  authenticateSocket,
  clearSessionCookie,
  createSession,
  requireUser,
  logoutBrowserSessions,
  sessionCookieName,
  setSessionCookie,
  withoutUnprotectedSessionCookies
} from "./auth/sessions.js";
import {
  bearerToken,
  isBotTokenValid,
  isBotUser,
  createRetiredBotSessionCleaner,
  issueBotSession,
  musicBotAccounts,
  rejectBotTarget,
  seedMusicBots,
  type BotConfig
} from "./bots.js";
import { helmetOptions } from "./security.js";
import { consumeOwnerClaim } from "./auth/ownerClaims.js";
import { all, defaultServerId, dumpTables, one, openDatabase, run, type VoxlyDatabase } from "./db/database.js";
import {
  activateServerMembership,
  activeServerIds,
  currentChoice,
  hasActiveServerMembership,
  isVisiblyOnline,
  memberProfile,
  memberRoleIdsColumn,
  parseRoleIds,
  presenceChoiceFor,
  presenceStatusOf,
  publicPresence,
  outranks,
  permissionsFor,
  requireServerPermission,
  serverMembership,
  serverPresenceUser,
  serverPresenceUserIncludingBanned,
  serverPresenceUsers,
  readPresenceChoice,
  writePresenceChoice,
  clearRoomGrants,
  clearMemberRoles,
  roomAccess,
  type OnlineRegistry
} from "./members.js";
import { roomById } from "./rooms.js";
import {
  authenticatedWriteLimit,
  requireJoinedServer,
  requirePermittedServer,
  roomIdParam,
  serverIdParam,
  unauthenticatedWriteLimit,
  userIdParam,
  type RealtimeModeration,
  type RouteContext
} from "./http.js";
import { registerDeviceLinkRoutes } from "./deviceLinks.js";
import { registerDesktopAuthorizationRoutes } from "./desktopAuthorization.js";
import { registerDeviceRoutes } from "./devices.js";
import { registerRecoveryRoutes } from "./recovery.js";
import { registerInviteRoutes, revokeInvitesCreatedBy } from "./invites.js";
import { registerNotificationRoutes } from "./notifications.js";
import { registerMessageRoutes } from "./messages.js";
import { registerOwnerPanelRoutes } from "./ownerPanel.js";
import { registerAccountDeletionRoutes } from "./accountDeletion.js";
import { registerRoleRoutes } from "./roles.js";
import { registerServerRoutes } from "./servers.js";
import { createUser, nicknameSchema, publicUser } from "./users.js";
import {
  observeSocketRoomChange,
  roomIdPayloadSchema,
  safeSocketHandler,
  socketsForSession,
  socketsForUser
} from "./socket.js";
import { createMusicRealtime } from "./music.js";
import { createOriginPolicy, isBrowserRequest } from "./originPolicy.js";
import { createVoiceRealtime } from "./voice.js";
import type { TurnstileConfig } from "./turnstile.js";
import type { RtcConfigProvider } from "./rtcConfig.js";

export interface CreateVoxlyAppOptions {
  databasePath: string;
  publicUrl?: string;
  ownerBootstrapToken?: string;
  allowHttpOwnerBootstrap?: boolean;
  secureCookies: boolean;
  rtc?: RtcConfigProvider;
  turnstile?: TurnstileConfig;
  /**
   * The credential the Music bot process presents to obtain its sessions. Left
   * unset the exchange endpoint is never registered, and the bot accounts sit in
   * their servers offline.
   */
  bot?: BotConfig;
  /** Optional analytics chosen by the operator. */
  analytics?: AnalyticsConfig;
  webDistPath?: string;
  /** Derive client IPs from X-Forwarded-For. Defaults to true; see below. */
  trustProxy?: boolean;
  /**
   * Request and error logging. Off by default so tests stay quiet; `main.ts`
   * enables it, because a silent process gives operators no way to diagnose a
   * 500 or a crash.
   */
  logger?: boolean;
}

export interface VoxlyApp {
  server: FastifyInstance;
  io: Server<ClientToServerEvents, ServerToClientEvents>;
  sqlite: DatabaseSync;
  dumpTables: () => Record<string, unknown>;
  close: () => Promise<void>;
}

/** Fastify attaches `statusCode` to framework errors; anything without one is a fault. */
function errorStatusCode(error: unknown) {
  const candidate = (error as { statusCode?: unknown } | null)?.statusCode;
  return typeof candidate === "number" ? candidate : 500;
}

const voiceModerationBodySchema = z
  .object({
    muted: z.boolean().optional(),
    deafened: z.boolean().optional()
  })
  .strict()
  .refine((body) => body.muted !== undefined || body.deafened !== undefined);

/**
 * Request-log fields. An invite link carries its bearer token in the path
 * (`/invite/<token>`, served by the SPA fallback), and the default serializer
 * would write it to stdout on every visit. Raw tokens are never logged.
 */
export const requestLogOptions = {
  serializers: {
    req(request: FastifyRequest) {
      return {
        method: request.method,
        url: request.url.replace(/^\/invite\/[^?#]*(?:[?#].*)?$/, "/invite/<redacted>"),
        host: request.host,
        remoteAddress: request.ip,
        remotePort: request.socket?.remotePort
      };
    }
  }
};

export async function createVoxlyApp(options: CreateVoxlyAppOptions): Promise<VoxlyApp> {
  const database = await openDatabase(options.databasePath);
  seedMusicBots(database);
  const server = Fastify({
    logger: options.logger ? requestLogOptions : false,
    // Every supported Voxly topology terminates TLS in a reverse proxy, so the
    // socket address is always the proxy's. Without this, per-IP rate limits
    // would collapse into a single shared bucket and one abusive client would
    // lock out everyone. Operators who expose the app directly should set
    // TRUST_PROXY=false so a spoofed X-Forwarded-For cannot forge identities.
    trustProxy: options.trustProxy ?? true
  });
  await server.register(helmet, helmetOptions({ https: options.secureCookies, analytics: options.analytics }));
  await server.register(rateLimit, {
    // Opt in per route rather than throttling reads and WebSocket polling.
    global: false
  });
  await server.register(cookie);
  const originPolicy = createOriginPolicy(options.publicUrl);
  // Registered after the cookie parser, so the cookies it narrows are parsed.
  server.addHook("onRequest", async (request, reply) => {
    if (!originPolicy.allowsRequest(request.method, request.headers.origin)) {
      return reply.code(403).send({ error: "forbidden" });
    }
    if (options.secureCookies && isBrowserRequest(request.headers)) {
      request.cookies = withoutUnprotectedSessionCookies(request.cookies) as typeof request.cookies;
    }
  });
  server.setErrorHandler((error, request, reply) => {
    if (error instanceof z.ZodError) {
      reply.code(400).send({ error: "bad_request" });
      return;
    }
    // Framework-generated client errors carry their own status and a safe,
    // non-revealing message — rate limiting (429), unsupported media type (415),
    // and malformed JSON (400) all arrive this way and must keep their shape.
    if (errorStatusCode(error) < 500) {
      throw error;
    }
    // Anything else is an internal fault. Fastify's default handler would return
    // `error.message` verbatim, which leaks SQLite constraint and column names to
    // the caller; the operator needs that detail instead.
    request.log.error({ err: error }, "unhandled route error");
    reply.code(500).send({ error: "internal_error" });
  });

  const io = new Server<ClientToServerEvents, ServerToClientEvents>(server.server, {
    serveClient: false,
    allowRequest: (request, callback) => callback(null, originPolicy.allowsHandshake(request.headers.origin))
  });

  const realtime = registerRealtime(io, database, server.log, options.secureCookies);
  // What a route group is handed, and deliberately nothing more; `http.ts` says
  // why each field is here.
  const context: RouteContext = {
    fastify: server,
    database,
    io,
    realtime,
    secureCookies: options.secureCookies,
    turnstile: options.turnstile
  };
  const clientVersion = options.webDistPath ? await readClientVersion(options.webDistPath) : null;
  registerRoutes(options, context, clientVersion);
  // Route groups that own their own rules register themselves against the same
  // Fastify instance; see `http.ts` for what they are handed and why.
  registerDeviceRoutes(context);
  registerDeviceLinkRoutes(context);
  registerDesktopAuthorizationRoutes(context);
  registerRecoveryRoutes(context);
  registerServerRoutes(context);
  registerInviteRoutes(context);
  registerRoleRoutes(context);
  registerAuditLogRoutes(context);
  registerMessageRoutes(context);
  registerNotificationRoutes(context);
  registerOwnerPanelRoutes(context);
  registerAccountDeletionRoutes(context);
  if (options.webDistPath) {
    await registerWebStatic(server, options.webDistPath);
  }

  return {
    server,
    io,
    sqlite: database.sqlite,
    dumpTables: () => dumpTables(database.sqlite),
    async close() {
      await io.close();
      realtime.close();
      await server.close();
      database.close();
    }
  };
}

async function registerWebStatic(server: FastifyInstance, webDistPath: string) {
  await server.register(staticPlugin, {
    root: webDistPath,
    prefix: "/",
    setHeaders(reply, path) {
      if (path.endsWith("index.html")) {
        reply.header("Cache-Control", "private, no-cache");
      } else if (/[/\\]assets[/\\]/.test(path)) {
        reply.header("Cache-Control", "public, max-age=31536000, immutable");
      } else {
        reply.header("Cache-Control", "no-cache");
      }
    }
  });

  server.setNotFoundHandler((request, reply) => {
    if (request.method !== "GET" || request.url.startsWith("/api/") || request.url.startsWith("/socket.io/")) {
      reply.code(404).send({ error: "not_found" });
      return;
    }

    reply.header("Cache-Control", "private, no-cache");
    reply.sendFile("index.html", { maxAge: 0, immutable: false });
  });
}

async function readClientVersion(webDistPath: string) {
  try {
    const index = await readFile(join(webDistPath, "index.html"), "utf8");
    return index.match(/<script\b(?=[^>]*\btype=["']module["'])[^>]*\bsrc=["']([^"']+)["']/i)?.[1] ?? null;
  } catch {
    return null;
  }
}

/**
 * The routes no domain module owns yet: health, config and RTC configuration;
 * `/api/me`; everything that mints or ends a session — owner bootstrap, the
 * owner claim, the bot exchange and logout; and the member directory alongside
 * the membership-moderation routes.
 *
 * Membership moderation stays here rather than following the owner panel out.
 * The two look alike and are not: these routes are server-scoped and answer to
 * a Permission and rank (ADR-0038), while the panel in `ownerPanel.ts` is
 * global-owner and
 * addresses accounts and sessions across the installation.
 *
 * Takes the same `RouteContext` the extracted modules are handed rather than
 * the pieces of it, so there is no way for the handshake these routes use and
 * the one `servers.ts` and `invites.ts` use to drift apart.
 */
function registerRoutes(options: CreateVoxlyAppOptions, context: RouteContext, clientVersion: string | null) {
  const { fastify: server, database, io, realtime } = context;
  server.get("/api/health", async () => {
    // Deliberately unauthenticated and dependency-checking: container and load
    // balancer probes need a signal that the process can still reach SQLite,
    // not merely that the event loop is alive.
    one<{ ok: number }>(database.sqlite, "select 1 as ok");
    return { status: "ok" } satisfies HealthResponse;
  });

  server.get("/api/config", async (_request, reply) => {
    reply.header("Cache-Control", "no-store");
    return {
      // Read by the desktop app, whose interface does not arrive with this Installation (ADR-0049).
      ...({
        contractVersion,
        turnstile: options.turnstile ? { siteKey: options.turnstile.siteKey } : null
      } satisfies Required<ContractStatement>),
      clientVersion,
      publicUrl: normalizePublicUrl(options.publicUrl),
      // Public by definition: the browser has to load this script itself.
      analytics: options.analytics
        ? {
            provider: options.analytics.provider,
            scriptUrl: options.analytics.scriptUrl,
            websiteId: options.analytics.websiteId,
            ...(options.analytics.hostUrl ? { hostUrl: options.analytics.hostUrl } : {}),
            ...(options.analytics.trackApp ? { trackApp: true } : {})
          }
        : null
    };
  });

  server.get("/api/rtc/config", async (request, reply) => {
    const user = requireUser(database, request, reply, options.secureCookies);
    if (!user) return;
    const configuration: RtcConfigResponse = options.rtc?.getUserConfig(user.id) ?? { iceServers: [], expiresAt: null };
    return configuration;
  });

  server.get("/api/me", async (request, reply) => {
    const user = requireUser(database, request, reply, options.secureCookies);
    if (!user) return;

    return { user: publicUser(user) } satisfies CurrentUserResponse;
  });

  // A rotated cookie becomes reuse evidence only after the browser proves it
  // received the replacement. The web client calls this immediately when a
  // response advertises a rotation; any ordinary authenticated request would
  // confirm it as well.
  server.post("/api/session/confirm", { config: authenticatedWriteLimit }, async (request, reply) => {
    const user = requireUser(database, request, reply, options.secureCookies);
    if (!user) return;
    return reply.code(204).send();
  });

  if (options.allowHttpOwnerBootstrap && options.ownerBootstrapToken) {
    server.post("/api/bootstrap/owner", { config: unauthenticatedWriteLimit }, async (request, reply) => {
      const body = z
        .object({
          bootstrapToken: z.string().min(1),
          nickname: nicknameSchema
        })
        .parse(request.body);

      if (body.bootstrapToken !== options.ownerBootstrapToken) {
        return reply.code(403).send({ error: "forbidden" });
      }

      const ownerCount =
        one<{ count: number }>(database.sqlite, "select count(*) as count from users where role = 'owner'")?.count ?? 0;
      if (ownerCount > 0) {
        return reply.code(409).send({ error: "owner_exists" });
      }

      const user = createUser(database, body.nickname, "owner");
      activateServerMembership(database, defaultServerId, user.id, "owner", new Date().toISOString());
      const token = createSession(database, user.id, request.headers["user-agent"]);
      clearSessionCookie(reply, request.cookies);
      setSessionCookie(reply, token, options.secureCookies);

      return reply.code(201).send({ user: publicUser(user) });
    });
  }

  const botConfig = options.bot;
  if (botConfig) {
    const retiredSessionCleaner = createRetiredBotSessionCleaner(database);
    server.addHook("onClose", async () => retiredSessionCleaner.stop());

    /**
     * The Music bot's way in. It holds the operator's credential, not a session,
     * and trades it for one ordinary session per bot account — after which it is
     * an ordinary member and every existing authorization check applies to it
     * unchanged.
     *
     * Returning every account at once is what lets one bot process serve servers
     * created after it started: it re-runs this on each reconnect and picks up
     * whatever exists then.
     */
    server.post("/api/bot/sessions", { config: unauthenticatedWriteLimit }, async (request, reply) => {
      if (!isBotTokenValid(botConfig.token, bearerToken(request.headers.authorization))) {
        return reply.code(401).send({ error: "unauthorized" });
      }
      const sessions = musicBotAccounts(database.sqlite).map((account) => {
        const session = issueBotSession(database, account.userId);
        return {
          serverId: account.serverId,
          userId: account.userId,
          nickname: account.nickname,
          token: session.token,
          expiresAt: session.expiresAt
        };
      });
      retiredSessionCleaner.start();
      // The cookie name is the server's to choose, and the bot is not a browser
      // that was told one at sign-in. Naming it here keeps the two from drifting.
      return reply.code(201).send({ cookieName: sessionCookieName, sessions });
    });
  }

  server.post("/api/setup/owner/claim", { config: unauthenticatedWriteLimit }, async (request, reply) => {
    const body = z
      .object({
        claimToken: z.string().min(24)
      })
      .parse(request.body);

    const user = consumeOwnerClaim(database, body.claimToken);
    if (!user) {
      return reply.code(404).send({ error: "owner_claim_invalid" });
    }

    const token = createSession(database, user.id, request.headers["user-agent"]);
    clearSessionCookie(reply, request.cookies);
    setSessionCookie(reply, token, options.secureCookies);

    return reply.code(201).send({ user: publicUser(user) });
  });

  server.post("/api/logout", async (request, reply) => {
    for (const sessionId of logoutBrowserSessions(database, request)) {
      const session = one<{ user_id: string }>(database.sqlite, "select user_id from sessions where id = ?", [
        sessionId
      ]);
      if (session) realtime.disconnectDevice(session.user_id, sessionId);
    }
    clearSessionCookie(reply, request.cookies);
    return reply.code(204).send();
  });

  server.get("/api/servers/:serverId/directory", async (request, reply) => {
    const scope = requireJoinedServer(context, request, reply);
    if (!scope) return;
    const { serverId } = scope;
    const members = all<{
      userId: string;
      nickname: string;
      role: "owner" | "member";
      roleIds: string | null;
      isBot: number;
    }>(
      database.sqlite,
      `select users.id as userId, server_members.mention_code as mentionCode,
        coalesce(server_members.nickname, users.nickname) as nickname,
        server_members.role,
        ${memberRoleIdsColumn} as roleIds,
        users.is_bot as isBot
       from server_members
       join users on users.id = server_members.user_id
       where server_members.server_id = ?
         and server_members.banned_at is null
         and server_members.removed_at is null
       order by nickname asc`,
      [serverId]
    );
    return {
      members: members.map((member) => ({
        ...member,
        roleIds: parseRoleIds(member.roleIds),
        isBot: Boolean(member.isBot)
      }))
    };
  });

  // Asked for when a Profile card opens, so the directory stays as small as it was.
  server.get("/api/servers/:serverId/members/:userId/profile", async (request, reply) => {
    const scope = requireJoinedServer(context, request, reply);
    if (!scope) return;
    const { userId } = z.object({ userId: z.string().min(1).max(100) }).parse(request.params);
    const profile = memberProfile(database.sqlite, scope.serverId, scope.user.id, userId);
    if (!profile) return reply.code(404).send({ error: "member_not_found" });
    return { profile };
  });

  server.get("/api/servers/:serverId/members", async (request, reply) => {
    const scope = requireJoinedServer(context, request, reply);
    if (!scope) return;
    const { serverId } = scope;
    // Server settings › Members and › Bans: anyone who may act on a member
    // there (ADR-0038, design decision 15).
    const held = permissionsFor(database.sqlite, serverId, scope.user.id);
    if (!memberSettingsPermissions.some((item) => held.includes(item))) {
      return reply.code(403).send({ error: "forbidden" });
    }
    // The banned are listed only to whoever may unban them.
    const showsBanned = held.includes("manageMembers");
    const members = all<{
      id: string;
      nickname: string;
      role: "owner" | "member";
      bannedAt: string | null;
      removedAt: string | null;
      joinedAt: string;
      moderatorMuted: number;
      moderatorDeafened: number;
      roleIds: string | null;
      isBot: number;
    }>(
      database.sqlite,
      `select users.id,
        coalesce(server_members.nickname, users.nickname) as nickname,
        server_members.role,
        server_members.banned_at as bannedAt, server_members.removed_at as removedAt,
        server_members.joined_at as joinedAt,
        server_members.moderator_muted as moderatorMuted,
        server_members.moderator_deafened as moderatorDeafened,
        ${memberRoleIdsColumn} as roleIds,
        users.is_bot as isBot
       from server_members
       join users on users.id = server_members.user_id
       where server_members.server_id = ?
         and server_members.removed_at is null
       order by nickname asc`,
      [serverId]
    );
    return {
      members: members
        .filter((member) => showsBanned || !member.bannedAt)
        .map(({ moderatorMuted, moderatorDeafened, roleIds, isBot, ...member }) => ({
          ...member,
          roleIds: parseRoleIds(roleIds),
          isBot: Boolean(isBot),
          moderation: { muted: Boolean(moderatorMuted), deafened: Boolean(moderatorDeafened) }
        }))
    };
  });

  server.patch("/api/servers/:serverId/members/:userId/nickname", async (request, reply) => {
    // Spelled out rather than using `requirePermittedServer`: this route
    // answers a malformed body before it answers a caller without Manage
    // members, and which of the two a client sees is observable.
    const caller = requireUser(database, request, reply, options.secureCookies);
    if (!caller) return;
    const { serverId, userId } = z.object({ serverId: serverIdParam, userId: userIdParam }).parse(request.params);
    // `null` clears the override, so the Account's own nickname shows through
    // again. An empty string is still malformed: clearing is said, not implied.
    const { nickname } = z.object({ nickname: nicknameSchema.nullable() }).parse(request.body);

    // Renaming *somebody else* is moderation and takes Manage members.
    // Renaming yourself is not: what a member is called is theirs, and needing
    // to ask someone to change it is the kind of small indignity that makes a
    // private group feel like somebody else's property.
    const renamingSelf = userId === caller.id;
    if (!renamingSelf && !requireServerPermission(database, serverId, caller.id, "manageMembers", reply)) return;
    if (renamingSelf && !hasActiveServerMembership(database.sqlite, serverId, caller.id)) {
      return reply.code(403).send({ error: "not_a_member" });
    }

    const target = serverMembership(database.sqlite, serverId, userId);
    if (!target || target.removed_at) {
      return reply.code(404).send({ error: "member_not_found" });
    }
    if (target.role === "owner" && !renamingSelf) {
      return reply.code(409).send({ error: "cannot_rename_owner" });
    }
    // Only someone strictly below the actor (ADR-0038, decision 4).
    if (!renamingSelf && !outranks(database.sqlite, serverId, caller.id, userId)) {
      return reply.code(403).send({ error: "forbidden" });
    }
    const previousNickname =
      one<{ nickname: string | null }>(
        database.sqlite,
        "select nickname from server_members where server_id = ? and user_id = ?",
        [serverId, userId]
      )?.nickname ?? null;
    run(database.sqlite, "update server_members set nickname = ? where server_id = ? and user_id = ?", [
      nickname,
      serverId,
      userId
    ]);
    audit(database, caller.id, "member.nickname_updated", userId, serverId, null, {
      name: nickname,
      previousName: previousNickname
    });
    database.save();
    const updated = realtime.refreshMemberIdentity(serverId, userId);
    if (!updated) return reply.code(404).send({ error: "member_not_found" });
    return { user: updated };
  });

  server.patch("/api/servers/:serverId/members/:userId/voice-moderation", async (request, reply) => {
    // Spelled out rather than using `requirePermittedServer`: this route
    // answers a malformed body before it answers a caller without Voice
    // moderation, and which of the two a client sees is observable.
    const actor = requireUser(database, request, reply, options.secureCookies);
    if (!actor) return;
    const { serverId, userId } = z.object({ serverId: serverIdParam, userId: userIdParam }).parse(request.params);
    const body = voiceModerationBodySchema.parse(request.body ?? {});
    if (!requireServerPermission(database, serverId, actor.id, "voiceModeration", reply)) return;
    const target = serverMembership(database.sqlite, serverId, userId);
    if (!target || target.removed_at) return reply.code(404).send({ error: "member_not_found" });
    if (userId === actor.id || target.role === "owner") {
      return reply.code(409).send({ error: "cannot_moderate_owner" });
    }
    if (!outranks(database.sqlite, serverId, actor.id, userId)) return reply.code(403).send({ error: "forbidden" });

    const moderation = {
      muted: body.muted ?? Boolean(target.moderator_muted),
      deafened: body.deafened ?? Boolean(target.moderator_deafened)
    };
    run(
      database.sqlite,
      `update server_members
       set moderator_muted = ?, moderator_deafened = ?
       where server_id = ? and user_id = ?`,
      [moderation.muted ? 1 : 0, moderation.deafened ? 1 : 0, serverId, userId]
    );
    audit(database, actor.id, "member.voice_moderation_updated", userId, serverId, null, moderation);
    database.save();
    realtime.updateVoiceModeration(serverId, userId, moderation);
    io.to(`server:${serverId}`).emit("server:directoryChanged", { serverId });
    return { moderation };
  });

  server.post("/api/servers/:serverId/members/:userId/:action", async (request, reply) => {
    const scope = requirePermittedServer(context, request, reply, "manageMembers", {
      userId: userIdParam,
      action: z.enum(["ban", "unban", "kick"])
    });
    if (!scope) return;
    const { user: actor, serverId, userId, action } = scope;
    if (userId === actor.id) return reply.code(409).send({ error: "cannot_moderate_owner" });
    const member = serverMembership(database.sqlite, serverId, userId);
    if (!member) return reply.code(404).send({ error: "member_not_found" });
    if (rejectBotTarget(database, userId, reply)) return;
    // Only someone strictly below the actor, and never an owner (decision 4).
    if (!outranks(database.sqlite, serverId, actor.id, userId)) return reply.code(403).send({ error: "forbidden" });
    const now = new Date().toISOString();
    // Losing access also drops the member's Roles, so one who returns through a
    // later invite cannot silently resume issuing links or anything else.
    //
    // Dropping the Roles is not enough on its own: invites are bearer tokens with
    // no tie to their creator's standing, so any link the member already minted
    // stays usable. A kicked member could replay one to clear their own
    // `removed_at`, and a banned one could replay it under a fresh nickname —
    // the ban binds to a user id, and identities are free. Revoking what they
    // issued closes both paths, in one transaction with the membership change so
    // the two can never diverge.
    database.sqlite.exec("begin immediate");
    try {
      if (action === "ban") {
        run(
          database.sqlite,
          "update server_members set banned_at = ?, removed_at = null where server_id = ? and user_id = ?",
          [now, serverId, userId]
        );
      } else if (action === "unban") {
        run(database.sqlite, "update server_members set banned_at = null where server_id = ? and user_id = ?", [
          serverId,
          userId
        ]);
      } else {
        run(database.sqlite, "update server_members set removed_at = ? where server_id = ? and user_id = ?", [
          now,
          serverId,
          userId
        ]);
      }
      if (action === "ban" || action === "kick") {
        revokeInvitesCreatedBy(database, serverId, userId, now);
        // Rejoining must never quietly restore a Private channel (ADR-0037) or a Role (ADR-0038).
        clearRoomGrants(database.sqlite, serverId, userId);
        clearMemberRoles(database.sqlite, serverId, userId);
      }
      audit(database, actor.id, `member.${action}`, userId, serverId);
      database.sqlite.exec("commit");
    } catch (cause) {
      database.sqlite.exec("rollback");
      throw cause;
    }
    database.save();
    if (action === "ban" || action === "kick") {
      realtime.revokeServerAccess(serverId, userId, action === "ban" ? "banned" : "kicked");
    }
    io.to(`server:${serverId}`).emit("server:directoryChanged", { serverId });
    return reply.code(204).send();
  });

  server.post("/api/servers/:serverId/voice/:roomId/members/:userId/disconnect", async (request, reply) => {
    const scope = requirePermittedServer(context, request, reply, "moveMembers", {
      roomId: roomIdParam,
      userId: userIdParam
    });
    if (!scope) return;
    const { user: actor, serverId, roomId, userId } = scope;
    const room = roomById(database.sqlite, roomId);
    if (!room || room.serverId !== serverId || room.kind !== "voice")
      return reply.code(404).send({ error: "room_not_found" });
    // Moving and disconnecting ask for the Permission and not for rank, so the
    // owner and other Admins are included (ADR-0041). Leaving is your own.
    if (userId === actor.id) return reply.code(403).send({ error: "forbidden" });
    if (!realtime.disconnectVoice(serverId, roomId, userId))
      return reply.code(409).send({ error: "member_not_in_voice" });
    audit(database, actor.id, "voice.disconnected", userId, serverId, null, auditRoom(room));
    database.save();
    return reply.code(204).send();
  });

  server.post("/api/servers/:serverId/voice/members/:userId/move", async (request, reply) => {
    const scope = requirePermittedServer(context, request, reply, "moveMembers", { userId: userIdParam });
    if (!scope) return;
    const { user: actor, serverId, userId } = scope;
    const { roomId } = z.object({ roomId: roomIdParam }).parse(request.body);
    const room = roomById(database.sqlite, roomId);
    // Scoped to this server, so a move can never place a member in a room they
    // have no membership for.
    if (!room || room.serverId !== serverId || room.kind !== "voice") {
      return reply.code(404).send({ error: "room_not_found" });
    }
    // Whatever room is named. A move is an instruction the *client* carries out
    // by joining, and the Music bot has no client to carry it out with — but
    // that is the small reason. The large one is that neither half of a move
    // means anything for it: arriving would put it in a room nobody in that
    // room summoned it into, and leaving would destroy a Queue from a control
    // that says nothing about destroying one. ADR-0010.
    if (rejectBotTarget(database, userId, reply)) return;
    if (userId === actor.id) return reply.code(403).send({ error: "forbidden" });
    // A move is a join the member's own client performs, so it obeys the same
    // rule a join does: no placing someone in a Private channel they cannot
    // enter (ADR-0037).
    if (!roomAccess(database.sqlite, room, userId).canEnter) {
      return reply.code(409).send({ error: "room_forbidden" });
    }
    if (!realtime.moveVoice(serverId, userId, roomId)) {
      return reply.code(409).send({ error: "member_not_in_voice" });
    }
    audit(database, actor.id, "voice.moved", userId, serverId, null, auditRoom(room));
    database.save();
    return reply.code(204).send();
  });
}

function registerRealtime(
  io: Server<ClientToServerEvents, ServerToClientEvents>,
  database: VoxlyDatabase,
  logger: FastifyInstance["log"],
  secureCookies: boolean
): RealtimeModeration {
  const online: OnlineRegistry = new Map();
  const choiceExpiries = new Map<string, ReturnType<typeof setTimeout>>();
  const voice = createVoiceRealtime(io, database);

  const presenceView = (userId: string) => ({
    visible: isVisiblyOnline(online, userId),
    status: presenceStatusOf(online, userId)
  });

  // One path for every change in what others see: a measured idle, a picked
  // Status, a Status running out, and a connection dropping. Memberships are
  // read at emit time: a kick or ban leaves the socket connected, and a list
  // captured earlier would keep reporting to that server.
  function publishPresenceChange(userId: string, before: ReturnType<typeof presenceView>) {
    const after = presenceView(userId);
    if (before.visible === after.visible && (!after.visible || before.status === after.status)) return;
    for (const serverId of activeServerIds(database.sqlite, userId)) {
      const room = io.to(`server:${serverId}`);
      if (!after.visible) {
        room.emit("presence:serverOffline", { serverId, userId });
      } else if (!before.visible) {
        const serverUser = serverPresenceUser(database.sqlite, serverId, userId);
        if (serverUser) room.emit("presence:serverOnline", { serverId, user: { ...serverUser, status: after.status } });
      } else {
        room.emit("presence:serverStatus", { serverId, userId, status: after.status });
      }
    }
  }

  // The server holds the expiry rather than the client, so a Status still runs
  // out while every one of the member's Devices is asleep or closed.
  function scheduleChoiceExpiry(userId: string) {
    clearTimeout(choiceExpiries.get(userId));
    choiceExpiries.delete(userId);
    const until = online.get(userId)?.choice.until;
    if (!until) return;
    const timer = setTimeout(
      () => {
        choiceExpiries.delete(userId);
        const entry = online.get(userId);
        if (!entry) return;
        const before = presenceView(userId);
        entry.choice = { status: "online", until: null };
        writePresenceChoice(database.sqlite, userId, entry.choice);
        database.save();
        for (const socket of socketsForUser(io, userId)) socket.emit("presence:choice", entry.choice);
        publishPresenceChange(userId, before);
      },
      Math.max(0, Date.parse(until) - Date.now())
    );
    timer.unref?.();
    choiceExpiries.set(userId, timer);
  }
  const music = createMusicRealtime(io, database, voice);

  io.use((socket, next) => {
    const user = authenticateSocket(
      database,
      socket.handshake.headers.cookie,
      socket.handshake.headers["user-agent"],
      { logger, requestId: socket.id },
      secureCookies && isBrowserRequest(socket.handshake.headers)
    );
    if (!user) {
      next(new Error("unauthorized"));
      return;
    }

    socket.data.user = publicPresence(user);
    // The only moment the cookie is read, so the only moment the Device this
    // connection belongs to can be known. Everything addressed at one Device
    // rather than one account reads it from here.
    socket.data.sessionId = user.sessionId;
    next();
  });

  io.on("connection", (socket) => {
    const user = socket.data.user as PresenceUser;
    const serverIds = activeServerIds(database.sqlite, user.userId);
    for (const serverId of serverIds) {
      observeSocketRoomChange(socket.join(`server:${serverId}`));
    }

    socket.on(
      "connection:probe",
      safeSocketHandler("connection:probe", (ack) => {
        if (typeof ack === "function") ack();
      })
    );

    socket.on(
      "presence:setStatus",
      safeSocketHandler("presence:setStatus", (status) => {
        if (status !== "online" && status !== "idle") return;
        const presence = online.get(user.userId);
        if (!presence) return;
        const before = presenceView(user.userId);
        if (status === "idle") presence.idleSockets.add(socket.id);
        else presence.idleSockets.delete(socket.id);
        publishPresenceChange(user.userId, before);
      })
    );

    socket.on(
      "presence:setChoice",
      safeSocketHandler("presence:setChoice", (request, ack) => {
        if (typeof ack !== "function") return;
        const presence = online.get(user.userId);
        if (!presence || !isPresenceChoiceRequest(request)) {
          ack({ ok: false });
          return;
        }
        const before = presenceView(user.userId);
        presence.choice = presenceChoiceFor(request);
        writePresenceChoice(database.sqlite, user.userId, presence.choice);
        database.save();
        scheduleChoiceExpiry(user.userId);
        for (const userSocket of socketsForUser(io, user.userId)) userSocket.emit("presence:choice", presence.choice);
        publishPresenceChange(user.userId, before);
        ack({ ok: true, state: presence.choice });
      })
    );
    const entry = online.get(user.userId);
    const isNewPresence = !entry;
    if (entry) {
      entry.sockets.add(socket.id);
    } else {
      online.set(user.userId, {
        user,
        sockets: new Set([socket.id]),
        idleSockets: new Set(),
        choice: readPresenceChoice(database.sqlite, user.userId)
      });
      scheduleChoiceExpiry(user.userId);
    }
    const presence = online.get(user.userId)!;
    socket.emit("presence:choice", currentChoice(presence.choice));
    const announce = isNewPresence && isVisiblyOnline(online, user.userId);
    for (const serverId of serverIds) {
      const serverUser = serverPresenceUser(database.sqlite, serverId, user.userId);
      socket.emit("presence:serverSnapshot", {
        serverId,
        users: serverPresenceUsers(database.sqlite, online, serverId, user.userId)
      });
      if (announce && serverUser) {
        socket.to(`server:${serverId}`).emit("presence:serverOnline", {
          serverId,
          user: { ...serverUser, status: presenceStatusOf(online, user.userId) }
        });
      }
    }

    socket.on(
      "room:join",
      safeSocketHandler("room:join", (roomId) => {
        const parsed = roomIdPayloadSchema.safeParse(roomId);
        if (!parsed.success) return;
        const room = roomById(database.sqlite, parsed.data);
        if (
          !room ||
          !serverMembership(database.sqlite, room.serverId, user.userId) ||
          !hasActiveServerMembership(database.sqlite, room.serverId, user.userId) ||
          !roomAccess(database.sqlite, room, user.userId).canRead
        ) {
          return;
        }
        observeSocketRoomChange(socket.join(`room:${parsed.data}`));
      })
    );

    socket.on(
      "room:leave",
      safeSocketHandler("room:leave", (roomId) => {
        const parsed = roomIdPayloadSchema.safeParse(roomId);
        if (!parsed.success) return;
        observeSocketRoomChange(socket.leave(`room:${parsed.data}`));
      })
    );

    voice.registerHandlers(socket, user);
    music.registerHandlers(socket, user);

    socket.on("disconnect", () => {
      voice.leaveAllRooms(socket, user.userId);

      const current = online.get(user.userId);
      if (!current) {
        return;
      }
      const before = presenceView(user.userId);
      current.sockets.delete(socket.id);
      // Dropping an idle connection can make the remaining ones the majority,
      // so the derived status has to be re-published rather than left stale.
      current.idleSockets.delete(socket.id);
      if (current.sockets.size === 0) {
        online.delete(user.userId);
        clearTimeout(choiceExpiries.get(user.userId));
        choiceExpiries.delete(user.userId);
      }
      publishPresenceChange(user.userId, before);
    });
  });

  return {
    close() {
      for (const timer of choiceExpiries.values()) clearTimeout(timer);
      choiceExpiries.clear();
      voice.dispose();
    },
    // Routes speak the moderation vocabulary; voice.ts owns the implementation.
    disconnectVoice: (serverId, roomId, userId) => voice.disconnectMember(serverId, roomId, userId),
    moveVoice: (serverId, userId, targetRoomId) => voice.moveMember(serverId, userId, targetRoomId),
    updateVoiceModeration: (serverId, userId, moderation) => voice.updateModeration(serverId, userId, moderation),
    disconnectUser(userId) {
      voice.forceLeave(userId, "server_access_revoked");
      for (const socket of socketsForUser(io, userId)) socket.disconnect(true);
    },
    terminateAccount(userId, reason) {
      voice.forceLeave(userId, "server_access_revoked");
      for (const socket of socketsForUser(io, userId)) {
        socket.emit("account:deleted", { reason });
        socket.disconnect(true);
      }
    },
    disconnectDevice(userId, sessionId) {
      for (const socket of socketsForSession(io, userId, sessionId)) socket.disconnect(true);
    },
    disconnectOtherDevices(userId, keepSessionId) {
      for (const socket of socketsForUser(io, userId)) {
        if (socket.data.sessionId !== keepSessionId) socket.disconnect(true);
      }
    },
    deleteRoom(_serverId, roomId) {
      voice.deleteRoom(roomId, "room_deleted");
      for (const socket of io.sockets.sockets.values()) observeSocketRoomChange(socket.leave(`room:${roomId}`));
    },
    revokeRoomAccess(serverId, roomId) {
      const room = roomById(database.sqlite, roomId);
      if (!room || room.serverId !== serverId) return;
      for (const socket of io.sockets.sockets.values()) {
        const socketUser = socket.data.user as PresenceUser | undefined;
        if (!socketUser) continue;
        const access = roomAccess(database.sqlite, room, socketUser.userId);
        if (!access.canRead) observeSocketRoomChange(socket.leave(`room:${roomId}`));
      }
      voice.revokeRoomAccess(room);
    },
    deleteServer(serverId, roomIds, affectedUserIds) {
      for (const roomId of roomIds) {
        voice.deleteRoom(roomId, "server_deleted");
      }
      const affected = new Set(affectedUserIds);
      for (const socket of io.sockets.sockets.values()) {
        const socketUser = socket.data.user as PresenceUser | undefined;
        if (!socketUser || !affected.has(socketUser.userId)) continue;
        observeSocketRoomChange(socket.leave(`server:${serverId}`));
        for (const roomId of roomIds) observeSocketRoomChange(socket.leave(`room:${roomId}`));
        socket.emit("server:deleted", { serverId });
      }
    },
    async grantServerAccess(serverId, userId) {
      const entry = online.get(userId);
      if (!entry) return;

      const userSockets = socketsForUser(io, userId);
      await Promise.all(
        userSockets.map(async (socket) => {
          await socket.join(`server:${serverId}`);
        })
      );

      const users = serverPresenceUsers(database.sqlite, online, serverId, userId);
      const serverUser = isVisiblyOnline(online, userId) ? serverPresenceUser(database.sqlite, serverId, userId) : null;
      for (const socket of userSockets) {
        socket.emit("presence:serverSnapshot", { serverId, users });
      }
      for (const socket of io.sockets.sockets.values()) {
        const socketUser = socket.data.user as PresenceUser | undefined;
        if (serverUser && socketUser?.userId !== userId && socket.rooms.has(`server:${serverId}`)) {
          socket.emit("presence:serverOnline", {
            serverId,
            user: { ...serverUser, status: presenceStatusOf(online, userId) }
          });
        }
      }
    },
    refreshMemberIdentity(serverId, userId) {
      const updated = serverPresenceUserIncludingBanned(database.sqlite, serverId, userId);
      if (!updated) return null;
      voice.refreshMemberIdentity(serverId, userId, updated);
      io.to(`server:${serverId}`).emit("server:memberUpdated", { serverId, user: updated });
      return updated;
    },
    revokeServerAccess(serverId, userId, reason) {
      const textRoomIds = all<{ id: string }>(
        database.sqlite,
        "select id from rooms where server_id = ? and kind = 'text'",
        [serverId]
      ).map((room) => room.id);
      voice.forceLeave(userId, "server_access_revoked", serverId);
      for (const socket of socketsForUser(io, userId)) {
        observeSocketRoomChange(socket.leave(`server:${serverId}`));
        for (const roomId of textRoomIds) {
          observeSocketRoomChange(socket.leave(`room:${roomId}`));
        }
        socket.emit("server:accessRevoked", { serverId, reason });
      }
      io.to(`server:${serverId}`).emit("presence:serverOffline", { serverId, userId });
    },
    notifyBotOfServerChange() {
      for (const socket of io.sockets.sockets.values()) {
        const socketUser = socket.data.user as PresenceUser | undefined;
        if (socketUser && isBotUser(database.sqlite, socketUser.userId)) {
          socket.emit("bot:resync");
        }
      }
    }
  };
}

function normalizePublicUrl(value: string | undefined) {
  return value ? value.replace(/\/+$/, "") : null;
}
