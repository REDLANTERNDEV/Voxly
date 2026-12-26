import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { describe, it } from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { DesktopAppCard, DesktopAppNavButton } from "../src/components/DesktopAppSettings.js";
import type { DesktopLaunchControl } from "../src/components/useDesktopLaunch.js";
import { desktopAppMayBeInstalled } from "../src/lib/desktopLinks.js";
import { translate } from "../src/lib/i18n.js";

const launch: DesktopLaunchControl = {
  href: "voxly://open?origin=https%3A%2F%2Fchat.example",
  ready: true,
  failed: false,
  start: () => {},
  retry: () => {},
  dialog: null
};
const card = (language: "en" | "tr", state: Partial<DesktopLaunchControl> = {}) =>
  renderToStaticMarkup(
    createElement(DesktopAppCard, { t: (key) => translate(language, key), launch: { ...launch, ...state } })
  );
const nav = (language: "en" | "tr", state: Partial<DesktopLaunchControl> = {}, explainsFailure = true) =>
  renderToStaticMarkup(
    createElement(DesktopAppNavButton, {
      t: (key) => translate(language, key),
      launch: { ...launch, ...state },
      explainsFailure
    })
  );

describe("The desktop app in Settings", () => {
  it("names the app, says what happens, and offers one labelled action in both languages", () => {
    for (const language of ["en", "tr"] as const) {
      const html = card(language);
      for (const key of ["desktop.app", "desktop.appHint", "desktop.openInApp"] as const)
        assert.ok(html.includes(translate(language, key)), key);
      assert.equal(html.match(/<button/g)?.length, 1);
      assert.ok(nav(language).includes(translate(language, "desktop.openInApp")));
    }
  });

  it("keeps its buttons focusable while a launch is being prepared", () => {
    for (const html of [card("en", { ready: false }), nav("en", { ready: false })]) {
      assert.match(html, /aria-disabled="true"/);
      assert.doesNotMatch(html, / disabled=""/);
    }
  });

  it("explains a failed preparation once and leaves the button pressable", () => {
    const failed = { ready: false, failed: true };
    assert.match(card("en", failed), /role="alert"/);
    assert.match(card("en", failed), /aria-disabled="false"/);
    assert.match(nav("en", failed), /role="alert"/);
    assert.doesNotMatch(nav("en", failed, false), /role="alert"/);
  });

  it("is absent where the page can never open the app", () => {
    assert.equal(card("en", { href: null }), "");
    assert.equal(nav("en", { href: null }), "");
  });

  it("offers the navigation row only in a Windows browser outside the app", () => {
    const saved = (["window", "navigator"] as const).map(
      (name) => [name, Object.getOwnPropertyDescriptor(globalThis, name)] as const
    );
    const set = (userAgent: string, shell?: { version: number }) => {
      Object.defineProperty(globalThis, "window", { configurable: true, value: { __VOXLY_DESKTOP_V1__: shell } });
      Object.defineProperty(globalThis, "navigator", { configurable: true, value: { userAgent } });
    };
    try {
      set("Mozilla/5.0 (Windows NT 10.0; Win64; x64)");
      assert.equal(desktopAppMayBeInstalled(), true);
      set("Mozilla/5.0 (Windows NT 10.0; Win64; x64)", { version: 1 });
      assert.equal(desktopAppMayBeInstalled(), false);
      set("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)");
      assert.equal(desktopAppMayBeInstalled(), false);
    } finally {
      for (const [name, descriptor] of saved)
        if (descriptor) Object.defineProperty(globalThis, name, descriptor);
        else Reflect.deleteProperty(globalThis, name);
    }
  });

  it("shares one launch and one approval dialog between the two places", () => {
    const settings = readFileSync("src/components/shell/SettingsDialog.tsx", "utf8");
    assert.equal(settings.match(/useDesktopLaunch\(/g)?.length, 1);
    assert.equal(settings.match(/\{\s*appLaunch\.dialog\s*\}/g)?.length, 1);
    assert.doesNotMatch(readFileSync("src/components/DeviceSettings.tsx", "utf8"), /OpenInDesktop/);
  });
});
