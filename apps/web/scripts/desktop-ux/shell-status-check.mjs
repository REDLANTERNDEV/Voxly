import assert from "node:assert/strict";
import { chromium, expect } from "@playwright/test";

/** The member panel choice, the dock's place, and what it says about the connection. */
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
        /** The card keeps its corner and its own room; the panels beside it reach the window's foot. */
        const checkPlaces = async (state) => {
          const boxes = await page.evaluate(() =>
            Object.fromEntries(
              [".voice-dock", ".workspace-rail", ".rail", ".main-panel", ".member-panel"].flatMap((name) => {
                const box = document.querySelector(`.app-shell > ${name}`)?.getBoundingClientRect();
                return box?.width
                  ? [[name, { left: box.left, right: box.right, top: box.top, bottom: box.bottom }]]
                  : [];
              })
            )
          );
          const where = `${state} ${width}px ${JSON.stringify(boxes)}`;
          const { ".voice-dock": card, ...panels } = boxes;
          assert.equal(card.left, 10, where);
          assert.equal(card.right, 298, where);
          assert.equal(card.bottom, 758, where);
          for (const [name, panel] of Object.entries(panels)) {
            const apart = panel.right <= card.left || panel.left >= card.right || panel.bottom <= card.top;
            assert(apart, `${name} runs under the card: ${where}`);
            if (/main|member/.test(name)) assert.equal(panel.bottom, 758, `${name}: ${where}`);
          }
          const spill = await page.locator(".app-shell > .voice-dock").evaluate((element) => {
            const frame = element.getBoundingClientRect();
            return [...element.querySelectorAll("button, summary")]
              .map((part) => part.getBoundingClientRect())
              .filter(
                (box) => box.width && (box.left < frame.left || box.right > frame.right || box.bottom > frame.bottom)
              ).length;
          });
          assert.equal(spill, 0, `a control leaves the card: ${where}`);
        };
        await open();
        const dock = page.locator("#root > .app-shell > .voice-dock");
        const toggle = page.getByRole("button", { name: label.list, exact: true });
        const panel = page.locator(".member-panel");

        await expect(panel).toBeVisible();
        await expect(toggle).toHaveAttribute("aria-pressed", "true");
        await expect(dock.locator(".dock-connection")).toHaveCount(0);
        assert.doesNotMatch(await page.locator("#root").innerText(), /\d ms|Offline|Çevrimdışı/);
        const header = await page.locator(".room-header").boundingBox();
        assert(header.height <= 80, `header wrapped at ${width}px: ${header.height}`);
        await checkPlaces("panel open");
        await shot("open");
        await toggle.focus();
        await page.keyboard.press("Enter");
        await expect(panel).toBeHidden();
        await expect(toggle).toBeFocused();
        await checkPlaces("panel closed");
        assert.equal(await dock.locator(".dock-toggles, .dock-leave").count(), 0);
        await shot("closed");

        const summary = dock.locator(".account-menu > summary");
        await summary.focus();
        await page.keyboard.press("Enter");
        const menu = await dock.locator(".account-menu-panel").boundingBox();
        assert(menu.x >= 0 && menu.y >= 0 && menu.x + menu.width <= width, JSON.stringify(menu));
        await shot("account");
        await page.keyboard.press("Escape");
        await expect(dock.locator(".account-menu-panel")).toHaveCount(0);
        await expect(summary).toBeFocused();
        await open();
        await expect(panel).toBeHidden();
        await expect(toggle).toHaveAttribute("aria-pressed", "false");

        await page.evaluate(() => window.fixtureOverride({ socketState: "reconnecting" }));
        await expect(dock.locator(".dock-connection")).toContainText(label.lost);
        await checkPlaces("reconnecting");
        await shot("lost");

        await page.evaluate(() => window.fixtureOverride({ serverAnswering: false }));
        await expect(dock.locator(".dock-connection")).toContainText(label.lost);

        await page.evaluate(() => window.fixtureJoin());
        for (const [grade, symptom] of [
          ["breaking", "loss"],
          ["clear", "none"]
        ]) {
          await page.evaluate((next) => window.fixtureOverride(next), {
            voiceSnapshots,
            voiceQuality: quality(grade, symptom)
          });
          await checkPlaces(grade);
          await expect(dock.locator(".dock-toggles .control-icon:visible")).toHaveCount(2);
          await expect(dock.locator(".dock-controls").getByRole("button")).toHaveCount(3);
          const leave = await dock.locator(".dock-connection .dock-leave").boundingBox();
          const line = await dock.locator(".dock-connection").boundingBox();
          assert(leave.x + leave.width >= line.x + line.width - 1, "Leave is not at the end of the connection's line");
          await shot(grade);
        }
        await page.evaluate((next) => window.fixtureOverride(next), {
          voiceSnapshots,
          voiceQuality: quality("clear"),
          microphoneHealthWarning: true,
          currentNickname: "Bartholomew Featherstonehaugh-Cholmondeley"
        });
        await checkPlaces("long name and warning");
        await shot("long");
        // Music opens over a text channel too: it belongs to the call.
        await dock.locator(".dock-controls .music-button").click();
        await expect(page.locator(".chat-dialog .music-panel")).toBeVisible();
        await shot("music");
        await page.keyboard.press("Escape");
        await expect(page.locator(".chat-dialog")).toHaveCount(0);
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
        await signal.click();
        await expect(detail).toBeVisible();
        await signal.click();
        await expect(detail).toHaveCount(0);
        await signal.click();
        await page.evaluate(() => window.fixtureLeave());
        await expect(detail).toHaveCount(0);
        await page.evaluate(() => window.fixtureJoin());
        await expect(signal).toBeVisible();
        await expect(detail).toHaveCount(0);
        // The call goes on while another Server is on screen.
        await page.evaluate(() =>
          window.fixtureOverride({
            activeVoiceRoomId: "elsewhere",
            channelsByServer: { other: { rooms: [{ id: "elsewhere", name: "Studio" }] } }
          })
        );
        await expect(dock.locator(".dock-status-room")).toHaveText("Studio");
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
