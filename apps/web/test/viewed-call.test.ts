import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { describe, it } from "node:test";
import type { VoiceMemberState } from "@voxly/shared";
import { isViewingOwnCall } from "../src/lib/viewedCall.js";

const member = (userId: string) => ({ user: { userId } }) as VoiceMemberState;
const confirmed = { viewerInVoiceRoom: true, members: [member("me"), member("other")] };

describe("whether the call area on screen is this Device's call", () => {
  it("is true only in the call's own room, once the server confirms it", () => {
    assert.equal(isViewingOwnCall("lounge", "lounge", confirmed, "me"), true);
  });

  it("is false in a text channel, in another voice room, and outside a call", () => {
    assert.equal(isViewingOwnCall(null, "lounge", undefined, "me"), false);
    assert.equal(isViewingOwnCall("studio", "lounge", confirmed, "me"), false);
    assert.equal(isViewingOwnCall("lounge", null, confirmed, "me"), false);
  });

  it("is false until the snapshot names this Device, so the card keeps Leave meanwhile", () => {
    assert.equal(isViewingOwnCall("lounge", "lounge", undefined, "me"), false);
    assert.equal(isViewingOwnCall("lounge", "lounge", { ...confirmed, viewerInVoiceRoom: false }, "me"), false);
    assert.equal(isViewingOwnCall("lounge", "lounge", { ...confirmed, members: [member("other")] }, "me"), false);
  });
});

describe("the account card's place", () => {
  const visual = readFileSync("src/visual-refresh.css", "utf8");
  const wide = visual.match(/\.app-shell\s+>\s+\.voice-dock\s+\{[^}]*\}/)?.[0] ?? "";

  it("is a row of the shell's grid, so the browser reserves its height", () => {
    assert.match(wide, /grid-row:\s+2;/);
    assert.match(wide, /grid-column:\s+1 \/ 3;/);
    assert.match(wide, /position:\s+relative;/);
    assert.doesNotMatch(visual, /calc\(100% \+ var\(--dock\)/);
  });

  it("is drawn inside the shell it is a row of", () => {
    const chrome = readFileSync("src/components/shell/AppChrome.tsx", "utf8");
    const shell = chrome.indexOf("<MemberPanel");
    const end = chrome.indexOf("<NotificationViewport", shell);
    assert.match(chrome.slice(shell, end), /<VoiceDock\b[\s\S]*\/>\s*<\/div>/);
  });
});
