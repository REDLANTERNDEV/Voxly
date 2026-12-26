/**
 * How the bot gets in without a human.
 *
 * It holds the operator's credential rather than a session, and trades it at
 * `POST /api/bot/sessions` for one ordinary session per Music bot account. From
 * there on it is an ordinary member: the session goes on the handshake as the
 * cookie the server named, and every authorization check on the other side is
 * the one that already applies to everyone else.
 *
 * The exchange is re-run on every reconnect rather than cached, which is also
 * how a server created after the bot started gets picked up.
 */

import type { BotEnvironment } from "./config.js";

export interface BotSession {
  serverId: string;
  userId: string;
  nickname: string;
  /** Raw session token. Never log this. */
  token: string;
  expiresAt: string;
}

export interface BotCredentials {
  /** The server names its own session cookie; the bot does not assume one. */
  cookieName: string;
  sessions: BotSession[];
}

export type FetchLike = (
  url: string,
  init: { method: string; headers: Record<string, string>; signal?: AbortSignal }
) => Promise<{
  status: number;
  json: () => Promise<unknown>;
}>;

export function parseBotCredentials(value: unknown): BotCredentials {
  if (!isRecord(value) || typeof value.cookieName !== "string" || !Array.isArray(value.sessions)) {
    throw new Error("The bot session response did not have the expected shape.");
  }
  return {
    cookieName: value.cookieName,
    sessions: value.sessions.map((session) => {
      if (
        !isRecord(session) ||
        typeof session.serverId !== "string" ||
        typeof session.userId !== "string" ||
        typeof session.nickname !== "string" ||
        typeof session.token !== "string" ||
        typeof session.expiresAt !== "string"
      ) {
        throw new Error("The bot session response did not have the expected shape.");
      }
      return {
        serverId: session.serverId,
        userId: session.userId,
        nickname: session.nickname,
        token: session.token,
        expiresAt: session.expiresAt
      };
    })
  };
}

/** A reconnect waits for an exchange already under way, so none may hang without end. */
const exchangeTimeoutMs = 60_000;

export async function requestBotCredentials(
  environment: BotEnvironment,
  fetchImpl: FetchLike = globalThis.fetch as unknown as FetchLike
): Promise<BotCredentials> {
  const response = await fetchImpl(`${environment.serverUrl}/api/bot/sessions`, {
    method: "POST",
    headers: { authorization: `Bearer ${environment.token}` },
    signal: AbortSignal.timeout(exchangeTimeoutMs)
  });

  if (response.status === 401) {
    throw new Error("The Voxly server rejected VOXLY_BOT_TOKEN.");
  }
  if (response.status === 404) {
    throw new Error("The Voxly server has no bot credential configured; set VOXLY_BOT_TOKEN there too.");
  }
  if (response.status !== 201) {
    // The status is the whole diagnosis here, and the body may carry a token.
    throw new Error(`The Voxly server answered the bot session exchange with ${response.status}.`);
  }

  return parseBotCredentials(await response.json());
}

export interface BotSessions {
  /** Trades the operator credential for a new session per account. */
  exchange: () => Promise<BotCredentials>;
  /** The newest token for one server's account. Read it per request, not once. */
  tokenFor: (serverId: string) => string | undefined;
  /** A token to present instead of one the server has just refused. */
  replace: (serverId: string, refusedToken: string) => Promise<string>;
}

/**
 * The newest session of every bot account, shared by everything that needs one.
 *
 * An exchange mints a session for every account and retires the previous ones,
 * so two that overlap leave whoever ran the first holding retired tokens. There
 * is therefore one source: a caller that asks during an exchange gets that
 * exchange's result.
 *
 * A socket is authorized at its handshake and never again, so it outlives its
 * session. HTTP calls are not so lucky: a token retired or expired underneath
 * one is refused, and for the Music bot that means a Set that quietly runs
 * without TURN. Usually a newer token is already here, so `replace` runs an
 * exchange of its own only when the refused token was the newest.
 */
export function createBotSessions(
  environment: BotEnvironment,
  requestCredentials: (environment: BotEnvironment) => Promise<BotCredentials> = requestBotCredentials
): BotSessions {
  let newest: BotCredentials | null = null;
  let running: Promise<BotCredentials> | null = null;

  function exchange() {
    running ??= requestCredentials(environment)
      .then((credentials) => (newest = credentials))
      .finally(() => {
        running = null;
      });
    return running;
  }

  const tokenFor = (serverId: string) => newest?.sessions.find((entry) => entry.serverId === serverId)?.token;

  return {
    exchange,
    tokenFor,
    async replace(serverId, refusedToken) {
      // An exchange under way may be what retired the refused token. If it
      // fails, the one below reports why.
      await running?.catch(() => {});
      const known = tokenFor(serverId);
      if (known !== undefined && known !== refusedToken) return known;
      await exchange();
      const token = tokenFor(serverId);
      if (token === undefined) {
        throw new Error(`The Voxly server no longer has a Music bot account for server ${serverId}.`);
      }
      return token;
    }
  };
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}
