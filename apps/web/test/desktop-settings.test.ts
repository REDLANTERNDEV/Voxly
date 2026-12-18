import assert from "node:assert/strict";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, it } from "node:test";
import {
  bindingsOverlap,
  defaultShortcuts,
  desktopSettingsAvailable,
  desktopBindingLabel,
  desktopMouseCode,
  emptyShortcutChord,
  observeShortcutChord,
  requestedBinding,
  shortcutChordBinding,
  shortcutOwner,
  rememberCompletedDesktopAuthentication,
  type DesktopSettingsBridge
} from "../src/lib/desktopSettings.js";
import {
  DesktopGeneralSettings,
  DesktopHomeButton,
  DesktopMicrophoneSettings,
  DesktopShortcutSettings
} from "../src/components/DesktopSettings.js";
import { translate } from "../src/lib/i18n.js";

/** The binding for keys pressed together in this order, or why there is none. */
function bindingFor(codes: string[]) {
  const capture = codes.reduce((state, code) => observeShortcutChord(state, code, true), emptyShortcutChord);
  const result = shortcutChordBinding(capture.chord);
  return typeof result === "string" ? result : result.binding;
}

describe("desktop-only settings", () => {
  it("shows no native controls in an ordinary browser", () => {
    assert.equal(desktopSettingsAvailable({}), false);
    for (const language of ["en", "tr"] as const) {
      const t = (key: Parameters<typeof translate>[1]) => translate(language, key);
      assert.equal(renderToStaticMarkup(createElement(DesktopHomeButton, { t })), "");
      assert.equal(renderToStaticMarkup(createElement(DesktopMicrophoneSettings, { t, onShortcuts() {} })), "");
      assert.equal(renderToStaticMarkup(createElement(DesktopShortcutSettings, { t, onAudio() {} })), "");
    }
  });
  it("offers separate media recovery actions and disables them on older shells", () => {
    const previous = Object.getOwnPropertyDescriptor(globalThis, "window");
    try {
      for (const supported of [false, true]) {
        Object.defineProperty(globalThis, "window", {
          configurable: true,
          value: {
            __VOXLY_DESKTOP_SETTINGS_V1__: { version: 1, apply: async () => ({}) },
            ...(supported
              ? {
                  __VOXLY_DESKTOP_MEDIA_PERMISSIONS_V1__: {
                    version: 1,
                    resetMicrophone: async () => true,
                    resetCamera: async () => true
                  }
                }
              : {})
          }
        });
        for (const language of ["en", "tr"] as const) {
          const t = (key: Parameters<typeof translate>[1]) => translate(language, key);
          const html = renderToStaticMarkup(createElement(DesktopMicrophoneSettings, { t, onShortcuts() {} }));
          assert.ok(html.includes(t("desktopSettings.microphoneReset")));
          assert.ok(html.includes(t("desktopSettings.cameraReset")));
          assert.equal(html.includes(t("desktopSettings.updateRequired")), !supported);
          const actions = html.split("desktop-permission-recovery")[1];
          assert.equal((actions.match(/disabled=""/g) ?? []).length, supported ? 0 : 2);
        }
      }
    } finally {
      if (previous) Object.defineProperty(globalThis, "window", previous);
      else Reflect.deleteProperty(globalThis, "window");
    }
  });
  it("records physical modified shortcuts including plain keys and lone modifiers", () => {
    assert.equal(bindingFor(["ControlLeft", "ShiftLeft", "KeyM"]), "ControlLeft+ShiftLeft+KeyM");
    for (const modifier of ["Control", "Alt", "Shift"])
      for (const side of ["Left", "Right"]) assert.equal(bindingFor([modifier + side]), modifier + side);
    assert.equal(bindingFor(["ShiftLeft", "KeyM"]), "ShiftLeft+KeyM");
    assert.equal(bindingFor(["ControlLeft", "F25"]), "invalid");
    assert.equal(desktopMouseCode(3), "Mouse4");
    assert.equal(desktopMouseCode(4), "Mouse5");
    assert.equal(desktopMouseCode(0), null);
  });
  it("only remembers successful current browser approval and tolerates local storage failure", async () => {
    const operations: unknown[] = [];
    const target = {
      __VOXLY_DESKTOP_SETTINGS_V1__: {
        version: 1,
        async apply(operation) {
          operations.push(operation);
          throw new Error("storage_failed");
        }
      } as DesktopSettingsBridge
    };
    for (const state of ["pending", "refused", "expired", "cancelled"])
      await rememberCompletedDesktopAuthentication(target, state, () => true);
    await rememberCompletedDesktopAuthentication(target, "approved", () => false);
    assert.deepEqual(operations, []);
    await rememberCompletedDesktopAuthentication(target, "approved", () => true);
    assert.deepEqual(operations, [{ kind: "authenticationCompleted" }]);
  });
});

describe("desktop settings presentation", () => {
  it("associates the close-window switch with its full translated title and description", () => {
    for (const language of ["en", "tr"] as const) {
      const t = (key: Parameters<typeof translate>[1]) => translate(language, key);
      const html = renderToStaticMarkup(createElement(DesktopGeneralSettings, { t }));
      const labelId = html.match(/aria-labelledby="([^"]+)"/)?.[1];
      const descriptionId = html.match(/aria-describedby="([^"]+)"/)?.[1];
      assert.ok(labelId);
      assert.ok(descriptionId);
      assert.ok(html.includes(`id="${labelId}"`));
      assert.ok(html.includes(`id="${descriptionId}"`));
      assert.ok(html.includes(t("desktopSettings.quitOnClose")));
      assert.ok(html.includes(t("desktopSettings.quitOnCloseHint")));
      assert.match(html, /role="switch"\s+aria-checked="false"/);
      assert.match(html, /disabled=""/);
    }
  });
  it("keeps recording in one button and places audio links inside held-shortcut rows", async () => {
    const { readFileSync } = await import("node:fs");
    const source = readFileSync("src/components/DesktopSettings.tsx", "utf8");
    assert.doesNotMatch(source, /saveButton|desktopSettings\.save|DesktopPreferences/);
    assert.match(source, /desktopSettings\.stopRecording/);
    assert.match(source, /action\s+===\s+"pushToTalk"\s+\|\|\s+action\s+===\s+"pushToMute"/);
    assert.match(source, /kind:\s+"recording",\s+enabled:\s+false/);
    assert.match(source, /event\.key\s+===\s+"Escape"[\s\S]*?onRecording\(\s*null\s*\)/);
    const settings = readFileSync("src/components/shell/SettingsDialog.tsx", "utf8");
    assert.match(settings, /desktop\s+\?\s+\(?\s*\[\s*"general",\s+\.\.\.sections,\s+"shortcuts"\s*\]/);
    assert.match(settings, /section\s+===\s+"general"\s+&&\s+desktop/);
    assert.doesNotMatch(settings, /section\s+===\s+"desktop"/);
    assert.match(settings, /DesktopHomeButton/);
    assert.match(settings, /settings-nav-footer/);
    assert.match(settings, /section\s+===\s+"notifications"/);
  });
});

it("records exact modifier sides in keyboard and mouse chords", () => {
  assert.equal(bindingFor(["ControlRight", "KeyM"]), "ControlRight+KeyM");
  assert.equal(bindingFor(["ControlRight", "ShiftLeft", "NumpadEnter"]), "ControlRight+ShiftLeft+NumpadEnter");
  assert.equal(bindingFor(["ControlRight", "Mouse5"]), "ControlRight+Mouse5");
  for (const code of ["Space", "KeyM", "Digit1", "Enter", "ArrowLeft", "Semicolon", "Numpad1", "NumpadDivide", "F24"])
    assert.equal(bindingFor([code]), code);
  for (const code of ["Escape", "Tab", "F25", "Unidentified"]) assert.equal(bindingFor([code]), "invalid");
  assert.equal(desktopBindingLabel("ControlRight+ShiftLeft+NumpadEnter"), "RCtrl + LShift + Numpad Enter");
});

describe("a shortcut the desktop did not see pressed", () => {
  it("tells the member to record it again, in both languages", async () => {
    const { readFileSync } = await import("node:fs");
    const { translate } = await import("../src/lib/i18n.js");
    const source = readFileSync("src/components/DesktopSettings.tsx", "utf8");
    // The desktop app binds only keys its own hook saw; a mismatch is a retry,
    // not a conflict with another application.
    assert.match(source, /error === "shortcut_unobserved"\s*\?\s*"desktopSettings\.unobserved"/);
    assert.notEqual(translate("en", "desktopSettings.unobserved"), translate("tr", "desktopSettings.unobserved"));
  });
});

describe("a shortcut waiting for the member's confirmation in the Voxly window", () => {
  it("is a neutral status that refreshes when the member returns, in both languages", async () => {
    const { readFileSync } = await import("node:fs");
    const { translate } = await import("../src/lib/i18n.js");
    const source = readFileSync("src/components/DesktopSettings.tsx", "utf8");
    // Not shown as a failure: nothing went wrong, the Home window is asking.
    assert.match(source, /error === "shortcut_pending"\)\s*return \(\s*<p className="muted small" role="status">/);
    assert.match(source, /if \(error !== "shortcut_pending"\) return;[\s\S]*addEventListener\("focus", refresh\)/);
    assert.notEqual(translate("en", "desktopSettings.pending"), translate("tr", "desktopSettings.pending"));
  });
});

describe("the draft a recording saves", () => {
  // The native hook keeps every key pressed since all keys were last released
  // (`ShortcutCapture`) and commits only a binding that is exactly that chord
  // (`matches_observed`). A draft built any other way is refused on Stop.
  it("is the whole chord since every key was last released", async () => {
    const press = (codes: [string, boolean][]) =>
      codes.reduce((chord, [code, pressed]) => observeShortcutChord(chord, code, pressed), emptyShortcutChord);
    // Ctrl held, Shift tapped, then M: Shift is part of what the hook saw.
    const chord = press([
      ["ControlLeft", true],
      ["ShiftLeft", true],
      ["ShiftLeft", false],
      ["KeyM", true]
    ]);
    assert.deepEqual(shortcutChordBinding(chord.chord), { binding: "ControlLeft+ShiftLeft+KeyM" });
    // A fumbled attempt, fully released, does not linger in the next one.
    const retried = press([
      ["KeyA", true],
      ["KeyA", false],
      ["AltRight", true],
      ["ControlRight", true],
      ["KeyM", true],
      ["KeyM", false]
    ]);
    assert.deepEqual(shortcutChordBinding(retried.chord), { binding: "ControlRight+AltRight+KeyM" });
    // A lone modifier stands alone; two with no key are still being chosen.
    assert.deepEqual(shortcutChordBinding(press([["ControlRight", true]]).chord), { binding: "ControlRight" });
    assert.equal(
      shortcutChordBinding(
        press([
          ["ControlLeft", true],
          ["ShiftLeft", true]
        ]).chord
      ),
      "incomplete"
    );
    // Both sides of one modifier, in the order the native parser requires.
    assert.deepEqual(
      shortcutChordBinding(
        press([
          ["ShiftRight", true],
          ["ShiftLeft", true],
          ["KeyM", true]
        ]).chord
      ),
      { binding: "ShiftLeft+ShiftRight+KeyM" }
    );
    // Two ordinary keys, or a key the desktop cannot bind, cannot be saved.
    assert.equal(
      shortcutChordBinding(
        press([
          ["KeyM", true],
          ["KeyN", true]
        ]).chord
      ),
      "invalid"
    );
    assert.equal(shortcutChordBinding(press([["CapsLock", true]]).chord), "invalid");
    assert.equal(
      shortcutChordBinding(
        press([
          ["ControlLeft", true],
          ["PrintScreen", true]
        ]).chord
      ),
      "invalid"
    );
    // Mouse buttons join the chord as the hook names them.
    assert.equal(desktopMouseCode(0), null);
    assert.equal(desktopMouseCode(1), "Mouse3");
    assert.equal(desktopMouseCode(3), "Mouse4");
    assert.equal(desktopMouseCode(4), "Mouse5");
    assert.deepEqual(
      shortcutChordBinding(
        press([
          ["AltLeft", true],
          ["Mouse4", true]
        ]).chord
      ),
      {
        binding: "AltLeft+Mouse4"
      }
    );
    assert.equal(shortcutChordBinding([]), "incomplete");
  });
});

describe("stopping a shortcut recording", () => {
  it("saves before it ends, so the desktop still holds the keys it checks", async () => {
    const { readFileSync } = await import("node:fs");
    const source = readFileSync("src/components/DesktopSettings.tsx", "utf8");
    const stop = source.slice(source.indexOf("async function stop()"), source.indexOf("const warning ="));
    // Ending the recording makes the desktop drop the keys; saving must come first.
    assert.ok(stop.indexOf("await save(") < stop.indexOf("onRecording(null)"));
    // A key the desktop cannot bind ends the recording and asks for nothing.
    const guard = stop.search(/if\s*\(\s*draft\s*&&\s*!invalid\s*\)/);
    assert.ok(guard > 0 && guard < stop.indexOf("await save("));
    // Modifiers alone clear the draft rather than leave the previous chord on it.
    assert.match(source, /setDraft\(\s*result\s*===\s*"incomplete"\s*\?\s*undefined\s*:\s*result\.binding\s*\)/);
  });

  it("freezes at the desktop's own limit and says so in both languages", async () => {
    const { readFileSync } = await import("node:fs");
    const { desktopRecordingLimitMs } = await import("../src/lib/desktopSettings.js");
    const native = readFileSync("../desktop/src-tauri/src/shell/remote_shortcuts.rs", "utf8");
    const seconds = Number(/RECORDING_LIMIT[^=]*=\s*std::time::Duration::from_secs\((\d+)\)/.exec(native)?.[1]);
    assert.equal(desktopRecordingLimitMs, seconds * 1000);
    const en = translate("en", "desktopSettings.recordingExpired");
    const tr = translate("tr", "desktopSettings.recordingExpired");
    assert.ok(en && tr);
    assert.notEqual(en, tr);
    assert.match(readFileSync("src/components/DesktopSettings.tsx", "utf8"), /desktopSettings\.recordingExpired/);
  });
});

describe("a shortcut another action already uses", () => {
  const preferences = {
    muteShortcut: "ControlLeft+KeyM",
    deafenShortcut: "Control+KeyD",
    pushToTalkShortcut: null,
    pushToMuteShortcut: "AltRight"
  };

  it("names the action that holds it, by the desktop's own overlap rule", () => {
    assert.equal(shortcutOwner(preferences, "deafen", "ControlLeft+KeyM"), "mute");
    // Recording an action's own shortcut again is not a conflict.
    assert.equal(shortcutOwner(preferences, "mute", "ControlLeft+KeyM"), null);
    // A binding saved without a side answers to either one.
    assert.equal(shortcutOwner(preferences, "mute", "ControlRight+KeyD"), "deafen");
    assert.equal(shortcutOwner(preferences, "deafen", "ControlLeft+ControlRight+KeyM"), "mute");
    assert.equal(shortcutOwner(preferences, "mute", "AltRight"), "pushToMute");
    for (const free of ["ControlRight+KeyM", "ControlLeft+ShiftLeft+KeyM", "KeyM", "AltLeft", "AltRight+KeyM"])
      assert.equal(shortcutOwner(preferences, "pushToTalk", free), null, free);
  });

  it("says which action it is, in both languages", () => {
    for (const language of ["en", "tr"] as const) {
      const action = translate(language, "desktopSettings.mute");
      const message = translate(language, "desktopSettings.duplicateOf", { shortcut: "LCtrl + M", action });
      assert.ok(message.includes("LCtrl + M") && message.includes(action));
      assert.doesNotMatch(message, /[{}]/);
    }
  });

  it("agrees with the desktop on the cases both are tested against", async () => {
    const { readFileSync } = await import("node:fs");
    const cases = JSON.parse(readFileSync("../desktop/src-tauri/src/shortcut-overlaps.json", "utf8")) as {
      first: string;
      second: string;
      overlaps: boolean;
    }[];
    assert.ok(cases.length > 0);
    for (const { first, second, overlaps } of cases) {
      assert.equal(bindingsOverlap(first, second), overlaps, `${first} / ${second}`);
      assert.equal(bindingsOverlap(second, first), overlaps, `${second} / ${first}`);
    }
  });

  it("can be named when a reset is what collided, from the desktop's own defaults", async () => {
    const { readFileSync } = await import("node:fs");
    const native = readFileSync("../desktop/src-tauri/src/shortcuts.rs", "utf8");
    const body = native.slice(native.indexOf("fn default_binding"), native.indexOf("pub fn index"));
    const restored = [...body.matchAll(/Self::(\w+)\s*=>\s*Some\("([^"]+)"\)/g)].map(([, name, binding]) => [
      name.toLowerCase(),
      binding
    ]);
    assert.deepEqual(
      restored,
      Object.entries(defaultShortcuts).filter(([, binding]) => binding)
    );
    const wanted = requestedBinding({ kind: "resetShortcut", action: "mute" });
    assert.ok(wanted);
    assert.equal(
      shortcutOwner({ ...preferences, deafenShortcut: "ControlLeft+ShiftLeft+KeyM" }, "mute", wanted),
      "deafen"
    );
    assert.equal(requestedBinding({ kind: "shortcut", action: "mute", binding: null }), null);
  });

  it("is refused before the desktop is asked to save it", async () => {
    const { readFileSync } = await import("node:fs");
    const source = readFileSync("src/components/DesktopSettings.tsx", "utf8");
    const stop = source.slice(source.indexOf("async function stop()"), source.indexOf("function submit("));
    const refusal = stop.indexOf("shortcut_duplicate");
    assert.ok(refusal > 0 && refusal < stop.indexOf("await save("));
  });
});
