/**
 * Puts the web client's own parts in the places of `app/src/gallery.rs`, and pictures of
 * both beside each other, in both themes and languages. Look at them: nothing here judges.
 *
 *   npm run build:tests -w @voxly/web
 *   (cd apps/native && cargo build --locked -p voxly-app --features lab)
 *   node apps/native/lab/gallery.mjs <folder for the pictures>
 *
 * Set CHROMIUM to a Chromium executable if Playwright's own is not installed.
 */
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdir, readFile } from "node:fs/promises";
import { createInterface } from "node:readline";
import { join, resolve } from "node:path";
import { chromium } from "@playwright/test";
import { createElement as h } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { root, wait } from "./server.mjs";

const folder = resolve(process.argv[2] ?? assert.fail("Name a folder for the pictures"));
const web = (path) => import(join(root, "apps/web/dist-test/src", path));
const size = { width: 1180, height: 860 };

const Icons = await web("components/ui/Icons.js");
const { translate } = await web("lib/i18n.js");
const { ControlButton, StatusPill, VolumeControl } = await web("components/ui/Primitives.js");
const { AudioLevelControl } = await web("components/AudioControls.js");
const { Avatar, avatarTint } = await web("components/ui/Avatar.js");
const { RoleLabels } = await web("components/ui/RoleLabels.js");
const { RoleTintedName } = await web("components/ui/RoleTintedName.js");
const { InviterName } = await web("components/ui/InviterName.js");
const { BrandLockup } = await web("components/ui/Navigation.js");
const { NotificationViewport } = await web("components/ui/Notifications.js");
const { MessageListSkeleton } = await web("components/AppShellSkeleton.js");
const { UnsavedChangesBar } = await web("components/ui/UnsavedChangesBar.js");
const { roleColors } = await import("@voxly/shared");

const nothing = () => {};
const div = (style, ...children) => h("div", { style }, ...children);
/** The dock's own buttons depend on where they are in it. The dock itself is not wanted. */
const bare = { all: "unset", display: "block" };
const flex = { alignItems: "center", display: "flex", gap: 14 };
/** Classes that style what is inside them, without their own box. */
const inside = (classes, ...children) =>
  classes.reduceRight(
    (inner, name) => [h("div", { className: name, style: { display: "contents" } }, ...inner)],
    children
  )[0];

function page(t) {
  const row = (caption, ...parts) =>
    div(
      { alignItems: "center", display: "flex" },
      div({ color: "var(--muted)", flex: "none", fontSize: 12, width: 130 }, caption),
      div(flex, ...parts)
    );
  const button = (tone, label, disabled, icon) =>
    h("button", { className: `btn btn-${tone}`, disabled, type: "button" }, icon, label);
  const tones = (disabled) => [
    button("primary", t("common.startScreenShare"), disabled),
    button("ghost", t("common.cancel"), disabled),
    button("danger", t("common.leave"), disabled)
  ];
  const control = (props, icon) =>
    h(ControlButton, { label: t("common.muteMic"), tone: "neutral", enabled: true, onClick: nothing, ...props }, icon);
  const iconButtons = () => [
    h("button", { className: "icon-btn", type: "button" }, h(Icons.GearIcon)),
    control({ active: true }, h(Icons.MicIcon, { off: false })),
    control({ active: false }, h(Icons.ScreenIcon, { off: false })),
    control({ active: false, silenced: true }, h(Icons.MicIcon, { off: true })),
    control({ active: false, tone: "danger" }, h(Icons.MicIcon, { off: true })),
    h("button", { className: "btn btn-danger dock-leave", type: "button" }, h(Icons.LeaveIcon)),
    control({ active: true, enabled: false }, h(Icons.MicIcon, { off: false })),
    control({ active: true, tone: "danger", enabled: false }, h(Icons.MicIcon, { off: true }))
  ];
  const label = t("audio.notificationSounds");
  const toggles = [false, true].flatMap((disabled) =>
    [true, false].flatMap((on) => [
      h("button", { className: `audio-switch ${on ? "is-on" : ""}`, disabled, type: "button" }, h("span")),
      inside(
        ["channel-access-list"],
        h("input", { type: "checkbox", defaultChecked: on, disabled, "aria-label": label })
      )
    ])
  );
  const slider = (value, disabled) => {
    const markup = renderToStaticMarkup(
      h(AudioLevelControl, { label: t("audio.outputVolume"), value, onChange: nothing })
    );
    const html = disabled ? markup.replace("<input", "<input disabled") : markup;
    return h("div", { style: { width: 240 }, dangerouslySetInnerHTML: { __html: html } });
  };
  // The web client has this one in its desktop settings only.
  const delay = () => {
    const markup = renderToStaticMarkup(
      h(AudioLevelControl, { label: t("audio.outputVolume"), value: 200, max: 2000, onChange: nothing })
    );
    return h("div", {
      style: { width: 240 },
      dangerouslySetInnerHTML: { __html: markup.replace("200%", "200 ms") }
    });
  };
  const people = ["ada", "Şule", "a", "b", "🙂", "nameless"];
  const presences = [null, "online", "idle", "dnd", "offline", "invisible"];
  const surfaces = {
    surface: "var(--surface)",
    bg: "var(--bg)",
    surface_warm: "var(--surface-warm)",
    surface_2: "var(--surface-2)",
    rail_bg: "var(--rail-bg)",
    rail_surface: "var(--rail-surface)"
  };
  const names = (caption, attributes) =>
    h(
      "div",
      {
        ...attributes,
        style: {
          alignItems: "center",
          border: 0,
          borderRadius: 0,
          display: "flex",
          fontSize: 13,
          fontWeight: 590,
          gap: 12,
          height: 26,
          lineHeight: 1.2,
          margin: 0,
          minHeight: 0,
          padding: "0 8px",
          whiteSpace: "nowrap",
          width: 860,
          ...attributes.style
        }
      },
      ...roleColors.map((color) => h(RoleTintedName, { as: "span", name: "Şule Ada", color })),
      h("span", null, caption)
    );
  const notice = (id, tone, titleKey, messageKey, more) => ({
    id,
    tone,
    titleKey,
    messageKey,
    timeoutMs: null,
    occurrences: 1,
    revision: 1,
    ...more
  });
  const notices = (...items) =>
    h("div", { className: "notices", style: { width: 380 } }, h(NotificationViewport, { items, t, onDismiss: nothing, onExpire: nothing, onAction: nothing })); // prettier-ignore
  const cardRow = (icon, label, props, note) =>
    h(
      "button",
      { className: "account-card-row", type: "button", ...props },
      icon,
      h("span", null, label),
      note ? h("span", { className: "account-card-note" }, note) : null
    );
  const role = (color, name, kind) => ({ id: String(color), color, name, kind });

  const field = (label, width, tag, props) =>
    h(
      "label",
      { className: "form-field", style: { width } },
      h("span", null, label),
      h(tag, { className: "input", placeholder: t("room.chatPlaceholder"), readOnly: true, ...props })
    );
  const bar = (...state) => div({ margin: -16, marginTop: 0, width: 352 }, unsaved(t, ...state));

  return div(
    { display: "flex", flexDirection: "column", gap: 18, padding: 20 },
    row("button", ...tones(false), ...tones(true), button("ghost", t("common.copy"), false, h(Icons.CopyIcon))),
    row("icon button", ...iconButtons().toSpliced(5, 1)),
    row(
      "in the dock",
      ...iconButtons()
        .slice(1)
        .map((one) => inside(["voice-dock", "dock-controls", "dock-toggles"], one))
    ),
    row(
      "in a call",
      div(
        { width: 184 },
        h(
          "div",
          { className: "voice-dock", style: bare },
          h(
            "div",
            { className: "dock-controls" },
            control({ active: false, enabled: false }, h(Icons.CameraIcon, { off: true })),
            control({ active: false }, h(Icons.ScreenIcon, { off: false }))
          )
        )
      ),
      h(
        "div",
        { className: "voice-dock", style: bare },
        h(
          "div",
          { className: "dock-connection" },
          h("button", { className: "btn btn-danger dock-leave", type: "button" }, h(Icons.HangUpIcon))
        )
      )
    ),
    row("switch, checkbox", ...toggles),
    row("slider", slider(80), slider(200), slider(80, true), delay()),
    row(
      "segments",
      h(
        "div",
        { className: "theme-options", style: { width: 300 } },
        ...["auto", "light", "dark"].map((name) =>
          h(
            "button",
            { className: "theme-option", type: "button", "aria-pressed": name === "auto" },
            t(`common.${name}`)
          )
        )
      )
    ),
    row(
      "badge",
      h("span", { className: "badge" }, "12"),
      h("span", { className: "badge unread-badge" }, "3"),
      inside(["rail"], h("span", { className: "badge unread-badge mention-badge" }, "3")),
      h("span", { className: "account-card-badge" }, t("common.owner")),
      h("span", { className: "stream-tile-badge is-live" }, t("common.live")),
      h(StatusPill, { tone: "online" }, t("presence.online")),
      h(StatusPill, { tone: "live" }, t("common.live")),
      h(StatusPill, { tone: "warn" }, t("common.checking")),
      h(StatusPill, { tone: "danger" }, t("common.muted")),
      h("span", { className: "member-role-tag is-bot" }, t("common.bot"))
    ),
    row(
      "avatar",
      ...people.map((id, index) =>
        div(
          { display: "flex", position: "relative" },
          h(
            Avatar,
            { userId: id, name: id === "nameless" ? "" : id, className: "measured" },
            presences[index] ? h("span", { className: `presence-dot is-${presences[index]}` }) : null
          )
        )
      ),
      h(Avatar, { userId: null, name: "" }),
      inside(["voice-channel-user is-speaking"], h(Avatar, { userId: "ada", name: "ada" }))
    ),
    row(
      "Role label",
      div(
        { width: 900 },
        h(RoleLabels, {
          t,
          roles: [...roleColors.map((color) => role(color, null, "admin")), role(null, null, "everyone")]
        })
      )
    ),
    row(
      "in a card",
      ...[
        ["account-card-avatar", "idle"],
        ["profile-card-avatar", "dnd"],
        ["profile-preview-avatar", "invisible"]
      ].map(([className, presence]) =>
        h(Avatar, { userId: "ada", name: "ada", className }, h("span", { className: `presence-dot is-${presence}` }))
      ),
      h(
        "div",
        { className: "account-card", style: { padding: 0, width: 264 } },
        h(
          "div",
          { className: "account-card-section" },
          h(
            "button",
            { className: "account-card-row menu-submenu-trigger", type: "button" },
            h("span", { className: "presence-dot is-dnd" }),
            h(
              "span",
              { className: "menu-submenu-copy" },
              h("span", null, t("presence.dnd")),
              h("small", null, t("presence.for1h"))
            ),
            h("span", { className: "menu-submenu-caret" }, "›")
          ),
          cardRow(h(Icons.CopyIcon), t("shell.copyMentionCode"), {}, t("shell.mentionCodeCopied")),
          cardRow(h(Icons.LeaveIcon), t("common.logout"), { className: "account-card-row is-danger" }),
          cardRow(h(Icons.LeaveIcon), t("common.logout"), { className: "account-card-row is-danger", disabled: true })
        )
      ),
      h(
        "div",
        { className: "member-row is-offline" },
        h(Avatar, { userId: "ada", name: "ada" }, h("span", { className: "presence-dot is-offline" }))
      ),
      h(
        "div",
        { className: "profile-card", style: { width: 264 } },
        h("div", { className: "profile-card-banner", style: avatarTint("ada") }),
        h(
          Avatar,
          { userId: "ada", name: "ada", className: "profile-card-avatar" },
          h("span", { className: "presence-dot is-online" })
        ),
        h("strong", null, "Ada ", h("span", { className: "member-role-tag is-bot" }, t("common.bot"))),
        h(
          "dl",
          { className: "profile-card-facts" },
          h("div", null, h("dt", null, t("profileCard.memberSince")), h("dd", null, "—"))
        )
      )
    ),
    row(
      "Role colours",
      div(
        {},
        ...Object.entries(surfaces).map(([name, background]) => names(name, { style: { background } })),
        names("member_row_hover", { className: "member-row hovered", style: {} }),
        names("message_hover", { className: "message hovered", style: {} })
      )
    ),
    row(
      "brand, Inviter",
      h(BrandLockup, { subtitle: "chat.example.com" }),
      h("span", null, h(InviterName, { t, person: { state: "active", nickname: "Şule", mentionCode: "4821" } })),
      h("span", null, h(InviterName, { t, person: { state: "deleted", nickname: null } }))
    ),
    row(
      "tooltip",
      h(
        "span",
        { className: "screen-connection-warning", style: { display: "block" } },
        h("span", { className: "shown" }, t("voice.screenConnectionWarning"))
      )
    ),
    row(
      "notification",
      notices(
        notice("danger", "danger", "notification.voiceErrorTitle", "voiceError.microphoneMissing", {
          action: "open-audio-settings",
          occurrences: 2,
          timeoutMs: 3_600_000
        }),
        notice("neutral", "neutral", "notification.voiceNoticeTitle", "voiceNotice.joinedAnotherDevice")
      ),
      notices(
        notice("warning", "warning", "notification.settingsErrorTitle", "devices.signOutFailed", {
          timeoutMs: 3_600_000
        }),
        notice("success", "success", "notification.voiceNoticeTitle", "member.nicknameUpdated")
      )
    ),
    row("loading", div({ width: 380 }, h(MessageListSkeleton, { label: t("room.loadingMessages") }))),
    row(
      "text field",
      field(t("channel.name"), 180, "input", {}),
      field(t("member.nicknameLabel"), 180, "input", { value: "Iğdır'lı Şule 👩🏽‍🚀" }),
      field(t("serverSettings.accessLinks"), 180, "input", { type: "password", value: "ışık" }),
      field(t("common.typeToConfirm"), 260, "textarea", { value: translate("tr", "server.deleteCopy") })
    ),
    row(
      "field, bare",
      h(
        "label",
        { className: "member-panel-search", style: { margin: 0, width: 220 } },
        h("input", { type: "search", placeholder: t("member.search"), readOnly: true })
      ),
      h(
        "span",
        { className: "profile-server-field", style: { width: 220 } },
        h("input", { className: "input", readOnly: true, value: "Iğdır'lı Şule 👩🏽‍🚀 Iğdır'lı Şule 👩🏽‍🚀" }),
        h("button", { className: "profile-server-clear", type: "button" }, h(Icons.CloseIcon))
      )
    ),
    row(
      "page",
      h("div", { className: "profile-dialog-head", style: { padding: 0 } }, h("h2", null, t("profile.title"))),
      h(
        "div",
        { className: "profile-servers-head", style: { width: 360 } },
        h("h3", null, t("profile.serverNicknames")),
        h("p", { className: "muted small", style: { marginBottom: 0 } }, t("server.deleteCopy"))
      )
      // The card for what belongs together is Preview's own.
    ),
    row(
      "menu, popover",
      h("button", { className: "icon-btn", id: "menu", type: "button" }, h(Icons.MoreIcon)),
      h("button", { className: "btn btn-ghost", id: "popover", type: "button" }, t("profileCard.open")),
      h(
        "div",
        { className: "account-card", style: { padding: 0, width: 264 } },
        h(
          "div",
          { className: "account-card-section" },
          h(
            "button",
            { className: "account-card-row account-status-row menu-submenu-trigger", id: "status", type: "button" },
            h("span", { className: "presence-dot is-dnd" }),
            h("span", { className: "menu-submenu-copy" }, h("span", null, t("presence.dnd"))),
            h("span", { className: "menu-submenu-caret" }, "›")
          )
        )
      ),
      h("select", { className: "input", style: { width: 200 } }, h("option", null, t("audio.microphone"))),
      h("button", { className: "btn btn-ghost", id: "aside", type: "button" }, t("member.nicknameLabel"))
    ),
    row(
      "dialog",
      ...[
        "member.changeNickname",
        "channel.rename",
        "member.kick",
        "server.delete",
        "music.title",
        "connection.reconnecting",
        "profile.title"
      ].map((key) => button("ghost", t(key)))
    ),
    row("unsaved", div({ ...flex, gap: 46, marginLeft: 16 }, bar(false), bar(true), bar(false, true))),
    // The web client has none, so their places stay empty.
    row("update card", div({ height: 340 })),
    row("update card", div({ height: 340 }))
  );
}

const unsaved = (t, blocked, saving = false) =>
  h(UnsavedChangesBar, {
    barRef: { current: null },
    dirty: true,
    blocked,
    blockedMessage: t("profile.unsavedBlocked"),
    saving,
    canSave: true,
    t,
    onReset: nothing,
    onSave: nothing
  });

/**
 * What opens over the page: the web's own markup, since its components wait for a browser,
 * and the keys that open the same in the native window. Each starts with nothing focused.
 */
function opened(t) {
  const who = { nickname: "Şule" };
  const item = (label, icon, props) => h("button", { type: "button", ...props }, h("span", null, label), icon);
  const separator = h("hr", { className: "context-menu-separator" });
  const role = (name, held, color, locked) =>
    h(
      "button",
      { type: "button", "aria-checked": held, className: `member-role-option${locked ? " is-locked" : ""}` },
      h("span", { className: "member-role-check" }),
      h("span", {
        className: `member-role-dot${color ? "" : " is-plain"}`,
        style: color ? { "--role-color": color } : undefined
      }),
      h("span", { className: "member-role-name" }, name)
    );
  const menu = h(
    "div",
    { className: "context-menu sidebar-context-menu", "data-beside": "#menu" },
    item(t("profileCard.open"), h(Icons.ProfileIcon)),
    separator,
    h(VolumeControl, { label: t("voice.memberVolume", who), value: 130, onChange: nothing }),
    separator,
    item(t("member.changeNickname"), h(Icons.EditIcon)),
    separator,
    h(
      "div",
      { className: "menu-submenu" },
      h(
        "button",
        { type: "button", className: "menu-submenu-trigger", id: "roles", "aria-expanded": true },
        h(
          "span",
          { className: "menu-submenu-copy" },
          h("span", null, t("member.roles")),
          h("small", null, t("role.recruiter"))
        ),
        h("span", { className: "menu-submenu-caret" }, "›")
      )
    ),
    item(t("member.disconnect"), null, { disabled: true }),
    separator,
    item(t("member.kick"), h(Icons.TrashIcon), { className: "is-danger" })
  );
  const roles = h(
    "div",
    { className: "context-menu menu-submenu-panel is-panel", "data-beside": "#roles", "data-right": true },
    role(t("role.recruiter"), true, roleColors[0]),
    role(t("audio.notificationSounds"), false, roleColors[3]),
    role(t("role.admin"), false, null, true),
    separator,
    role(t("role.everyone"), true, null, true)
  );
  const popover = h(
    "div",
    {
      className: "anchored-popover context-menu",
      "data-beside": "#popover",
      style: { display: "grid", gap: 14, padding: 14, width: 320 }
    },
    h("label", { className: "form-field" }, h("span", null, t("member.nicknameLabel")), h("input", { className: "input", value: "Şulex", readOnly: true })), // prettier-ignore
    unsaved(t, true)
  );
  const actions = (label, tone, disabled) =>
    h(
      "div",
      { className: "confirm-actions" },
      h("button", { className: "btn btn-ghost", type: "button" }, t("common.cancel")),
      h("button", { className: `btn btn-${tone}`, disabled, type: "button" }, label)
    );
  const dialog = (...children) =>
    h("div", { className: "confirm-backdrop" }, h("section", { className: "confirm-dialog" }, ...children));
  const input = (label, value) =>
    h("label", { className: "form-field" }, h("span", null, label), h("input", { className: "input", autoFocus: true, defaultValue: value })); // prettier-ignore
  // In the order of their rows. Behind them are the four buttons of the row "unsaved".
  const openers = [
    ...["menu", "popover", "status", "choices", "aside"],
    ...["nickname", "channel", "question", "typed", "titled", "blocking", "wide"]
  ];
  const to = (name) => Array(4 + openers.length - openers.indexOf(name)).fill("shift-tab");
  const status = (name, description, picked) =>
    h(
      "button",
      { type: "button", className: `account-status-option menu-submenu-trigger${picked ? " is-current" : ""}` },
      h("span", { className: `presence-dot is-${name}` }),
      h(
        "span",
        { className: "menu-submenu-copy" },
        h("span", null, t(`presence.${name}`)),
        description ? h("small", null, t(description)) : null
      ),
      h("span", { className: "menu-submenu-caret" }, "›")
    );
  const statuses = h(
    "div",
    { className: "context-menu menu-submenu-panel is-panel", "data-beside": "#status", "data-right": true },
    h(
      "button",
      { type: "button", className: "account-status-option" },
      h("span", { className: "presence-dot is-online" }),
      h("span", null, t("presence.online"))
    ),
    status("idle"),
    status("dnd", "presence.dndDescription", true),
    status("invisible", "presence.invisibleDescription")
  );
  const beside = h(
    "div",
    {
      className: "anchored-popover context-menu",
      "data-beside": "#aside",
      "data-right": true,
      style: { padding: 14, width: 240 }
    },
    t("server.deleteCopy")
  );
  // Its backdrop is only there when a script opens it.
  const wide = h(
    "div",
    { style: { background: "rgb(0 0 0 / 0.6)", display: "grid", inset: 0, position: "fixed" } },
    h(
      "div",
      { className: "profile-dialog", style: { boxSizing: "border-box" } },
      h(
        "header",
        { className: "profile-dialog-head" },
        h("h2", null, t("profile.title")),
        h("button", { className: "icon-btn profile-dialog-close", type: "button", autoFocus: true }, h(Icons.CloseIcon))
      ),
      h("p", { className: "muted small", style: { margin: "0 24px" } }, t("server.deleteCopy"))
    )
  );
  return [
    [h("div", null, menu, roles), [...to("menu"), "enter", "end", "up", "right", "end"]],
    [popover, [...to("popover"), "enter", "end", "x", "escape"], ["tab", "enter", "escape"]],
    [
      dialog(
        h("h2", null, t("member.changeNickname")),
        input(t("member.nicknameLabel"), "Şule"),
        h("p", { className: "muted small" }, t("member.nicknameLength")),
        actions(t("member.changeNickname"), "primary")
      ),
      [...to("nickname"), "enter"]
    ],
    [
      dialog(
        h("h2", null, t("channel.rename")),
        input(t("channel.name"), "x"),
        h("p", { className: "error-text" }, t("channel.nameLength")),
        actions(t("common.save"), "primary")
      ),
      [...to("channel"), "enter", "x", "enter"]
    ],
    [
      dialog(
        h("h2", null, t("member.kickTitle", who)),
        h("p", null, t("member.kickCopy")),
        actions(t("member.kick"), "danger")
      ),
      [...to("question"), "enter"]
    ],
    [
      dialog(
        h("h2", null, t("server.deleteTitle", { server: "Voxly" })),
        h("p", null, t("server.deleteCopy")),
        input(t("common.typeToConfirm"), ""),
        actions(t("server.delete"), "danger", true)
      ),
      [...to("typed"), "enter"]
    ],
    [
      h(
        "div",
        { className: "chat-dialog-backdrop" },
        h(
          "section",
          { className: "chat-dialog" },
          h(
            "header",
            null,
            h("h2", null, t("music.title")),
            h("button", { className: "icon-btn", type: "button" }, h(Icons.CloseIcon))
          ),
          t("server.deleteCopy")
        )
      ),
      [...to("titled"), "enter"]
    ],
    [
      h("div", { className: "reconnect-overlay" }, h("div", { className: "reconnect-panel" }, t("server.deleteCopy"))),
      [...to("blocking"), "enter"]
    ],
    [wide, [...to("wide"), "enter"]],
    [statuses, [...to("status"), "enter"]],
    [beside, [...to("aside"), "enter"]],
    // The web leaves the list of a control to the browser.
    [h("div"), [...to("choices"), "enter"]],
    // The mark of the focus, inside a row.
    [h("div", { "data-focus": "#status" }), to("status"), []]
  ].map(([markup, keys, leave = ["escape", "escape"]]) => ({ html: renderToStaticMarkup(markup), keys, leave }));
}

/** Undoes only what places a part in its page. */
const placed = `
  body { background: var(--surface); margin: 0; overflow: auto; }
  .channel-access-list input { order: 0 !important; }
  body::before, body::after { display: none; }
  .notices .notification-region { inset: auto; max-height: none; overflow: visible; position: static; width: 380px; }
  .screen-connection-warning .shown { display: block; inset: auto; opacity: 1; position: static; visibility: visible; }
`;

const browser = await chromium.launch({ executablePath: process.env.CHROMIUM });
const styles = (
  await Promise.all(
    ["styles", "visual-refresh"].map((name) => readFile(join(root, `apps/web/src/${name}.css`), "utf8"))
  )
).join("\n");
await mkdir(folder, { recursive: true });

/** What a member rests the pointer on, and what they reach with this many Tabs. */
const pointed = [[200, 38], [313, 38], [397, 38], [169, 94], [221, 94], [325, 94], [230, 153], [404, 153]]; // prettier-ignore
const tabs = [1, 5, 9, 14, 15, 18, 20];
const strip = 380;

/** Where each picture starts, so that together they have every row. */
const tops = (below) => {
  const count = Math.ceil(below / (size.height - 160)) + 1;
  return Array.from({ length: count }, (_, index) => Math.round((below * index) / (count - 1)));
};
async function takeWeb(theme, language) {
  const view = await browser.newPage({ viewport: size, deviceScaleFactor: 2, reducedMotion: "reduce" });
  await view.route("**/brand/**", async (route) =>
    route.fulfill({ path: join(root, "apps/web/public", new URL(route.request().url()).pathname) })
  );
  await view.route("http://gallery.test/", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: `<!doctype html><html lang="${language}" data-theme="${theme}"><meta charset="utf-8"><style>${styles}${placed}</style><body>${renderToStaticMarkup(
        page((key, values) => translate(language, key, values))
      )}</body></html>`
    })
  );
  await view.goto("http://gallery.test/");
  // Two rows stand on what only a pointer brings out.
  const session = await view.context().newCDPSession(view);
  await session.send("DOM.enable");
  await session.send("CSS.enable");
  const { root: document } = await session.send("DOM.getDocument");
  const { nodeIds } = await session.send("DOM.querySelectorAll", { nodeId: document.nodeId, selector: ".hovered" });
  for (const nodeId of nodeIds) {
    await session.send("CSS.forcePseudoState", { nodeId, forcedPseudoClasses: ["hover"] });
  }
  await view.waitForTimeout(300);
  const below = (await view.evaluate(() => document.documentElement.scrollHeight)) - size.height;
  const pictures = [];
  for (const y of tops(below)) {
    await view.evaluate((top) => scrollTo({ top, behavior: "instant" }), y);
    pictures.push(await view.screenshot());
  }
  const states = [];
  if (language === "en") {
    await view.evaluate(() => scrollTo({ top: 0, behavior: "instant" }));
    for (const [x, y] of pointed) {
      await view.mouse.move(x, y);
      await view.waitForTimeout(200);
      states.push(await view.screenshot({ clip: { x: 0, y: 0, width: size.width, height: strip } }));
    }
    await view.mouse.move(1100, 700);
    for (let pressed = 1; pressed <= tabs.at(-1); pressed++) {
      await view.keyboard.press("Tab");
      if (!tabs.includes(pressed)) continue;
      await view.waitForTimeout(200);
      states.push(await view.screenshot({ clip: { x: 0, y: 0, width: size.width, height: strip } }));
    }
  }
  await view.mouse.move(1, 1);
  // With room above the buttons and below them, for what opens there.
  const at = await view.evaluate(() => {
    const top = Math.round(document.querySelector("#menu").getBoundingClientRect().top + scrollY - 300);
    scrollTo({ top, behavior: "instant" });
    return top;
  });
  const layers = [];
  for (const { html } of opened((key, values) => translate(language, key, values))) {
    await view.evaluate((markup) => {
      document.activeElement?.blur();
      const over = document.createElement("div");
      over.id = "over";
      over.innerHTML = markup;
      document.body.append(over);
      // As the web's own components place them.
      for (const part of over.querySelectorAll("[data-beside]")) {
        const { height, width } = part.getBoundingClientRect();
        const anchor = document.querySelector(part.dataset.beside).getBoundingClientRect();
        const right = "right" in part.dataset;
        const gap = part.matches(".sidebar-context-menu") ? 0 : 8;
        const under = anchor.bottom + gap + height <= innerHeight - 8;
        const top = right ? anchor.top : under ? anchor.bottom + gap : anchor.top - gap - height;
        Object.assign(part.style, {
          position: "fixed",
          left: `${right ? anchor.right + gap : Math.min(anchor.left, innerWidth - 8 - width)}px`,
          top: `${Math.min(top, innerHeight - 8 - height)}px`
        });
      }
      over.querySelector("[autofocus]")?.focus();
      over.querySelector("input[autofocus]")?.select();
      const focused = over.querySelector("[data-focus]")?.dataset.focus;
      if (focused) document.querySelector(focused).focus({ focusVisible: true });
    }, html);
    await view.waitForTimeout(300);
    layers.push(await view.screenshot());
    await view.evaluate(() => document.querySelector("#over").remove());
  }
  await view.close();
  return { at, below, pictures, states, layers };
}

const native = spawn(join(root, "apps/native/target/debug/voxly-preview"), ["--gallery", "--lab"], {
  stdio: ["pipe", "pipe", "inherit"]
});
const closed = once(native, "exit").then(() => assert.fail("The gallery closed"));
closed.catch(() => {});
const answers = createInterface({ input: native.stdout })[Symbol.asyncIterator]();
const tell = (line) => native.stdin.write(`${line}\n`);
async function takeNative(name) {
  const path = join(folder, name);
  tell(`picture ${path}`);
  const answer = await Promise.race([
    answers.next(),
    closed,
    new Promise((_, fail) => setTimeout(() => fail(new Error("The gallery took no picture")), 20_000).unref())
  ]);
  assert.equal(answer.value, path);
  return readFile(path);
}

/** Opens everything with the keyboard alone. */
async function compareLayers(theme, language, at, layers) {
  tell(`scroll ${at}`);
  const own = [];
  for (const { keys, leave } of opened((key, values) => translate(language, key, values))) {
    tell("blur");
    for (const key of keys) tell(`key ${key}`);
    // A refusal blinks for 900 ms.
    await wait(keys.at(-1) === "escape" ? 1100 : 250);
    own.push(await takeNative("state.png"));
    for (const key of leave) tell(`key ${key}`);
  }
  const both = await browser.newPage({ viewport: { width: 2 * size.width + 20, height: 200 }, deviceScaleFactor: 1 });
  const image = (bytes) => `<img width="${size.width}" src="data:image/png;base64,${bytes.toString("base64")}">`;
  for (const [index, layer] of layers.entries()) {
    await both.setContent(
      `<body style="margin:0;display:grid;grid-template-columns:auto auto;gap:4px 20px;background:#888">${image(layer)}${image(own[index])}</body>`
    );
    await both.screenshot({ path: join(folder, `both-${theme}-${language}-opened-${index + 1}.png`), fullPage: true });
  }
  await both.close();
}

async function compareStates(theme, states) {
  tell("scroll 0");
  const own = [];
  for (const [x, y] of pointed) {
    tell(`point ${x} ${y}`);
    await wait(200);
    own.push(await takeNative("state.png"));
  }
  tell("point 1100 700");
  tell("blur");
  for (let pressed = 1; pressed <= tabs.at(-1); pressed++) {
    tell("key tab");
    if (!tabs.includes(pressed)) continue;
    await wait(200);
    own.push(await takeNative("state.png"));
  }
  const both = await browser.newPage({ viewport: { width: 1220, height: 200 }, deviceScaleFactor: 2 });
  const half = (bytes) =>
    `<div style="width:600px;height:${strip}px;overflow:hidden"><img width="${size.width}" src="data:image/png;base64,${bytes.toString("base64")}"></div>`;
  const rows = states.map((state, index) => half(state) + half(own[index])).join("");
  await both.setContent(
    `<body style="margin:0;display:grid;grid-template-columns:auto auto;gap:4px 20px;background:#888">${rows}</body>`
  );
  await both.screenshot({ path: join(folder, `both-${theme}-pointer-and-focus.png`), fullPage: true });
  await both.close();
}

try {
  tell("still");
  // The brand mark is drawn once it is loaded, so not yet in the first picture.
  await takeNative("state.png");
  const looks = [
    ["dark", "en"],
    ["light", "en"],
    ["dark", "tr"],
    ["light", "tr"]
  ];
  const fromWeb = looks.map(([theme, language]) => takeWeb(theme, language));
  // One that fails is heard of when its turn comes.
  for (const pictures of fromWeb) pictures.catch(() => {});
  for (const [theme, language] of looks) {
    const { at, below, pictures, states, layers } = await fromWeb.shift();
    tell(`theme ${theme}`);
    tell(`language ${language}`);
    tell("blur");
    const own = [];
    for (const [index, y] of tops(below).entries()) {
      tell(`scroll ${y}`);
      await wait(400);
      own.push(await takeNative(`${theme}-${language}-${index + 1}.png`));
    }
    if (states.length) await compareStates(theme, states);
    await compareLayers(theme, language, at, layers);
    const both = await browser.newPage({ viewport: { width: 2 * size.width + 20, height: 200 }, deviceScaleFactor: 1 });
    for (const [index, left] of pictures.entries()) {
      const image = (bytes) => `<img width="${size.width}" src="data:image/png;base64,${bytes.toString("base64")}">`;
      await both.setContent(
        `<body style="margin:0;display:grid;grid-template-columns:auto auto;gap:4px 20px;background:#888;font:16px sans-serif"><b>Web</b><b>Preview</b>${image(left)}${image(own[index])}</body>`
      );
      await both.screenshot({ path: join(folder, `both-${theme}-${language}-${index + 1}.png`), fullPage: true });
    }
    await both.close();
  }
  console.log(`Pictures are in ${folder}`);
} finally {
  tell("quit");
  native.stdin.end();
  await browser.close();
}
