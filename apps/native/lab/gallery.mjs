/**
 * Puts the web client's own parts in the places of `app/src/gallery.rs`, and pictures of
 * both beside each other, in both themes and languages. Look at them: nothing here judges.
 *
 *   npm run build:tests -w @voxly/web
 *   (cd apps/native && cargo build --locked -p voxly-app --features lab)
 *   node apps/native/lab/gallery.mjs <folder for the pictures>
 *
 * Set CHROMIUM to a Chromium executable if Playwright's own is not installed.
 */
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdir, readFile } from "node:fs/promises";
import { createInterface } from "node:readline";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "@playwright/test";
import { createElement as h } from "react";
import { renderToStaticMarkup } from "react-dom/server";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../../..");
const folder = resolve(process.argv[2] ?? assert.fail("Name a folder for the pictures"));
const web = (path) => import(join(root, "apps/web/dist-test/src", path));
const size = { width: 1180, height: 860 };

const Icons = await web("components/ui/Icons.js");
const { translate } = await web("lib/i18n.js");
const { ControlButton, StatusPill } = await web("components/ui/Primitives.js");
const { AudioLevelControl } = await web("components/AudioControls.js");
const { Avatar } = await web("components/ui/Avatar.js");
const { RoleLabels } = await web("components/ui/RoleLabels.js");
const { RoleTintedName } = await web("components/ui/RoleTintedName.js");
const { InviterName } = await web("components/ui/InviterName.js");
const { BrandLockup } = await web("components/ui/Navigation.js");
const { NotificationViewport } = await web("components/ui/Notifications.js");
const { MessageListSkeleton } = await web("components/AppShellSkeleton.js");
const { roleColors } = await import("@voxly/shared");

const nothing = () => {};
const div = (style, ...children) => h("div", { style }, ...children);
const flex = { alignItems: "center", display: "flex", gap: 14 };
/** Classes that style what is inside them, without their own box. */
const inside = (classes, ...children) =>
  classes.reduceRight(
    (inner, name) => [h("div", { className: name, style: { display: "contents" } }, ...inner)],
    children
  )[0];

function page(t) {
  const row = (caption, ...parts) =>
    div(
      { alignItems: "center", display: "flex" },
      div({ color: "var(--muted)", flex: "none", fontSize: 12, width: 130 }, caption),
      div(flex, ...parts)
    );
  const button = (tone, label, disabled, icon) =>
    h("button", { className: `btn btn-${tone}`, disabled, type: "button" }, icon, label);
  const tones = (disabled) => [
    button("primary", t("common.startScreenShare"), disabled),
    button("ghost", t("common.cancel"), disabled),
    button("danger", t("common.leave"), disabled)
  ];
  const control = (props, icon) =>
    h(ControlButton, { label: t("common.muteMic"), tone: "neutral", enabled: true, onClick: nothing, ...props }, icon);
  const iconButtons = () => [
    h("button", { className: "icon-btn", type: "button" }, h(Icons.GearIcon)),
    control({ active: true }, h(Icons.MicIcon, { off: false })),
    control({ active: false }, h(Icons.ScreenIcon, { off: false })),
    control({ active: false, silenced: true }, h(Icons.MicIcon, { off: true })),
    control({ active: false, tone: "danger" }, h(Icons.MicIcon, { off: true })),
    h("button", { className: "btn btn-danger dock-leave", type: "button" }, h(Icons.LeaveIcon)),
    control({ active: true, enabled: false }, h(Icons.MicIcon, { off: false })),
    control({ active: true, tone: "danger", enabled: false }, h(Icons.MicIcon, { off: true }))
  ];
  const label = t("audio.notificationSounds");
  const toggles = [false, true].flatMap((disabled) =>
    [true, false].flatMap((on) => [
      h("button", { className: `audio-switch ${on ? "is-on" : ""}`, disabled, type: "button" }, h("span")),
      inside(
        ["channel-access-list"],
        h("input", { type: "checkbox", defaultChecked: on, disabled, "aria-label": label })
      )
    ])
  );
  const slider = (value, disabled) => {
    const markup = renderToStaticMarkup(
      h(AudioLevelControl, { label: t("audio.outputVolume"), value, onChange: nothing })
    );
    const html = disabled ? markup.replace("<input", "<input disabled") : markup;
    return h("div", { style: { width: 240 }, dangerouslySetInnerHTML: { __html: html } });
  };
  const people = ["ada", "Şule", "a", "b", "🙂", "nameless"];
  const presences = [null, "online", "idle", "dnd", "offline", "invisible"];
  const surfaces = {
    surface: "var(--surface)",
    bg: "var(--bg)",
    surface_warm: "var(--surface-warm)",
    surface_2: "var(--surface-2)",
    rail_bg: "var(--rail-bg)",
    rail_surface: "var(--rail-surface)"
  };
  const names = (caption, attributes) =>
    h(
      "div",
      {
        ...attributes,
        style: {
          alignItems: "center",
          border: 0,
          borderRadius: 0,
          display: "flex",
          fontSize: 13,
          fontWeight: 590,
          gap: 12,
          height: 26,
          lineHeight: 1.2,
          margin: 0,
          minHeight: 0,
          padding: "0 8px",
          whiteSpace: "nowrap",
          width: 860,
          ...attributes.style
        }
      },
      ...roleColors.map((color) => h(RoleTintedName, { as: "span", name: "Şule Ada", color })),
      h("span", null, caption)
    );
  const notice = (id, tone, titleKey, messageKey, more) => ({
    id,
    tone,
    titleKey,
    messageKey,
    timeoutMs: null,
    occurrences: 1,
    revision: 1,
    ...more
  });
  const notices = (...items) =>
    h("div", { className: "notices", style: { width: 380 } }, h(NotificationViewport, { items, t, onDismiss: nothing, onExpire: nothing, onAction: nothing })); // prettier-ignore
  const role = (color, name, kind) => ({ id: String(color), color, name, kind });

  return div(
    { display: "flex", flexDirection: "column", gap: 18, padding: 20 },
    row("button", ...tones(false), ...tones(true), button("ghost", t("common.copy"), false, h(Icons.CopyIcon))),
    row("icon button", ...iconButtons().toSpliced(5, 1)),
    row(
      "in the dock",
      ...iconButtons()
        .slice(1)
        .map((one) => inside(["voice-dock", "dock-controls", "dock-toggles"], one))
    ),
    row("switch, checkbox", ...toggles),
    row("slider", slider(80), slider(200), slider(80, true)),
    row(
      "segments",
      h(
        "div",
        { className: "theme-options", style: { width: 300 } },
        ...["auto", "light", "dark"].map((name) =>
          h(
            "button",
            { className: "theme-option", type: "button", "aria-pressed": name === "auto" },
            t(`common.${name}`)
          )
        )
      )
    ),
    row(
      "badge",
      h("span", { className: "badge" }, "12"),
      h("span", { className: "badge unread-badge" }, "3"),
      inside(["rail"], h("span", { className: "badge unread-badge mention-badge" }, "3")),
      h("span", { className: "account-card-badge" }, t("common.owner")),
      h("span", { className: "stream-tile-badge is-live" }, t("common.live")),
      h(StatusPill, { tone: "online" }, t("presence.online")),
      h(StatusPill, { tone: "live" }, t("common.live")),
      h(StatusPill, { tone: "warn" }, t("common.checking")),
      h(StatusPill, { tone: "danger" }, t("common.muted"))
    ),
    row(
      "avatar",
      ...people.map((id, index) =>
        div(
          { display: "flex", position: "relative" },
          h(
            Avatar,
            { userId: id, name: id === "nameless" ? "" : id, className: "measured" },
            presences[index] ? h("span", { className: `presence-dot is-${presences[index]}` }) : null
          )
        )
      ),
      h(Avatar, { userId: null, name: "" }),
      inside(["voice-channel-user is-speaking"], h(Avatar, { userId: "ada", name: "ada" }))
    ),
    row(
      "Role label",
      div(
        { width: 900 },
        h(RoleLabels, {
          t,
          roles: [...roleColors.map((color) => role(color, null, "admin")), role(null, null, "everyone")]
        })
      )
    ),
    row(
      "Role colours",
      div(
        {},
        ...Object.entries(surfaces).map(([name, background]) => names(name, { style: { background } })),
        names("member_row_hover", { className: "member-row hovered", style: {} }),
        names("message_hover", { className: "message hovered", style: {} })
      )
    ),
    row(
      "brand, Inviter",
      h(BrandLockup, { subtitle: "chat.example.com" }),
      h("span", null, h(InviterName, { t, person: { state: "active", nickname: "Şule", mentionCode: "4821" } })),
      h("span", null, h(InviterName, { t, person: { state: "deleted", nickname: null } }))
    ),
    row(
      "tooltip",
      h(
        "span",
        { className: "screen-connection-warning", style: { display: "block" } },
        h("span", { className: "shown" }, t("voice.screenConnectionWarning"))
      )
    ),
    row(
      "notification",
      notices(
        notice("danger", "danger", "notification.voiceErrorTitle", "voiceError.microphoneMissing", {
          action: "open-audio-settings",
          occurrences: 2,
          timeoutMs: 3_600_000
        }),
        notice("neutral", "neutral", "notification.voiceNoticeTitle", "voiceNotice.joinedAnotherDevice")
      ),
      notices(
        notice("warning", "warning", "notification.settingsErrorTitle", "devices.signOutFailed", {
          timeoutMs: 3_600_000
        }),
        notice("success", "success", "notification.voiceNoticeTitle", "member.nicknameUpdated")
      )
    ),
    row("loading", div({ width: 380 }, h(MessageListSkeleton, { label: t("room.loadingMessages") })))
  );
}

/** Undoes only what places a part in its page. */
const placed = `
  body { background: var(--surface); margin: 0; overflow: auto; }
  .channel-access-list input { order: 0 !important; }
  body::before, body::after { display: none; }
  .notices .notification-region { inset: auto; max-height: none; overflow: visible; position: static; width: 380px; }
  .screen-connection-warning .shown { display: block; inset: auto; opacity: 1; position: static; visibility: visible; }
`;

const browser = await chromium.launch({ executablePath: process.env.CHROMIUM });
const styles = (
  await Promise.all(
    ["styles", "visual-refresh"].map((name) => readFile(join(root, `apps/web/src/${name}.css`), "utf8"))
  )
).join("\n");
await mkdir(folder, { recursive: true });

/** What a member rests the pointer on, and what they reach with this many Tabs. */
const pointed = [[200, 38], [313, 38], [397, 38], [169, 94], [221, 94], [325, 94], [230, 153], [404, 153]]; // prettier-ignore
const tabs = [1, 5, 9, 14, 15, 18, 20];
const strip = 380;

/** Rows this far down are in a second picture of the window. */
let below;
async function takeWeb(theme, language) {
  const view = await browser.newPage({ viewport: size, deviceScaleFactor: 2, reducedMotion: "reduce" });
  await view.route("**/brand/**", async (route) =>
    route.fulfill({ path: join(root, "apps/web/public", new URL(route.request().url()).pathname) })
  );
  await view.route("http://gallery.test/", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: `<!doctype html><html lang="${language}" data-theme="${theme}"><meta charset="utf-8"><style>${styles}${placed}</style><body>${renderToStaticMarkup(
        page((key, values) => translate(language, key, values))
      )}</body></html>`
    })
  );
  await view.goto("http://gallery.test/");
  // Two rows stand on what only a pointer brings out.
  const session = await view.context().newCDPSession(view);
  await session.send("DOM.enable");
  await session.send("CSS.enable");
  const { root: document } = await session.send("DOM.getDocument");
  const { nodeIds } = await session.send("DOM.querySelectorAll", { nodeId: document.nodeId, selector: ".hovered" });
  for (const nodeId of nodeIds) {
    await session.send("CSS.forcePseudoState", { nodeId, forcedPseudoClasses: ["hover"] });
  }
  await view.waitForTimeout(300);
  below = (await view.evaluate(() => document.documentElement.scrollHeight)) - size.height;
  const pictures = [];
  for (const y of [0, below]) {
    await view.evaluate((top) => scrollTo({ top, behavior: "instant" }), y);
    pictures.push(await view.screenshot());
  }
  const states = [];
  if (language === "en") {
    await view.evaluate(() => scrollTo({ top: 0, behavior: "instant" }));
    for (const [x, y] of pointed) {
      await view.mouse.move(x, y);
      await view.waitForTimeout(200);
      states.push(await view.screenshot({ clip: { x: 0, y: 0, width: size.width, height: strip } }));
    }
    await view.mouse.move(1100, 700);
    for (let pressed = 1; pressed <= tabs.at(-1); pressed++) {
      await view.keyboard.press("Tab");
      if (!tabs.includes(pressed)) continue;
      await view.waitForTimeout(200);
      states.push(await view.screenshot({ clip: { x: 0, y: 0, width: size.width, height: strip } }));
    }
  }
  await view.close();
  return [...pictures, ...states];
}

const native = spawn(join(root, "apps/native/target/debug/voxly-preview"), ["--gallery", "--lab"], {
  stdio: ["pipe", "pipe", "inherit"]
});
const closed = once(native, "exit").then(() => assert.fail("The gallery closed"));
closed.catch(() => {});
const answers = createInterface({ input: native.stdout })[Symbol.asyncIterator]();
const tell = (line) => native.stdin.write(`${line}\n`);
async function takeNative(name) {
  const path = join(folder, name);
  tell(`picture ${path}`);
  const answer = await Promise.race([
    answers.next(),
    closed,
    new Promise((_, fail) => setTimeout(() => fail(new Error("The gallery took no picture")), 20_000).unref())
  ]);
  assert.equal(answer.value, path);
  return readFile(path);
}

async function compareStates(theme, states) {
  tell("scroll 0");
  const own = [];
  for (const [x, y] of pointed) {
    tell(`point ${x} ${y}`);
    await new Promise((done) => setTimeout(done, 200));
    own.push(await takeNative("state.png"));
  }
  tell("point 1100 700");
  tell("blur");
  for (let pressed = 1; pressed <= tabs.at(-1); pressed++) {
    tell("key tab");
    if (!tabs.includes(pressed)) continue;
    await new Promise((done) => setTimeout(done, 200));
    own.push(await takeNative("state.png"));
  }
  const both = await browser.newPage({ viewport: { width: 1220, height: 200 }, deviceScaleFactor: 2 });
  const half = (bytes) =>
    `<div style="width:600px;height:${strip}px;overflow:hidden"><img width="${size.width}" src="data:image/png;base64,${bytes.toString("base64")}"></div>`;
  const rows = states.map((state, index) => half(state) + half(own[index])).join("");
  await both.setContent(
    `<body style="margin:0;display:grid;grid-template-columns:auto auto;gap:4px 20px;background:#888">${rows}</body>`
  );
  await both.screenshot({ path: join(folder, `both-${theme}-pointer-and-focus.png`), fullPage: true });
  await both.close();
}

try {
  tell("still");
  // The brand mark is drawn once it is loaded, so not yet in the first picture.
  await takeNative("dark-en-top.png");
  for (const [theme, language] of [
    ["dark", "en"],
    ["light", "en"],
    ["dark", "tr"],
    ["light", "tr"]
  ]) {
    const [first, second, ...states] = await takeWeb(theme, language);
    tell(`theme ${theme}`);
    tell(`language ${language}`);
    tell("blur");
    tell("scroll 0");
    await new Promise((done) => setTimeout(done, 400));
    const own = [await takeNative(`${theme}-${language}-top.png`)];
    tell(`scroll ${below}`);
    await new Promise((done) => setTimeout(done, 400));
    own.push(await takeNative(`${theme}-${language}-rest.png`));
    if (states.length) await compareStates(theme, states);
    const both = await browser.newPage({ viewport: { width: 2 * size.width + 20, height: 200 }, deviceScaleFactor: 1 });
    for (const [part, left, right] of [
      ["top", first, own[0]],
      ["rest", second, own[1]]
    ]) {
      const image = (bytes) => `<img width="${size.width}" src="data:image/png;base64,${bytes.toString("base64")}">`;
      await both.setContent(
        `<body style="margin:0;display:grid;grid-template-columns:auto auto;gap:4px 20px;background:#888;font:16px sans-serif"><b>Web</b><b>Preview</b>${image(left)}${image(right)}</body>`
      );
      await both.screenshot({ path: join(folder, `both-${theme}-${language}-${part}.png`), fullPage: true });
    }
    await both.close();
  }
  console.log(`Pictures are in ${folder}`);
} finally {
  tell("quit");
  native.stdin.end();
  await browser.close();
}
