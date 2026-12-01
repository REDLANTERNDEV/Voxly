import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { activeInvites, inviteCountdown } from "../src/lib/inviteTrail.js";
import { translate } from "../src/lib/i18n.js";
import type { OwnerInvite } from "../src/types.js";

const second = 1000;
const now = Date.parse("2026-10-27T12:00:00.000Z");

function invite(id: string, expiresAt: string | null): OwnerInvite {
  return {
    id,
    label: "Friends",
    expiresAt,
    maxUses: 1,
    usedCount: 0,
    createdAt: new Date(now).toISOString(),
    createdBy: { userId: "owner", nickname: "Owner", mentionCode: "1234", state: "active" }
  };
}

const t = (language: "en" | "tr") => (key: Parameters<typeof translate>[1], values?: Record<string, string | number>) =>
  translate(language, key, values);

describe("active invites (ADR-0042)", () => {
  it("keeps a permanent invite, and drops a timed one the moment it runs out", () => {
    const invites = [invite("forever", null), invite("soon", new Date(now + second).toISOString())];
    const ids = (at: number) => activeInvites(invites, at).map((item) => item.id);
    assert.deepEqual(ids(now), ["forever", "soon"]);
    assert.deepEqual(ids(now + second), ["forever"]);
  });

  it("counts down as a clock, with whole days in front", () => {
    assert.equal(inviteCountdown(29 * 60 * second + 41 * second, t("en")), "00:29:41");
    const week = 7 * 24 * 60 * 60 * second - 52 * second;
    assert.equal(inviteCountdown(week, t("en")), "6d 23:59:08");
    assert.equal(inviteCountdown(week, t("tr")), "6g 23:59:08");
    assert.equal(inviteCountdown(-5 * second, t("en")), "00:00:00");
  });
});
