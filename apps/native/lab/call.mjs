/**
 * Puts the native peer in a call with three real Chromium members and checks
 * what each side actually receives. Everything is local and thrown away.
 *
 *   npm run build -w @voxly/server && npm run build -w @voxly/web
 *   (cd apps/native && cargo build --locked --release -p voxly-client)
 *   node apps/native/lab/call.mjs
 *
 * WINDOW=<folder> drives the real window instead, and saves pictures of it there:
 *
 *   (cd apps/native && cargo build --locked --release -p voxly-app --features lab)
 */
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import { mkdir, mkdtemp, rm } from "node:fs/promises";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { once } from "node:events";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { chromium } from "@playwright/test";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../../..");
const profile = process.env.PROFILE ?? "release";
const binary = join(root, "apps/native/target", profile, "headless");
const wait = (ms) => new Promise((done) => setTimeout(done, ms));

async function until(what, check, limit = 20_000) {
  const end = Date.now() + limit;
  let last;
  while (Date.now() < end) {
    last = await check();
    if (last) return last;
    await wait(200);
  }
  throw new Error(`Timed out: ${what}`);
}

const probe = createServer();
await new Promise((done) => probe.listen(0, "127.0.0.1", done));
const port = probe.address().port;
await new Promise((done) => probe.close(done));
const base = `http://127.0.0.1:${port}`;
const folder = await mkdtemp(join(tmpdir(), "voxly-native-lab-"));
const secret = randomBytes(32).toString("hex");
const children = [];
let browser;

/** Turnstile as an operator turns it on. Nothing here can pass it, or asks Cloudflare to. */
const challenge = { TURNSTILE_SITE_KEY: "lab", TURNSTILE_SECRET_KEY: "lab" };

function startServer(more = {}) {
  const server = spawn(process.execPath, ["apps/server/dist/src/main.js"], {
    cwd: root,
    env: {
      ...process.env,
      PORT: String(port),
      HOST: "127.0.0.1",
      DATABASE_PATH: join(folder, "lab.sqlite"),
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
  children.push(server);
  return server;
}

/** Keeps every RTCPeerConnection, so the page can be asked what arrived. */
function watchPeers() {
  const Native = window.RTCPeerConnection;
  window.labPeers = [];
  window.RTCPeerConnection = class extends Native {
    constructor(...options) {
      super(...options);
      window.labPeers.push(this);
    }
  };
  window.labStats = async () => {
    const all = [];
    for (const peer of window.labPeers) {
      if (peer.connectionState === "closed") continue;
      const one = { state: peer.connectionState, energy: 0, audioTracks: 0, frames: 0, height: 0, sent: 0, codec: "" };
      const report = await peer.getStats();
      for (const entry of report.values()) {
        if (entry.type === "inbound-rtp" && entry.kind === "audio") {
          one.energy += entry.totalAudioEnergy ?? 0;
          one.audioTracks += 1;
        }
        if (entry.type === "inbound-rtp" && entry.kind === "video") {
          one.frames += entry.framesDecoded ?? 0;
          one.height = Math.max(one.height, entry.frameHeight ?? 0);
          one.codec = report.get(entry.codecId)?.mimeType ?? "";
        }
        if (entry.type === "outbound-rtp" && entry.kind === "video") one.sent += entry.framesEncoded ?? 0;
      }
      all.push(one);
    }
    return all;
  };
}

/** CPU time and memory of one process. */
function usageOf(pid) {
  const [cpu, memory] = execFileSync("ps", ["-o", "cputime=,rss=", "-p", String(pid)])
    .toString()
    .trim()
    .split(/\s+/);
  const seconds = cpu.split(":").reduce((total, part) => total * 60 + Number(part), 0);
  return { seconds, megabytes: Math.round(Number(memory) / 1024) };
}

/** The real window: the same steps, with a picture and a measurement at each. */
async function drive({ owner, two, three, native, enter }) {
  const pictures = resolve(process.env.WINDOW);
  await mkdir(pictures, { recursive: true });
  const app = spawn(join(root, "apps/native/target", profile, "voxly-preview"), [base, "--synthetic", "--lab"], {
    stdio: ["pipe", "pipe", "pipe"]
  });
  children.push(app);
  watchLog(app);
  const said = [];
  createInterface({ input: app.stdout }).on("line", (line) => said.push(line));
  const tell = (line) => app.stdin.write(`${line}\n`);
  const drawn = async () => {
    said.length = 0;
    tell("drawn");
    return Number(await until("the drawn count", () => said[0]));
  };
  const step = async (name) => {
    const [before, first] = [usageOf(app.pid), await drawn()];
    await wait(4000);
    const [after, last] = [usageOf(app.pid), await drawn()];
    tell(`picture ${join(pictures, `${name}.png`)}`);
    await wait(500);
    pass(name, {
      cpuPercentOfOneCore: Math.round((after.seconds - before.seconds) * 25),
      memoryMb: after.megabytes,
      // Zero while something covers the window, so its figures leave out drawing.
      drawnPerSecond: Math.round((last - first) / 4)
    });
  };
  await wait(2000);
  await step("sign-in");
  const link = await native.post("/api/devices/links");
  tell(`code ${link.code}`);
  await until("the claim", async () => {
    const answer = await native.context.request.get(`${base}/api/devices/links/waiting`);
    return (await answer.json()).waiting;
  });
  await wait(500);
  tell(`picture ${join(pictures, "confirm.png")}`);
  await native.post("/api/devices/links/approve", { approve: true });
  await wait(9000);
  await step("idle");
  tell("home");
  await wait(500);
  tell(`picture ${join(pictures, "home.png")}`);
  await wait(500);
  tell("back");
  await Promise.all([owner, two, three].map(enter));
  tell("join");
  await wait(3000);
  await step("in-call");
  await owner.page
    .getByRole("button", { name: /camera/i })
    .first()
    .click();
  await wait(2000);
  await step("camera");
  await two.page.getByRole("button", { name: "Share screen", exact: true }).first().click();
  await wait(1500);
  tell(`watch ${two.id}`);
  await wait(3000);
  await step("watching");
  tell(`unwatch ${two.id}`);
  await two.page.getByRole("button", { name: "Stop sharing", exact: true }).first().click();
  tell("picker");
  await wait(2500);
  await step("picker");
  tell("choose 0");
  await wait(2000);
  for (const who of [owner, two, three]) await who.page.getByRole("button", { name: /watch/i }).first().click();
  tell("stats");
  await wait(3000);
  await step("sharing");
  assert.equal(app.exitCode, null, "the window closed early");
  tell("quit");
  await until("the window to close", () => app.exitCode !== null, 5000);
}

/** The native side reports a failed offer or answer in its log and carries on. */
const failures = [];
function watchLog(child) {
  createInterface({ input: child.stderr }).on("line", (line) => {
    if (process.env.VERBOSE) console.log("  log:", line.slice(0, 300));
    if (line.includes("connection step failed")) failures.push(line);
  });
}

function pass(name, detail) {
  console.log(`✓ ${name}${detail ? `  ${JSON.stringify(detail)}` : ""}`);
}

try {
  let server = startServer();
  const healthy = () =>
    until("server", () =>
      fetch(`${base}/api/config`).then(
        (answer) => answer.ok,
        () => false
      )
    );
  await healthy();
  browser = await chromium.launch({
    ...(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {}),
    args: [
      "--use-fake-ui-for-media-stream",
      "--use-fake-device-for-media-stream",
      "--auto-select-desktop-capture-source=Entire screen",
      "--autoplay-policy=no-user-gesture-required"
    ]
  });

  const member = async () => {
    const context = await browser.newContext({ permissions: ["microphone", "camera"], locale: "en-US" });
    await context.addInitScript(watchPeers);
    await context.addInitScript(() => localStorage.setItem("voxly:language", "en"));
    const post = async (path, data) => {
      const answer = await context.request.post(`${base}${path}`, { data, headers: { origin: base } });
      assert.ok(answer.ok(), `${path}: HTTP ${answer.status()}`);
      return answer.json();
    };
    return { context, post };
  };
  const owner = await member();
  await owner.post("/api/bootstrap/owner", { bootstrapToken: secret, nickname: "Browser one" });
  const join_ = async (nickname) => {
    const who = await member();
    const { invite } = await owner.post("/api/owner/invites", { label: nickname });
    const answer = await who.post("/api/invites/accept", { inviteToken: invite.token, nickname });
    return { ...who, id: answer.user.userId ?? answer.user.id };
  };
  const [two, three, native] = [await join_("Browser two"), await join_("Browser three"), await join_("Native")];
  const viewers = [owner, two, three];
  const { rooms } = await (await owner.context.request.get(`${base}/api/rooms`)).json();
  const room = rooms.find((room) => room.kind === "voice" && !room.isAfk);

  const path = `${base}/app/server/${room.serverId}/voice/${room.id}`;
  const enter = async (who) => {
    who.page = await who.context.newPage();
    await who.page.goto(path);
    await who.page.getByRole("button", { name: "Join this voice room", exact: true }).click();
  };
  if (process.env.WINDOW) {
    await drive({ owner, two, three, native, enter });
    throw "done";
  }

  // The server now wants a browser's proof for a Link code, so a browser starts the
  // sign-in instead: a link, a number to compare, an approval.
  server.kill();
  await once(server, "exit");
  server = startServer(challenge);
  await healthy();
  const peer = spawn(binary, [base], {
    stdio: ["pipe", "pipe", "pipe"],
    env: { RUST_LOG: "warn,libwebrtc=off", ...process.env }
  });
  children.push(peer);
  watchLog(peer);
  const heard = [];
  createInterface({ input: peer.stdout }).on("line", (line) => {
    const event = JSON.parse(line);
    if (process.env.VERBOSE) console.log("  native:", line.slice(0, 300));
    heard.push(event);
  });
  const tell = (line) => peer.stdin.write(`${line}\n`);
  const next = async (name, limit, match = () => true) => {
    const event = await until(
      `native "${name}"`,
      () => heard.find((event) => event.event === name && match(event)),
      limit
    );
    heard.splice(heard.indexOf(event), 1);
    return event;
  };
  const link = await native.post("/api/devices/links");
  tell(link.code);
  assert.match((await next("refused")).text, /Sign in with your browser/);
  const launch = await native.post("/api/devices/desktop-launches");
  tell(`voxly://open?origin=${encodeURIComponent(base)}&launch=${launch.id}`);
  const { confirmation } = await next("claimed");
  const ask = async (path) => (await native.context.request.get(`${base}/api/devices/${path}`)).json();
  const { authorizationId } = await ask(`desktop-launches/${launch.id}`);
  const waiting = await ask(`desktop-authorizations/${authorizationId}`);
  assert.equal(waiting.confirmation, confirmation, "Both sides must show the same number");
  await native.post(`/api/devices/desktop-authorizations/${authorizationId}/decision`, { approve: true });
  const signedIn = await next("signed-in", 25_000);
  await next("rooms");
  pass("signed in through a browser, on a server with Turnstile");

  // Two members are inside before the native app arrives, one comes after.
  await Promise.all([enter(owner), enter(two)]);
  await wait(1500);
  tell(`join ${room.id}`);
  await next("joined");
  await wait(1000);
  await enter(three);

  const nativeStats = async () => {
    tell("stats");
    return next("stats");
  };
  /** Each page has a peer for every other member, the native one included. */
  const pageStats = (who) => who.page.evaluate(() => window.labStats());
  const everyoneConnected = async () => {
    const pages = await Promise.all(viewers.map(pageStats));
    return pages.every((peers) => peers.length === 3 && peers.every((peer) => peer.state === "connected"));
  };
  await until("every connection", everyoneConnected);
  const hearing = async () => {
    const before = await Promise.all(viewers.map(pageStats));
    await wait(1500);
    const after = await Promise.all(viewers.map(pageStats));
    return after.every((peers, page) => peers.every((peer, index) => peer.energy > before[page][index].energy + 1e-5));
  };
  await until("every browser hears everyone, the native app included", hearing);
  const first = await nativeStats();
  assert.equal(first.peers.length, 3);
  const audible = await until("the native app hears all three", async () => {
    const samples = [];
    for (let round = 0; round < 8; round++) {
      samples.push((await nativeStats()).peers);
      await wait(100);
    }
    return first.peers.every(({ user }) =>
      samples.some((peers) => peers.find((peer) => peer.user === user)?.audio_level > 0.001)
    );
  });
  assert.ok(audible);
  pass("two-way voice with three browsers, joining before and after");

  // A browser's camera, seen natively.
  await owner.page
    .getByRole("button", { name: /camera/i })
    .first()
    .click();
  const me = await (await owner.context.request.get(`${base}/api/me`)).json();
  await until("camera in the snapshot", async () => {
    heard.length = 0;
    tell(`watch ${me.user.id} camera`);
    await wait(700);
    return heard.some((event) => event.event === "video");
  });
  const shown = (await nativeStats()).shown;
  await wait(3000);
  const cameraFps = ((await nativeStats()).shown - shown) / 3;
  assert.ok(cameraFps > 10, `camera only reached ${cameraFps} fps`);
  pass("a browser's camera arrives", { fps: Math.round(cameraFps) });

  // A browser's share, watched and then left. The connection it arrived on has to
  // carry the native share next.
  await two.page.getByRole("button", { name: "Share screen", exact: true }).first().click();
  await until("a browser's share", async () => {
    tell(`watch ${two.id}`);
    await wait(700);
    return heard.some((event) => event.event === "video" && event.kind === "screen");
  });
  // How many pictures the browser makes varies, so what counts is how many get here.
  const sentAndSeen = async () => {
    const [peers, stats] = await Promise.all([pageStats(two), nativeStats()]);
    return [
      peers.reduce((total, peer) => total + peer.sent, 0),
      stats.peers.find((peer) => peer.user === two.id).video_in
    ];
  };
  const [sentBefore, seenBefore] = await sentAndSeen();
  await wait(3000);
  const [sentAfter, seenAfter] = await sentAndSeen();
  const [sent, watched] = [sentAfter - sentBefore, seenAfter - seenBefore];
  assert.ok(watched > 0, "no pictures of the browser's share arrived");
  assert.ok(watched >= sent * 0.8, `only ${watched} of ${sent} pictures arrived`);
  tell(`unwatch ${two.id}`);
  await two.page.getByRole("button", { name: "Stop sharing", exact: true }).first().click();
  await wait(1500);
  pass("a browser's share arrives", { sent, watched });

  // Three cameras are all a channel takes. A refused share must not go live later,
  // with the next change of the microphone.
  const cameras = [two, three].map((who) => who.page.getByRole("button", { name: /camera/i }).first());
  for (const camera of cameras) await camera.click();
  await wait(1500);
  tell("share");
  assert.match((await next("problem")).text, /visual_limit_reached/);
  for (const camera of cameras) await camera.click();
  await wait(1000);
  tell("mute");
  tell("unmute");
  await wait(1000);
  assert.equal(await three.page.getByRole("button", { name: /watch/i }).count(), 0, "a refused share went live");
  assert.ok(!heard.some((event) => event.event === "sharing"));
  pass("a refused share stays off");

  // The native share, seen by three browsers.
  tell("share");
  await next("sharing");
  for (const who of viewers) {
    await who.page.getByRole("button", { name: /watch/i }).first().click({ timeout: 15_000 });
  }
  const sharedTo = async () => {
    const pages = await Promise.all(viewers.map(pageStats));
    return pages.map((peers) => peers.find((peer) => peer.audioTracks === 2) ?? null);
  };
  await until("all three viewers to receive the share and its sound", async () =>
    (await sharedTo()).every((peer) => peer && peer.frames > 30 && peer.height === 720)
  );
  await wait(4000);
  const usage = () => usageOf(peer.pid);
  const [from, start] = [await sharedTo(), usage()];
  await wait(10_000);
  const [to, end] = [await sharedTo(), usage()];
  const shareFps = to.map((peer, index) => (peer.frames - from[index].frames) / 10);
  const sending = await nativeStats();
  assert.ok(
    shareFps.every((fps) => fps > 20),
    `the share reached ${shareFps} fps`
  );
  pass("a native 720p share with sound reaches three browsers", {
    fps: shareFps,
    codec: to[0].codec,
    encoder: sending.peers[0].encoder,
    encodeMs: Number(sending.peers[0].encode_ms.toFixed(1)),
    cpuPercentOfOneCore: Math.round((end.seconds - start.seconds) * 10),
    memoryMb: end.megabytes
  });
  tell("unshare");
  await next("sharing");

  // An owner moves the native member away and back. A move keeps the member's mute.
  const { room: other } = await owner.post(`/api/servers/${room.serverId}/rooms`, { name: "Second", kind: "voice" });
  const move = async (to) => {
    const answer = await owner.context.request.post(
      `${base}/api/servers/${room.serverId}/voice/members/${native.id}/move`,
      { data: { roomId: to.id }, headers: { origin: base } }
    );
    assert.ok(answer.ok(), `move: HTTP ${answer.status()}`);
    await next("left");
    return next("joined");
  };
  tell("mute");
  await wait(500);
  const moved = await move(other);
  assert.deepEqual([moved.room, moved.muted], [other.id, true]);
  assert.equal((await move(room)).room, room.id);
  tell("unmute");
  await until("every connection after a move", everyoneConnected);
  await until("sound after a move", hearing);
  pass("an owner's move is followed, and keeps the mute");

  // The server goes away for a moment. The call is peer to peer and must not notice.
  const energy = async () => (await pageStats(two)).reduce((total, peer) => total + peer.energy, 0);
  server.kill();
  await next("offline");
  const during = await energy();
  await wait(1500);
  assert.ok((await energy()) > during + 1e-5, "Sound stopped with the server");
  server = startServer();
  await healthy();
  await next("rooms", 25_000);
  await wait(2000);
  await until("sound after the reconnect", hearing);
  const states = heard.filter((event) => event.event === "peer" && event.state === "Failed");
  assert.equal(states.length, 0);
  pass("voice continues while the server is down, and after it returns");

  // A page that reloads is a new media instance with the same account.
  await two.page.reload();
  await two.page.getByRole("button", { name: "Join this voice room", exact: true }).click();
  await until("the reloaded browser", everyoneConnected, 25_000);
  await until("sound after a reload", hearing);
  pass("a reloaded browser is heard again");

  tell("leave");
  await next("left");
  await until("the native app to be gone", async () => (await pageStats(owner)).length === 2);
  pass("leaving is noticed", { signedInAs: signedIn.user === native.id });
  tell("quit");
  await until("exit", () => peer.exitCode !== null, 5000);
  assert.equal(peer.exitCode, 0);
  const problems = heard.filter((event) => event.event === "problem");
  assert.deepEqual(problems, []);
} catch (error) {
  if (error !== "done") {
    console.error(error);
    process.exitCode = 1;
  }
} finally {
  if (failures.length) {
    console.error("failed negotiations:", failures);
    process.exitCode = 1;
  }
  await browser?.close().catch(() => {});
  for (const child of children) child.kill();
  await rm(folder, { recursive: true, force: true });
}
