import assert from "node:assert/strict";
import { describe, it } from "node:test";
import type { PresenceUser, RoleSummary } from "@voxly/shared";
import { mentionOptions } from "../src/lib/chatInteractions.js";
import { unreadDividerIndex } from "../src/lib/unreadMarkers.js";

const person = (userId: string, nickname: string): PresenceUser => ({
  userId,
  nickname,
  mentionCode: userId.toUpperCase(),
  role: "member"
});
const role = (id: string, position: number, extra: Partial<RoleSummary> = {}): RoleSummary => ({
  id,
  serverId: "s",
  name: id,
  color: null,
  position,
  separate: false,
  mentionable: true,
  permissions: [],
  kind: null,
  ...extra
});

describe("Mention picker", () => {
  const members = [person("b", "Bravo"), person("a", "Alpha")];
  const roles = [
    role("bravo-fans", 2),
    role("moderators", 5),
    role("secret", 3, { mentionable: false }),
    role("everyone", 0, { kind: "everyone", name: null })
  ];
  const options = (query: string, canMentionAllRoles = false) =>
    mentionOptions({
      members,
      onlineIds: new Set(["b"]),
      roles,
      canMentionAllRoles,
      query,
      roleLabel: (item) => item.name ?? "@everyone"
    });

  it("lists people, then @everyone and @here, then Roles by rank", () => {
    assert.deepEqual(
      options("").map((option) => `${option.section}:${option.key}`),
      [
        "people:b",
        "people:a",
        "collective:everyone",
        "collective:here",
        "roles:role:moderators",
        "roles:role:bravo-fans"
      ]
    );
  });

  it("offers a Role nobody may mention only to Manage roles, and never the @everyone Role", () => {
    assert.ok(!options("").some((option) => option.key === "role:secret"));
    const all = options("", true).map((option) => option.key);
    assert.ok(all.includes("role:secret"));
    assert.ok(!all.includes("role:everyone"));
  });

  it("matches the query in every section", () => {
    assert.deepEqual(
      options("br").map((option) => option.key),
      ["b", "role:bravo-fans"]
    );
    assert.deepEqual(
      options("he").map((option) => option.key),
      ["here"]
    );
  });
});

describe("Unread divider", () => {
  const messages = [
    { sequence: 4, userId: "other" },
    { sequence: 5, userId: "me" },
    { sequence: 6, userId: "other" }
  ];
  it("goes before the first message past the cursor that the reader did not write", () => {
    assert.equal(unreadDividerIndex(messages, 3, "me"), 0);
    assert.equal(unreadDividerIndex(messages, 4, "me"), 2);
    assert.equal(unreadDividerIndex(messages, 6, "me"), -1);
  });
});
