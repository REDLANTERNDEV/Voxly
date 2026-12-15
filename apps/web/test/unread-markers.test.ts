import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { describe, it } from "node:test";
import { notificationMuteMinutes, seededRoleNames, type RoomSummary } from "@voxly/shared";
import { translate } from "../src/lib/i18n.js";
import { canMemberRead } from "../src/lib/memberDirectory.js";
import { unreadBarText, unreadEntry } from "../src/lib/unreadMarkers.js";

const t = (key: string, values: Record<string, string | number>) => `${key}:${JSON.stringify(values)}`;

describe("the new-messages bar", () => {
  it("says since when once the first unread message is on the page, otherwise only how many", () => {
    const entry = unreadEntry({ lastReadSequence: 4, unreadCount: 3 });
    assert.deepEqual(entry, { lastReadSequence: 4, count: 3 });
    assert.equal(unreadBarText(null, "9:15 PM", t), "");
    assert.equal(unreadBarText(entry, null, t), 'chat.newMessagesCount:{"count":3}');
    assert.equal(unreadBarText(entry, "9:15 PM", t), 'chat.newMessagesSince:{"count":3,"time":"9:15 PM"}');
    assert.equal(
      unreadBarText({ lastReadSequence: 4, count: 1 }, "9:15 PM", t),
      'chat.newMessageSince:{"time":"9:15 PM"}'
    );
  });

  it("is worded in both languages", () => {
    for (const language of ["en", "tr"] as const) {
      assert.match(translate(language, "chat.newMessagesSince", { count: 2, time: "21:15" }), /2.*21:15|21:15.*2/);
      assert.ok(translate(language, "notify.markRead").length > 0);
    }
  });
});

describe("who a Mention in a private channel reaches", () => {
  const member = { userId: "reader", role: "member" as const, roleIds: [] };
  const room = (listed: boolean): Pick<RoomSummary, "isPrivate" | "listed" | "accessUserIds" | "accessRoleIds"> => ({
    isPrivate: true,
    listed,
    accessUserIds: [],
    accessRoleIds: []
  });

  it("offers every member of a Listed channel, since every member reads it", () => {
    assert.equal(canMemberRead(room(true), member), true);
    assert.equal(canMemberRead(room(false), member), false);
    assert.equal(canMemberRead({ ...room(false), accessUserIds: ["reader"] }, member), true);
  });
});

describe("Role Mention labels", () => {
  it("words an unnamed Role only in names the server accepts", () => {
    assert.ok((seededRoleNames.admin as readonly string[]).includes(translate("en", "role.admin")));
    assert.ok((seededRoleNames.admin as readonly string[]).includes(translate("tr", "role.admin")));
    assert.ok((seededRoleNames.recruiter as readonly string[]).includes(translate("en", "role.recruiter")));
    assert.ok((seededRoleNames.recruiter as readonly string[]).includes(translate("tr", "role.recruiter")));
  });
});

describe("channel notification controls", () => {
  const rail = readFileSync("src/components/shell/ChannelRail.tsx", "utf8");
  const menu = readFileSync("src/components/shell/NotificationMenuItems.tsx", "utf8");

  it("reach a member without the gear by keyboard and by touch", () => {
    assert.match(rail, /event\.key !== "ContextMenu" && !\(event\.shiftKey && event\.key === "F10"\)/);
    assert.match(rail, /channel-row-touch-menu/);
    const css = readFileSync("src/visual-refresh.css", "utf8");
    assert.match(css, /\.channel-row-touch-menu\s*\{\s*display:\s*none;/);
    assert.match(css, /@media \(pointer: coarse\)[\s\S]*\.channel-row-touch-menu\s*\{\s*display:\s*inline-flex;/);
  });

  it("say when a setting could not be saved", () => {
    assert.match(rail, /server\.notificationSaveFailed/);
  });

  it("offer the mute lengths the server accepts", () => {
    assert.match(menu, /notificationMuteMinutes\.map/);
    assert.deepEqual([...notificationMuteMinutes], [15, 60, 180, 480, 1440]);
  });
});
