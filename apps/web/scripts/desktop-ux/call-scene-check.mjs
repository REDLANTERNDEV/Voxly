// The call area in a crowded channel, against the disposable fixture server.
import assert from "node:assert/strict";
import { chromium } from "@playwright/test";

const base = "http://127.0.0.1:1422/implementation.html?screen=voice&crowd&warning";
const browser = await chromium.launch({
  headless: true,
  args: ["--autoplay-policy=no-user-gesture-required"],
  ...(process.env.VOXLY_TEST_BROWSER_PATH ? { executablePath: process.env.VOXLY_TEST_BROWSER_PATH } : {})
});
const enlarged = "li.is-enlarged";

async function open({ width, height, touch = false, query = "", noFullscreen = false, crowd = true }) {
  const context = await browser.newContext({ viewport: { width, height }, hasTouch: touch, isMobile: touch });
  const page = await context.newPage();
  page.setDefaultTimeout(8_000);
  if (noFullscreen)
    await page.addInitScript(() => Object.defineProperty(Document.prototype, "fullscreenEnabled", { value: false }));
  await page.goto((crowd ? base : base.replace("&crowd", "")) + query);
  await page.locator(".voice-tile-grid").waitFor();
  return page;
}
const watch = async (page, name) => {
  await page.locator(`.voice-stream-watch[aria-label$="— ${name}"]`).click();
  await page.locator(enlarged, { hasText: name }).waitFor();
};
const fullscreen = async (page, on) => {
  await page.evaluate(
    (enter) => (enter ? document.querySelector(".call-scene").requestFullscreen() : document.exitFullscreen()),
    on
  );
  await page.waitForFunction(
    (enter) =>
      Boolean(document.fullscreenElement) === enter &&
      Boolean(
        document.querySelector(
          '.stream-tile-controls [aria-label="Exit full screen"], .stream-tile-controls [aria-label="Tam ekrandan çık"]'
        )
      ) === enter,
    on
  );
};
/** Parts of a tile that touch each other, leave it, or push the page sideways. */
const collisions = (page) =>
  page.evaluate(() => {
    const found = [];
    if (document.documentElement.scrollWidth > innerWidth) found.push("page scrolls sideways");
    const parts =
      ".voice-tile-caption, .stream-tile-badge, .stream-tile-controls, .stream-watch-label, .call-avatar, .sidebar-menu-trigger, .call-bar-controls, .people-toggle";
    for (const tile of document.querySelectorAll(".voice-tile-grid > li")) {
      const frame = tile.getBoundingClientRect();
      const boxes = [...tile.querySelectorAll(parts)]
        .filter((part) => !part.matches(".people-toggle *"))
        .map((part) => ({ name: part.classList[0], box: part.getBoundingClientRect() }))
        .filter(({ box }) => box.width > 0 && box.height > 0);
      const name = tile.querySelector("strong").textContent;
      boxes.forEach(({ name: part, box }, index) => {
        if (
          box.left < frame.left - 1 ||
          box.right > frame.right + 1 ||
          box.top < frame.top - 1 ||
          // The people button hangs beneath the picture, beside the row.
          (part !== "people-toggle" && box.bottom > frame.bottom + 1)
        )
          found.push(`${name}: ${part} leaves its tile`);
        for (const other of boxes.slice(index + 1)) {
          const wide = Math.min(box.right, other.box.right) - Math.max(box.left, other.box.left);
          const high = Math.min(box.bottom, other.box.bottom) - Math.max(box.top, other.box.top);
          if (wide > 1 && high > 1)
            found.push(`${name}: ${part} covers ${other.name} by ${Math.round(wide)}x${Math.round(high)}`);
        }
      });
    }
    return found;
  });

async function checkLayout([width, height, touch]) {
  const page = await open({ width, height, touch, query: "&lang=tr" });
  const size = `${width}x${height}`;
  assert.deepEqual(await collisions(page), [], `${size} grid`);
  await watch(page, "Alex");
  assert.deepEqual(await collisions(page), [], `${size} enlarged`);
  await fullscreen(page, true);
  assert.deepEqual(await collisions(page), [], `${size} fullscreen`);
  const fills = () =>
    page.locator(`${enlarged} video`).evaluate((video) => {
      const box = video.getBoundingClientRect();
      return [box.x, box.y, box.width - innerWidth, box.height - innerHeight].map(Math.round);
    });
  assert.deepEqual(await fills(), [0, 0, 0, 0], `${size} fullscreen is not the whole screen`);
  assert.equal(await page.locator(".voice-person-tile:visible").count(), 0, `${size} fullscreen opens with people`);
  await page.locator(".people-toggle").click();
  await page.locator(".voice-person-tile").first().waitFor();
  assert.deepEqual(await fills(), [0, 0, 0, 0], `${size} people take room from the fullscreen picture`);
  assert.deepEqual(await collisions(page), [], `${size} fullscreen with people`);
  await page.context().close();
}
async function checkStopAnother() {
  const page = await open({ width: 1280, height: 800 });
  await watch(page, "Alex");
  await page.locator(`${enlarged} .voice-stream-watch`).click({ position: { x: 20, y: 20 } });
  await watch(page, "Zoë");
  await fullscreen(page, true);
  await page.locator(".people-toggle").click();
  await page.getByRole("button", { name: "Stream options — Alex" }).focus();
  await page.keyboard.press("Enter");
  await page.getByRole("button", { name: "Stop watching", exact: true }).click();
  await page.getByRole("button", { name: "Watch stream — Alex" }).waitFor();
  assert.equal(await page.locator(enlarged, { hasText: "Zoë" }).count(), 1);
  assert.equal(await page.evaluate(() => Boolean(document.fullscreenElement)), true);
  await page.context().close();
}
async function checkFocus(width, expected) {
  const page = await open({ width, height: 800 });
  await watch(page, "Alex");
  await fullscreen(page, true);
  await page.locator(".call-bar-controls").getByRole("button", { name: "Deafen" }).focus();
  await fullscreen(page, false);
  await page.waitForFunction((label) => document.activeElement?.getAttribute("aria-label") === label, expected, {
    timeout: 3_000
  });
  await page.context().close();
}
async function checkWithoutFullscreen() {
  const page = await open({ width: 375, height: 812, touch: true, noFullscreen: true });
  await watch(page, "Alex");
  assert.equal(await page.getByRole("button", { name: "Fullscreen", exact: true }).count(), 0);
  await page.context().close();
}
async function checkLeaveHover() {
  const page = await open({ width: 1280, height: 800 });
  await watch(page, "Alex");
  await fullscreen(page, true);
  const leave = page.locator(".call-bar-controls .dock-leave");
  await leave.hover();
  assert.equal(await leave.evaluate((element) => getComputedStyle(element).color), "rgb(255, 255, 255)");
  await page.context().close();
}
/** A stream that ends sends the bar back under the tiles; the button in use keeps focus. */
async function checkFocusMoves() {
  const page = await open({ width: 1280, height: 800 });
  await watch(page, "Alex");
  await page.locator(".call-bar-controls").getByRole("button", { name: "Deafen" }).focus();
  await page.evaluate(() => [...document.querySelectorAll("button")].find((b) => b.innerText === "End source").click());
  await page.locator(".call-bar > .call-bar-controls").waitFor();
  assert.equal(
    await page.evaluate(() => document.activeElement?.closest(".call-bar") && document.activeElement.ariaLabel),
    "Deafen",
    "focus lost when the stream ended"
  );
  await page.context().close();
}
/** A wide screen has every call button in the dock and on the call; a narrow one has one bar. */
async function checkCallButtons(width, height, query = "") {
  const page = await open({ width, height, query: `&dock${query}` });
  const wide = width > 900;
  const shot = (name) =>
    process.env.VOXLY_SHOT_DIR
      ? page.screenshot({ path: `${process.env.VOXLY_SHOT_DIR}/room-${name}-${width}x${height}${query}.png` })
      : undefined;
  const check = async (state, onStage) => {
    const label = `${width}px ${state}`;
    assert.equal(await page.locator(".voice-dock .dock-leave:visible").count(), 1, `${label}: Leave in the dock`);
    for (const name of [/^(Music|Müzik)/, /camera|kamera/i, /screen|ekran/i])
      assert.equal(
        await page.locator(".dock-controls").getByRole("button", { name }).count(),
        1,
        `${label}: ${name} in the dock`
      );
    assert.equal(await page.locator(".call-scene .dock-leave").isVisible(), onStage, `${label}: where Leave is`);
    assert.equal(await page.locator(".dock-toggles .control-icon:visible").count(), wide ? 2 : 0, `${label}: card`);
    if (!onStage || !wide) return;
    const states = (root) =>
      page
        .locator(`${root} .control-icon`)
        .evaluateAll((buttons) =>
          buttons.slice(0, 2).map((button) => [button.ariaLabel, button.disabled, button.className])
        );
    assert.deepEqual(await states(".dock-toggles"), await states(".call-bar-controls"), `${label}: copies differ`);
    const seen = await page.locator(".call-bar-controls").evaluate((bar) => {
      const box = bar.getBoundingClientRect();
      return (
        box.top >= 0 && box.bottom <= innerHeight && bar.contains(document.elementFromPoint(box.x + 30, box.y + 28))
      );
    });
    assert.equal(seen, true, `${label}: the call bar is off screen or covered`);
  };
  assert.equal(await page.locator(":is(.dock-leave, .dock-toggles):visible").count(), 0, `${width}px outside the call`);
  await shot("outside");
  await watch(page, "Alex");
  assert.deepEqual(await collisions(page), [], `${width}px beside the card`);
  await check("enlarged", wide);
  if (wide && height >= 700) {
    const people = await page.locator(".voice-tile-grid > li:not(.is-enlarged)").first().boundingBox();
    assert(people.y + 60 <= height, `${width}x${height}: the people row starts off screen at ${people.y}`);
  }
  await shot("enlarged");
  await fullscreen(page, true);
  await check("fullscreen", true);
  await fullscreen(page, false);
  await check("after fullscreen", wide);
  await page.evaluate((target) => document.querySelector(target).click(), `${enlarged} .voice-stream-watch`);
  await page.locator(enlarged).waitFor({ state: "detached" });
  await check("tiles", wide);
  await shot("tiles");
  await page.context().close();
}
/** Watch is often pressed below the fold, and the picture opens at the top. */
async function checkOpensInView(width, height, touch) {
  const page = await open({ width, height, touch, query: "&dock" });
  await watch(page, "Alex");
  await page.waitForFunction(
    (target) => {
      const tile = document.querySelector(target).getBoundingClientRect();
      const surface = document.querySelector(".call-surface").getBoundingClientRect();
      return tile.top >= surface.top - 1 && tile.top < surface.bottom - 100;
    },
    enlarged,
    { timeout: 3_000 }
  );
  await page.context().close();
}
async function checkCameraFits(width, height) {
  const page = await open({ width, height, query: "&dock&camera" });
  await watch(page, "Alex");
  const spill = () =>
    page.locator(".voice-person-tile:has(video)").evaluate((tile) => {
      return tile.querySelector("video").getBoundingClientRect().bottom - tile.getBoundingClientRect().bottom;
    });
  assert((await spill()) <= 0, `${width}px: the camera leaves its tile beside a stream`);
  await page.locator(`${enlarged} .voice-stream-watch`).click();
  await page.locator(enlarged).waitFor({ state: "detached" });
  assert((await spill()) <= 0, `${width}px: the camera leaves its tile in the grid`);
  await page.context().close();
}
/** Hiding people hands their row's space to the picture and leaves nothing behind. */
async function checkHidePeople(width, height, touch, crowd) {
  const page = await open({ width, height, touch, query: "&dock", crowd });
  await watch(page, "Alex");
  const label = `${width}x${height}${crowd ? " crowded" : ""}`;
  const toggle = page.locator(".people-toggle");
  const row = page.locator(".voice-tile-grid > li:not(.is-enlarged):visible");
  const before = await page.locator(enlarged).boundingBox();
  await toggle.click();
  assert.equal(await row.count(), 0, `${label}: something is left in the row`);
  assert.equal(await toggle.locator(".is-live").count(), crowd ? 1 : 0, `${label}: LIVE mark`);
  const after = await page.locator(enlarged).boundingBox();
  const surface = await page.locator(".call-surface").boundingBox();
  const over = await page.locator(".call-surface").evaluate((panel) => panel.scrollHeight - panel.clientHeight);
  assert(after.height > before.height + 60, `${label}: the picture grew only ${after.height - before.height}px`);
  assert(surface.height - after.height < 60, `${label}: ${surface.height - after.height}px is left empty`);
  assert(over <= 1, `${label}: the panel scrolls by ${over}px`);
  const box = await toggle.boundingBox();
  assert(box.height >= (touch ? 44 : 28) && box.y + box.height <= surface.y + surface.height, `${label}: button`);
  await toggle.click();
  assert((await row.count()) >= 2, `${label}: people did not come back`);
  await page.context().close();
}
async function checkMusicWindow() {
  const page = await open({ width: 1366, height: 768, query: "&dock&music" });
  await watch(page, "Alex");
  const dialog = page.getByRole("dialog", { name: "Music" });
  const results = dialog.getByText("Results", { exact: true });
  const inDock = page.locator(".dock-controls .music-button");
  const onCall = page.locator(".call-bar-controls .music-button");
  const shut = (how) =>
    dialog.waitFor({ state: "detached" }).catch(() => assert.fail(`the Music window stays after ${how}`));
  await inDock.click();
  await dialog.getByText("Night drive").first().waitFor();
  await dialog.getByRole("textbox").fill("harbour");
  await page.keyboard.press("Enter");
  await results.waitFor();
  await page.keyboard.press("Escape");
  await results.waitFor({ state: "detached" });
  assert.equal(await dialog.count(), 1, "the first Escape closed the window with the results");
  await page.keyboard.press("Escape");
  await shut("Escape");
  await page.waitForFunction(() => document.activeElement?.closest(".dock-controls .music-button"));
  await onCall.click();
  await dialog.getByRole("button", { name: "Close" }).click();
  await shut("Close");
  await fullscreen(page, true);
  await onCall.click();
  await dialog.waitFor();
  assert(await page.evaluate(() => document.fullscreenElement.contains(document.querySelector(".chat-dialog"))));
  await page.mouse.click(20, 400);
  await shut("a click outside");
  await fullscreen(page, false);
  await inDock.click();
  await dialog.waitFor();
  await page.evaluate(() => [...document.querySelectorAll("button")].find((b) => b.innerText === "Leave room").click());
  await shut("the call ends");
  await watch(page, "Alex");
  assert.equal(await dialog.count(), 0, "the Music window came back with the next call");
  await page.context().close();
}
async function checkRetryTarget() {
  const page = await open({ width: 390, height: 844, touch: true, query: "&playback=failed" });
  await watch(page, "Alex");
  const box = await page.locator(".stream-tile-notice.is-action").boundingBox();
  assert(box.height >= 44, `Retry is ${box.height}px tall`);
  await page.context().close();
}
const sizes = [
  [320, 568, true],
  [375, 812, true],
  [560, 800, true],
  [561, 800, true],
  [720, 900, true],
  [721, 900, false],
  [844, 390, true],
  [900, 700, false],
  [901, 700, false],
  [1280, 800, false],
  [1920, 1080, false]
];
const queue = [
  ...sizes.map((size) => () => checkLayout(size)),
  checkStopAnother,
  () => checkFocus(1280, "Deafen"),
  () => checkFocus(800, "Remove Alex from stage"),
  checkFocusMoves,
  () => checkCallButtons(1920, 1080),
  () => checkCallButtons(1366, 768),
  () => checkCallButtons(1366, 768, "&ownerMuted&theme=light&lang=tr"),
  () => checkCallButtons(1366, 600),
  () => checkCallButtons(1181, 768),
  () => checkCallButtons(901, 700),
  () => checkCallButtons(390, 844),
  () => checkOpensInView(1024, 600, false),
  () => checkOpensInView(844, 390, true),
  () => checkOpensInView(667, 375, true),
  () => checkCameraFits(1366, 768),
  () => checkCameraFits(320, 568),
  () => checkHidePeople(1366, 768, false, false),
  () => checkHidePeople(1920, 1080, false, false),
  () => checkHidePeople(1366, 768, false, true),
  () => checkHidePeople(390, 844, true, false),
  checkMusicWindow,
  checkRetryTarget,
  checkWithoutFullscreen,
  checkLeaveHover
];
const failures = [];
try {
  const work = async () => {
    for (let check = queue.shift(); check; check = queue.shift())
      await check().catch((error) => failures.push(error.message));
  };
  await Promise.all(Array.from({ length: 4 }, work));
} finally {
  await browser.close();
}
if (failures.length) {
  console.error(failures.join("\n\n"));
  process.exitCode = 1;
} else
  console.log(
    `Call area: ${sizes.length} sizes, stopping another stream, focus, call buttons in both places, opening in view, cameras, hidden people, the Music window, hover, and no fullscreen`
  );
