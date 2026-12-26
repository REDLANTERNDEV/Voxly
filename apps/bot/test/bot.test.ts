import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { resolveBotEnvironment, type BotEnvironment } from "../src/config.js";
import { parseBotCredentials, requestBotCredentials, type BotSession, type FetchLike } from "../src/credentials.js";
import {
  createMusicBotPresence,
  detachTimeoutMs,
  handshakeTimeoutMs,
  retryDelayMs,
  type AttachToServer,
  type BotSocket
} from "../src/presence.js";

const environment: BotEnvironment = {
  serverUrl: "http://127.0.0.1:3000",
  token: "a-bot-token-that-is-long-enough",
  extractorPath: "yt-dlp",
  encoderPath: "ffmpeg",
  extractorClient: ""
};

function session(serverId: string): BotSession {
  return {
    serverId,
    userId: `user-${serverId}`,
    nickname: "Music",
    token: `token-${serverId}`,
    expiresAt: "2026-01-01T01:00:00.000Z"
  };
}

/**
 * A socket double that records what the supervisor did to it. `connects`
 * decides whether the handshake succeeds, which is the difference between a
 * server that is reachable and one that answers HTTP but refuses the upgrade.
 */
function socketDouble(connects = true, answers = true) {
  const listeners = new Map<string, Array<(payload?: unknown) => void>>();
  const state = { disconnected: false };
  const add = (event: string, handler: (payload?: unknown) => void) => {
    listeners.set(event, [...(listeners.get(event) ?? []), handler]);
  };
  const socket = {
    // As on a real client: up from the handshake until something closes it.
    connected: false,
    on(event: string, handler: (payload?: unknown) => void) {
      add(event, handler);
      return socket;
    },
    once(event: string, handler: (payload?: unknown) => void) {
      add(event, handler);
      // The supervisor waits for the handshake before wiring anything else, so
      // the double has to answer it rather than sit silent.
      if (answers && event === (connects ? "connect" : "connect_error")) {
        queueMicrotask(() => {
          socket.connected = connects;
          handler(new Error("websocket error"));
        });
      }
      return socket;
    },
    removeAllListeners() {
      listeners.clear();
      return socket;
    },
    disconnect() {
      state.disconnected = true;
      socket.connected = false;
      return socket;
    }
  };
  return {
    socket: socket as unknown as BotSocket,
    state,
    emit(event: string) {
      if (event === "connect") socket.connected = true;
      if (event === "disconnect") socket.connected = false;
      for (const handler of listeners.get(event) ?? []) handler();
    }
  };
}

describe("bot environment", () => {
  it("names every missing value at once instead of one per restart", () => {
    assert.throws(() => resolveBotEnvironment({}), /VOXLY_SERVER_URL and VOXLY_BOT_TOKEN/);
    assert.throws(() => resolveBotEnvironment({ VOXLY_BOT_TOKEN: "x" }), /VOXLY_SERVER_URL/);
    assert.throws(() => resolveBotEnvironment({ VOXLY_SERVER_URL: "http://x.test" }), /VOXLY_BOT_TOKEN/);
  });

  it("refuses a server address that is not an http URL", () => {
    assert.throws(() => resolveBotEnvironment({ VOXLY_SERVER_URL: "voxly.test", VOXLY_BOT_TOKEN: "x" }), /not a URL/);
    assert.throws(
      () => resolveBotEnvironment({ VOXLY_SERVER_URL: "ws://voxly.test", VOXLY_BOT_TOKEN: "x" }),
      /http or https/
    );
  });

  it("stores one normalized form of the server address", () => {
    assert.deepEqual(
      resolveBotEnvironment({ VOXLY_SERVER_URL: " https://chat.example.com/ ", VOXLY_BOT_TOKEN: " secret " }),
      {
        serverUrl: "https://chat.example.com",
        token: "secret",
        extractorPath: "yt-dlp",
        encoderPath: "ffmpeg",
        extractorClient: ""
      }
    );
  });

  it("finds the extractor and the encoder on PATH unless told otherwise", () => {
    // The default is a bare command name on purpose. An absolute path baked in
    // here would be a path that works on whichever machine wrote it.
    const base = { VOXLY_SERVER_URL: "https://chat.example.com", VOXLY_BOT_TOKEN: "secret" };

    assert.deepEqual(
      [resolveBotEnvironment(base).extractorPath, resolveBotEnvironment(base).encoderPath],
      ["yt-dlp", "ffmpeg"]
    );
    const configured = resolveBotEnvironment({
      ...base,
      VOXLY_YTDLP_PATH: " /opt/bin/yt-dlp ",
      VOXLY_FFMPEG_PATH: "/opt/bin/ffmpeg"
    });
    assert.equal(configured.extractorPath, "/opt/bin/yt-dlp");
    assert.equal(configured.encoderPath, "/opt/bin/ffmpeg");
  });

  it("carries the upstream client the operator chose, and refuses a strange one", () => {
    // It reaches yt-dlp as an argument. The value is the operator's, and the
    // vocabulary is yt-dlp's, so what is checked is the shape rather than the
    // meaning.
    const base = { VOXLY_SERVER_URL: "https://chat.example.com", VOXLY_BOT_TOKEN: "secret" };

    assert.equal(resolveBotEnvironment(base).extractorClient, "");
    assert.equal(
      resolveBotEnvironment({ ...base, VOXLY_YTDLP_CLIENT: "web_safari,tv" }).extractorClient,
      "web_safari,tv"
    );
    assert.throws(() => resolveBotEnvironment({ ...base, VOXLY_YTDLP_CLIENT: "web; rm -rf /" }), /VOXLY_YTDLP_CLIENT/);
  });
});

describe("bot credentials", () => {
  function fetchDouble(status: number, body: unknown) {
    const calls: Array<{ url: string; headers: Record<string, string> }> = [];
    const fetchImpl: FetchLike = async (url, init) => {
      calls.push({ url, headers: init.headers });
      return { status, json: async () => body };
    };
    return { fetchImpl, calls };
  }

  it("presents the credential as a bearer header on the exchange endpoint", async () => {
    const { fetchImpl, calls } = fetchDouble(201, { cookieName: "voxly_session", sessions: [session("one")] });

    const credentials = await requestBotCredentials(environment, fetchImpl);

    assert.equal(calls[0].url, "http://127.0.0.1:3000/api/bot/sessions");
    assert.equal(calls[0].headers.authorization, `Bearer ${environment.token}`);
    assert.equal(credentials.cookieName, "voxly_session");
    assert.deepEqual(
      credentials.sessions.map((entry) => entry.serverId),
      ["one"]
    );
  });

  it("limits how long an exchange may take, because a reconnect waits for it", async () => {
    let signal: AbortSignal | undefined;
    const { fetchImpl } = fetchDouble(201, { cookieName: "voxly_session", sessions: [] });
    await requestBotCredentials(environment, (url, init) => {
      signal = init.signal;
      return fetchImpl(url, init);
    });
    assert.ok(signal instanceof AbortSignal);
  });

  it("says which side is misconfigured rather than reporting a bare status", async () => {
    await assert.rejects(
      requestBotCredentials(environment, fetchDouble(401, {}).fetchImpl),
      /rejected VOXLY_BOT_TOKEN/
    );
    await assert.rejects(
      requestBotCredentials(environment, fetchDouble(404, {}).fetchImpl),
      /no bot credential configured/
    );
    await assert.rejects(requestBotCredentials(environment, fetchDouble(500, {}).fetchImpl), /answered .* with 500/);
  });

  it("rejects a response that does not carry a usable session", () => {
    assert.throws(() => parseBotCredentials(null), /expected shape/);
    assert.throws(() => parseBotCredentials({ sessions: [] }), /expected shape/);
    assert.throws(
      () => parseBotCredentials({ cookieName: "voxly_session", sessions: [{ serverId: "one" }] }),
      /expected shape/
    );
    assert.deepEqual(parseBotCredentials({ cookieName: "voxly_session", sessions: [] }).sessions, []);
  });
});

describe("bot presence", () => {
  it("backs off further each attempt and stops growing at a minute", () => {
    assert.equal(retryDelayMs(1), 1000);
    assert.equal(retryDelayMs(2), 2000);
    assert.equal(retryDelayMs(3), 4000);
    assert.equal(retryDelayMs(20), 60_000);
  });

  it("opens one connection per bot account, carrying the cookie the server named", async () => {
    const opened: Array<{ serverUrl: string; cookieName: string; token: string }> = [];
    const presence = createMusicBotPresence({
      environment,
      log: () => {},
      requestCredentials: async () => ({ cookieName: "voxly_session", sessions: [session("one"), session("two")] }),
      connect: (serverUrl, cookieName, entry) => {
        opened.push({ serverUrl, cookieName, token: entry.token });
        return socketDouble().socket;
      }
    });

    await presence.start();

    assert.deepEqual(presence.connectedServerIds(), ["one", "two"]);
    assert.deepEqual(
      opened.map((entry) => entry.token),
      ["token-one", "token-two"]
    );
    assert.equal(
      opened.every((entry) => entry.cookieName === "voxly_session"),
      true
    );
    assert.equal(
      opened.every((entry) => entry.serverUrl === environment.serverUrl),
      true
    );
    presence.stop();
  });

  it("waits for a server that is not up yet instead of exiting", async () => {
    const waits: number[] = [];
    let attempts = 0;
    const presence = createMusicBotPresence({
      environment,
      log: () => {},
      wait: async (milliseconds) => {
        waits.push(milliseconds);
      },
      requestCredentials: async () => {
        attempts += 1;
        if (attempts < 3) throw new Error("connect ECONNREFUSED");
        return { cookieName: "voxly_session", sessions: [session("one")] };
      },
      connect: () => socketDouble().socket
    });

    await presence.start();

    assert.deepEqual(waits, [1000, 2000]);
    assert.deepEqual(presence.connectedServerIds(), ["one"]);
    presence.stop();
  });

  it("re-authenticates after a drop rather than replaying the session it held", async () => {
    const doubles: ReturnType<typeof socketDouble>[] = [];
    const waits: number[] = [];
    let exchanges = 0;
    const presence = createMusicBotPresence({
      environment,
      log: () => {},
      wait: async (milliseconds) => {
        waits.push(milliseconds);
      },
      requestCredentials: async () => {
        exchanges += 1;
        return {
          cookieName: "voxly_session",
          sessions: [
            { ...session("one"), token: `token-${exchanges}` },
            { ...session("two"), token: `token-${exchanges}` }
          ]
        };
      },
      connect: () => {
        const double = socketDouble();
        doubles.push(double);
        return double.socket;
      }
    });
    await presence.start();

    doubles[0].emit("disconnect");
    await new Promise((resolve) => setTimeout(resolve, 0));

    assert.equal(exchanges, 2, "a reconnect must mint new sessions");
    assert.deepEqual(waits, [1000], "a reconnect waits rather than re-authenticating immediately");
    // Both original sockets are retired: the exchange revoked the sessions the
    // untouched one was still holding, so keeping it would leave it authenticated
    // by a credential the server no longer honours.
    assert.equal(doubles[0].state.disconnected, true);
    assert.equal(doubles[1].state.disconnected, true);
    assert.deepEqual(presence.connectedServerIds(), ["one", "two"]);
    presence.stop();
  });

  it("backs off when the server answers the exchange but refuses the connection", async () => {
    // Wiring the loss handler before the handshake completed made this the one
    // failure the retry loop could not see: every refusal restarted the cycle at
    // once, turning an unreachable websocket into a hot loop on the exchange.
    const waits: number[] = [];
    let exchanges = 0;
    const presence = createMusicBotPresence({
      environment,
      log: () => {},
      wait: async (milliseconds) => {
        waits.push(milliseconds);
      },
      requestCredentials: async () => {
        exchanges += 1;
        return { cookieName: "voxly_session", sessions: [session("one")] };
      },
      connect: () => socketDouble(exchanges >= 3).socket
    });

    await presence.start();

    assert.deepEqual(waits, [1000, 2000], "each refusal must widen the wait");
    assert.deepEqual(presence.connectedServerIds(), ["one"]);
    presence.stop();
  });

  it("does not wire loss handlers onto a connection that never came up", async () => {
    const doubles: ReturnType<typeof socketDouble>[] = [];
    const presence = createMusicBotPresence({
      environment,
      log: () => {},
      wait: async () => {
        presence.stop();
      },
      requestCredentials: async () => ({ cookieName: "voxly_session", sessions: [session("one")] }),
      connect: () => {
        const double = socketDouble(false);
        doubles.push(double);
        return double.socket;
      }
    });

    await presence.start();

    assert.equal(doubles[0].state.disconnected, true);
    assert.deepEqual(presence.connectedServerIds(), []);
  });

  it("stops trying once it has been told to stop", async () => {
    const presence = createMusicBotPresence({
      environment,
      log: () => {},
      wait: async () => {
        presence.stop();
      },
      requestCredentials: async () => {
        throw new Error("connect ECONNREFUSED");
      },
      connect: () => socketDouble().socket
    });

    await presence.start();

    assert.deepEqual(presence.connectedServerIds(), []);
  });

  it("closes every connection when stopped", async () => {
    const doubles: ReturnType<typeof socketDouble>[] = [];
    const presence = createMusicBotPresence({
      environment,
      log: () => {},
      requestCredentials: async () => ({ cookieName: "voxly_session", sessions: [session("one"), session("two")] }),
      connect: () => {
        const double = socketDouble();
        doubles.push(double);
        return double.socket;
      }
    });
    await presence.start();

    await presence.stop();

    assert.equal(
      doubles.every((double) => double.state.disconnected),
      true
    );
    assert.deepEqual(presence.connectedServerIds(), []);
  });

  it("lets whatever it attached finish before the socket goes", async () => {
    // A Set says it is leaving over the socket it is leaving on: `speaking:
    // false`, then `voice:leave`. Disconnecting first would leave the room's
    // last word on the bot being that it was still playing.
    const order: string[] = [];
    let double: ReturnType<typeof socketDouble> | null = null;
    const presence = createMusicBotPresence({
      environment,
      log: () => {},
      requestCredentials: async () => ({ cookieName: "voxly_session", sessions: [session("one")] }),
      connect: () => {
        double = socketDouble();
        const original = double.socket.disconnect.bind(double.socket);
        double.socket.disconnect = () => {
          order.push("disconnected");
          return original();
        };
        return double.socket;
      },
      attach: () => async () => {
        await new Promise((resolve) => setTimeout(resolve, 5));
        order.push("detached");
      }
    });
    await presence.start();

    await presence.stop();

    assert.deepEqual(order, ["detached", "disconnected"]);
  });

  it("keeps stopping even when what it attached fails on the way out", async () => {
    const messages: string[] = [];
    const doubles: ReturnType<typeof socketDouble>[] = [];
    const presence = createMusicBotPresence({
      environment,
      log: (message) => messages.push(message),
      requestCredentials: async () => ({ cookieName: "voxly_session", sessions: [session("one")] }),
      connect: () => {
        const double = socketDouble();
        doubles.push(double);
        return double.socket;
      },
      attach: () => () => {
        throw new Error("the Set fell over");
      }
    });
    await presence.start();

    await presence.stop();

    assert.equal(doubles[0].state.disconnected, true);
    assert.ok(messages.some((message) => message.includes("the Set fell over")));
  });

  it("connects to newly added servers on bot:resync event without dropping existing connections", async () => {
    let currentSessions = [session("one")];
    const doubles = new Map<string, ReturnType<typeof socketDouble>>();
    const presence = createMusicBotPresence({
      environment,
      log: () => {},
      requestCredentials: async () => ({ cookieName: "voxly_session", sessions: currentSessions }),
      connect: (_serverUrl, _cookieName, s) => {
        const double = socketDouble();
        doubles.set(s.serverId, double);
        return double.socket;
      }
    });

    await presence.start();
    assert.deepEqual(presence.connectedServerIds(), ["one"]);
    assert.equal(doubles.get("one")?.state.disconnected, false);

    // New server is added
    currentSessions = [session("one"), session("two")];
    // Emit bot:resync on server "one"'s socket
    doubles.get("one")?.emit("bot:resync");

    await presence.sync();

    assert.deepEqual(presence.connectedServerIds().sort(), ["one", "two"]);
    assert.equal(doubles.get("one")?.state.disconnected, false, "existing socket must not be dropped");
    assert.equal(doubles.get("two")?.state.disconnected, false);

    await presence.stop();
  });

  it("disconnects removed servers on bot:resync event", async () => {
    let currentSessions = [session("one"), session("two")];
    const doubles = new Map<string, ReturnType<typeof socketDouble>>();
    const presence = createMusicBotPresence({
      environment,
      log: () => {},
      requestCredentials: async () => ({ cookieName: "voxly_session", sessions: currentSessions }),
      connect: (_serverUrl, _cookieName, s) => {
        const double = socketDouble();
        doubles.set(s.serverId, double);
        return double.socket;
      }
    });

    await presence.start();
    assert.deepEqual(presence.connectedServerIds().sort(), ["one", "two"]);

    // Server two is removed
    currentSessions = [session("one")];
    await presence.sync();

    assert.deepEqual(presence.connectedServerIds(), ["one"]);
    assert.equal(doubles.get("one")?.state.disconnected, false);
    assert.equal(doubles.get("two")?.state.disconnected, true, "removed server socket must be disconnected");

    await presence.stop();
  });

  it("polls for a missed server change while another server stays connected", async () => {
    let currentSessions = [session("one")];
    let poll: (() => void) | undefined;
    let rejectNewServer = true;
    const doubles = new Map<string, ReturnType<typeof socketDouble>>();
    const presence = createMusicBotPresence({
      environment,
      log: () => {},
      requestCredentials: async () => ({ cookieName: "voxly_session", sessions: currentSessions }),
      connect: (_serverUrl: string, _cookieName: string, entry: BotSession) => {
        if (entry.serverId === "two" && rejectNewServer) return socketDouble(false).socket;
        const double = socketDouble();
        doubles.set(entry.serverId, double);
        return double.socket;
      },
      setInterval: (callback: () => void) => {
        poll = callback;
        return 0 as unknown as NodeJS.Timeout;
      },
      clearInterval: () => {}
    });

    await presence.start();
    currentSessions = [session("one"), session("two")];
    poll?.();
    await new Promise<void>((resolve) => setImmediate(resolve));
    assert.deepEqual(presence.connectedServerIds(), ["one"]);

    rejectNewServer = false;
    poll?.();
    await new Promise<void>((resolve) => setImmediate(resolve));

    assert.deepEqual(presence.connectedServerIds().sort(), ["one", "two"]);
    assert.equal(doubles.get("one")?.state.disconnected, false, "existing socket must stay connected");
    assert.equal(doubles.get("two")?.state.disconnected, false);

    await presence.stop();
  });

  it("never lets a sync and a reconnect hold sessions from competing exchanges", async () => {
    let exchanges = 0;
    let rejected = 0;
    let holdNext = false;
    let release = () => {};
    let releaseReconnect = () => {};
    const doubles: ReturnType<typeof socketDouble>[] = [];
    const presence = createMusicBotPresence({
      environment,
      log: () => {},
      wait: () => new Promise<void>((resolve) => (releaseReconnect = resolve)),
      requestCredentials: async () => {
        if (holdNext) {
          holdNext = false;
          await new Promise<void>((resolve) => (release = resolve));
        }
        // As on the server: the newest exchange is the only one still honoured.
        exchanges += 1;
        return {
          cookieName: "voxly_session",
          sessions: ["one", "two"].map((id) => ({ ...session(id), token: `${exchanges}` }))
        };
      },
      connect: (_serverUrl, _cookieName, entry) => {
        const honoured = entry.token === `${exchanges}`;
        if (!honoured) rejected += 1;
        const double = socketDouble(honoured);
        doubles.push(double);
        return double.socket;
      }
    });
    const settle = () => new Promise<void>((resolve) => setImmediate(resolve));
    await presence.start();

    holdNext = true;
    const sync = presence.sync();
    doubles[0].emit("disconnect");
    await settle();
    releaseReconnect();
    await settle();
    assert.equal(exchanges, 1, "the reconnect waits for the sync's exchange");
    await presence.sync();
    assert.equal(exchanges, 1, "no sync starts while reconnecting");

    release();
    await sync;
    await settle();

    assert.equal(exchanges, 3);
    assert.equal(rejected, 0);
    assert.equal(doubles.length, 4, "the superseded sync opens nothing");
    assert.deepEqual(presence.connectedServerIds(), ["one", "two"]);
    assert.equal(doubles.filter((double) => !double.state.disconnected).length, 2);
    await presence.stop();
  });

  /** Presence whose handshakes go unanswered for as long as `answering` is false. */
  function silentHandshakes(attach?: AttachToServer) {
    const messages: string[] = [];
    const control = { answering: true, servers: ["one"], doubles: [] as ReturnType<typeof socketDouble>[] };
    const presence = createMusicBotPresence({
      environment,
      attach,
      log: (message) => messages.push(message),
      wait: () => Promise.resolve(),
      requestCredentials: () =>
        Promise.resolve({ cookieName: "voxly_session", sessions: control.servers.map((id) => session(id)) }),
      connect: () => {
        const double = socketDouble(true, control.answering);
        control.doubles.push(double);
        return double.socket;
      }
    });
    return { control, presence, messages, settle: () => new Promise<void>((resolve) => setImmediate(resolve)) };
  }

  it("recovers when a reconnect's handshake is cut short or never answered", async (t) => {
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const { control, presence, settle } = silentHandshakes();
    await presence.start();

    control.answering = false;
    control.doubles[0].emit("disconnect");
    await settle();
    assert.equal(control.doubles.length, 2);
    // The transport closed before the handshake was answered.
    control.doubles[1].emit("disconnect");
    await settle();
    assert.equal(control.doubles.length, 3, "a cut handshake is retried");

    control.answering = true;
    t.mock.timers.tick(handshakeTimeoutMs);
    await settle();
    assert.equal(control.doubles.length, 4, "a silent handshake is retried");
    assert.equal(control.doubles[2].state.disconnected, true);
    assert.deepEqual(presence.connectedServerIds(), ["one"]);
    await presence.stop();
  });

  it("does not let a sync's cut handshake hold up a reconnect", async () => {
    const { control, presence, settle } = silentHandshakes();
    await presence.start();

    control.servers = ["one", "two"];
    control.answering = false;
    const sync = presence.sync();
    await settle();
    control.doubles[0].emit("disconnect");
    control.answering = true;
    control.doubles[1].emit("disconnect");
    await sync;
    await settle();
    assert.deepEqual(presence.connectedServerIds(), ["one", "two"]);
    await presence.stop();
  });

  it("retries when an account drops while the others are still connecting", async () => {
    const { control, presence, settle } = silentHandshakes();
    control.servers = ["one", "two"];
    const started = presence.start();
    // "one" is up by the time "two" is opened, so only "two" goes unanswered.
    while (control.doubles.length === 0) await Promise.resolve();
    control.answering = false;
    await settle();
    assert.equal(control.doubles.length, 2);

    control.doubles[0].emit("disconnect");
    control.answering = true;
    control.doubles[1].emit("connect");
    await started;

    assert.equal(control.doubles.length, 4, "the whole set connects again");
    assert.equal(control.doubles[1].state.disconnected, true);
    assert.deepEqual(presence.connectedServerIds(), ["one", "two"]);
    assert.equal(control.doubles.filter((double) => !double.state.disconnected).length, 2);
    await presence.stop();
  });

  it("reconnects even when what it attached never finishes", async (t) => {
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const { control, presence, settle, messages } = silentHandshakes(() => () => new Promise<void>(() => {}));
    control.servers = ["one", "two"];
    await presence.start();

    control.doubles[0].emit("disconnect");
    await settle();
    assert.equal(control.doubles.length, 2, "it is given time to finish first");
    assert.equal(control.doubles[1].state.disconnected, false);

    t.mock.timers.tick(detachTimeoutMs);
    await settle();
    assert.equal(control.doubles.length, 4, "one limit covers every connection");
    assert.equal(control.doubles[1].state.disconnected, true);
    assert.deepEqual(presence.connectedServerIds(), ["one", "two"]);
    assert.ok(messages.some((message) => message.includes(`not finished after ${detachTimeoutMs} ms`)));

    const stopped = presence.stop();
    t.mock.timers.tick(detachTimeoutMs);
    await stopped;
  });
});
