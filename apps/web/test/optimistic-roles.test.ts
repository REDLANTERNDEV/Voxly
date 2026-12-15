import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { describe, it } from "node:test";
import type { RoleSummary } from "@voxly/shared";
import { withRoleChanged, withRoleHeld } from "../src/lib/roles.js";

describe("a Role change shown before the server answers", () => {
  it("gives and takes away one Role", () => {
    assert.deepEqual(withRoleHeld(["a"], "b", true), ["a", "b"]);
    assert.deepEqual(withRoleHeld(["a", "b"], "a", false), ["b"]);
    assert.deepEqual(withRoleHeld(undefined, "a", true), ["a"]);
  });

  it("leaves a member's Roles alone when they already hold it as asked", () => {
    // Undoing a refused toggle must never remove a Role held all along.
    assert.deepEqual(withRoleHeld(["a"], "a", true), ["a"]);
    assert.deepEqual(withRoleHeld([], "a", false), []);
  });

  it("changes only the edited Role", () => {
    const roles = [
      { id: "r1", name: "One", permissions: [] },
      { id: "r2", name: "Two", permissions: [] }
    ] as unknown as RoleSummary[];
    const next = withRoleChanged(roles, "r2", { name: "Second", permissions: ["manageMessages"] });
    assert.equal(next[0], roles[0]);
    assert.equal(next[1]?.name, "Second");
    assert.deepEqual(next[1]?.permissions, ["manageMessages"]);
  });

  it("puts the toggle back when the server refuses it", () => {
    const controller = readFileSync("src/app/useWorkspaceController.ts", "utf8");
    const toggle = controller.slice(
      controller.indexOf("setMemberRole: async"),
      controller.indexOf("disconnectMember:")
    );
    assert.ok(
      toggle.indexOf("patchMemberRoles(serverId, userId, roleId, give)") < toggle.indexOf("await setServerMemberRole")
    );
    assert.match(
      toggle,
      /catch \(error\) \{\s*if \(changes\) patchMemberRoles\(serverId, userId, roleId, !give\);\s*throw error;/
    );
  });

  it("does not reload every member after a toggle in Server settings", () => {
    const section = readFileSync("src/features/serverSettings/ServerMembersSection.tsx", "utf8");
    assert.doesNotMatch(section, /onSetMemberRole\(member\.id, roleId, give\)\s*\.then\(props\.onChanged\)/);
  });
});

describe("history fetched ahead of a server switch", () => {
  const chat = readFileSync("src/features/chat/useChatController.ts", "utf8");
  const preload = chat.slice(chat.indexOf("const preloadedRef"), chat.indexOf("}, [accountId, landingRoomIds]);"));

  it("never marks a preloaded channel read", () => {
    assert.doesNotMatch(preload, /setLoadedWatermarks|loadedAccountsRef\.current\.set|markRead/);
  });

  it("never overwrites a channel the visit itself has loaded", () => {
    assert.match(preload, /loadedAccountsRef\.current\.get\(roomId\) === account\s*\?\s*current/);
  });

  it("forgets what it preloaded when the Account changes", () => {
    assert.match(chat, /preloadedRef\.current\.clear\(\);\s*setMessagesByRoom\(\{\}\);/);
  });
});
