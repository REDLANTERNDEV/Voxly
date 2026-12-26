import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { memberPanelStorageKey, readMemberPanelOpen, saveMemberPanelOpen } from "../src/lib/memberPanelPreference.js";

describe("member panel preference", () => {
  const holding = (value: string | null) => ({ getItem: () => value });
  const broken = () => {
    throw new Error("storage is blocked");
  };

  it("starts open and stays open for a value it does not know", () => {
    assert.equal(readMemberPanelOpen(holding(null)), true);
    assert.equal(readMemberPanelOpen(holding("nonsense")), true);
    assert.equal(readMemberPanelOpen({ getItem: broken }), true);
  });

  it("keeps one choice for every channel", () => {
    const stored = new Map<string, string>();
    const storage = {
      getItem: (key: string) => stored.get(key) ?? null,
      setItem: (key: string, value: string) => void stored.set(key, value)
    };
    saveMemberPanelOpen(storage, false);
    assert.equal(readMemberPanelOpen(storage), false);
    saveMemberPanelOpen(storage, true);
    assert.equal(readMemberPanelOpen(storage), true);
    assert.deepEqual([...stored.keys()], [memberPanelStorageKey]);
  });

  it("does not fail when the choice cannot be written", () => {
    assert.doesNotThrow(() => saveMemberPanelOpen({ setItem: broken }, false));
  });
});
