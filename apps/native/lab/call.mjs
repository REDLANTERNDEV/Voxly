/**
 * Puts the native peer in a call with real Chromium members and checks what each side
 * actually receives. Everything is local and thrown away.
 *
 *   npm run build -w @voxly/server && npm run build -w @voxly/web && npm run build -w @voxly/bot
 *   (cd apps/native && cargo build --locked --release -p voxly-client)
 *   node apps/native/lab/call.mjs [part…]
 *
 * Without a part, all of them run: `controls`, `routes`, `outages` and `music` side by side,
 * and then `media`, which measures and so has the computer to itself.
 *
 * WINDOW=<folder> drives the real window instead, and saves pictures of it there:
 *
 *   (cd apps/native && cargo build --locked --release -p voxly-app --features lab)
 */
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import { once } from "node:events";
import { chmod, mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { chromium } from "@playwright/test";
import { Between } from "./between.mjs";
import { freePort, healthy, root, serve, wait } from "./server.mjs";

const profile = process.env.PROFILE ?? "release";
const binary = join(root, "apps/native/target", profile, "headless");
const [part, ...more] = process.argv.slice(2);
if (more.length || (!part && !process.env.WINDOW)) {
  process.exit(await runParts(part ? [part, ...more] : ["controls", "routes", "outages", "music", "media"]));
}

/** Each in a program of its own, and what it said once it is over. */
async function runParts(names) {
  const run = async (name) => {
    const child = spawn(process.execPath, [fileURLToPath(import.meta.url), name], {
      stdio: ["ignore", "pipe", "pipe"]
    });
    const said = [];
    for (const stream of [child.stdout, child.stderr]) stream.on("data", (data) => said.push(data));
    const [code] = await once(child, "close");
    console.log(`${name}\n${Buffer.concat(said)}`);
    return code;
  };
  const alone = names.filter((name) => name === "media");
  const codes = await Promise.all(names.filter((name) => name !== "media").map(run));
  for (const name of alone) codes.push(await run(name));
  return codes.some((code) => code !== 0) ? 1 : 0;
}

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

const [port, back] = [await freePort(), await freePort()];
const base = `http://127.0.0.1:${port}`;
const folder = await mkdtemp(join(tmpdir(), "voxly-native-lab-"));
const secret = randomBytes(32).toString("hex");
const botToken = randomBytes(32).toString("hex");
const children = [];
let browser;
// A share is measured, so nothing stands in its way.
const between = new Between({ front: port, back, leads: part === "routes" || part === "music" });
await between.ready;

/** Turnstile as an operator turns it on. Nothing here can pass it, or asks Cloudflare to. */
const challenge = { TURNSTILE_SITE_KEY: "lab", TURNSTILE_SECRET_KEY: "lab" };

let server;
async function startServer(more = {}) {
  const file = join(folder, "lab.sqlite");
  server = serve({ port: back, base, file, secret, more: { VOXLY_BOT_TOKEN: botToken, ...more } });
  children.push(server);
  await healthy(base);
}
async function stopServer() {
  server.kill();
  await once(server, "exit");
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
  /** The energy of what the microphone of this page has sent. */
  window.labSoundSent = async () => {
    let energy = 0;
    for (const peer of window.labPeers) {
      if (peer.connectionState === "closed") continue;
      for (const report of (await peer.getStats()).values()) {
        if (report.type === "media-source" && report.kind === "audio") energy += report.totalAudioEnergy ?? 0;
      }
    }
    return energy;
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
async function drive({ owner, two, three, native, room, enter }) {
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
  const moderate = (change) =>
    owner.ask("PATCH", `/api/servers/${room.serverId}/members/${native.id}/voice-moderation`, change);
  await moderate({ muted: true, deafened: true });
  await wait(1000);
  tell(`picture ${join(pictures, "moderated.png")}`);
  await wait(500);
  await moderate({ muted: false, deafened: false });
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

let lastPass = Date.now();
function pass(name, detail) {
  const seconds = Math.round((Date.now() - lastPass) / 1000);
  lastPass = Date.now();
  console.log(`✓ ${name} (${seconds} s)${detail ? `  ${JSON.stringify(detail)}` : ""}`);
}

/** An owner, two more in browsers, and the account that Voxly Preview signs in to. */
async function members() {
  await startServer();
  browser = await chromium.launch({
    ...(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {}),
    args: [
      "--use-fake-ui-for-media-stream",
      "--use-fake-device-for-media-stream",
      "--auto-select-desktop-capture-source=Entire screen",
      "--autoplay-policy=no-user-gesture-required",
      // What it plays is measured in the page. This computer's own output may be asleep.
      "--disable-audio-output"
    ]
  });
  const member = async () => {
    const context = await browser.newContext({ permissions: ["microphone", "camera"], locale: "en-US" });
    await context.addInitScript(watchPeers);
    await context.addInitScript(() => localStorage.setItem("voxly:language", "en"));
    const ask = async (method, path, data) => {
      const answer = await context.request.fetch(`${base}${path}`, { method, data, headers: { origin: base } });
      assert.ok(answer.ok(), `${path}: HTTP ${answer.status()}`);
      return answer.status() === 204 ? undefined : answer.json();
    };
    return { context, ask, post: (path, data) => ask("POST", path, data) };
  };
  const owner = await member();
  await owner.post("/api/bootstrap/owner", { bootstrapToken: secret, nickname: "Browser one" });
  owner.id = (await owner.ask("GET", "/api/me")).user.id;
  const invited = async (nickname) => {
    const who = await member();
    const { invite } = await owner.post("/api/owner/invites", { label: nickname });
    const answer = await who.post("/api/invites/accept", { inviteToken: invite.token, nickname });
    return { ...who, id: answer.user.userId ?? answer.user.id };
  };
  const [two, three, native] = [await invited("Browser two"), await invited("Browser three"), await invited("Native")];
  const { rooms } = await owner.ask("GET", "/api/rooms");
  const room = rooms.find((room) => room.kind === "voice" && !room.isAfk);
  const afk = rooms.find((room) => room.isAfk);
  const enter = async (who) => {
    who.page = await who.context.newPage();
    await who.page.goto(`${base}/app/server/${room.serverId}/voice/${room.id}`);
    await who.page.getByRole("button", { name: "Join this voice room", exact: true }).click();
  };
  return { owner, two, three, native, invited, room, afk, enter };
}

/** Starts the program, signed in as `native` once `signIn` has done its part. */
async function start(native, signIn = codeSignIn) {
  const peer = spawn(binary, [base], {
    stdio: ["pipe", "pipe", "pipe"],
    env: { RUST_LOG: "warn,libwebrtc=off", ...process.env }
  });
  children.push(peer);
  watchLog(peer);
  const heard = [];
  /** What the member's microphone and headset are now, and everything they ever were. */
  const voices = [];
  createInterface({ input: peer.stdout }).on("line", (line) => {
    const event = JSON.parse(line);
    if (process.env.VERBOSE) console.log("  native:", line.slice(0, 300));
    if (event.event === "voice") voices.push(event);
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
  const says = (what) =>
    until(`the member's voice to be ${JSON.stringify(what)}`, () =>
      Object.entries(what).every(([name, value]) => voices.at(-1)?.[name] === value)
    );
  const stats = async () => {
    tell("stats");
    return next("stats");
  };
  /** Whether sound of every one of them arrives. A beep comes about once a second. */
  const hears = async (...users) => {
    const loud = new Set();
    for (let round = 0; round < 15; round++) {
      for (const { user, audio_level } of (await stats()).peers) if (audio_level > 0.001) loud.add(user);
      await wait(100);
    }
    return users.every((user) => loud.has(user));
  };
  const it = { peer, heard, voices, tell, next, says, stats, hears };
  await signIn(native, it);
  it.signedIn = await next("signed-in", 25_000);
  await next("rooms");
  /** Ends the program and looks back at what it said. */
  it.end = async () => {
    tell("quit");
    await until("exit", () => peer.exitCode !== null, 5000);
    assert.equal(peer.exitCode, 0);
    assert.deepEqual(
      heard.filter((event) => event.event === "problem"),
      []
    );
  };
  return it;
}

async function codeSignIn(native, { tell }) {
  const link = await native.post("/api/devices/links");
  tell(link.code);
  await until("the claim", async () => (await native.ask("GET", "/api/devices/links/waiting")).waiting);
  await native.post("/api/devices/links/approve", { approve: true });
}

/** A server with a check only a browser can pass takes no Link code from here. */
async function browserSignIn(native, { tell, next }) {
  const link = await native.post("/api/devices/links");
  tell(link.code);
  assert.match((await next("refused")).text, /Sign in with your browser/);
  const launch = await native.post("/api/devices/desktop-launches");
  tell(`voxly://open?origin=${encodeURIComponent(base)}&launch=${launch.id}`);
  const { confirmation } = await next("claimed");
  const ask = (path) => native.ask("GET", `/api/devices/${path}`);
  const { authorizationId } = await ask(`desktop-launches/${launch.id}`);
  const waiting = await ask(`desktop-authorizations/${authorizationId}`);
  assert.equal(waiting.confirmation, confirmation, "Both sides must show the same number");
  await native.post(`/api/devices/desktop-authorizations/${authorizationId}/decision`, { approve: true });
}

/** Each page has a peer for every other member, the native one included. */
const pageStats = (who) => who.page.evaluate(() => window.labStats());
const areConnected = async (viewers, peers = 3) => {
  const pages = await Promise.all(viewers.map(pageStats));
  return pages.every((all) => all.length === peers && all.every((peer) => peer.state === "connected"));
};
/** How many of the others each page hears nothing of. */
const silent = async (viewers) => {
  const before = await Promise.all(viewers.map(pageStats));
  await wait(1500);
  const after = await Promise.all(viewers.map(pageStats));
  return after.map(
    (peers, page) => peers.filter((peer, index) => !(peer.energy > before[page][index]?.energy + 1e-5)).length
  );
};
const areSilent = async (viewers, count) => (await silent(viewers)).every((it) => it === count);

/** Everybody hears everybody, Voxly Preview included. */
async function everybodyHears(what, viewers, it) {
  await until(`every connection ${what}`, () => areConnected(viewers), 30_000);
  await until(`every browser to hear everyone ${what}`, () => areSilent(viewers, 0));
  await until(`Voxly Preview to hear all three ${what}`, () => it.hears(...viewers.map((who) => who.id)));
}

const parts = {
  /** What the member and an owner do to a call. */
  async controls({ owner, two, three, native, room, enter }) {
    const viewers = [owner, two, three];
    await stopServer();
    await startServer(challenge);
    const it = await start(native, browserSignIn);
    const { tell, next, says } = it;
    pass("signed in through a browser, on a server with Turnstile");

    // Two members are inside before Voxly Preview arrives, one comes after.
    await Promise.all([enter(owner), enter(two)]);
    await until("two in the call", () => areConnected([owner, two], 1));
    tell(`join ${room.id}`);
    assert.equal((await next("joined")).heard, true);
    await until("Voxly Preview in the call", () => areConnected([owner, two], 2));
    await enter(three);
    await everybodyHears("at first", viewers, it);
    pass("two-way voice with three browsers, joining before and after");

    tell("mute");
    await until("the mute", () => areSilent(viewers, 1));
    tell("unmute");
    await until("the unmute", () => areSilent(viewers, 0));
    tell("deafen");
    await says({ deafened: true, heard: false });
    await until("the deafen", () => areSilent(viewers, 1));
    tell("undeafen");
    await says({ deafened: false, heard: true });
    await until("sound after the deafen", () => areSilent(viewers, 0));
    pass("mute and deafen, and what was before them");

    tell("unplug");
    await says({ heard: false });
    await next("troubles", 5000, ({ troubles }) => troubles.includes("MicrophoneLost"));
    await until("the lost microphone", () => areSilent(viewers, 1));
    assert.ok(await areConnected(viewers), "the call ended with the microphone");
    tell("plug");
    await until("the microphone to be back", () => areSilent(viewers, 0));
    pass("a microphone that goes and comes back keeps the call");

    const moderate = (change) =>
      owner.ask("PATCH", `/api/servers/${room.serverId}/members/${native.id}/voice-moderation`, change);
    await moderate({ muted: true });
    await says({ ownerMuted: true, heard: false });
    const since = it.voices.length;
    for (const line of ["unmute", "deafen", "undeafen", "unplug", "plug"]) {
      tell(line);
      await wait(250);
    }
    await until("the owner's mute", () => areSilent(viewers, 1));
    assert.ok(
      it.voices.slice(since).every((voice) => voice.ownerMuted && !voice.heard),
      "an owner's mute was lifted"
    );
    await moderate({ deafened: true });
    await says({ ownerMuted: true, ownerDeafened: true, deafened: false });
    // A move carries both, and nobody hears the member on the way.
    const { room: other } = await owner.post(`/api/servers/${room.serverId}/rooms`, { name: "Second", kind: "voice" });
    const move = async (to) => {
      await owner.post(`/api/servers/${room.serverId}/voice/members/${native.id}/move`, { roomId: to.id });
      await next("left");
      return next("joined", 20_000, (joined) => joined.room === to.id);
    };
    assert.equal((await move(other)).heard, false);
    assert.equal((await move(room)).heard, false);
    await until("every connection after a move", () => areConnected(viewers));
    await until("the owner's mute after a move", () => areSilent(viewers, 1));
    assert.ok(it.voices.slice(since).every((voice) => voice.ownerMuted && !voice.heard));
    await moderate({ muted: false, deafened: false });
    await says({ ownerMuted: false, ownerDeafened: false, heard: true });
    await everybodyHears("after the owner let go", viewers, it);
    pass("an owner's mute, deafen and move, never lifted for a moment");

    // Whoever an owner muted is not heard here either, whatever their own program sends.
    const silence = (muted) =>
      owner.ask("PATCH", `/api/servers/${room.serverId}/members/${two.id}/voice-moderation`, { muted });
    /** The page turns its microphone off by itself. This turns it on again. */
    const insists = () =>
      two.page.evaluate(() => {
        const senders = window.labPeers.flatMap((peer) => peer.getSenders());
        const tracks = senders.map((sender) => sender.track).filter((track) => track?.kind === "audio");
        const were = tracks.map((track) => track.enabled);
        for (const track of tracks) track.enabled = true;
        return were.some((enabled) => !enabled);
      });
    await silence(true);
    await until("the page to obey", insists);
    await until("the muted member to be silent", async () => !(await it.hears(two.id)));
    const sentBefore = await two.page.evaluate(() => window.labSoundSent());
    assert.equal(await it.hears(two.id), false);
    assert.ok((await two.page.evaluate(() => window.labSoundSent())) > sentBefore + 0.01, "the page sent no sound");
    await silence(false);
    await everybodyHears("after the other mute", viewers, it);
    pass("a member an owner muted is silent here, whatever they send");

    tell("mute");
    await says({ heard: false });
    assert.equal((await move(other)).heard, false);
    assert.equal((await move(room)).heard, false);
    pass("a move keeps the member's own mute");

    await owner.post(`/api/servers/${room.serverId}/voice/${room.id}/members/${native.id}/disconnect`);
    assert.match((await next("left")).reason, /OwnerDisconnect/);
    await until("Voxly Preview to be gone", () => areConnected(viewers, 2));
    // Coming back is a choice, and starts afresh.
    tell(`join ${room.id}`);
    assert.equal((await next("joined")).heard, true);
    await everybodyHears("after coming back", viewers, it);
    tell("leave");
    await next("left");
    await until("Voxly Preview to be gone", () => areConnected(viewers, 2));
    pass("an owner's disconnect, coming back, and leaving", { signedInAs: it.signedIn.user === native.id });
    await it.end();
  },

  /** What the network, and two sides that speak at once, do to its connections. */
  async routes({ owner, two, three, native, room, enter }) {
    const viewers = [owner, two, three];
    const it = await start(native);
    const { tell, next, heard } = it;
    await enter(owner);
    tell(`join ${room.id}`);
    await next("joined");
    await Promise.all([enter(two), enter(three)]);
    await everybodyHears("at first", viewers, it);
    pass("two-way voice over routes that can be lost");

    // Both sides want something new of the connection at the same time.
    tell("share");
    await next("sharing");
    await owner.page.getByRole("button", { name: /watch/i }).first().waitFor();
    between.hold();
    await owner.page
      .getByRole("button", { name: /camera/i })
      .first()
      .click();
    await owner.page.getByRole("button", { name: /watch/i }).first().click();
    await until("two offers that cross", () => {
      const all = between.held;
      return all.includes("in offer") && all.includes("out offer");
    });
    const crossed = between.release().filter((it) => it.endsWith("offer"));
    await until("the camera after the glare", async () => {
      tell(`watch ${owner.id} camera`);
      await wait(700);
      return heard.some((event) => event.event === "video" && event.user === owner.id);
    });
    await until("the share after the glare", async () => (await pageStats(owner)).some((peer) => peer.frames > 5));
    await everybodyHears("after the glare", viewers, it);
    tell("unshare");
    await next("sharing", 5000, ({ name }) => name === null);
    pass("offers that cross", { crossed });

    heard.length = 0;
    between.loseRoutes();
    await next("peer", 20_000, ({ state }) => state === "Reconnecting");
    await everybodyHears("over new routes", viewers, it);
    assert.ok(!heard.some((event) => event.event === "left"));
    pass("a lost route is replaced");

    // A page that reloads is a new media instance with the same account.
    await two.page.reload();
    await two.page.getByRole("button", { name: "Join this voice room", exact: true }).click();
    await everybodyHears("after a reload", viewers, it);
    pass("a reloaded browser is heard again");
    await it.end();
  },

  /** A server that Voxly Preview, or nobody, can reach for a while. */
  async outages({ owner, two, three, native, room, enter }) {
    const viewers = [owner, two, three];
    const it = await start(native);
    const { tell, next, heard } = it;
    await Promise.all(viewers.map(enter));
    tell(`join ${room.id}`);
    await next("joined");
    await everybodyHears("at first", viewers, it);

    // Shorter than the server keeps a seat: the others notice nothing.
    const energy = async () => (await pageStats(two)).reduce((total, peer) => total + peer.energy, 0);
    const peers = async () => (await pageStats(two)).length;
    heard.length = 0;
    between.cut();
    await next("offline");
    const during = await energy();
    await wait(4000);
    assert.ok((await energy()) > during + 1e-5, "sound stopped with the server");
    assert.equal(await peers(), 3);
    between.mend();
    await next("rooms", 25_000);
    await everybodyHears("after a short outage", viewers, it);
    assert.deepEqual(
      heard.filter((event) => event.event === "peer"),
      [],
      "a connection was touched"
    );
    pass("an outage shorter than the seat is kept");

    // Longer: the seat is gone, the others close their side, and the member returns as new.
    between.cut();
    await next("offline");
    await until("the others to see the member go", async () => (await peers()) === 2, 25_000);
    assert.ok(heard.some((event) => event.event === "peer" && event.state === null));
    assert.ok(!heard.some((event) => event.event === "left"));
    between.mend();
    await next("rooms", 40_000);
    await everybodyHears("after a long outage", viewers, it);
    pass("an outage longer than the seat is kept");

    // The whole server goes away and forgets who was where.
    await stopServer();
    await next("offline");
    const alone = await energy();
    await wait(1500);
    assert.ok((await energy()) > alone + 1e-5, "sound stopped with the server");
    await startServer();
    await next("rooms", 25_000);
    await everybodyHears("after the server came back", viewers, it);
    pass("a server that starts again");

    await it.end();
  },

  /** With programs that stand in for the ones that fetch a Track, which this computer may not have. */
  async music({ owner, invited, room, enter }) {
    const { members } = await owner.ask("GET", `/api/servers/${room.serverId}/members`);
    const bot = members.find((member) => member.isBot);
    assert.ok(bot, "no Music bot on this server");
    const botId = bot.userId ?? bot.id;
    // Only the side that does not offer asks for a restart, and the lower id offers.
    let native;
    for (let tries = 0; !native; tries++) {
      assert.ok(tries < 40, "no account with a higher id than the Music bot's");
      const who = await invited(`Native ${tries}`);
      if (who.id > botId) native = who;
    }
    const assets = join(root, "apps/bot/test");
    const program = async (name, lines) => {
      const path = join(folder, name);
      await writeFile(path, `#!${process.execPath}\nconst { readFileSync } = require("node:fs");\n${lines}\n`);
      await chmod(path, 0o700);
      return path;
    };
    const extractor = await program(
      "extractor",
      `if (process.argv.includes("--dump-single-json"))
         process.stdout.write(readFileSync(${JSON.stringify(join(assets, "fixtures/video.json"))}));
       else process.stdout.write("sound");`
    );
    const encoder = await program(
      "encoder",
      `const chime = readFileSync(${JSON.stringify(join(assets, "assets/chime.opus"))});
       process.stdin.resume().on("end", () => process.stdout.write(Buffer.concat(Array(60).fill(chime))));`
    );
    const music = spawn(process.execPath, ["apps/bot/dist/src/main.js"], {
      cwd: root,
      env: {
        ...process.env,
        VOXLY_SERVER_URL: `http://127.0.0.1:${back}`,
        VOXLY_BOT_TOKEN: botToken,
        VOXLY_YTDLP_PATH: extractor,
        VOXLY_FFMPEG_PATH: encoder
      },
      stdio: ["ignore", "pipe", "pipe"]
    });
    children.push(music);
    for (const stream of [music.stdout, music.stderr]) {
      createInterface({ input: stream }).on("line", (line) => process.env.VERBOSE && console.log("  bot:", line));
    }
    const it = await start(native);
    const { tell, next, heard } = it;
    await enter(owner);
    tell(`join ${room.id}`);
    await next("joined");
    await owner.page.getByRole("button", { name: "Music", exact: true }).first().click();
    const input = owner.page.getByRole("textbox", { name: "Track name or YouTube link" });
    await input.fill("https://youtu.be/aB3dE5gH7jK");
    await until("the Music bot to take the Track", async () => {
      await input.press("Enter");
      await wait(1000);
      return (await it.stats()).peers.some((peer) => peer.user === botId);
    });
    await until("Voxly Preview to hear the Music bot", () => it.hears(botId));
    pass("the Music bot is heard");

    heard.length = 0;
    between.loseRoutes();
    await next("peer", 20_000, ({ user, state }) => user === botId && state === "Reconnecting");
    await next("peer", 30_000, ({ user, state }) => user === botId && state === "Connected");
    await until("the Music bot after a restart", () => it.hears(botId));
    pass("the Music bot is heard again after a request for a restart");
    await it.end();
  },

  /** Cameras and shares. */
  async media({ owner, two, three, native, room, enter }) {
    const viewers = [owner, two, three];
    const it = await start(native);
    const { peer, tell, next, heard } = it;
    const nativeStats = it.stats;
    await Promise.all(viewers.map(enter));
    tell(`join ${room.id}`);
    await next("joined");
    await everybodyHears("at first", viewers, it);

    // A browser's camera, seen natively.
    await owner.page
      .getByRole("button", { name: /camera/i })
      .first()
      .click();
    await until("camera in the snapshot", async () => {
      heard.length = 0;
      tell(`watch ${owner.id} camera`);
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
    const [from, begin] = [await sharedTo(), usage()];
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
      cpuPercentOfOneCore: Math.round((end.seconds - begin.seconds) * 10),
      memoryMb: end.megabytes
    });
    tell("unshare");
    await next("sharing");

    await it.end();
  }
};

try {
  const all = await members();
  if (process.env.WINDOW) await drive(all);
  else await parts[part](all);
} catch (error) {
  console.error(error);
  process.exitCode = 1;
} finally {
  if (failures.length) {
    console.error("failed negotiations:", failures);
    process.exitCode = 1;
  }
  await browser?.close().catch(() => {});
  for (const child of children) child.kill();
  between.close();
  await rm(folder, { recursive: true, force: true });
}
