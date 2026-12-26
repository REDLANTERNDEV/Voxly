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
    (enter) => Boolean(document.querySelector("li.is-enlarged .call-bar-controls")) === enter,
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
/** The dock's call buttons are the only ones until fullscreen covers the dock. */
async function checkOneCallRow(width, height) {
  const page = await open({ width, height, query: "&dock" });
  await watch(page, "Alex");
  const rows = () => page.locator(".dock-leave:visible").count();
  assert.equal(await rows(), 1, `${width}px draws one row`);
  assert.equal(await page.locator(".voice-dock .dock-leave").isVisible(), true);
  if (process.env.VOXLY_SHOT_DIR) await page.screenshot({ path: `${process.env.VOXLY_SHOT_DIR}/row-${width}.png` });
  await fullscreen(page, true);
  assert.equal(await page.locator(".call-scene .dock-leave").count(), 1);
  await fullscreen(page, false);
  assert.equal(await rows(), 1, `${width}px draws one row after fullscreen`);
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
  () => checkFocus(1280, "Remove Alex from stage"),
  () => checkFocus(800, "Remove Alex from stage"),
  () => checkOneCallRow(1366, 768),
  () => checkOneCallRow(901, 700),
  () => checkOneCallRow(390, 844),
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
    `Call area: ${sizes.length} sizes, stopping another stream, focus, one call row, hover, and no fullscreen`
  );
