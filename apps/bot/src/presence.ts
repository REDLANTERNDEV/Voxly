/**
 * Keeping the Music bot online.
 *
 * One connection per bot account, because each server has its own account and a
 * socket carries exactly one identity. Reconnection is owned here rather than
 * left to Socket.IO: the handshake carries a session that expires, so a retry
 * has to re-run the credential exchange first. Socket.IO's own reconnect would
 * replay a stale cookie forever.
 */

import { io as createClient } from "socket.io-client";
import type { BotEnvironment } from "./config.js";
import type { BotCredentials, BotSession } from "./credentials.js";
import { requestBotCredentials } from "./credentials.js";
import type { BotSocket } from "./socket.js";

export type { BotSocket };

/** How long a server may leave a handshake unanswered before it counts as failed. */
export const handshakeTimeoutMs = 30_000;

/** How long what was attached to a connection may take to finish before it is closed anyway. */
export const detachTimeoutMs = 10_000;

/** Backs off to a minute, which is the right pace for a server that is down. */
export function retryDelayMs(attempt: number) {
  return Math.min(1000 * 2 ** Math.max(0, attempt - 1), 60_000);
}

function closeSocket(socket: BotSocket) {
  socket.removeAllListeners();
  socket.disconnect();
}

export function connectBotSession(serverUrl: string, cookieName: string, session: BotSession): BotSocket {
  return createClient(serverUrl, {
    transports: ["websocket"],
    extraHeaders: { cookie: `${cookieName}=${session.token}` },
    // See the module comment: a reconnect needs a fresh session, not this one.
    reconnection: false
  });
}

/**
 * What a connected server's socket is handed to, so playback can be wired to it.
 * Returns the teardown for whatever it attached; presence calls it when the
 * connection goes away, which is what stops a Set outliving its transport.
 */
export type AttachToServer = (context: {
  socket: BotSocket;
  session: BotSession;
  cookieName: string;
}) => () => void | Promise<void>;

export interface MusicBotPresenceOptions {
  environment: BotEnvironment;
  /** Optional so presence can be tested, and started, without any audio. */
  attach?: AttachToServer;
  requestCredentials?: (environment: BotEnvironment) => Promise<BotCredentials>;
  connect?: (serverUrl: string, cookieName: string, session: BotSession) => BotSocket;
  setInterval?: (callback: () => void, milliseconds: number) => NodeJS.Timeout;
  clearInterval?: (timer: NodeJS.Timeout) => void;
  /** Injected so tests do not wait out a real backoff. */
  wait?: (milliseconds: number) => Promise<void>;
  log?: (message: string) => void;
}

export interface MusicBotPresence {
  /**
   * Resolves once every account is connected. It keeps retrying rather than
   * rejecting, so a bot started before the server is ready simply waits.
   */
  start: () => Promise<void>;
  /**
   * Resolves once every connection has been closed and whatever was attached to
   * it has finished. Await it before exiting: a Set that has not said it is
   * leaving is a bot the room still believes is playing.
   */
  stop: () => Promise<void>;
  connectedServerIds: () => string[];
  sync: () => Promise<void>;
}

export function createMusicBotPresence(options: MusicBotPresenceOptions): MusicBotPresence {
  const requestCredentials = options.requestCredentials ?? requestBotCredentials;
  const connect = options.connect ?? connectBotSession;
  const schedule = options.setInterval ?? ((callback, milliseconds) => setInterval(callback, milliseconds));
  const cancel = options.clearInterval ?? ((timer) => clearInterval(timer));
  // Deliberately not `unref`ed. Between losing the last socket and opening the
  // next one, this timer is the only thing referencing the event loop — an
  // unreferenced one lets Node decide the process has nothing left to do and
  // exit silently, mid-backoff, exactly when the server is down. Tests inject
  // their own `wait` and never reach this.
  const wait =
    options.wait ??
    ((milliseconds: number) =>
      new Promise<void>((resolve) => {
        setTimeout(resolve, milliseconds);
      }));
  const log = options.log ?? ((message: string) => console.log(message));

  const sockets = new Map<string, BotSocket>();
  const detachers = new Map<string, () => void | Promise<void>>();
  let running = false;
  let cycle: Promise<void> | null = null;
  /**
   * True from the moment the whole set starts connecting until it is up. Every
   * exchange revokes the sessions of the one before it, so a sync that ran
   * beside a reconnect would leave one of them presenting revoked sessions.
   */
  let connecting = false;
  let syncing: Promise<void> | null = null;

  /**
   * Awaited, not fired and forgotten. A Set says it is leaving — `speaking:
   * false`, then `voice:leave` — over the socket it is leaving on, so the
   * detacher has to finish before that socket goes. Disconnecting first would
   * leave the room's last word on the bot being that it was playing, until the
   * server noticed the socket had gone.
   *
   * Only for so long, though. A reconnect waits for this, and a detacher can be
   * held up by a request to the very server that went away.
   */
  async function closeConnection(serverId: string, socket: BotSocket, detach?: () => void | Promise<void>) {
    let timer: ReturnType<typeof setTimeout> | undefined;
    try {
      // `try` rather than `.catch`, because a detacher that throws
      // synchronously never produces a promise to catch on — and a failure
      // here must still leave the socket closed.
      await Promise.race([
        detach?.(),
        new Promise<never>((_resolve, reject) => {
          timer = setTimeout(() => reject(new Error(`not finished after ${detachTimeoutMs} ms`)), detachTimeoutMs);
        })
      ]);
    } catch (cause) {
      log(`Music bot could not close its work for server ${serverId} cleanly: ${String(cause)}`);
    } finally {
      clearTimeout(timer);
    }
    closeSocket(socket);
  }

  /**
   * The maps are emptied up front, before the first await, so a second
   * disconnect arriving mid-teardown finds nothing to tear down again.
   */
  async function dropSockets() {
    const closing = [...sockets.entries()];
    const detaching = new Map(detachers);
    sockets.clear();
    detachers.clear();
    // Together, so the limit holds for all of them rather than for each in turn.
    await Promise.all(closing.map(([serverId, socket]) => closeConnection(serverId, socket, detaching.get(serverId))));
  }

  /**
   * A dropped connection retires the whole set rather than reconnecting the one
   * that fell over. The sessions were minted together and the exchange retires
   * the previous ones, so refreshing a single account would invalidate the
   * credentials the others are still holding.
   *
   * The wait before re-authenticating is what keeps a server that accepts a
   * handshake and immediately drops it from becoming a hot loop against the
   * exchange endpoint.
   */
  function onConnectionLost(serverId: string, cause: string) {
    if (!running || !sockets.has(serverId)) return;
    log(`Music bot lost its connection for server ${serverId} (${cause}); re-authenticating.`);
    connecting = true;
    cycle = reconnect();
    void cycle.catch(() => {});
  }

  async function reconnect() {
    await dropSockets();
    await wait(retryDelayMs(1));
    if (!running) return;
    await connectAll();
  }

  /**
   * Resolves once the socket has actually completed its handshake, so a server
   * that answers the credential exchange but refuses the upgrade is a failure
   * the retry loop can see. Wiring the loss handlers here instead would report
   * that failure after `connectOnce` had already claimed success, and the
   * backoff would never run.
   *
   * It must always settle, because a reconnect waits for it and no sync runs
   * meanwhile. A server that goes away between accepting the transport and
   * answering the handshake produces only `disconnect`, and one that stays
   * silent produces nothing at all.
   */
  function openSession(cookieName: string, session: BotSession) {
    return new Promise<BotSocket>((resolve, reject) => {
      const socket = connect(options.environment.serverUrl, cookieName, session);
      let settled = false;
      const settle = () => {
        if (settled) return false;
        settled = true;
        clearTimeout(timer);
        return true;
      };
      const fail = (cause: string) => {
        if (!settle()) return;
        closeSocket(socket);
        reject(new Error(`server ${session.serverId} did not accept the connection: ${cause}`));
      };
      const timer = setTimeout(() => fail("the handshake was never answered"), handshakeTimeoutMs);
      socket.once("connect", () => {
        if (settle()) resolve(socket);
      });
      socket.once("connect_error", (cause: Error) => fail(cause.message));
      socket.once("disconnect", (reason: string) => fail(reason));
    });
  }

  async function syncServers() {
    // Checked after every wait: once a reconnect has begun, it owns the sockets.
    const superseded = () => !running || connecting;
    try {
      const credentials = await requestCredentials(options.environment);
      if (superseded()) return;
      const targetServerIds = new Set(credentials.sessions.map((s) => s.serverId));

      // Remove sockets for servers that no longer exist
      for (const [serverId, socket] of [...sockets.entries()]) {
        if (!targetServerIds.has(serverId)) {
          log(`Music bot disconnecting removed server ${serverId}.`);
          sockets.delete(serverId);
          const detach = detachers.get(serverId);
          detachers.delete(serverId);
          await closeConnection(serverId, socket, detach);
          if (superseded()) return;
        }
      }

      // Add sockets for new servers
      for (const session of credentials.sessions) {
        if (superseded()) return;
        if (sockets.has(session.serverId)) continue;

        try {
          const socket = await openSession(credentials.cookieName, session);
          if (superseded()) {
            closeSocket(socket);
            return;
          }
          sockets.set(session.serverId, socket);
          socket.on("disconnect", (reason: string) => onConnectionLost(session.serverId, reason));
          socket.on("connect_error", (cause: Error) => onConnectionLost(session.serverId, cause.message));
          socket.on("bot:resync", () => void triggerSync());
          const detach = options.attach?.({ socket, session, cookieName: credentials.cookieName });
          if (detach) detachers.set(session.serverId, detach);
          log(`Music bot online in new server ${session.serverId}.`);
        } catch (cause) {
          log(`Music bot could not connect to new server ${session.serverId}: ${(cause as Error).message}`);
        }
      }
    } catch (cause) {
      log(`Music bot could not sync servers: ${(cause as Error).message}`);
    }
  }

  function triggerSync(): Promise<void> {
    if (!running || connecting) return Promise.resolve();
    if (syncing) return syncing;
    syncing = syncServers().finally(() => {
      syncing = null;
    });
    return syncing;
  }

  let pollTimer: ReturnType<typeof setInterval> | null = null;

  async function connectOnce() {
    const credentials = await requestCredentials(options.environment);
    for (const session of credentials.sessions) {
      if (!running) return;
      sockets.set(session.serverId, await openSession(credentials.cookieName, session));
    }
    // Nothing was listening for a loss while the later accounts were still
    // connecting. Unreported, it would leave that account offline for good: no
    // event comes again, and a sync skips a server it already has a socket for.
    for (const [serverId, socket] of sockets) {
      if (!socket.connected) throw new Error(`server ${serverId} dropped while the others were connecting`);
    }
    // Only once every account is up, so a failure part-way through is reported
    // to the retry loop rather than mistaken for a connection that dropped.
    for (const session of credentials.sessions) {
      const socket = sockets.get(session.serverId);
      if (!socket) continue;
      // The reason is the whole diagnosis when a bot starts reconnecting in a
      // loop: a transport close and a server-side disconnect need different
      // answers from whoever is reading the log.
      socket.on("disconnect", (reason: string) => onConnectionLost(session.serverId, reason));
      socket.on("connect_error", (cause: Error) => onConnectionLost(session.serverId, cause.message));
      socket.on("bot:resync", () => void triggerSync());
      const detach = options.attach?.({ socket, session, cookieName: credentials.cookieName });
      if (detach) detachers.set(session.serverId, detach);
    }
    log(`Music bot online in ${credentials.sessions.length} server(s).`);
  }

  async function connectAll() {
    connecting = true;
    // Let a sync already under way stop first, so its exchange cannot land after
    // this one and revoke what this one was given.
    await syncing;
    for (let attempt = 1; running; attempt += 1) {
      try {
        await connectOnce();
        connecting = false;
        if (pollTimer) cancel(pollTimer);
        pollTimer = schedule(() => {
          if (!running) return;
          void triggerSync();
        }, 60_000);
        pollTimer.unref?.();
        return;
      } catch (cause) {
        await dropSockets();
        if (!running) return;
        const delay = retryDelayMs(attempt);
        log(`Music bot could not connect (${(cause as Error).message}); retrying in ${delay}ms.`);
        await wait(delay);
      }
    }
  }

  return {
    async start() {
      if (running) return cycle ?? Promise.resolve();
      running = true;
      cycle = connectAll();
      await cycle;
    },
    stop() {
      running = false;
      if (pollTimer) {
        cancel(pollTimer);
        pollTimer = null;
      }
      return dropSockets();
    },
    connectedServerIds: () => [...sockets.keys()],
    sync: () => triggerSync()
  };
}
