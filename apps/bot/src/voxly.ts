/**
 * The parts of Voxly's HTTP surface the bot reads once it has a session.
 *
 * Everything here is a request a browser makes too. The bot has no private
 * endpoint and no database: if a person could not obtain it with their own
 * session, neither can the bot.
 */

export interface IceServer {
  urls: string | string[];
  username?: string;
  credential?: string;
}

export type FetchJson = (
  url: string,
  init: { headers: Record<string, string>; signal?: AbortSignal }
) => Promise<{
  ok: boolean;
  status: number;
  json: () => Promise<unknown>;
}>;

export interface VoxlyHttp {
  serverUrl: string;
  cookieName: string;
  sessionToken: string;
  /**
   * Obtains a session to use instead of the refused one. Bot sessions last an
   * hour at most and a live socket outlives one, because a socket is authorized
   * at its handshake and never again — so an HTTP call is what finds the
   * credential gone.
   */
  refreshSession?: (refusedToken: string) => Promise<string>;
  fetchImpl?: FetchJson;
}

/**
 * TURN credentials are short-lived and minted per user, so they are fetched at
 * the start of a Set rather than cached across one.
 *
 * Failing to reach the endpoint is not fatal: an empty list still connects two
 * peers that can see each other directly, which is the common self-hosted case,
 * and refusing to play at all would be a worse answer than playing without
 * TURN. A rejected session is worth one retry first, though — silently dropping
 * TURN for every Set after the bot's first hour is exactly the kind of slow
 * failure nobody would connect back to a session lifetime.
 */
export async function fetchIceServers(http: VoxlyHttp): Promise<IceServer[]> {
  return (await fetchRtcConfig(http)).iceServers;
}

/** The servers and when their TURN credentials run out (epoch seconds), if they do. */
export interface RtcConfig {
  iceServers: IceServer[];
  expiresAt: number | null;
}

/** The same read, keeping the expiry so a Set that outlasts it can refresh. */
export async function fetchRtcConfig(http: VoxlyHttp): Promise<RtcConfig> {
  const config = await getJsonAuthenticated(http, "/api/rtc/config");
  if (typeof config !== "object" || config === null) return { iceServers: [], expiresAt: null };
  const { iceServers, expiresAt } = config as { iceServers?: unknown; expiresAt?: unknown };
  return {
    iceServers: Array.isArray(iceServers) ? (iceServers as IceServer[]) : [],
    expiresAt: typeof expiresAt === "number" && Number.isFinite(expiresAt) ? expiresAt : null
  };
}

async function getJsonAuthenticated(http: VoxlyHttp, path: string) {
  const response = await get(http, path, http.sessionToken);
  if (response.status !== 401 || !http.refreshSession) {
    return readJson(response, path);
  }
  return readJson(await get(http, path, await http.refreshSession(http.sessionToken)), path);
}

/** A Summon waits for this read, and leaving the room waits for the Summon. */
const readTimeoutMs = 10_000;

function get(http: VoxlyHttp, path: string, sessionToken: string) {
  const fetchImpl = http.fetchImpl ?? (globalThis.fetch as unknown as FetchJson);
  return fetchImpl(`${http.serverUrl}${path}`, {
    // The session travels as the cookie the server named, exactly as it does on
    // the handshake. Never as a query parameter: that is a token in a log line.
    headers: { cookie: `${http.cookieName}=${sessionToken}` },
    signal: AbortSignal.timeout(readTimeoutMs)
  });
}

async function readJson(response: { ok: boolean; status: number; json: () => Promise<unknown> }, path: string) {
  if (!response.ok) {
    // The status, never the body: a failed request against this endpoint has
    // nothing worth logging that is not a credential.
    throw new Error(`GET ${path} failed with ${response.status}`);
  }
  return await response.json();
}
