import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { describe, it } from "node:test";
import { renderToStaticMarkup } from "react-dom/server";
import { InviteComposer } from "../src/features/invites/InviteComposer.js";
import { ServerInvitesSection } from "../src/features/serverSettings/ServerInvitesSection.js";
import { translate } from "../src/lib/i18n.js";
import type { OwnerInvite } from "../src/types.js";

const t = (key: Parameters<typeof translate>[1], values?: Record<string, string | number>) =>
  translate("en", key, values);
const invite: OwnerInvite = {
  id: "11111111-2222-3333-4444-555555555555",
  label: "Friends",
  expiresAt: null,
  maxUses: 5,
  usedCount: 1,
  createdAt: "2026-11-01T00:00:00.000Z",
  createdBy: { userId: "owner", nickname: "Owner", mentionCode: "ABC123", state: "active" }
};

describe("channels and invites on Permissions (ADR-0038, ticket 04)", () => {
  it("lists each active invite with its Inviter, uses, time left and Revoke", () => {
    const html = renderToStaticMarkup(
      <ServerInvitesSection
        serverId="server"
        invites={[
          invite,
          { ...invite, id: "timed", expiresAt: new Date(Date.now() + 3_600_500).toISOString() },
          { ...invite, id: "gone", label: "Gone", expiresAt: "2020-01-01T00:00:00.000Z" }
        ]}
        language="en"
        timeFormat="auto"
        t={t}
        onChanged={async () => undefined}
        onError={() => undefined}
      />
    );
    assert.match(html, /<strong>Owner<\/strong>[^]*#ABC123/);
    assert.match(html, /Ref 11111111/);
    assert.match(html, /1 \/ 5 used/);
    assert.match(html, /aria-hidden="true">01:00:0\d<\/span><span class="sr-only">/);
    assert.match(html, /Revoke/);
    assert.doesNotMatch(html, /Gone/);
  });

  it("offers a link that never expires only with Manage invites", () => {
    const plain = renderToStaticMarkup(<InviteComposer serverId="s" publicUrl={null} idPrefix="a" t={t} />);
    assert.doesNotMatch(plain, /value="never"/);
    const manager = renderToStaticMarkup(
      <InviteComposer serverId="s" publicUrl={null} idPrefix="b" allowPermanent t={t} />
    );
    assert.match(manager, /value="never"/);
  });

  it("gates the rail's channel actions on Manage channels, not ownership", () => {
    const rail = readFileSync("src/components/shell/ChannelRail.tsx", "utf8");
    assert.match(rail, /permissions\.includes\("manageChannels"\)/);
    // The gear and a channel's own actions follow Manage channels; the bell and
    // notification rows are every reader's.
    assert.match(rail, /const\s+manage\s*=\s*canManageChannels\s*&&\s*room\.canEnter;/);
    assert.match(rail, /\{manage \? \(\s*<SidebarMenuTrigger/);
    assert.match(rail, /canManage=\{canManageChannels\}/);
  });
});
