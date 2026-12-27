import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { describe, it } from "node:test";
import { renderToStaticMarkup } from "react-dom/server";
import type { MemberProfile, PresenceUser } from "@voxly/shared";
import { ProfileCardContent } from "../src/components/shell/ProfileCard.js";
import { avatarColor, avatarColors } from "../src/lib/avatarColor.js";
import { translate } from "../src/lib/i18n.js";
import { mentionSelection } from "../src/lib/composerMention.js";
import { isNoticeKind, sentenceParts } from "../src/lib/messages.js";

const t = (key: Parameters<typeof translate>[1], values?: Record<string, string | number>) =>
  translate("en", key, values);
const ali: PresenceUser = { userId: "ali-1", nickname: "Ali", role: "member", mentionCode: "A1B2C3" };
const profile: MemberProfile = {
  userId: "ali-1",
  accountNickname: "ali.kaya",
  joinedAt: "2026-10-02T12:00:00.000Z",
  mutualServers: [
    { id: "here", name: "Basement" },
    { id: "there", name: "Football" }
  ]
};
function render(overrides: Partial<Parameters<typeof ProfileCardContent>[0]> = {}) {
  return renderToStaticMarkup(
    <ProfileCardContent
      person={ali}
      serverId="here"
      member={ali}
      presence="online"
      isSelf={false}
      profile={profile}
      failed={false}
      language="en"
      t={t}
      onRetry={() => undefined}
      onMention={() => undefined}
      onEditProfile={() => undefined}
      onSelectServer={() => undefined}
      {...overrides}
    />
  );
}

describe("Profile card (ADR-0047)", () => {
  it("tells two people with one nickname apart by account nickname and Mention code", () => {
    const html = render();
    assert.match(html, /<h2 id="profileCardName"><span>Ali<\/span>/);
    assert.match(html, /ali\.kaya/);
    assert.match(html, /#A1B2C3/);
    assert.match(html, /October 2, 2026/);
    assert.match(html, /Mutual servers \(2\)/);
    assert.match(html, /<button class="profile-card-server" type="button">Football/);
    assert.match(html, /<span class="profile-card-server" aria-current="true">Basement/);
  });

  it("draws what is known before the server answers, and offers a retry when it does not", () => {
    const loading = render({ profile: null });
    assert.match(loading, /Ali/);
    assert.match(loading, /#A1B2C3/);
    assert.match(loading, /role="status"/);
    assert.match(render({ profile: null, failed: true }), /Could not load\. Try again/);
  });

  it("offers Edit profile on your own card and Mention only where one can be written", () => {
    const own = render({ isSelf: true });
    assert.match(own, /Edit profile/);
    assert.doesNotMatch(own, /Mention/);
    assert.doesNotMatch(render({ onMention: undefined }), /Mention/);
  });

  it("names a Bot and the Server owner", () => {
    assert.match(render({ member: { ...ali, isBot: true } }), /is-bot/);
    assert.match(render({ member: { ...ali, role: "owner" } }), /member-owner-crown/);
  });

  it("says someone has left, with nothing to do and nothing pending", () => {
    const html = render({ member: undefined, profile: null });
    assert.match(html, /Former member/);
    assert.doesNotMatch(html, /<button|role="status"|presence-dot/);
  });
});

describe("avatar colour", () => {
  it("is fixed by the Account and spread over the palette", () => {
    assert.equal(avatarColor("ali-1"), avatarColor("ali-1"));
    const seen = new Set(Array.from({ length: 200 }, (_, index) => avatarColor(`user-${index}`)));
    assert.equal(seen.size, avatarColors.length);
  });

  it("keeps the white letter readable on every colour", () => {
    const styles = readFileSync("src/styles.css", "utf8");
    const share = Number(styles.match(/var\(--avatar-color\) (\d+)%, black\)/)?.[1]) / 100;
    for (const color of avatarColors) {
      const [r, g, b] = [1, 3, 5].map((at) => {
        const value = (parseInt(color.slice(at, at + 2), 16) / 255) * share;
        return value <= 0.03928 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
      }) as [number, number, number];
      const contrast = 1.05 / (0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05);
      assert.ok(contrast >= 4.5, `${color}: ${contrast.toFixed(2)}`);
    }
  });
});

describe("Pin notice", () => {
  const item = readFileSync("src/features/chat/MessageItem.tsx", "utf8");
  it("reads as one sentence in each language, with its links where that language puts them", () => {
    const read = (language: "en" | "tr") =>
      sentenceParts((values) => translate(language, "chat.pinNotice", values), ["nickname", "message", "pins"])
        .map((part) =>
          "text" in part
            ? part.text
            : part.slot === "nickname"
              ? "Ali"
              : translate(language, part.slot === "message" ? "chat.pinNoticeMessage" : "chat.pinNoticePins")
        )
        .join("");
    assert.equal(read("en"), "Ali pinned a message to this channel. See all pinned messages.");
    assert.equal(read("tr"), "Ali bu kanala bir mesaj sabitledi. Tüm sabitlenmiş mesajları gör.");
  });

  it("is a notice, so it is never pinned itself and quotes nothing under it", () => {
    assert.equal(isNoticeKind("messagePinned"), true);
    assert.equal(isNoticeKind("message"), false);
    assert.match(item, /canPin && !isPinNotice \?/);
    assert.match(item, /message\.replyToMessageId && !isPinNotice \?/);
  });

  it("asks before pinning unless Shift is held", () => {
    assert.match(item, /if \(event\.shiftKey\) void togglePin\(\);\s*else setConfirmingPin\(true\);/);
  });
});

describe("Focus and presses around a popover", () => {
  const source = (path: string) => readFileSync(new URL(`../../src/${path}`, import.meta.url), "utf8");

  it("puts a Mention inside a Draft that was emptied by sending it", () => {
    assert.deepEqual(mentionSelection({ start: 11, end: 11 }, 0), { from: 0, to: 0 });
    assert.deepEqual(mentionSelection({ start: 2, end: 5 }, 9), { from: 2, to: 5 });
    assert.match(
      source("features/chat/ChatComposerInput.tsx"),
      /mentionFromCard = useEffectEvent\([\s\S]{0,120}?mentionSelection\(selection\.current, body\.length\)/
    );
  });

  it("closes a sheet on the click, so the tap never reaches what it covered", () => {
    const popover = source("components/ui/AnchoredPopover.tsx");
    assert.match(popover, /outsidePress: \(event\) =>\s*!sheet &&/);
    assert.match(popover, /className="anchored-scrim" aria-hidden="true" onClick=\{onClose\}/);
    assert.match(popover, /modal=\{sheet\}/);
  });

  it("gives focus back to a control that is still there", () => {
    assert.match(source("components/ui/AnchoredPopover.tsx"), /returnFocus=\{returnTo \? returnFocus : true\}/);
    const message = source("features/chat/MessageItem.tsx");
    assert.match(message, /setPickerAnchor\(\{ \.\.\.menu\.position, returnFocus: menu\.trigger \}\)/);
    assert.match(message, /setConfirmingPin\(false\);\s*returnToRow\(\);/);
    assert.match(message, /setConfirmingDelete\(false\);\s*returnToRow\(\);/);
    assert.match(source("features/chat/PinnedMessages.tsx"), /unpinTriggerRef\.current\?\.focus\(\)/);
  });

  it("goes to the control beside a row or an avatar, which take no focus themselves", () => {
    const popover = source("components/ui/AnchoredPopover.tsx");
    assert.match(popover, /if \(anchor\.tabIndex >= 0\) return anchor;/);
    assert.match(popover, /anchor\.querySelector\("button"\) \?\?/);
    assert.match(popover, /querySelector<HTMLElement>\("\.person-button"\)/);
  });

  it("leaves a notice its whole row, and its links clear of the toolbar", () => {
    const styles = source("visual-refresh.css");
    assert.doesNotMatch(styles.match(/\.message-notice-line \{[^}]*\}/)![0], /padding-inline-end/);
    assert.match(styles, /@media not \(pointer: coarse\) \{\s*\.message-notice > \.message-toolbar \{\s*top: -26px;/);
  });

  it("starts the member menu in Server settings with Profile, but not for a banned one", () => {
    const section = source("features/serverSettings/ServerMembersSection.tsx");
    assert.match(section, /canOpenProfile = mode === "members" && openProfileCard !== null/);
    assert.ok(section.indexOf('t("profileCard.open")') < section.indexOf('t("member.changeNickname")'));
    const chrome = source("components/shell/AppChrome.tsx");
    assert.match(chrome, /props\.currentRoom\?\.canEnter && !serverSettingsOpen \? props\.currentRoom : null/);
  });

  it("draws nobody's colour for a Deleted account in the Audit log", () => {
    assert.match(
      source("features/serverSettings/ServerAuditLogSection.tsx"),
      /userId=\{entry\.actor\?\.nickname === null \? null : entry\.actor\?\.userId\}/
    );
  });

  it("leaves no empty line where a Former member's identity would be", () => {
    assert.doesNotMatch(
      render({ member: undefined, profile: null, person: { userId: "x", nickname: "Selin" } }),
      /profile-card-identity/
    );
  });
});
