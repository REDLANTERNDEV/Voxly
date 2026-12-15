import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { describe, it } from "node:test";
import type { RoomSummary, VoiceMemberState, VoiceSnapshot } from "@voxly/shared";
import { translate } from "../src/lib/i18n.js";
import type { ServerChannels } from "../src/lib/serverChannels.js";
import { serverVoiceActivities, serverVoiceActivity } from "../src/lib/serverVoiceActivity.js";

const room = (id: string, kind: "text" | "voice" = "voice", serverId = "s") =>
  ({ id, serverId, kind, position: 0 }) as RoomSummary;
const channels = (...rooms: RoomSummary[]): ServerChannels => ({ rooms, categories: [], uncategorizedPosition: 0 });
const member = (userId: string, isBot = false) => ({ user: { userId, nickname: userId, isBot } }) as VoiceMemberState;
const snapshot = (roomId: string, ...members: VoiceMemberState[]): VoiceSnapshot => ({
  roomId,
  viewerInVoiceRoom: false,
  members
});

describe("server voice activity", () => {
  it("is self when the member's own voice room belongs to the Server", () => {
    assert.equal(serverVoiceActivity(channels(room("t", "text"), room("v")), {}, "v"), "self");
  });

  it("is not self for a voice room on another Server", () => {
    assert.equal(serverVoiceActivity(channels(room("v")), {}, "elsewhere"), null);
  });

  it("is occupied when a person is in one of the Server's listed voice rooms", () => {
    assert.equal(serverVoiceActivity(channels(room("v")), { v: snapshot("v", member("a")) }, null), "occupied");
  });

  it("ignores a roster for a channel no longer in the Server's list", () => {
    // Deleted, or turned Hidden: the snapshot may linger, the badge must not.
    assert.equal(serverVoiceActivity(channels(room("v")), { gone: snapshot("gone", member("a")) }, null), null);
  });

  it("does not count a Bot alone as somebody in voice", () => {
    assert.equal(serverVoiceActivity(channels(room("v")), { v: snapshot("v", member("bot", true)) }, null), null);
    assert.equal(
      serverVoiceActivity(channels(room("v")), { v: snapshot("v", member("bot", true), member("a")) }, null),
      "occupied"
    );
  });

  it("is quiet for empty rooms and unloaded Servers", () => {
    assert.equal(serverVoiceActivity(channels(room("v")), { v: snapshot("v") }, null), null);
    assert.equal(serverVoiceActivity(undefined, {}, "v"), null);
  });

  it("maps every loaded Server and leaves quiet ones out", () => {
    const byServer = {
      mine: channels(room("v1", "voice", "mine")),
      busy: channels(room("v2", "voice", "busy")),
      quiet: channels(room("v3", "voice", "quiet"))
    };
    assert.deepEqual(serverVoiceActivities(byServer, { v2: snapshot("v2", member("a")) }, "v1"), {
      mine: "self",
      busy: "occupied"
    });
  });
});

describe("server voice badge presentation", () => {
  it("draws the badge as decoration and names the state in the icon's label", () => {
    const rail = readFileSync("src/components/shell/WorkspaceRail.tsx", "utf8");
    assert.match(rail, /className=\{`server-voice-badge is-\$\{voice\}`\}\s+aria-hidden="true"/);
    assert.match(rail, /aria-label=\{label\}/);
    assert.equal(translate("en", "server.voiceSelf"), "you are in voice");
    assert.equal(translate("tr", "server.voiceSelf"), "sesli kanaldasın");
    assert.equal(translate("en", "server.voiceOccupied"), "people in voice");
    assert.equal(translate("tr", "server.voiceOccupied"), "sesli kanalda kişiler var");
  });

  it("keeps letter avatars out of text selection", () => {
    const styles = readFileSync("src/styles.css", "utf8");
    const rule = styles.match(/\.avatar,\s*\.call-avatar,\s*\.channel-access-avatar,\s*\.server-avatar\s*\{([^}]*)\}/);
    assert.ok(rule);
    assert.match(rule[1]!, /(^|[^-])user-select:\s*none/);
  });
});
