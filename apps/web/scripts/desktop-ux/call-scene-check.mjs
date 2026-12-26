// The call area in a crowded room, against the disposable fixture server.
import assert from "node:assert/strict";
import { chromium } from "@playwright/test";

const base = "http://127.0.0.1:1422/implementation.html?screen=voice&crowd&warning";
const browser = await chromium.launch({
  headless: true,
  args: ["--autoplay-policy=no-user-gesture-required"],
  ...(process.env.VOXLY_TEST_BROWSER_PATH ? { executablePath: process.env.VOXLY_TEST_BROWSER_PATH } : {})
});
const enlarged = "li.is-enlarged";

async function open({ width, height, touch = false, query = "", noFullscreen = false }) {
  const context = await browser.newContext({ viewport: { width, height }, hasTouch: touch, isMobile: touch });
  const page = await context.newPage();
  page.setDefaultTimeout(8_000);
  if (noFullscreen)
    await page.addInitScript(() => Object.defineProperty(Document.prototype, "fullscreenEnabled", { value: false }));
  await page.goto(base + query);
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
      ".voice-tile-caption, .stream-tile-badge, .stream-tile-controls, .stream-watch-label, .call-avatar, .sidebar-menu-trigger, .call-bar-controls";
    for (const tile of document.querySelectorAll(".voice-tile-grid > li")) {
      const frame = tile.getBoundingClientRect();
      const boxes = [...tile.querySelectorAll(parts)]
        .map((part) => ({ name: part.classList[0], box: part.getBoundingClientRect() }))
        .filter(({ box }) => box.width > 0 && box.height > 0);
      const name = tile.querySelector("strong").textContent;
      boxes.forEach(({ name: part, box }, index) => {
        if (
          box.left < frame.left - 1 ||
          box.right > frame.right + 1 ||
          box.top < frame.top - 1 ||
          box.bottom > frame.bottom + 1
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
  const picture = await page.locator(enlarged).evaluate((tile) => tile.getBoundingClientRect().height / innerHeight);
  assert(picture > 0.6, `${size} fullscreen picture fills only ${Math.round(picture * 100)}%`);
  await page.context().close();
}
async function checkStopAnother() {
  const page = await open({ width: 1280, height: 800 });
  await watch(page, "Alex");
  await page.locator(`${enlarged} .voice-stream-watch`).click({ position: { x: 20, y: 20 } });
  await watch(page, "Zoë");
  await fullscreen(page, true);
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
/**
 * Leave, camera and screen are drawn once in every state. The microphone and
 * headset stay in the account card on a wide screen, whatever else shows them.
 */
async function checkOneCallRow(width, height, query = "") {
  const page = await open({ width, height, query: `&dock${query}` });
  const wide = width > 900;
  const shot = (name) =>
    process.env.VOXLY_SHOT_DIR
      ? page.screenshot({ path: `${process.env.VOXLY_SHOT_DIR}/room-${name}-${width}x${height}${query}.png` })
      : undefined;
  const check = async (state, onStage) => {
    const label = `${width}px ${state}`;
    const root = state === "fullscreen" ? ".call-scene " : "";
    assert.equal(await page.locator(`${root}.dock-leave:visible`).count(), 1, `${label}: Leave`);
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
async function checkHidePeople() {
  const page = await open({ width: 1366, height: 768, query: "&dock" });
  await watch(page, "Alex");
  await page.getByRole("button", { name: "Hide people", exact: true }).click();
  assert.equal(await page.locator(".voice-person-tile:visible").count(), 0);
  const other = await page.locator('.voice-stream-watch[aria-label$="— Zoë"]').boundingBox();
  assert(other && other.y + 40 < 768, "the other stream is hidden with the people");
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
  () => checkOneCallRow(1920, 1080),
  () => checkOneCallRow(1366, 768),
  () => checkOneCallRow(1366, 768, "&ownerMuted&theme=light&lang=tr"),
  () => checkOneCallRow(1366, 600),
  () => checkOneCallRow(1181, 768),
  () => checkOneCallRow(901, 700),
  () => checkOneCallRow(390, 844),
  () => checkOpensInView(1024, 600, false),
  () => checkOpensInView(844, 390, true),
  () => checkOpensInView(667, 375, true),
  () => checkCameraFits(1366, 768),
  () => checkCameraFits(320, 568),
  checkHidePeople,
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
    `Call area: ${sizes.length} sizes, stopping another stream, focus, one call row, opening in view, cameras, hidden people, hover, and no fullscreen`
  );
