/**
 * Who a caller is, and how long that answer stays true.
 *
 * A Session is one row in `sessions`; rotating credentials have distinct cookie
 * names so delayed responses cannot overwrite their successors. The raw
 * token is handed to the caller once and kept only as a hash, so a copy of the
 * database is not a pile of usable logins. Every transport that needs an
 * identity asks here — HTTP routes, the Socket.IO handshake, and the Music bot,
 * whose credential exchange mints a session of exactly this shape rather than a
 * parallel one of its own (see
 * `docs/adr/0003-music-bot-service-account-credentials.md`). One session model
 * means one place where "is this caller still allowed in" is answered, and one
 * revocation that closes every door at once.
 *
 * This module decides; `app.ts` composes. Registering `@fastify/cookie` and
 * choosing which routes exist stay with the composition root.
 */

import type { FastifyReply, FastifyRequest } from "fastify";
import type { DatabaseSync } from "node:sqlite";
// Side-effect type import: `request.cookies`, `reply.setCookie` and
// `reply.clearCookie` are declaration merges this plugin contributes.
import type {} from "@fastify/cookie";
import { audit } from "../audit.js";
import { all, one, run, type VoxlyDatabase } from "../db/database.js";
import { deviceLabel } from "./deviceLabel.js";
import { createOpaqueToken, hashToken } from "./tokens.js";

export const sessionCookieName = "voxly_session";

/**
 * The legacy name, with the prefix that makes the browser enforce what we
 * already ask for: `Secure`, `Path=/`, and no `Domain` — which together stop a
 * sibling subdomain from writing a session cookie our host will then read.
 *
 * Only usable over HTTPS, because the prefix *requires* `Secure`. A deployment
 * without `secureCookies` keeps the plain name; there is nothing to enforce
 * over plain HTTP anyway.
 *
 * Both legacy names remain readable. Successful HTTP use moves the browser
 * to the token-specific name below without requiring another sign-in.
 */
export const hostSessionCookieName = `__Host-${sessionCookieName}`;

/** Immutable per credential, so an old response cannot overwrite a successor. */
export function sessionCookieNameFor(token: string, secure: boolean) {
  return `${secure ? hostSessionCookieName : sessionCookieName}_${hashToken(token)}`;
}

/**
 * Cookie values from the protected namespace take precedence. Generated names
 * must match their credential; SQLite, not header order, selects the Session.
 */
type SessionCookies = Record<string, string | undefined>;
const sessionCookiePattern = /^(?:__Host-)?voxly_session(?:_[a-f0-9]{64})?$/;

function cookieCandidates(cookies: SessionCookies) {
  const recognized = Object.entries(cookies).filter(([name]) => sessionCookiePattern.test(name));
  // Even an invalid protected cookie cannot be displaced by an unprotected one.
  const protectedPresent = recognized.some(([name, token]) => token && name.startsWith("__Host-"));
  return recognized.flatMap(([name, token]) => {
    if (!token || (protectedPresent && !name.startsWith("__Host-"))) return [];
    const hash = hashToken(token);
    const legacy = name === sessionCookieName || name === hostSessionCookieName;
    if (!legacy && !name.endsWith(`_${hash}`)) return [];
    return [{ name, token, hash }];
  });
}

/**
 * Drops the session cookies a sibling subdomain could have set. Under HTTPS
 * only the `__Host-` names are out of a sibling's reach; the plain name stays
 * readable for callers that are not browsers — the Music bot is told that name
 * and sends it from Node — and for plain-HTTP installations, which have nothing
 * to protect it with.
 */
export function withoutUnprotectedSessionCookies(cookies: SessionCookies): SessionCookies {
  return Object.fromEntries(
    Object.entries(cookies).filter(([name]) => !sessionCookiePattern.test(name) || name.startsWith("__Host-"))
  );
}

/** Latest represented Session, then its authoritative current credential. */
export function readSessionToken(sqlite: DatabaseSync, cookies: SessionCookies) {
  const candidates = cookieCandidates(cookies).flatMap((cookie) => {
    const row = one<{ session_order: number; current: number; pending: number; retired_at: string }>(
      sqlite,
      `select rowid as session_order, 1 as current, 0 as pending, '' as retired_at
       from sessions where token_hash = ?
       union all
       select sessions.rowid as session_order, 0 as current,
         session_tokens.replacement_seen_at is null as pending, session_tokens.superseded_at as retired_at
       from session_tokens join sessions on sessions.id = session_tokens.session_id
       where session_tokens.token_hash = ?`,
      [cookie.hash, cookie.hash]
    );
    return row ? [{ ...cookie, ...row }] : [];
  });
  candidates.sort(
    (a, b) =>
      b.session_order - a.session_order ||
      b.current - a.current ||
      b.pending - a.pending ||
      b.retired_at.localeCompare(a.retired_at) ||
      a.hash.localeCompare(b.hash)
  );
  return candidates[0]?.token;
}
const sessionDays = 180;
const sessionTouchIntervalMs = 15 * 60 * 1000;
const sessionRenewFloorMs = 7 * 24 * 60 * 60 * 1000;

/**
 * How long one token value is worth something before it is replaced. See
 * ADR-0015: the *session* stays long-lived, the *value* does not, and
 * conflating the two is what makes "fifteen minutes" look impossible for a
 * chat application.
 */
const tokenRotationMs = 15 * 60 * 1000;

/**
 * How long a retired value keeps working after it is replaced.
 *
 * Browsers fire requests in parallel. The window absorbs those requests after
 * a replacement is first observed; a replacement that was never observed uses
 * the delivery-recovery path instead of turning elapsed time into evidence.
 */
const tokenGraceMs = 2 * 60 * 1000;

/**
 * How long a replacement must have existed before seeing it counts as
 * delivered. Browsers batch cookie writes (Chromium, and so WebView2, every
 * thirty seconds or so); a replacement echoed back sooner may never reach disk
 * if the browser, the phone tab or the desktop app is killed. See ADR-0033.
 */
const tokenPersistenceMs = 5 * 60 * 1000;

/**
 * How long a retired value is remembered so that its reuse can still be
 * recognised. Past this it is simply unknown, and a stale cookie gets an
 * ordinary 401 rather than being treated as evidence.
 *
 * Counted only after replacement delivery is confirmed. An unconfirmed token
 * is still the browser's possible recovery path and must remain until the
 * Session itself ends.
 */
const tokenMemoryMs = 30 * 24 * 60 * 60 * 1000;

export interface AuthUser {
  id: string;
  nickname: string;
  role: "owner" | "member";
  bannedAt: string | null;
  /** A service account rather than a person; see `bots.ts`. */
  isBot: boolean;
  sessionId: string;
  sessionExpiresAt: string;
  sessionLastSeenAt: string | null;
  tokenIssuedAt: string | null;
  /** Authenticated on a retired value inside its grace window. */
  tokenSuperseded: boolean;
}

export interface SessionSummary extends Record<string, unknown> {
  id: string;
  userId: string;
  nickname: string;
  createdAt: string;
  expiresAt: string;
  revokedAt: string | null;
}

type SessionRow = {
  id: string;
  token_hash: string;
  user_id: string;
  expires_at: string;
  revoked_at: string | null;
  last_seen_at: string | null;
  token_issued_at: string | null;
};

type SessionUserRow = {
  id: string;
  nickname: string;
  role: "owner" | "member";
  banned_at: string | null;
  is_bot: number;
};

/**
 * `userAgent` names the Device this session belongs to, for the member's own
 * list. It is reduced to a coarse label on the way in and the raw header is
 * never stored (`deviceLabel.ts`). A caller with no header still gets a session
 * — an unnamed Device a member can sign out beats one they cannot see.
 */
/**
 * How a Device arrived. Shown in the member's own list so that "was that me?"
 * has more to go on than a browser name — a Device that appeared by Recovery is
 * a very different event from one somebody linked while holding both.
 */
export type SessionOrigin = "invite" | "link" | "recovery";

export function createSession(
  database: VoxlyDatabase,
  userId: string,
  userAgent?: string,
  origin: SessionOrigin = "invite"
) {
  const token = createOpaqueToken();
  const now = new Date();
  const expiresAt = sessionExpiry(now).toISOString();
  run(
    database.sqlite,
    "insert into sessions (id, token_hash, user_id, created_at, expires_at, label, last_seen_at, token_issued_at, origin) values (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    [
      crypto.randomUUID(),
      hashToken(token),
      userId,
      now.toISOString(),
      expiresAt,
      deviceLabel(userAgent),
      now.toISOString(),
      now.toISOString(),
      origin
    ]
  );
  database.save();
  return token;
}

/**
 * Older sessions predate the coarse label column, and sessions created while
 * a caller omitted its User-Agent may have the same fallback. Recover the
 * label the next time that Device authenticates with a usable header. Keep the
 * raw header transient and never replace a label that was already recorded.
 */
function refreshUnknownDeviceLabel(database: VoxlyDatabase, sessionId: string, userAgent?: string) {
  const label = deviceLabel(userAgent);
  if (label === "Unknown device") return;

  const changed = database.sqlite
    .prepare("update sessions set label = ? where id = ? and (label is null or label = 'Unknown device')")
    .run(label, sessionId).changes;
  if (changed > 0) database.save();
}

type AuthenticationResult =
  | { status: "authenticated"; user: AuthUser; confirmsReplacement: boolean }
  | { status: "unconfirmed_rotation"; user: AuthUser; retiredTokenHash: string; currentTokenHash: string }
  | {
      status: "unauthorized";
      reason: "missing_cookie" | "unknown_token" | "revoked" | "expired" | "account_unavailable";
      sessionId?: string;
    }
  | { status: "reused"; userId: string; sessionId: string; retiredTokenHash: string };

/**
 * The complete answer an HTTP caller needs from authentication.
 *
 * The account id behind a reused token stays private to this module: the
 * adapter records the audit line without clearing cookies or revoking the
 * successor. A route only decides which of the two safe errors to send.
 */
export type HttpAuthenticationResult =
  { ok: true; user: AuthUser } | { ok: false; error: "unauthorized" | "session_reused" };

const sessionColumns = "id, token_hash, user_id, expires_at, revoked_at, last_seen_at, token_issued_at";

function authenticate(sqlite: DatabaseSync, sessionToken: string | undefined): AuthenticationResult {
  if (!sessionToken) {
    return { status: "unauthorized", reason: "missing_cookie" };
  }

  const tokenHash = hashToken(sessionToken);
  let session = one<SessionRow>(sqlite, `select ${sessionColumns} from sessions where token_hash = ?`, [tokenHash]);
  // Not the current value. It may be one this session has already retired,
  // which is a different situation from an unknown token and is answered
  // differently.
  let superseded = false;
  let unconfirmedRotation = false;
  if (!session) {
    const retired = one<{ session_id: string; superseded_at: string; replacement_seen_at: string | null }>(
      sqlite,
      "select session_id, superseded_at, replacement_seen_at from session_tokens where token_hash = ?",
      [tokenHash]
    );
    if (!retired) return { status: "unauthorized", reason: "unknown_token" };
    const reuseClock = retired.replacement_seen_at ?? retired.superseded_at;
    const retiredFor = Date.now() - new Date(reuseClock).getTime();
    session = one<SessionRow>(sqlite, `select ${sessionColumns} from sessions where id = ?`, [retired.session_id]);
    if (!session) return { status: "unauthorized", reason: "unknown_token" };
    if (session.revoked_at || new Date(session.expires_at).getTime() <= Date.now()) {
      return { status: "unauthorized", reason: session.revoked_at ? "revoked" : "expired", sessionId: session.id };
    }
    if (retiredFor > tokenGraceMs) {
      if (retired.replacement_seen_at) {
        // The replacement has returned on a later request, so delivery is no
        // longer an assumption. Seeing its predecessor after the grace window
        // requires rejecting this old credential, not revoking its successor.
        // A delayed request is not proof that another party holds the token.
        return { status: "reused", userId: session.user_id, sessionId: session.id, retiredTokenHash: tokenHash };
      }
      // Time alone cannot distinguish theft from a response that never reached
      // the browser. The HTTP adapter can retry delivery; transports that
      // cannot write a cookie still admit the Device without calling it theft.
      unconfirmedRotation = true;
    }
    superseded = true;
  }

  if (!session || session.revoked_at || new Date(session.expires_at).getTime() <= Date.now()) {
    return { status: "unauthorized", reason: session?.revoked_at ? "revoked" : "expired", sessionId: session?.id };
  }

  const user = one<SessionUserRow & { deleted_at: string | null }>(
    sqlite,
    "select id, nickname, role, banned_at, is_bot, deleted_at from users where id = ?",
    [session.user_id]
  );
  if (!user || user.banned_at || user.deleted_at) {
    return { status: "unauthorized", reason: "account_unavailable", sessionId: session.id };
  }

  const authUser: AuthUser = {
    id: user.id,
    nickname: user.nickname,
    role: user.role,
    bannedAt: user.banned_at,
    isBot: user.is_bot === 1,
    sessionId: session.id,
    sessionExpiresAt: session.expires_at,
    sessionLastSeenAt: session.last_seen_at,
    tokenIssuedAt: session.token_issued_at,
    // A retired value authenticates but must not perform an ordinary rotation:
    // its replacement either remains inside the concurrency grace window or
    // needs the delivery-recovery path below.
    tokenSuperseded: superseded
  };
  if (unconfirmedRotation) {
    return {
      status: "unconfirmed_rotation",
      user: authUser,
      retiredTokenHash: tokenHash,
      currentTokenHash: session.token_hash
    };
  }
  return { status: "authenticated", user: authUser, confirmsReplacement: !superseded };
}

/**
 * The ordinary HTTP identity: authenticate, and extend the session while the
 * caller is still using it, so an active member is never signed out mid-use.
 */
export function authenticateHttp(
  database: VoxlyDatabase,
  request: FastifyRequest,
  reply: FastifyReply,
  secureCookies: boolean
): HttpAuthenticationResult {
  const { sessionToken, result } = authenticateCookies(database, request.cookies);
  if (result.status === "reused") {
    reportStaleRejection(database, result);
    logAuthenticationRejection(request, result);
    return { ok: false, error: "session_reused" };
  }
  if (result.status === "unauthorized") {
    logAuthenticationRejection(request, result);
    return { ok: false, error: "unauthorized" };
  }

  if (result.status === "unconfirmed_rotation") {
    refreshUnknownDeviceLabel(database, result.user.sessionId, request.headers["user-agent"]);
    const touched = touchSession(database, result.user);
    if (sessionToken) {
      if (touched || expiringSoon(result.user.sessionExpiresAt)) renewSession(database, result.user);
      if (recoverUnconfirmedRotation(database, result, reply, secureCookies)) {
        clearObsoleteSessionCookies(database, request.cookies, reply, result.user.sessionId);
        request.log?.info(
          {
            event: "session.recovered",
            reason: "unconfirmed_delivery",
            sessionId: result.user.sessionId,
            requestId: request.id,
            transport: "http"
          },
          "Session delivery recovered"
        );
      }
    }
    return { ok: true, user: result.user };
  }

  const { user } = result;
  refreshUnknownDeviceLabel(database, user.sessionId, request.headers["user-agent"]);
  if (result.confirmsReplacement) confirmReplacementDelivery(database, user.sessionId);
  if (sessionToken) {
    // Renewal rides on the touch throttle: seen means still in use, and still
    // in use means the window starts again. The second clause is a floor rather
    // than a second policy — a session that somehow ended up close to expiry is
    // rescued on sight instead of waiting a quarter of an hour to be noticed.
    const touched = touchSession(database, user);
    const renewed = touched || expiringSoon(user.sessionExpiresAt);
    if (renewed) renewSession(database, user);
    const rotated = rotateTokenIfNeeded(database, user, sessionToken, reply, secureCookies);
    const legacy =
      request.cookies[hostSessionCookieName] === sessionToken || request.cookies[sessionCookieName] === sessionToken;
    if (!rotated && !user.tokenSuperseded && (legacy || renewed) && !user.isBot) {
      setSessionCookie(reply, sessionToken, secureCookies, new Date(user.sessionExpiresAt));
    }
    if (!user.isBot && !user.tokenSuperseded)
      clearObsoleteSessionCookies(database, request.cookies, reply, user.sessionId);
  }
  return { ok: true, user };
}

/**
 * Replace the token value while leaving the session alone.
 *
 * This is not re-authentication and the member notices nothing: same row, same
 * id, same expiry, everything bound to the session unchanged. Only the value in
 * the cookie is new, and the old one is remembered so that its later use can be
 * recognised rather than merely refused. See ADR-0015 and ADR-0016.
 */
export function rotateTokenIfNeeded(
  database: VoxlyDatabase,
  user: AuthUser,
  sessionToken: string,
  reply: FastifyReply,
  secure: boolean,
  now = new Date()
) {
  // Rotating on a retired value would retire the one the member is actually
  // holding, turning a single lost response into a chain of them.
  if (user.tokenSuperseded) return false;
  const issuedAt = user.tokenIssuedAt ? new Date(user.tokenIssuedAt).getTime() : 0;
  // A session predating this feature has no issue time. Treat the first sight
  // of it as the clock starting rather than rotating every such request.
  if (!issuedAt) {
    run(database.sqlite, "update sessions set token_issued_at = ? where id = ? and token_issued_at is null", [
      now.toISOString(),
      user.sessionId
    ]);
    database.save();
    user.tokenIssuedAt = now.toISOString();
    return false;
  }
  if (now.getTime() - issuedAt < tokenRotationMs) return false;

  const nextToken = createOpaqueToken();
  const currentHash = hashToken(sessionToken);
  database.sqlite.exec("begin immediate");
  try {
    // Guarded on the value we were shown, so two parallel requests that both
    // decide to rotate produce one rotation rather than two — the loser's
    // update matches nothing and it simply keeps the cookie it has.
    const claimed = one<{ id: string }>(database.sqlite, "select id from sessions where id = ? and token_hash = ?", [
      user.sessionId,
      currentHash
    ]);
    if (!claimed) {
      database.sqlite.exec("rollback");
      return false;
    }
    run(
      database.sqlite,
      "insert or replace into session_tokens (token_hash, session_id, superseded_at, replacement_seen_at) values (?, ?, ?, null)",
      [currentHash, user.sessionId, now.toISOString()]
    );
    run(database.sqlite, "update sessions set token_hash = ?, token_issued_at = ? where id = ?", [
      hashToken(nextToken),
      now.toISOString(),
      user.sessionId
    ]);
    // Retired values are only useful while the reuse question can still be
    // asked. Cleaning up here keeps the table bounded without a scheduled job.
    run(
      database.sqlite,
      `delete from session_tokens
       where replacement_seen_at < ?
          or not exists (
            select 1 from sessions
            where sessions.id = session_tokens.session_id
              and sessions.revoked_at is null
              and sessions.expires_at > ?
          )`,
      [new Date(now.getTime() - tokenMemoryMs).toISOString(), now.toISOString()]
    );
    database.sqlite.exec("commit");
  } catch (cause) {
    database.sqlite.exec("rollback");
    throw cause;
  }
  database.save();
  user.tokenIssuedAt = now.toISOString();
  setRotatedSessionCookie(reply, nextToken, secure, new Date(user.sessionExpiresAt));
  return true;
}

/**
 * Retry a rotation whose replacement never came back from the browser.
 *
 * The compare-and-swap on the current hash makes a parallel recovery burst
 * issue one replacement. Every abandoned candidate remains hashed in
 * `session_tokens`; once the new replacement is observed they all become
 * confirmed stale credentials together.
 */
function recoverUnconfirmedRotation(
  database: VoxlyDatabase,
  result: Extract<AuthenticationResult, { status: "unconfirmed_rotation" }>,
  reply: FastifyReply,
  secure: boolean,
  now = new Date()
) {
  const nextToken = createOpaqueToken();
  const nextHash = hashToken(nextToken);
  database.sqlite.exec("begin immediate");
  try {
    const pending = one<{ token_hash: string }>(
      database.sqlite,
      `select token_hash from session_tokens
       where token_hash = ? and session_id = ? and replacement_seen_at is null`,
      [result.retiredTokenHash, result.user.sessionId]
    );
    const current = one<{ token_hash: string }>(
      database.sqlite,
      "select token_hash from sessions where id = ? and revoked_at is null and token_hash = ?",
      [result.user.sessionId, result.currentTokenHash]
    );
    if (!pending || !current) {
      database.sqlite.exec("rollback");
      return false;
    }
    run(
      database.sqlite,
      "insert or ignore into session_tokens (token_hash, session_id, superseded_at, replacement_seen_at) values (?, ?, ?, null)",
      [current.token_hash, result.user.sessionId, now.toISOString()]
    );
    // This is one delivery attempt for the whole pending family. Moving its
    // grace clock together prevents a burst of requests carrying the same old
    // cookie from issuing a burst of different replacements.
    run(
      database.sqlite,
      "update session_tokens set superseded_at = ? where session_id = ? and replacement_seen_at is null",
      [now.toISOString(), result.user.sessionId]
    );
    run(database.sqlite, "update sessions set token_hash = ?, token_issued_at = ? where id = ? and token_hash = ?", [
      nextHash,
      now.toISOString(),
      result.user.sessionId,
      current.token_hash
    ]);
    database.sqlite.exec("commit");
  } catch (cause) {
    database.sqlite.exec("rollback");
    throw cause;
  }
  database.save();
  result.user.tokenIssuedAt = now.toISOString();
  setRotatedSessionCookie(reply, nextToken, secure, new Date(result.user.sessionExpiresAt));
  return true;
}

/**
 * A returned replacement is the evidence time alone could never provide — but
 * only once the browser has had time to write it down. Seen sooner, it may
 * still live only in memory, and a browser killed then reopens holding its
 * predecessor. See ADR-0033.
 */
function confirmReplacementDelivery(database: VoxlyDatabase, sessionId: string, now = new Date()) {
  const changed = database.sqlite
    .prepare(
      `update session_tokens set replacement_seen_at = ?
       where session_id = ? and replacement_seen_at is null and superseded_at <= ?`
    )
    .run(now.toISOString(), sessionId, new Date(now.getTime() - tokenPersistenceMs).toISOString()).changes;
  if (changed > 0) database.save();
}

/**
 * When this Device was last used, for the member's own list.
 *
 * Throttled rather than written per request: a write per request is a write per
 * request, and "within the last quarter of an hour" is as precise as a list of
 * Devices ever needs to be. Activity also drives the sliding expiry.
 */
export function touchSession(database: VoxlyDatabase, user: AuthUser, now = new Date()) {
  const lastSeen = user.sessionLastSeenAt ? new Date(user.sessionLastSeenAt).getTime() : 0;
  if (Number.isFinite(lastSeen) && now.getTime() - lastSeen < sessionTouchIntervalMs) return false;
  const seenAt = now.toISOString();
  run(database.sqlite, "update sessions set last_seen_at = ? where id = ?", [seenAt, user.sessionId]);
  database.save();
  user.sessionLastSeenAt = seenAt;
  return true;
}

/**
 * The same identity without the renewal, for a caller that is ending its
 * session rather than using it. Renewing a session on the way out would set a
 * fresh cookie the response is about to clear.
 */
export function authenticateWithoutRenewal(database: VoxlyDatabase, request: FastifyRequest) {
  const { result } = authenticateCookies(database, request.cookies);
  if (result.status === "reused" || result.status === "unauthorized") logAuthenticationRejection(request, result);
  return authenticatedUser(database, result);
}

/**
 * The Socket.IO handshake identity, read from the raw header. A handshake is
 * authenticated before any connection exists, so there is no Fastify request to
 * carry parsed cookies.
 */
export function authenticateSocket(
  database: VoxlyDatabase,
  cookieHeader: string | undefined,
  userAgent?: string,
  diagnostics?: { logger: FastifyRequest["log"]; requestId: string },
  /** Read only the `__Host-` names: an HTTPS installation's browser handshake. */
  protectedCookiesOnly = false
) {
  const cookies = parseCookieHeader(cookieHeader ?? "");
  const { result } = authenticateCookies(
    database,
    protectedCookiesOnly ? withoutUnprotectedSessionCookies(cookies) : cookies
  );
  if (diagnostics && (result.status === "reused" || result.status === "unauthorized")) {
    diagnostics.logger.info(
      {
        event: "session.rejected",
        reason: result.status === "reused" ? "stale_token" : result.reason,
        sessionId: result.sessionId,
        requestId: diagnostics.requestId,
        transport: "socket"
      },
      "Session authentication rejected"
    );
  }
  const user = authenticatedUser(database, result);
  if (user) refreshUnknownDeviceLabel(database, user.sessionId, userAgent);
  return user;
}

export function requireUser(
  database: VoxlyDatabase,
  request: FastifyRequest,
  reply: FastifyReply,
  secureCookies: boolean
) {
  const result = authenticateHttp(database, request, reply, secureCookies);
  if (!result.ok) {
    reply.code(401).send({ error: result.error });
    return null;
  }
  return result.user;
}

export function requireOwner(
  database: VoxlyDatabase,
  request: FastifyRequest,
  reply: FastifyReply,
  secureCookies: boolean
) {
  const user = requireUser(database, request, reply, secureCookies);
  if (!user) {
    return null;
  }
  if (user.role !== "owner") {
    reply.code(403).send({ error: "forbidden" });
    return null;
  }
  return user;
}

/** Close enough to expiry that it is renewed regardless of the touch throttle. */
function expiringSoon(expiresAt: string, now = Date.now()) {
  const remaining = new Date(expiresAt).getTime() - now;
  return Number.isFinite(remaining) && remaining < sessionRenewFloorMs;
}

/**
 * Push the expiry back out to a full window, every time the member is seen.
 *
 * The session slides rather than counting down. Somebody who keeps using Voxly
 * is never signed out — which for a self-hosted group chat is the only sensible
 * behaviour, and the alternative is asking people to prove who they are again
 * for no event that happened.
 *
 * Sliding also makes expiry mean one thing instead of two: a session ends
 * because nobody has used it for the whole window, and there is no separate
 * idle rule that could disagree with the absolute one.
 *
 * Throttled to the same interval as `touchSession` — this rides on it, so an
 * active member costs one write per quarter hour rather than one per request.
 */
function renewSession(database: VoxlyDatabase, user: AuthUser, now = new Date()) {
  const nextExpiresAt = sessionExpiry(now);
  run(database.sqlite, "update sessions set expires_at = ? where id = ?", [
    nextExpiresAt.toISOString(),
    user.sessionId
  ]);
  database.save();
  user.sessionExpiresAt = nextExpiresAt.toISOString();
}

/**
 * Revoke one session. The write is left unsaved so a caller that revokes as
 * part of a larger action persists it once, with the audit line it belongs to.
 */
export function revokeSession(sqlite: DatabaseSync, sessionId: string, now = new Date().toISOString()) {
  run(sqlite, "update sessions set revoked_at = ? where id = ?", [now, sessionId]);
}

/**
 * Revoke every live session but one. For a member clearing their account out
 * from a Device they are still sitting at — signing them out of the Device in
 * their hand as well would leave them with nothing to act from.
 */
export function revokeOtherSessionsForUser(
  sqlite: DatabaseSync,
  userId: string,
  keepSessionId: string,
  now = new Date().toISOString()
) {
  run(sqlite, "update sessions set revoked_at = ? where user_id = ? and id != ? and revoked_at is null", [
    now,
    userId,
    keepSessionId
  ]);
}

/** Revoke every live session an account holds; see `revokeSession` on saving. */
export function revokeSessionsForUser(sqlite: DatabaseSync, userId: string, now = new Date().toISOString()) {
  run(sqlite, "update sessions set revoked_at = ? where user_id = ? and revoked_at is null", [now, userId]);
}

/**
 * A member's own Devices: the sessions that could still be used, newest first.
 *
 * Revoked and expired rows are left out. The owner's console below deliberately
 * keeps them, because it answers a different question — this
 * one answers "what is signed in as me right now", and a list padded with dead
 * rows is one nobody reads.
 */
export function devicesForUser(sqlite: DatabaseSync, userId: string) {
  return all<DeviceRow>(
    sqlite,
    `select id, label, origin, created_at as createdAt, last_seen_at as lastSeenAt
     from sessions
     where user_id = ? and revoked_at is null and expires_at > ?
     order by coalesce(last_seen_at, created_at) desc`,
    [userId, new Date().toISOString()]
  );
}

export interface DeviceRow extends Record<string, unknown> {
  id: string;
  label: string | null;
  origin: SessionOrigin | null;
  createdAt: string;
  lastSeenAt: string | null;
}

/**
 * Revoke one of the caller's own Devices. Scoped to the owning account in the
 * statement itself rather than by a check beforehand, so a member cannot close
 * somebody else's session by guessing an id.
 */
export function revokeOwnDevice(database: VoxlyDatabase, userId: string, sessionId: string) {
  const session = one<{ id: string }>(
    database.sqlite,
    "select id from sessions where id = ? and user_id = ? and revoked_at is null",
    [sessionId, userId]
  );
  if (!session) return false;
  revokeSession(database.sqlite, sessionId);
  return true;
}

/**
 * Every session ever issued, newest first, for the owner's session console. The
 * Music bot's retired ones are the exception: `bots.ts` deletes them.
 */
export function allSessions(sqlite: DatabaseSync) {
  return all<SessionSummary>(
    sqlite,
    `select sessions.id, sessions.user_id as userId, users.nickname,
      sessions.created_at as createdAt, sessions.expires_at as expiresAt,
      sessions.revoked_at as revokedAt
     from sessions
     join users on users.id = sessions.user_id
     order by sessions.created_at desc`
  );
}

/**
 * Remember the first stale rejection per retired credential in the same
 * transaction as its audit event. No credential enters diagnostic output.
 */
function reportStaleRejection(database: VoxlyDatabase, result: Extract<AuthenticationResult, { status: "reused" }>) {
  database.sqlite.exec("begin immediate");
  try {
    recordStaleRejection(database, result);
    database.sqlite.exec("commit");
  } catch (cause) {
    database.sqlite.exec("rollback");
    throw cause;
  }
  database.save();
}

/** Joins the caller's transaction, including explicit logout. */
function recordStaleRejection(database: VoxlyDatabase, result: Extract<AuthenticationResult, { status: "reused" }>) {
  const changed = database.sqlite
    .prepare("update session_tokens set stale_rejected_at = ? where token_hash = ? and stale_rejected_at is null")
    .run(new Date().toISOString(), result.retiredTokenHash).changes;
  if (changed) audit(database, null, "session.stale_rejected", result.userId, undefined, result.sessionId);
}

/**
 * Transports without an HTTP error body still record stale rejection once.
 */
function authenticatedUser(database: VoxlyDatabase, result: AuthenticationResult) {
  if (result.status === "authenticated") {
    if (result.confirmsReplacement) confirmReplacementDelivery(database, result.user.sessionId);
    return result.user;
  }
  if (result.status === "unconfirmed_rotation") return result.user;
  if (result.status === "reused") reportStaleRejection(database, result);
  return null;
}

export const sessionRotatedHeaderName = "X-Voxly-Session-Rotated";

function setRotatedSessionCookie(reply: FastifyReply, token: string, secure: boolean, expires: Date) {
  setSessionCookie(reply, token, secure, expires);
  reply.header(sessionRotatedHeaderName, "1");
}

export function setSessionCookie(reply: FastifyReply, token: string, secure: boolean, expires = sessionExpiry()) {
  reply.setCookie(sessionCookieNameFor(token, secure), token, {
    httpOnly: true,
    secure,
    // `lax` rather than `strict`: invite and claim links are navigated to from
    // outside, and `strict` would present those arrivals as signed out. It
    // already refuses the cross-site POST that CSRF needs.
    sameSite: "lax",
    path: "/",
    expires
  });
}

export function clearSessionCookie(reply: FastifyReply, cookies: SessionCookies = {}) {
  for (const name of Object.keys(cookies)) {
    if (sessionCookiePattern.test(name)) {
      reply.clearCookie(name, { path: "/", secure: name.startsWith("__Host-") });
    }
  }
}

function authenticateCookies(database: VoxlyDatabase, cookies: SessionCookies) {
  const sessionToken = readSessionToken(database.sqlite, cookies);
  const result = authenticate(database.sqlite, sessionToken);
  if (
    result.status === "unauthorized" &&
    !sessionToken &&
    Object.keys(cookies).some((name) => sessionCookiePattern.test(name))
  ) {
    result.reason = "unknown_token";
  }
  return { sessionToken, result };
}

function logAuthenticationRejection(
  request: FastifyRequest,
  result: Extract<AuthenticationResult, { status: "reused" | "unauthorized" }>
) {
  request.log?.info(
    {
      event: "session.rejected",
      reason: result.status === "reused" ? "stale_token" : result.reason,
      sessionId: result.sessionId,
      requestId: request.id,
      transport: "http"
    },
    "Session authentication rejected"
  );
}

function clearObsoleteSessionCookies(
  database: VoxlyDatabase,
  cookies: SessionCookies,
  reply: FastifyReply,
  sessionId: string
) {
  for (const [name, token] of Object.entries(cookies)) {
    if (!sessionCookiePattern.test(name)) continue;
    const legacy = name === sessionCookieName || name === hostSessionCookieName;
    const current =
      token &&
      name === sessionCookieNameFor(token, name.startsWith("__Host-")) &&
      one(
        database.sqlite,
        "select id from sessions where token_hash = ? and id = ? and revoked_at is null and expires_at > ?",
        [hashToken(token), sessionId, new Date().toISOString()]
      );
    if (legacy || !current) reply.clearCookie(name, { path: "/", secure: name.startsWith("__Host-") });
  }
}

/** End only Sessions for which this browser presents an accepted credential. */
export function logoutBrowserSessions(database: VoxlyDatabase, request: FastifyRequest) {
  const closed = new Set<string>();
  database.sqlite.exec("begin immediate");
  try {
    for (const cookie of cookieCandidates(request.cookies)) {
      const result = authenticate(database.sqlite, cookie.token);
      if (result.status === "reused") {
        recordStaleRejection(database, result);
        logAuthenticationRejection(request, result);
      }
      if (result.status !== "authenticated" && result.status !== "unconfirmed_rotation") continue;
      const { user } = result;
      if (closed.has(user.sessionId)) continue;
      revokeSession(database.sqlite, user.sessionId);
      audit(database, user.id, "session.logged_out", user.id, undefined, user.sessionId);
      closed.add(user.sessionId);
    }
    database.sqlite.exec("commit");
  } catch (cause) {
    database.sqlite.exec("rollback");
    throw cause;
  }
  database.save();
  return closed;
}

function sessionExpiry(now = new Date()) {
  return new Date(now.getTime() + sessionDays * 24 * 60 * 60 * 1000);
}

/**
 * A malformed percent-escape must not be fatal.
 *
 * `decodeURIComponent` throws `URIError` on input like `%ZZ`, and this parser runs
 * inside the Socket.IO handshake middleware before any session exists. Socket.IO
 * invokes that middleware from an async caller, so a throw here surfaces as an
 * unhandled rejection and takes the process down — an unauthenticated remote kill.
 * `@fastify/cookie` on the HTTP path is lenient and yields the raw value, so
 * degrading the same way keeps the two paths reading a header identically.
 */
function safeDecodeCookieComponent(value: string) {
  try {
    return decodeURIComponent(value);
  } catch {
    return value;
  }
}

function parseCookieHeader(header: string) {
  return Object.fromEntries(
    header
      .split(";")
      .map((part) => part.trim())
      .filter(Boolean)
      .map((part) => {
        const index = part.indexOf("=");
        return index === -1
          ? [part, ""]
          : [safeDecodeCookieComponent(part.slice(0, index)), safeDecodeCookieComponent(part.slice(index + 1))];
      })
  );
}
