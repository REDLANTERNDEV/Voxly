import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { describe, it } from "node:test";
import { readAppSource } from "./app-source.js";

describe("exclusive sidebar context menus", () => {
  it("shares one menu controller across both sidebars", () => {
    const app = readAppSource();
    const chrome = app.match(/function AppChrome[\s\S]*?\n}\n\nfunction ChannelRail/)?.[0] ?? "";

    assert.match(chrome, /useReducer\(contextMenuReducer, null\)/);
    assert.match(chrome, /<ChannelRail[\s\S]*?actionMenu=/);
    assert.match(chrome, /<MemberPanel[\s\S]*?actionMenu=/);
  });

  it("opens actionable channel and member rows from right click or ellipsis", () => {
    const app = readAppSource();
    const rail = app.match(/function ChannelRail[\s\S]*?\n}\n\nfunction channelActionMenuHeight/)?.[0] ?? "";
    const members = app.match(/function MemberPanel[\s\S]*?\n}\n\nfunction RoomHeader/)?.[0] ?? "";

    assert.match(rail, /onContextMenu=/);
    assert.match(members, /onContextMenu=/);
    assert.match(app, /function SidebarMenuTrigger[\s\S]*?aria-haspopup="dialog"/);
    assert.match(rail, /<MemberActionMenu/);
    assert.match(members, /<MemberActionMenu/);
    assert.match(app, /function MemberActionMenu[\s\S]*?<SidebarMenuTrigger[\s\S]*?<ContextMenu/);
    assert.doesNotMatch(rail, /<details className="(?:channel-action-menu|rail-member-menu)/);
    assert.doesNotMatch(members, /<details className="member-action-menu/);
  });

  it("uses a reusable portal overlay and separates owner channel actions", () => {
    assert.equal(existsSync("src/components/ContextMenu.tsx"), true);
    const styles = readFileSync("src/styles.css", "utf8");

    assert.match(styles, /\.channel-row\s*\{[^}]*gap:\s*4px/s);
    assert.match(styles, /\.sidebar-menu-trigger/);
    assert.match(styles, /\.sidebar-context-menu/);
  });

  /**
   * Both of these are opened from inside a drawer. Drawn under it they still
   * open and still swallow the next tap, so the failure is a control that looks
   * dead rather than one that looks broken.
   */
  it("draws body-portalled menus above the drawers they are opened from", () => {
    const styles = readFileSync("src/styles.css", "utf8");
    const layer = (name: string) => Number(styles.match(new RegExp(`--layer-${name}: (\\d+);`))?.[1]);

    assert.ok(layer("menu") > layer("drawer"), "the menu layer must clear the drawers");
    assert.ok(layer("menu") < layer("modal"), "and stay under the dialogs");
    assert.match(styles, /\.context-menu \{[^}]*z-index: var\(--layer-menu\)/s);
    assert.match(styles, /\.invite-popover \{[^}]*z-index: var\(--layer-menu\)/s);
  });

  it("starts every label in one column, with the mark at the far end of its row", () => {
    const styles = readFileSync("src/styles.css", "utf8");

    assert.match(styles, /\.context-menu button \{[^}]*align-items: center;[^}]*display: flex;/s);
    assert.match(styles, /\.context-menu button > \.ui-icon \{[^}]*margin-inline-start: auto;[^}]*order: 1;/s);
    assert.doesNotMatch(styles, /message-context-menu/, "a message's menu is the shared one");
  });
});
