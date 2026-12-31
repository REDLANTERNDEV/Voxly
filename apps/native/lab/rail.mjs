/**
 * The list of Servers and channels against a real Voxly server. Everything is local and
 * thrown away.
 *
 *   npm run build -w @voxly/server
 *   node apps/native/lab/rail.mjs
 *
 * `app/src/app/real/tests.rs` holds the steps. This starts the server, changes it the way
 * a browser would, and stands between it and Voxly Preview to count connections and hold
 * answers back.
 *
 * With a folder, it takes pictures of the window and of the web client there instead:
 *
 *   npm run build -w @voxly/web
 *   (cd apps/native && cargo build --locked -p voxly-app --features lab)
 *   node apps/native/lab/rail.mjs <folder>
 */
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import { once } from "node:events";
import { mkdir, mkdtemp, rm } from "node:fs/promises";
import { createServer, request as ask } from "node:http";
import { connect } from "node:net";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { chromium } from "@playwright/test";
import { io } from "socket.io-client";
import { roleColors } from "@voxly/shared";
import { freePort, healthy, root, serve, someone, wait } from "./server.mjs";

const pictures = process.argv[2] && resolve(process.argv[2]);
const folder = await mkdtemp(join(tmpdir(), "voxly-native-rail-"));
const file = join(folder, "lab.sqlite");
const secret = randomBytes(32).toString("hex");
const [port, front] = [await freePort(), await freePort()];
const base = `http://127.0.0.1:${front}`;

/** Marks what this script asks itself, so that the rest is Voxly Preview. */
const own = { "x-lab": "1" };
const member = () => someone(base, own);
const isNative = ({ headers }) => !headers["x-lab"] && !headers["user-agent"]?.includes("Mozilla");
const sockets = new Set();
let held;

const between = createServer((request, response) => {
  const { headers, method, url } = request;
  const passed = ask({ port, host: "127.0.0.1", method, path: url, headers }, async (answer) => {
    const parts = await answer.toArray();
    // What the server said by now, delivered later.
    if (held && isNative(request) && url === held.path) {
      held.asked();
      await held.release;
    }
    response.writeHead(answer.statusCode, answer.headers).end(Buffer.concat(parts));
  });
  passed.on("error", () => response.destroy());
  request.pipe(passed);
});
between.on("upgrade", (request, socket) => {
  const lines = [`${request.method} ${request.url} HTTP/1.1`];
  const { rawHeaders } = request;
  for (let index = 0; index < rawHeaders.length; index += 2) {
    lines.push(`${rawHeaders[index]}: ${rawHeaders[index + 1]}`);
  }
  const passed = connect(port, "127.0.0.1", () => passed.write(`${lines.join("\r\n")}\r\n\r\n`));
  if (isNative(request)) sockets.add(socket);
  const end = () => {
    sockets.delete(socket);
    socket.destroy();
    passed.destroy();
  };
  for (const side of [socket, passed]) side.on("error", end).on("close", end);
  socket.pipe(passed).pipe(socket);
});

let server;
async function start() {
  server = serve({ port, base, file, secret });
  await healthy(base);
}
async function stop() {
  server.kill();
  await once(server, "exit");
}

/** In voice without sound: the server only knows what a member says of themselves. */
const voices = [];
function browse(who) {
  const socket = io(base, {
    transports: ["websocket"],
    forceNew: true,
    extraHeaders: { ...own, origin: base, cookie: who.cookie() }
  });
  voices.push(socket);
  return socket;
}
async function enter(who, room, media = {}) {
  const socket = browse(who);
  await once(socket, "connect");
  const quiet = { mic: true, camera: false, screen: false, deafened: false, speaking: false };
  const joined = await socket.emitWithAck("voice:join", { roomId: room, media: { ...quiet, ...media } });
  assert.ok(joined.ok, JSON.stringify(joined));
  return socket;
}

const owner = member();
const native = member();
const people = [];
const known = {};
const at = (server, path = "") => `/api/servers/${known[server]}${path}`;

async function invite(who, server, nickname) {
  const { invite } = await owner.call("POST", at(server, "/invites"), { label: "Lab" });
  return who.call("POST", "/api/invites/accept", { inviteToken: invite.token, ...(nickname ? { nickname } : {}) });
}
async function room(server, name, kind = "text", more = {}) {
  const { room } = await owner.call("POST", at(server, "/rooms"), { name, kind, ...more });
  known[name] = room.id;
}
async function category(server, name) {
  const { category } = await owner.call("POST", at(server, "/categories"), { name });
  known[name] = category.id;
}
async function role(name, more = {}) {
  const { role } = await owner.call("POST", at("first", "/roles"), { name });
  known[name] = role.id;
  await owner.call("PATCH", at("first", `/roles/${role.id}`), more);
}
const give = (who, name) => owner.call("PUT", at("first", `/members/${who.id}/roles/${known[name]}`));

/** Online without being in voice. */
async function appear(who) {
  const socket = browse(who);
  await once(socket, "connect");
  return socket;
}
async function choose(who, choice) {
  const { ok } = await (who.socket ??= await appear(who)).emitWithAck("presence:setChoice", choice);
  assert.ok(ok, JSON.stringify(choice));
}
/** Who is online in the first Server, as somebody who comes just now is told. */
async function presence(who) {
  const socket = browse(who);
  const told = new Promise((done) =>
    socket.on("presence:serverSnapshot", ({ serverId, users }) => serverId === known.first && done(users))
  );
  const users = await told;
  socket.disconnect();
  return users;
}
const only = (...users) => ({ access: { isPrivate: true, listed: false, userIds: users } });
const listed = (...users) => ({ access: { isPrivate: true, listed: true, userIds: users } });

async function begin() {
  await start();
  await owner.call("POST", "/api/bootstrap/owner", { bootstrapToken: secret, nickname: "Olive" });
  const { servers } = await owner.call("GET", "/api/servers");
  known.first = servers[0].id;
  await owner.call("PATCH", at("first"), { name: "Friends" });
  const { rooms } = await owner.call("GET", at("first", "/rooms"));
  for (const { id, kind, isAfk } of rooms) known[isAfk ? "afk" : kind] = id;
  const answer = await invite(native, "first", "Native");
  native.id = answer.user.userId ?? answer.user.id;
  for (const nickname of ["Ferhunde", "Şule", "A member with quite a long name"]) {
    const who = member();
    people.push(who);
    const { user } = await invite(who, "first", nickname);
    who.id = user.userId ?? user.id;
  }
  const { server } = await owner.call("POST", "/api/servers", { name: "Club" });
  known.club = server.id;
  await invite(native, "club");
  // Hidden from the start, and with someone in it.
  await category("first", "Archive");
  await room("first", "hidden-vault", "voice", only(people[0].id));
  await room("first", "hidden-notes", "text", only(people[0].id));
}

/** What the steps in Rust ask for, by path. */
const actions = {
  code: async () => (await native.call("POST", "/api/devices/links", {})).code,
  approve: async () => {
    while (!(await native.call("GET", "/api/devices/links/waiting")).waiting) await wait(50);
    await native.call("POST", "/api/devices/links/approve", { approve: true });
  },
  "hidden-ids": async () => [known["hidden-vault"], known["hidden-notes"]].join(" "),
  "enter-hidden": () => enter(people[0], known["hidden-vault"]),
  "create-channel": () => room("first", "fresh"),
  "rename-channel": () => owner.call("PATCH", at("first", `/rooms/${known.fresh}`), { name: "renamed" }),
  "create-category": () => category("first", "Games"),
  "rename-category": () => owner.call("PATCH", at("first", `/categories/${known.Games}`), { name: "Play" }),
  /** The new channel into the new category, and that above everything else. */
  "move-channel": async () => {
    const { rooms, categories } = await owner.call("GET", at("first", "/rooms"));
    const rest = [{ id: null }, ...categories.filter(({ id }) => id !== known.Games)];
    const groups = rest.map(({ id }) => ({
      categoryId: id,
      roomIds: rooms.filter((room) => room.categoryId === id && room.id !== known.fresh).map((room) => room.id)
    }));
    groups.unshift({ categoryId: known.Games, roomIds: [known.fresh] });
    await owner.call("PATCH", at("first", "/layout"), { groups });
  },
  "delete-category": () => owner.call("DELETE", at("first", `/categories/${known.Games}`)),
  "delete-channel": () => owner.call("DELETE", at("first", `/rooms/${known.fresh}`)),
  "create-diary": () => room("first", "diary", "text", only(native.id)),
  "diary-id": () => known.diary,
  "hide-diary": () => owner.call("PUT", at("first", `/rooms/${known.diary}/access`), only().access),
  "list-club-room": () => room("club", "backstage", "voice", listed()),
  "kick-from-club": () => owner.call("POST", at("club", `/members/${native.id}/kick`)),
  "return-to-club": () => invite(native, "club"),
  "club-id": () => known.club,
  "come-online": async () => {
    people[1].socket = await appear(people[1]);
  },
  "be-busy": () => choose(people[1], { status: "dnd", duration: { mode: "indefinite" } }),
  "go-offline": () => people[1].socket.disconnect(),
  "rename-member": () => owner.call("PATCH", at("first", `/members/${people[1].id}/nickname`), { nickname: "Selin" }),
  cut: () => sockets.forEach((socket) => socket.destroy()),
  "create-role": () => role("Guides", { separate: true, color: roleColors[3] }),
  "give-role": () => give(people[1], "Guides"),
  /** What the server last told others of the member at the window. */
  "native-status": async () => {
    const seen = await presence(people[1]);
    return seen.find(({ userId }) => userId === native.id)?.status ?? "offline";
  },
  /** The next answer about the Club's channels stays here. */
  hold: () => {
    held = { path: at("club", "/rooms") };
    held.release = new Promise((done) => (held.let = done));
    held.came = new Promise((done) => (held.asked = done));
  },
  held: () => held.came,
  release: async () => {
    held.let();
    held = undefined;
    await wait(500);
  },
  down: stop,
  /** Something changes that no event will tell of. */
  "up-changed": async () => {
    const sqlite = new DatabaseSync(file, { timeout: 5000 });
    sqlite.prepare("update rooms set name = 'while-away' where id = ?").run(known.text);
    sqlite.close();
    await start();
  },
  connections: () => sockets.size
};

const helper = createServer(async (request, response) => {
  try {
    const answer = await actions[request.url.slice(1)]();
    response.end(["string", "number"].includes(typeof answer) ? String(answer) : "");
  } catch (error) {
    console.error(request.url, error);
    response.writeHead(500).end();
  }
});

let browser;
let app;

/** The same member in the real window and in the web client, with something of everything. */
async function compare() {
  await mkdir(pictures, { recursive: true });
  await category("first", "Games");
  for (const name of ["Projects", "Empty", "Plans"]) await category("club", name);
  await room("first", "announcements");
  await room("first", "a-channel-with-a-name-too-long-for-the-rail");
  await room("first", "diary", "text", only(native.id));
  await room("first", "chess", "text", { categoryId: known.Games });
  await room("first", "Table one", "voice", { categoryId: known.Games });
  await invite(people[2], "club");
  await room("club", "Board room", "voice", { categoryId: known.Projects, ...listed(people[2].id) });
  await room("club", "blueprints", "text", { categoryId: known.Plans });
  const { server } = await owner.call("POST", "/api/servers", { name: "ışık" });
  known.third = server.id;
  await invite(native, "third");
  const { rooms } = await owner.call("GET", at("club", "/rooms"));
  await enter(owner, rooms.find((room) => room.kind === "voice" && !room.isAfk).id);
  await enter(people[0], known.voice, { screen: true, camera: true });
  await enter(people[1], known.voice, { mic: false, deafened: true });
  await enter(people[2], known["Board room"], { mic: false });

  // Somebody of every kind in the list of members.
  await role("Guides", { separate: true, color: roleColors[3] });
  await role("Night shift", { color: roleColors[0] });
  await give(people[1], "Guides");
  await give(people[1], "Night shift");
  await give(native, "Night shift");
  await choose(people[1], { status: "dnd", duration: { mode: "indefinite" } });
  await owner.call("PATCH", at("club", `/members/${native.id}/nickname`), { nickname: "Kulüpte" });

  browser = await chromium.launch({
    executablePath: process.env.CHROMIUM,
    args: ["--use-fake-ui-for-media-stream", "--use-fake-device-for-media-stream", "--disable-audio-output"]
  });
  const binary = join(root, "apps/native/target", process.env.PROFILE ?? "debug", "voxly-preview");
  app = spawn(binary, [base, "--synthetic", "--lab"], { stdio: ["pipe", "ignore", "inherit"] });
  const tell = (line) => app.stdin.write(`${line}\n`);
  await wait(2500);
  tell(`code ${await actions.code()}`);
  await actions.approve();
  while (!sockets.size) await wait(100);
  await wait(1500);
  tell(`server ${known.club}`);
  await wait(500);
  tell(`fold ${known.Plans}`);

  const views = [];
  for (const theme of ["light", "dark"]) {
    for (const language of ["en", "tr"]) views.push([theme, language]);
  }
  const pages = [];
  for (const [theme, language] of views) {
    const context = await browser.newContext({
      viewport: { width: 1180, height: 760 },
      deviceScaleFactor: 2,
      reducedMotion: "reduce",
      permissions: ["microphone"]
    });
    await context.addCookies([...native.cookies].map(([name, value]) => ({ name, value, url: base })));
    await context.addInitScript(
      ([theme, language]) => {
        localStorage.setItem("voxly:theme", theme);
        localStorage.setItem("voxly:language", language);
      },
      [theme, language]
    );
    context.setDefaultTimeout(8000);
    const page = await context.newPage();
    await page.goto(`${base}/app/server/${known.club}/text/${rooms.find((room) => room.kind === "text").id}`);
    await page.locator(".channel-category-head", { hasText: /plans/i }).getByRole("button").first().click();
    pages.push({ page, name: `${theme}-${language}` });
  }
  /** In a browser the web client has no shortcuts, so there is only the window to look at. */
  const both = async (state, { web = true } = {}) => {
    await wait(1200);
    for (const [index, { page, name }] of pages.entries()) {
      const [theme, language] = views[index];
      if (web) {
        await page.mouse.move(700, 500);
        await page.locator(".rail").evaluate((rail) => rail.scrollTo(0, 0));
        await page.screenshot({ path: join(pictures, `${state}-${name}-web.png`) });
      }
      tell(`theme ${theme}`);
      tell(`language ${language}`);
      await wait(400);
      tell(`picture ${join(pictures, `${state}-${name}-native.png`)}`);
      await wait(400);
    }
  };
  await both("other");
  for (const { page } of pages) await page.goto(`${base}/app/server/${known.first}/text/${known.text}`);
  tell(`server ${known.first}`);
  tell(`open ${known.text}`);
  await both("text");
  // What opens over the page. The window is pressed where the first page has it.
  const press = async (find, button = "left") => {
    const box = await find(pages[0].page).boundingBox();
    for (const { page } of pages) await find(page).click({ button });
    tell("theme light");
    tell("language en");
    await wait(300);
    tell(
      `${button === "left" ? "click" : "menu"} ${Math.round(box.x + box.width / 2)} ${Math.round(box.y + box.height / 2)}`
    );
    await wait(700);
  };
  const leave = async () => {
    for (const { page } of pages) await page.keyboard.press("Escape");
    tell("key escape");
    await wait(300);
  };
  const row = (name) => (page) => page.locator(".member-row", { hasText: name }).first();
  const chip = (page) => page.locator(".account-menu > summary:visible");
  await press(chip);
  await both("account");
  await press((page) => page.locator(".account-status-row"));
  await both("status");
  await leave();
  await leave();
  await press(row("Şule"));
  await both("profile");
  await leave();
  await press(row("Şule"), "right");
  await both("member-menu");
  await leave();
  // The web client's own two sections of it are in its larger Settings.
  for (const { page } of pages) {
    await chip(page).click();
    await page.locator("button.account-card-row:not(.account-status-row)").nth(1).click();
    await page.locator(".settings-nav-item", { hasText: /^(Voice & audio|Ses)$/ }).click();
  }
  tell("sound");
  await both("sound");
  // The browser draws the web client's list of devices itself, and leaves it out of a picture.
  tell("key tab");
  tell("key enter");
  await both("sound-devices");
  tell("key escape");
  // Push to talk, which has no shortcut yet.
  for (const key of ["tab", "enter", "down", "enter"]) tell(`key ${key}`);
  await both("microphone-mode", { web: false });
  await leave();
  tell("shortcuts");
  await wait(300);
  // Nobody listens for keys in this window, and it says so.
  for (const key of ["tab", "tab", "tab", "enter"]) tell(`key ${key}`);
  await both("shortcuts", { web: false });
  tell("key escape");
  await press(row("Native"));
  await both("own-profile");
  await leave();
  await press(chip);
  await press((page) => page.locator("button.account-card-row:not(.account-status-row)").first());
  await wait(500);
  await press((page) => page.locator(".profile-server-field input").first());
  for (const { page } of pages) await page.keyboard.type("Someone");
  for (const letter of "someone") tell(`key ${letter}`);
  await both("nicknames");
  for (const { page } of pages) await page.locator(".profile-unsaved .btn-ghost").click();
  for (let typed = "someone".length; typed > 0; typed--) tell("key backspace");
  await wait(300);
  await leave();
  tell(`open ${known.voice}`);
  await wait(1500);
  await both("call");
  tell("leave");
  await wait(500);
  tell(`open ${known.text}`);
  await stop();
  await wait(5000);
  await both("lost");
  tell("quit");
  await once(app, "exit");
  assert.deepEqual([app.exitCode, app.signalCode], [0, null]);
}

try {
  await new Promise((done) => between.listen(front, "127.0.0.1", done));
  await begin();
  if (pictures) {
    await compare();
  } else {
    await new Promise((done) => helper.listen(0, "127.0.0.1", done));
    const steps = spawn(
      "cargo",
      ["test", "--locked", "-p", "voxly-app", "--", "--ignored", "--nocapture", "against_a_real_server"],
      {
        cwd: join(root, "apps/native"),
        env: { ...process.env, VOXLY_LAB: base, VOXLY_LAB_HELPER: `127.0.0.1:${helper.address().port}` },
        stdio: "inherit"
      }
    );
    const [code] = await once(steps, "exit");
    process.exitCode = code ?? 1;
  }
} finally {
  for (const socket of voices) socket.disconnect();
  await browser?.close().catch(() => {});
  if (app?.exitCode === null) app.kill();
  server?.kill();
  for (const one of [helper, between]) {
    one.close();
    one.closeAllConnections();
  }
  for (const socket of sockets) socket.destroy();
  await rm(folder, { recursive: true, force: true });
}
