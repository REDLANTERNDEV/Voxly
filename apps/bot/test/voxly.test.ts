import assert from "node:assert/strict";
import type { BotEnvironment } from "../src/config.js";
import { describe, it } from "node:test";
import { createBotSessions } from "../src/credentials.js";
import { fetchIceServers, fetchRtcConfig, type FetchJson } from "../src/voxly.js";

const environment: BotEnvironment = {
  serverUrl: "http://127.0.0.1:3000",
  token: "a-bot-token-that-is-long-enough",
  extractorPath: "yt-dlp",
  encoderPath: "ffmpeg",
  extractorClient: ""
};

function session(serverId: string, token: string) {
  return { serverId, userId: `user-${serverId}`, nickname: "Music", token, expiresAt: "2026-01-01T01:00:00.000Z" };
}

function fetchDouble(responses: Array<{ status: number; body?: unknown }>) {
  const calls: Array<{ url: string; cookie: string }> = [];
  const fetchImpl: FetchJson = async (url, init) => {
    calls.push({ url, cookie: init.headers.cookie ?? "" });
    const next = responses[calls.length - 1] ?? responses.at(-1)!;
    return { ok: next.status >= 200 && next.status < 300, status: next.status, json: async () => next.body ?? {} };
  };
  return { fetchImpl, calls };
}

describe("reading the RTC configuration", () => {
  it("presents the session as the cookie the server named", async () => {
    const { fetchImpl, calls } = fetchDouble([{ status: 200, body: { iceServers: [{ urls: "stun:example.test" }] } }]);

    const servers = await fetchIceServers({
      serverUrl: environment.serverUrl,
      cookieName: "voxly_session",
      sessionToken: "token-one",
      fetchImpl
    });

    assert.deepEqual(servers, [{ urls: "stun:example.test" }]);
    assert.equal(calls[0].url, "http://127.0.0.1:3000/api/rtc/config");
    assert.equal(calls[0].cookie, "voxly_session=token-one");
  });

  it("reports when the credentials expire, so a long Set can refresh them", async () => {
    const { fetchImpl } = fetchDouble([
      { status: 200, body: { iceServers: [{ urls: "turn:example.test" }], expiresAt: 1_700_003_600 } }
    ]);
    assert.deepEqual(
      await fetchRtcConfig({ serverUrl: environment.serverUrl, cookieName: "c", sessionToken: "t", fetchImpl }),
      { iceServers: [{ urls: "turn:example.test" }], expiresAt: 1_700_003_600 }
    );
    const { fetchImpl: withoutExpiry } = fetchDouble([{ status: 200, body: { iceServers: [] } }]);
    assert.deepEqual(
      await fetchRtcConfig({
        serverUrl: environment.serverUrl,
        cookieName: "c",
        sessionToken: "t",
        fetchImpl: withoutExpiry
      }),
      { iceServers: [], expiresAt: null }
    );
  });

  it("answers with no servers rather than a shape nobody can use", async () => {
    for (const body of [{}, { iceServers: null }, "not an object"]) {
      const { fetchImpl } = fetchDouble([{ status: 200, body }]);
      assert.deepEqual(
        await fetchIceServers({ serverUrl: environment.serverUrl, cookieName: "c", sessionToken: "t", fetchImpl }),
        []
      );
    }
  });

  it("re-authenticates once when the session has expired underneath it", async () => {
    // A socket is authorized at its handshake and never again, so it outlives
    // the hour its session lasts. Without this, every Set after that hour would
    // silently run with no TURN.
    const sessions = createBotSessions(environment, async () => ({
      cookieName: "voxly_session",
      sessions: [session("one", "fresh")]
    }));
    const { fetchImpl, calls } = fetchDouble([
      { status: 401 },
      { status: 200, body: { iceServers: [{ urls: "turn:example.test", username: "u", credential: "c" }] } }
    ]);

    const servers = await fetchIceServers({
      serverUrl: environment.serverUrl,
      cookieName: "voxly_session",
      sessionToken: "stale",
      refreshSession: (refusedToken) => sessions.replace("one", refusedToken),
      fetchImpl
    });

    assert.equal(servers.length, 1);
    assert.deepEqual(
      calls.map((call) => call.cookie),
      ["voxly_session=stale", "voxly_session=fresh"]
    );
    assert.equal(sessions.tokenFor("one"), "fresh");
  });

  it("limits how long the read may take, because leaving a room can wait for it", async () => {
    const { fetchImpl } = fetchDouble([{ status: 200, body: { iceServers: [] } }]);
    let signal: AbortSignal | undefined;
    await fetchRtcConfig({
      serverUrl: environment.serverUrl,
      cookieName: "c",
      sessionToken: "t",
      fetchImpl: (url, init) => {
        signal = init.signal;
        return fetchImpl(url, init);
      }
    });
    assert.ok(signal instanceof AbortSignal);
  });

  it("does not retry a refusal that a fresh session would not fix", async () => {
    let refreshes = 0;
    const { fetchImpl, calls } = fetchDouble([{ status: 500 }]);

    await assert.rejects(
      fetchIceServers({
        serverUrl: environment.serverUrl,
        cookieName: "voxly_session",
        sessionToken: "token-one",
        refreshSession: async () => {
          refreshes += 1;
          return "fresh";
        },
        fetchImpl
      }),
      /failed with 500/
    );

    assert.equal(refreshes, 0);
    assert.equal(calls.length, 1);
  });

  it("reports the status and never the body, which may carry a credential", async () => {
    const { fetchImpl } = fetchDouble([{ status: 403, body: { token: "a-secret-that-must-not-be-logged" } }]);

    await assert.rejects(
      fetchIceServers({ serverUrl: environment.serverUrl, cookieName: "c", sessionToken: "t", fetchImpl }),
      (error: Error) => error.message === "GET /api/rtc/config failed with 403"
    );
  });
});

describe("replacing a session without reconnecting", () => {
  /** A server that, like the real one, honours only what its newest exchange minted. */
  function exchangingServer(serverIds = ["one", "two"]) {
    const server = { serverIds, exchanges: 0, hold: null as Promise<void> | null };
    const sessions = createBotSessions(environment, async () => {
      server.exchanges += 1;
      const minted = server.exchanges;
      await server.hold;
      return {
        cookieName: "voxly_session",
        sessions: server.serverIds.map((serverId) => session(serverId, `${serverId}-${minted}`))
      };
    });
    return { server, sessions };
  }

  it("hands back the token for this account, not another server's", async () => {
    const { sessions } = exchangingServer();

    assert.equal(await sessions.replace("two", "stale"), "two-1");
    assert.equal(sessions.tokenFor("two"), "two-1");
  });

  it("says so when the account has gone rather than presenting somebody else's", async () => {
    const { sessions } = exchangingServer(["one"]);

    await assert.rejects(sessions.replace("two", "stale"), /no longer has a Music bot account for server two/);
    assert.equal(sessions.tokenFor("two"), undefined);
  });

  it("uses the newer token a sync already brought instead of retiring it", async () => {
    // Every sync retires the token a connected account was using. Answering that
    // with another exchange would retire what the sync had just been given.
    const { server, sessions } = exchangingServer();
    await sessions.exchange();
    await sessions.exchange();

    assert.equal(await sessions.replace("one", "one-1"), "one-2");
    assert.equal(server.exchanges, 2);
    assert.equal(await sessions.replace("one", "one-2"), "one-3", "the newest itself was refused");
    assert.equal(server.exchanges, 3);
  });

  it("never runs two exchanges at once", async () => {
    const { server, sessions } = exchangingServer();
    await sessions.exchange();
    let release = () => {};
    server.hold = new Promise<void>((resolve) => (release = resolve));

    // The server has retired "one-1" already; its answer is still on the way.
    const sync = sessions.exchange();
    const other = sessions.exchange();
    const replaced = sessions.replace("one", "one-1");
    release();

    assert.equal(await sync, await other);
    assert.equal(await replaced, "one-2");
    assert.equal(server.exchanges, 2);
  });

  it("tries again itself when the exchange it waited for failed", async () => {
    let attempts = 0;
    const sessions = createBotSessions(environment, async () => {
      attempts += 1;
      if (attempts === 1) throw new Error("connect ECONNREFUSED");
      return { cookieName: "voxly_session", sessions: [session("one", "fresh")] };
    });
    const failed = sessions.exchange();
    const replaced = sessions.replace("one", "stale");

    await assert.rejects(failed, /ECONNREFUSED/);
    assert.equal(await replaced, "fresh");
  });
});
