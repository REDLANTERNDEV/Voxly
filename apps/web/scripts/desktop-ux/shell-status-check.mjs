import assert from "node:assert/strict";
import { chromium, expect } from "@playwright/test";

/** The member panel choice and what the dock says about the connection. */
const shots = process.env.VOXLY_SHOT_DIR;
const browser = await chromium.launch({
  headless: true,
  ...(process.env.VOXLY_TEST_BROWSER_PATH ? { executablePath: process.env.VOXLY_TEST_BROWSER_PATH } : {})
});
const words = {
  en: { list: "Member list", connected: "Voice connected", lost: "Reconnecting", details: "Voice connection" },
  tr: { list: "Üye listesi", connected: "Ses bağlı", lost: "Yeniden bağlanıyor", details: "Ses bağlantısı" }
};
const quality = (grade, symptom = "none") => ({
  grade,
  symptom,
  reading: { grade, symptom, lossPercent: 0.4, concealedMs: 0, spedUpMs: 0, slowedDownMs: 0, bufferMs: 40 },
  transport: { rttMs: 24, candidateType: "host", candidatePairState: "succeeded" },
  recoveryRequests: [],
  clearPeers: []
});
const voiceSnapshots = {
  "fixture-voice": {
    roomId: "fixture-voice",
    viewerInVoiceRoom: true,
    members: ["fixture", "other"].map((id) => ({
      user: { userId: id, nickname: id, role: "member" },
      media: { mic: true, camera: false, screen: false, deafened: false },
      moderation: { muted: false, deafened: false }
    }))
  }
};
try {
  const desktop = async (language) => {
    for (const theme of ["dark", "light"])
      for (const width of [1366, 1181, 901]) {
        const label = words[language];
        const context = await browser.newContext({ viewport: { width, height: 768 }, reducedMotion: "reduce" });
        const page = await context.newPage();
        const errors = [];
        page.on("pageerror", (error) => errors.push(error.message));
        const open = async () => {
          await page.goto(`http://127.0.0.1:1422/?mobile-shell&browser&${language}`);
          await page.evaluate((value) => (document.documentElement.dataset.theme = value), theme);
        };
        const shot = (name) =>
          shots
            ? page
                .evaluate(() => new Promise((done) => setTimeout(done, 250)))
                .then(() => page.screenshot({ path: `${shots}/${name}-${width}-${language}-${theme}.png` }))
            : undefined;
        await open();
        const dock = page.locator("#root > .voice-dock");
        const toggle = page.getByRole("button", { name: label.list, exact: true });
        const panel = page.locator(".member-panel");

        await expect(panel).toBeVisible();
        await expect(toggle).toHaveAttribute("aria-pressed", "true");
        await expect(dock.locator(".dock-connection")).toHaveCount(0);
        assert.doesNotMatch(await page.locator("#root").innerText(), /\d ms|Offline|Çevrimdışı/);
        const header = await page.locator(".room-header").boundingBox();
        assert(header.height <= 80, `header wrapped at ${width}px: ${header.height}`);
        await shot("open");
        await toggle.focus();
        await page.keyboard.press("Enter");
        await expect(panel).toBeHidden();
        await expect(toggle).toBeFocused();
        const composer = await page.locator(".composer").boundingBox();
        const account = await dock.locator(".dock-self").boundingBox();
        assert(composer.y + composer.height <= account.y + 1, JSON.stringify({ width, composer, account }));
        await shot("closed");
        await open();
        await expect(panel).toBeHidden();
        await expect(toggle).toHaveAttribute("aria-pressed", "false");

        await page.evaluate(() => window.fixtureOverride({ socketState: "reconnecting" }));
        await expect(dock.locator(".dock-connection")).toContainText(label.lost);
        await shot("lost");

        await page.evaluate(() => window.fixtureJoin());
        for (const [grade, symptom] of [
          ["breaking", "loss"],
          ["clear", "none"]
        ]) {
          await page.evaluate((next) => window.fixtureOverride(next), {
            voiceSnapshots,
            voiceQuality: quality(grade, symptom)
          });
          await shot(grade);
        }
        const signal = dock.locator("button.connection-signal");
        await expect(signal).toContainText(label.connected);
        assert.doesNotMatch(await signal.innerText(), /\d ms/);
        const tip = dock.locator(".connection-latency-tip");
        await expect(tip).toBeHidden();
        await signal.hover();
        await expect(tip).toHaveText("24 ms");
        await expect(tip).toBeVisible();
        await shot("tip");
        await signal.focus();
        await page.keyboard.press("Enter");
        const detail = page.getByRole("dialog", { name: label.details, exact: true });
        await expect(detail).toContainText("24 ms");
        const box = await detail.boundingBox();
        const anchor = await signal.boundingBox();
        assert(box.x >= 0 && box.y >= 0 && box.x + box.width <= width && box.y + box.height <= anchor.y);
        await shot("detail");
        await page.keyboard.press("Escape");
        await expect(detail).toHaveCount(0);
        await expect(signal).toBeFocused();
        assert.equal(errors.length, 0, errors.join("\n"));
        console.log(`${language} ${theme} ${width}px passed`);
        await context.close();
      }
  };
  await Promise.all(["en", "tr"].map(desktop));

  for (const width of [390, 900]) {
    const page = await browser.newPage({ viewport: { width, height: 844 }, hasTouch: true, reducedMotion: "reduce" });
    await page.addInitScript(() => localStorage.setItem("voxly:member-panel:v1", "hidden"));
    await page.goto("http://127.0.0.1:1422/?mobile-shell&browser&tr");
    await page.locator(".mobile-topbar button").last().click();
    await expect(page.locator(".member-panel")).toBeVisible();
    if (shots) await page.screenshot({ path: `${shots}/phone-members-${width}.png` });
    await page.locator(".drawer-scrim").click({ position: { x: 5, y: 400 } });
    await page.locator(".mobile-topbar button").first().click();
    await expect(page.locator(".drawer-voice-status .account-menu")).toBeInViewport();
    if (shots) await page.screenshot({ path: `${shots}/phone-quiet-${width}.png` });
    await page.evaluate(() => window.fixtureJoin());
    await page.evaluate((next) => window.fixtureOverride(next), { voiceSnapshots, voiceQuality: quality("clear") });
    await page.locator(".drawer-voice-status button.connection-signal").click();
    const box = await page.getByRole("dialog", { name: "Ses bağlantısı", exact: true }).boundingBox();
    assert(box.x >= 0 && box.y >= 0 && box.x + box.width <= width && box.y + box.height <= 844);
    if (shots) await page.screenshot({ path: `${shots}/phone-detail-${width}.png` });
    console.log(`phone ${width}px passed`);
    await page.close();
  }
} finally {
  await browser.close();
}
