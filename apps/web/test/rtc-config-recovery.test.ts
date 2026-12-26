import assert from "node:assert/strict";
import { describe, it } from "node:test";
import type { RtcConfigResponse } from "../src/types.js";
import * as appModule from "../src/app/rtcConfig.js";

describe("RTC configuration recovery", () => {
  it("uses public STUN only before a successful authenticated configuration", () => {
    const recover = (
      appModule as unknown as {
        rtcConfigAfterFetchFailure?: (current: RtcConfigResponse, hasSuccessfulConfig: boolean) => RtcConfigResponse;
      }
    ).rtcConfigAfterFetchFailure;
    const empty: RtcConfigResponse = { iceServers: [], expiresAt: null };
    const workingTurn: RtcConfigResponse = {
      iceServers: [{ urls: "turn:turn.voxly.example:3478", username: "user", credential: "credential" }],
      expiresAt: 1_700_003_600
    };

    assert.equal(typeof recover, "function");
    assert.deepEqual(recover?.(empty, false), {
      iceServers: [{ urls: "stun:stun.l.google.com:19302" }],
      expiresAt: null
    });
    assert.equal(recover?.(workingTurn, true), workingTurn);
  });

  it("refreshes as soon as a sleeping Device wakes past the due time", (t) => {
    t.mock.timers.enable({ apis: ["setInterval", "Date"], now: 0 });
    const page = new EventTarget();
    let refreshes = 0;
    appModule.scheduleRtcConfigRefresh(3_600, () => (refreshes += 1), page);

    page.dispatchEvent(new Event("focus"));
    assert.equal(refreshes, 0, "coming back early refreshes nothing");

    // Asleep: the clock moves on while no timer runs.
    t.mock.timers.setTime(4 * 3_600_000);
    page.dispatchEvent(new Event("visibilitychange"));
    assert.equal(refreshes, 1);
    page.dispatchEvent(new Event("focus"));
    t.mock.timers.tick(appModule.rtcConfigCheckMs * 2);
    assert.equal(refreshes, 1, "one schedule refreshes once");
  });

  it("refreshes five minutes before expiry without any event, unless cancelled", (t) => {
    t.mock.timers.enable({ apis: ["setInterval", "Date"], now: 0 });
    const page = new EventTarget();
    const refreshed: string[] = [];
    appModule.scheduleRtcConfigRefresh(3_600, () => refreshed.push("kept"), page);
    const cancel = appModule.scheduleRtcConfigRefresh(3_600, () => refreshed.push("cancelled"), page);
    cancel();

    t.mock.timers.tick(55 * 60_000 - 1);
    assert.deepEqual(refreshed, []);
    t.mock.timers.tick(1);
    assert.deepEqual(refreshed, ["kept"]);
  });
});
