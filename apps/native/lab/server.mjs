/** Starts the real, built server for a lab script, on this computer alone. */
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createServer } from "node:net";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

export const root = resolve(dirname(fileURLToPath(import.meta.url)), "../../..");
export const wait = (ms) => new Promise((done) => setTimeout(done, ms));

export async function freePort() {
  const probe = createServer();
  await new Promise((done) => probe.listen(0, "127.0.0.1", done));
  const { port } = probe.address();
  await new Promise((done) => probe.close(done));
  return port;
}

/** `base` is where members reach it, and `more` is what an operator would set beside this. */
export function serve({ port, base, file, secret, more = {} }) {
  return spawn(process.execPath, ["apps/server/dist/src/main.js"], {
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
}

export async function healthy(base) {
  for (let tries = 0; tries < 200; tries++) {
    const answer = await fetch(`${base}/api/health`).catch(() => undefined);
    if (answer?.ok) return;
    await wait(100);
  }
  throw new Error("The server did not start");
}

/** Someone who uses a browser at `base`. `more` are headers for everything they ask. */
export function someone(base, more = {}) {
  const cookies = new Map();
  const cookie = () => [...cookies].map(([name, value]) => `${name}=${value}`).join("; ");
  const call = async (method, path, body) => {
    const answer = await fetch(`${base}${path}`, {
      method,
      headers: {
        ...more,
        origin: base,
        cookie: cookie(),
        ...(body ? { "content-type": "application/json" } : {})
      },
      ...(body ? { body: JSON.stringify(body) } : {})
    });
    assert.ok(answer.ok, `${method} ${path}: HTTP ${answer.status}`);
    for (const line of answer.headers.getSetCookie()) {
      const [, name, value] = /^([^=]+)=([^;]*)/.exec(line);
      cookies.set(name, value);
    }
    return answer.status === 204 ? undefined : answer.json();
  };
  return { call, cookie, cookies };
}
