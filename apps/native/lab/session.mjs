/**
 * Signs the native client in to a real Voxly server, with Turnstile off and on, and
 * checks that it stays signed in the way `tests/session.rs` says it does against a
 * server of its own. Everything is local and thrown away.
 *
 *   npm run build -w @voxly/server
 *   node apps/native/lab/session.mjs
 *
 * `client/tests/real.rs` holds the steps. This starts the server, plays the browser that
 * approves, and lets time pass by moving what the server wrote down into the past.
 */
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import { once } from "node:events";
import { mkdtemp, rm } from "node:fs/promises";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../../..");
const folder = await mkdtemp(join(tmpdir(), "voxly-native-session-"));
const file = join(folder, "lab.sqlite");
const secret = randomBytes(32).toString("hex");
const wait = (ms) => new Promise((done) => setTimeout(done, ms));

async function listen(server) {
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  return server.address().port;
}

const probe = createServer();
const port = await listen(probe);
await new Promise((done) => probe.close(done));
const base = `http://127.0.0.1:${port}`;

let server;
async function start(more = {}) {
  if (server) {
    server.kill();
    await once(server, "exit");
  }
  server = spawn(process.execPath, ["apps/server/dist/src/main.js"], {
    cwd: root,
    env: {
      ...process.env,
      PORT: String(port),
      HOST: "127.0.0.1",
      DATABASE_PATH: file,
      VOXLY_PUBLIC_URL: base,
      WEB_DIST_PATH: join(root, "apps/web/dist"),
      VOXLY_LOG: "false",
      COOKIE_SECURE: "false",
      ENABLE_HTTP_OWNER_BOOTSTRAP: "true",
      OWNER_BOOTSTRAP_TOKEN: secret,
      TURN_REALM: "",
      TURN_STATIC_AUTH_SECRET: "",
      ...more
    },
    stdio: "ignore"
  });
  for (let tries = 0; tries < 100; tries++) {
    if (
      await fetch(`${base}/api/health`).then(
        (answer) => answer.ok,
        () => false
      )
    )
      return;
    await wait(100);
  }
  throw new Error("The server did not start");
}

/** The member's browser, already signed in. */
const cookies = new Map();
async function browser(method, path, body) {
  const answer = await fetch(`${base}${path}`, {
    method,
    headers: {
      origin: base,
      cookie: [...cookies].map(([name, value]) => `${name}=${value}`).join("; "),
      ...(body ? { "content-type": "application/json" } : {})
    },
    ...(body ? { body: JSON.stringify(body) } : {})
  });
  assert.ok(answer.ok, `${path}: HTTP ${answer.status}`);
  for (const line of answer.headers.getSetCookie()) {
    const [, name, value] = /^([^=]+)=([^;]*)/.exec(line);
    if (value) cookies.set(name, value);
    else cookies.delete(name);
  }
  return answer.json();
}

/** Only while nothing else is asked: the server does not wait for this to finish. */
const database = (work) => {
  const sqlite = new DatabaseSync(file, { timeout: 5000 });
  try {
    return work(sqlite);
  } finally {
    sqlite.close();
  }
};
/** Every session but the browser's, which came first. */
const others = "(select id from sessions where rowid > (select min(rowid) from sessions))";
let launch;

/** What the steps in Rust ask for, by path. */
const actions = {
  code: async () => (await browser("POST", "/api/devices/links", {})).code,
  waiting: async () => (await browser("GET", "/api/devices/links/waiting")).waiting.confirmation,
  approve: async () => (await browser("POST", "/api/devices/links/approve", { approve: true })) && "",
  launch: async () => {
    launch = (await browser("POST", "/api/devices/desktop-launches", {})).id;
    return `voxly://open?origin=${encodeURIComponent(base)}&launch=${launch}`;
  },
  "launch-number": async () => {
    const { authorizationId } = await browser("GET", `/api/devices/desktop-launches/${launch}`);
    return (await browser("GET", `/api/devices/desktop-authorizations/${authorizationId}`)).confirmation;
  },
  "launch-approve": async () => {
    const { authorizationId } = await browser("GET", `/api/devices/desktop-launches/${launch}`);
    await browser("POST", `/api/devices/desktop-authorizations/${authorizationId}/decision`, { approve: true });
    return "";
  },
  /** Whether the browser would now say that the desktop app gave up. */
  "launch-ended": async () => {
    const { authorizationId } = await browser("GET", `/api/devices/desktop-launches/${launch}`);
    return String(
      await browser("GET", `/api/devices/desktop-authorizations/${authorizationId}`).then(
        () => false,
        () => true
      )
    );
  },
  /** How many replaced tokens the server still waits to hear about. */
  unconfirmed: async () =>
    database((sqlite) =>
      String(
        sqlite
          .prepare(
            `select count(*) as waiting from session_tokens where replacement_seen_at is null and session_id in ${others}`
          )
          .get().waiting
      )
    ),
  revoke: async () =>
    database((sqlite) => {
      sqlite.prepare(`update sessions set revoked_at = ? where id in ${others}`).run(new Date().toISOString());
      return "";
    }),
  "turnstile-on": async () => {
    // As an operator turns it on. Nothing here can pass it, or asks Cloudflare to.
    await start({ TURNSTILE_SITE_KEY: "lab", TURNSTILE_SECRET_KEY: "lab" });
    return "";
  },
  "turnstile-off": async () => {
    await start();
    return "";
  },
  down: async () => {
    server.kill();
    await once(server, "exit");
    server = undefined;
    return "";
  },
  up: async () => {
    await start();
    return "";
  }
};

function pass(minutes) {
  database((sqlite) => {
    const earlier = (column) => `${column} = strftime('%Y-%m-%dT%H:%M:%fZ', ${column}, '-${minutes} minutes')`;
    sqlite.exec(`update sessions set ${earlier("token_issued_at")}, ${earlier("last_seen_at")} where id in ${others}`);
    sqlite.exec(
      `update session_tokens set ${earlier("superseded_at")}, ${earlier("replacement_seen_at")} where session_id in ${others}`
    );
  });
  return "";
}

const helper = createServer(async (request, response) => {
  const name = request.url.slice(1);
  try {
    const passed = /^pass-(\d+)$/.exec(name);
    response.end(passed ? pass(Number(passed[1])) : await actions[name]());
  } catch (error) {
    console.error(name, error);
    response.writeHead(500).end();
  }
});

try {
  await start();
  await browser("POST", "/api/bootstrap/owner", { bootstrapToken: secret, nickname: "Lab" });
  const steps = spawn(
    "cargo",
    ["test", "--locked", "-p", "voxly-client", "--test", "real", "--", "--ignored", "--nocapture"],
    {
      cwd: join(root, "apps/native"),
      env: { ...process.env, VOXLY_LAB: base, VOXLY_LAB_HELPER: `http://127.0.0.1:${await listen(helper)}` },
      stdio: "inherit"
    }
  );
  const [code] = await once(steps, "exit");
  process.exitCode = code ?? 1;
} finally {
  helper.close();
  helper.closeAllConnections();
  server?.kill();
  await rm(folder, { recursive: true, force: true });
}
