/**
 * What a hidden window costs, against a real Voxly server. Everything is local and thrown
 * away.
 *
 *   npm run build -w @voxly/server
 *   (cd apps/native && cargo build --locked --release -p voxly-app --features lab)
 *   node apps/native/lab/hidden.mjs
 *
 * The member is signed in and not in a call. Somebody else is in one, so the window has a
 * length to count while it can be seen. It is measured in sight, hidden, and back again:
 * how often it was drawn, and how much of one processor core it used. A locked screen shows
 * no window at all. Then only what it costs while hidden is measured, and the script says so.
 * Not for Windows, which has no `ps`.
 */
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import { once } from "node:events";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { io } from "socket.io-client";
import { freePort, healthy, root, serve, someone, wait } from "./server.mjs";

const folder = await mkdtemp(join(tmpdir(), "voxly-native-hidden-"));
const secret = randomBytes(32).toString("hex");
const port = await freePort();
const base = `http://127.0.0.1:${port}`;

const server = serve({ port, base, file: join(folder, "lab.sqlite"), secret });
let app;
let socket;
try {
  await healthy(base);
  const [owner, native] = [someone(base), someone(base)];
  await owner.call("POST", "/api/bootstrap/owner", { bootstrapToken: secret, nickname: "Olive" });
  const { servers } = await owner.call("GET", "/api/servers");
  const { rooms } = await owner.call("GET", `/api/servers/${servers[0].id}/rooms`);
  const { invite } = await owner.call("POST", `/api/servers/${servers[0].id}/invites`, { label: "Lab" });
  await native.call("POST", "/api/invites/accept", { inviteToken: invite.token, nickname: "Native" });
  socket = io(base, { transports: ["websocket"], extraHeaders: { origin: base, cookie: owner.cookie() } });
  await once(socket, "connect");
  const media = { mic: true, camera: false, screen: false, deafened: false, speaking: false };
  const voice = rooms.find((room) => room.kind === "voice" && !room.isAfk);
  assert.ok((await socket.emitWithAck("voice:join", { roomId: voice.id, media })).ok);

  const binary = join(root, "apps/native/target", process.env.PROFILE ?? "release", "voxly-preview");
  app = spawn(binary, [base, "--synthetic", "--lab"], { stdio: ["pipe", "pipe", "inherit"] });
  const lines = createInterface({ input: app.stdout })[Symbol.asyncIterator]();
  const tell = (line) => app.stdin.write(`${line}\n`);
  const ask = (line) => (tell(line), lines.next().then(({ value }) => value));
  const drawn = async () => ({ times: Number(await ask("drawn")), seen: (await ask("visible")) === "true" });
  /** Of one core, in seconds, since the program started. */
  const used = () => {
    const time = execFileSync("ps", ["-o", "cputime=", "-p", app.pid], { encoding: "utf8" });
    return time
      .trim()
      .split(":")
      .reduce((sum, part) => sum * 60 + Number(part), 0);
  };
  const memory = () => execFileSync("ps", ["-o", "rss=", "-p", app.pid], { encoding: "utf8" }).trim() / 1024;
  await wait(2500);
  tell(`code ${(await native.call("POST", "/api/devices/links", {})).code}`);
  while (!(await native.call("GET", "/api/devices/links/waiting")).waiting) await wait(50);
  await native.call("POST", "/api/devices/links/approve", { approve: true });
  await wait(4000);

  const measure = async (name, seconds) => {
    const [before, cpu, start] = [await drawn(), used(), performance.now()];
    await wait(seconds * 1000);
    const share = (used() - cpu) / ((performance.now() - start) / 1000);
    const after = await drawn();
    const count = after.times - before.times;
    const text = `${name}${after.seen ? "" : " (not to be seen)"}: drawn ${count} times in ${seconds} s, ${(share * 100).toFixed(2)}% of one core`;
    console.log(`${text}, ${Math.round(memory())} MB`);
    return { count, seen: before.seen && after.seen };
  };
  const first = await measure("in sight", 8);
  tell("hide");
  await wait(2000);
  const hidden = await measure("hidden", 30);
  tell("show");
  await wait(2000);
  const back = await measure("back", 5);
  assert.ok(!hidden.seen, "it was not hidden");
  assert.equal(hidden.count, 0, "a hidden window was drawn");
  if (first.seen) {
    assert.ok(first.count > 0, "nothing was drawn in sight");
    assert.ok(back.seen && back.count > 0, "it did not come back");
  } else {
    console.log("The screen is locked or the window covered: nothing here compares it with one in sight.");
  }
} finally {
  app?.kill();
  socket?.disconnect();
  server.kill();
  await rm(folder, { recursive: true, force: true });
}
