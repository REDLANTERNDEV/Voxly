import assert from "node:assert/strict";
import { describe, it } from "node:test";
import type { PresenceUser } from "@voxly/shared";
import { serverPermissions } from "@voxly/shared";
import { canVoiceModerate, currentServerPresence, groupDirectoryMembers } from "../src/lib/memberDirectory.js";
import { readFileSync } from "node:fs";
import { translate } from "../src/lib/i18n.js";
import { readAppSource } from "./app-source.js";

const owner: PresenceUser = { userId: "owner", nickname: "Owner", role: "owner" };
const ada: PresenceUser = { userId: "ada", nickname: "Ada", role: "member" };
const ece: PresenceUser = { userId: "ece", nickname: "Ece", role: "member" };

describe("member directory presence", () => {
  it("limits voice moderation to holders acting on someone below them", () => {
    const asOwner = { role: "owner" as const, permissions: [...serverPermissions], rank: 3, userId: owner.userId };
    const asAda = { role: "member" as const, permissions: [], rank: 0, userId: ada.userId };
    assert.equal(canVoiceModerate(asOwner, [], ada), true);
    assert.equal(canVoiceModerate(asOwner, [], owner), false);
    assert.equal(canVoiceModerate(asAda, [], ece), false);
    // Voice moderation alone does not reach someone at the same rank.
    assert.equal(canVoiceModerate({ ...asAda, permissions: ["voiceModeration"] }, [], ece), false);
  });

  it("groups active directory members online first and keeps offline members", () => {
    const grouped = groupDirectoryMembers([owner, ada, ece], [owner, ece], owner);

    assert.deepEqual(
      grouped.online.map((user) => user.userId),
      ["ece", "owner"]
    );
    assert.deepEqual(
      grouped.offline.map((user) => user.userId),
      ["ada"]
    );
  });

  it("lists your own row under Offline while you are Invisible, as everyone else sees it", () => {
    const grouped = groupDirectoryMembers([owner, ada], [owner, ada], owner, true);
    assert.deepEqual(
      grouped.online.map((user) => user.userId),
      ["ada"]
    );
    assert.deepEqual(
      grouped.offline.map((user) => user.userId),
      ["owner"]
    );
  });

  it("keeps live and current users visible while the directory is loading", () => {
    const grouped = groupDirectoryMembers([], [ece], owner);

    assert.deepEqual(
      grouped.online.map((user) => user.userId),
      ["ece", "owner"]
    );
    assert.deepEqual(grouped.offline, []);
  });

  it("uses the server-scoped nickname for the current user without a presence snapshot", () => {
    const current = { id: "owner", nickname: "Account Owner", role: "owner" as const, bannedAt: null };

    assert.deepEqual(currentServerPresence(current, [{ ...owner, nickname: "Server Owner" }]), {
      ...owner,
      nickname: "Server Owner"
    });
    assert.deepEqual(currentServerPresence(current, []), {
      userId: "owner",
      nickname: "Account Owner",
      role: "owner"
    });
  });

  it("offers a volume-only action menu for another owner outside voice", () => {
    const panel = readFileSync("src/components/shell/MemberPanel.tsx", "utf8");

    assert.match(panel, /const hasRemoteActions = user\.userId !== currentUser\.id;/);
    assert.match(panel, /hasVolume: user\.userId !== currentUser\.id,/);
    assert.match(panel, /canDisconnect: Boolean\(voiceRoom && canDisconnect\)/);
  });

  it("shows a picture and a name per row, with the crown and Bot tag beside it", () => {
    // As in Discord: Roles show through name colour, separate groups and the
    // profile card, and voice through the channel rail, so neither repeats
    // under every name.
    const panel = readFileSync("src/components/shell/MemberPanel.tsx", "utf8");
    assert.doesNotMatch(panel, /memberRoleLabel|\{detail\}/);
    const nameLine = panel.slice(panel.indexOf('className="member-name-line"'));
    assert.match(
      nameLine,
      /^[^]*?<RoleTintedName[^]*?member-owner-crown[^]*?aria-label=\{t\("member\.serverOwner"\)\}[^]*?is-bot/
    );
    assert.notEqual(translate("en", "member.serverOwner"), translate("tr", "member.serverOwner"));
  });

  it("refreshes the directory when membership changes", () => {
    const source = readAppSource();

    assert.match(
      source,
      /next\.on\("server:directoryChanged"[\s\S]*handlersRef\.current\.directoryChanged\(serverId\)/
    );
    assert.match(source, /directoryChanged: \(serverId\)[\s\S]*workspace\.refreshServerDirectory\(serverId\)/);
  });

  it("applies scoped realtime nickname updates to active client caches", () => {
    const source = readAppSource();

    assert.match(
      source,
      /next\.on\("server:memberUpdated"[\s\S]*handlersRef\.current\.memberUpdated\(serverId, nextUser\)/
    );
    assert.match(source, /replacePresenceUser\(current\[serverId\][^)]*next\)/s);
    assert.match(source, /renameMessagesForServer\(current, roomServerIds\.current, serverId, next\)/);
    assert.match(source, /currentNickname:/);
    assert.match(source, /onUpdateMemberNickname:/);
  });

  it("applies scoped realtime server name updates to navigation state", () => {
    const source = readAppSource();

    assert.match(source, /next\.on\("server:updated"[\s\S]*handlersRef\.current\.serverUpdated\(serverId, name\)/);
    assert.match(source, /server\.id === serverId \? \{ \.\.\.server, name \} : server/);
  });
});
