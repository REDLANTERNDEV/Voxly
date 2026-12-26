import assert from "node:assert/strict";
import { chromium, expect } from "@playwright/test";

/** Settings' two ways into the desktop app: where they show, and that they share one launch. */
const shots = process.env.VOXLY_SHOT_DIR;
const windows =
  "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";
const mac = windows.replace("Windows NT 10.0; Win64; x64", "Macintosh; Intel Mac OS X 10_15_7");
const browser = await chromium.launch({
  headless: true,
  ...(process.env.VOXLY_TEST_BROWSER_PATH ? { executablePath: process.env.VOXLY_TEST_BROWSER_PATH } : {})
});

async function open({ width = 1280, query = "?browser", section = "audio", userAgent = windows, fail = false } = {}) {
  const page = await browser.newPage({ viewport: { width, height: 800 }, userAgent });
  page.setDefaultTimeout(8000);
  page.on("pageerror", (error) => assert.fail(error.message));
  await page.goto(`http://127.0.0.1:1422/${query}`);
  await page.getByRole("button", { name: section, exact: true }).waitFor();
  await page.evaluate((initial) => {
    const real = window.fetch;
    window.launches = 0;
    window.failLaunch = initial;
    window.fetch = (input, options) => {
      if (String(input).endsWith("/desktop-launches") && options?.method === "POST") {
        window.launches++;
        if (window.failLaunch) return Promise.resolve(new Response("{}", { status: 503 }));
      }
      return real(input, options);
    };
  }, fail);
  await page.getByRole("button", { name: section, exact: true }).click();
  await page.locator(".settings-dialog").waitFor();
  return { page, nav: page.locator(".settings-open-app > button"), card: page.locator(".desktop-app-card") };
}

const checks = {
  async "one launch serves both places, and closing the dialog returns focus"() {
    const { page, nav, card } = await open({ section: "account" });
    await expect(nav).toHaveAttribute("aria-disabled", "false");
    assert.equal(await page.evaluate(() => window.launches), 1);
    for (const button of [card.getByRole("button"), nav]) {
      await expect(button).toHaveAttribute("aria-disabled", "false");
      await button.click();
      const dialog = page.locator(".desktop-launch-dialog[open]");
      await expect(dialog).toHaveCount(1);
      await dialog.getByRole("button", { name: "Approve", exact: true }).waitFor();
      if (shots) await page.screenshot({ path: `${shots}/settings-app-dialog.png` });
      await page.keyboard.press("Escape");
      await expect(dialog).toHaveCount(0);
      await expect(button).toBeFocused();
      await expect(page.locator(".settings-dialog")).toHaveCount(1);
    }
  },
  async "the navigation row opens and approves from any section"() {
    const { page, nav } = await open();
    await expect(nav).toHaveAttribute("aria-disabled", "false");
    await nav.focus();
    await page.keyboard.press("Enter");
    const dialog = page.locator(".desktop-launch-dialog[open]");
    await dialog.getByRole("button", { name: "Approve", exact: true }).click();
    await dialog.getByRole("button", { name: "Done", exact: true }).click();
    await expect(dialog).toHaveCount(0);
    await expect(nav).toBeFocused();
  },
  async "a failed preparation says so once and a press tries again"() {
    const { page, nav, card } = await open({ fail: true });
    await expect(page.locator(".settings-dialog [role=alert]")).toHaveCount(1);
    const width = () => page.locator(".settings-nav").evaluate((element) => element.getBoundingClientRect().width);
    const failedWidth = await width();
    if (shots) await page.screenshot({ path: `${shots}/settings-app-failed.png` });
    await page.locator(".settings-nav-item", { hasText: "Account" }).click();
    await expect(card.getByRole("alert")).toHaveCount(1);
    await expect(page.locator(".settings-open-app [role=alert]")).toHaveCount(0);
    await page.evaluate(() => (window.failLaunch = false));
    await nav.click();
    await expect(page.locator(".settings-dialog [role=alert]")).toHaveCount(0);
    await expect(nav).toHaveAttribute("aria-disabled", "false");
    assert.equal(await width(), failedWidth, "the message must not widen the navigation");
  },
  async "it shows only where it can help, and fits"() {
    const cases = [
      { width: 1280, nav: true, card: true },
      { width: 721, nav: true, card: true },
      { width: 720, nav: false, card: true },
      { width: 320, nav: false, card: true },
      { width: 1280, userAgent: mac, nav: false, card: true },
      { width: 1280, query: "", nav: false, card: false }
    ];
    await Promise.all(
      cases.map(async (item) => {
        const { page, nav, card } = await open({ ...item, section: "account" });
        const label = JSON.stringify(item);
        assert.equal(await nav.isVisible(), item.nav, `navigation ${label}`);
        assert.equal(await card.isVisible(), item.card, `card ${label}`);
        const spill = await page.evaluate(() =>
          [...document.querySelectorAll(".desktop-app-card, .settings-content, .settings-open-app")].some(
            (element) => element.scrollWidth > element.clientWidth
          )
        );
        assert.equal(spill, false, `overflow ${label}`);
        await page.close();
      })
    );
  }
};

try {
  const results = await Promise.allSettled(Object.values(checks).map((check) => check()));
  results.forEach((result, index) => {
    console.log(result.status === "fulfilled" ? "ok  " : "FAIL", Object.keys(checks)[index]);
    if (result.status === "rejected") console.log(result.reason);
  });
  if (results.some((result) => result.status === "rejected")) process.exitCode = 1;
} finally {
  await browser.close();
}
