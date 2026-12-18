export type DesktopAction = "mute" | "deafen" | "pushToTalk" | "pushToMute";
export interface DesktopSettingsSnapshot {
  preferences: {
    installations: { id: string; origin: string; name?: string | null }[];
    defaultInstallationId: string | null;
    openOnStartup: boolean;
    quitOnClose?: boolean;
    muteShortcut: string | null;
    deafenShortcut: string | null;
    pushToTalkShortcut: string | null;
    pushToMuteShortcut: string | null;
    microphoneMode: "openMic" | "pushToTalk" | "pushToMute";
    pushToTalkReleaseDelayMs: number;
  };
  registeredMuteShortcut: string | null;
  registeredDeafenShortcut: string | null;
  registeredPushToTalkShortcut: string | null;
  registeredPushToMuteShortcut: string | null;
  shortcutError: string | null;
  deafenShortcutError: string | null;
  pushToTalkShortcutError: string | null;
  pushToMuteShortcutError: string | null;
}
export type DesktopSettingsOperation =
  | { kind: "read" | "ready" | "home" | "authenticationCompleted" }
  | { kind: "default"; id: string | null; enabled: boolean }
  | { kind: "resetShortcut"; action: DesktopAction }
  | { kind: "shortcut"; action: DesktopAction; binding: string | null }
  | { kind: "microphone"; mode: DesktopSettingsSnapshot["preferences"]["microphoneMode"] }
  | { kind: "delay"; milliseconds: number }
  | { kind: "quitOnClose"; enabled: boolean }
  | { kind: "recording"; enabled: boolean };
export interface DesktopSettingsBridge {
  version: 1;
  apply(operation: DesktopSettingsOperation): Promise<DesktopSettingsSnapshot>;
}
export function desktopSettingsAvailable(target: { __VOXLY_DESKTOP_SETTINGS_V1__?: DesktopSettingsBridge }): boolean {
  return (
    target.__VOXLY_DESKTOP_SETTINGS_V1__?.version === 1 &&
    typeof target.__VOXLY_DESKTOP_SETTINGS_V1__.apply === "function"
  );
}
export async function applyDesktopSettings(operation: DesktopSettingsOperation): Promise<DesktopSettingsSnapshot> {
  if (!desktopSettingsAvailable(window)) throw new Error("unavailable");
  return window.__VOXLY_DESKTOP_SETTINGS_V1__!.apply(operation);
}
export function isShortcutModifier(code: string): boolean {
  return /^(Control|Alt|Shift|Meta)(Left|Right)$/.test(code);
}
/** How long the desktop watches keys for one recording (`RECORDING_LIMIT`, ADR-0020). */
export const desktopRecordingLimitMs = 15_000;

const bindableKey =
  /^(Key[A-Z]|Digit[0-9]|F([1-9]|1[0-9]|2[0-4])|Space|Enter|Backspace|Delete|Insert|Home|End|PageUp|PageDown|Arrow(Up|Down|Left|Right)|Backquote|Minus|Equal|BracketLeft|BracketRight|Backslash|IntlBackslash|Semicolon|Quote|Comma|Period|Slash|Numpad([0-9]|Add|Subtract|Multiply|Divide|Decimal|Enter)|Mouse[345])$/;
const modifierOrder = [
  "ControlLeft",
  "ControlRight",
  "AltLeft",
  "AltRight",
  "ShiftLeft",
  "ShiftRight",
  "MetaLeft",
  "MetaRight"
] as const;

/** The name the desktop hook gives a mouse button, or null for one it ignores. */
export function desktopMouseCode(button: number): string | null {
  return [1, 3, 4].includes(button) ? `Mouse${button === 1 ? 3 : button + 1}` : null;
}

export interface ShortcutChord {
  held: readonly string[];
  chord: readonly string[];
}

/**
 * Mirrors the desktop's `ShortcutCapture`: a press after every key was
 * released starts a new chord, and the chord keeps every key pressed since.
 */
export const emptyShortcutChord: ShortcutChord = { held: [], chord: [] };

export function observeShortcutChord(state: ShortcutChord, code: string, pressed: boolean): ShortcutChord {
  if (!pressed) return { held: state.held.filter((held) => held !== code), chord: state.chord };
  const chord = state.held.length ? state.chord : [];
  return {
    held: state.held.includes(code) ? state.held : [...state.held, code],
    chord: chord.includes(code) ? chord : [...chord, code]
  };
}

/**
 * The binding the desktop accepts for exactly this chord (`matches_observed`):
 * one bindable key or mouse button with the modifier sides held, or a lone
 * modifier. Modifiers alone are still being chosen.
 */
export function shortcutChordBinding(chord: readonly string[]): { binding: string } | "incomplete" | "invalid" {
  const keys = chord.filter((code) => !isShortcutModifier(code));
  const modifiers = modifierOrder.filter((code) => chord.includes(code));
  if (keys.length > 1 || keys.some((code) => !bindableKey.test(code))) return "invalid";
  if (!keys.length) return modifiers.length === 1 ? { binding: modifiers[0] } : "incomplete";
  return { binding: [...modifiers, keys[0]].join("+") };
}

const modifierGroups = ["Control", "Alt", "Shift", "Meta"];

/** Each modifier's sides as bits (left 1, right 2, either 4), then the key. */
function bindingParts(binding: string): { key: string; sides: number[] } {
  const sides = [0, 0, 0, 0];
  let key = "";
  for (const part of binding.split("+")) {
    const [, name, side] = /^(Control|Alt|Shift|Meta|Super)(Left|Right)?$/.exec(part) ?? [];
    if (name) sides[modifierGroups.indexOf(name === "Super" ? "Meta" : name)] |= side ? (/^L/.test(side) ? 1 : 2) : 4;
    else key = part;
  }
  return { key, sides };
}

/** Mirrors the desktop's `overlaps`: whether one press could trigger both. */
function bindingsOverlap(first: string, second: string): boolean {
  const a = bindingParts(first);
  const b = bindingParts(second);
  return (
    a.key === b.key &&
    a.sides.every((side, group) => {
      const other = b.sides[group];
      return side === other || (side !== 0 && other !== 0 && (side === 4 || other === 4 || (side & other) !== 0));
    })
  );
}

/**
 * The other action already holding this binding, so the refusal can name it.
 * The desktop still makes the decision for whatever is sent to it.
 */
export function shortcutOwner(
  preferences: Pick<DesktopSettingsSnapshot["preferences"], `${DesktopAction}Shortcut`>,
  action: DesktopAction,
  binding: string
): DesktopAction | null {
  return (
    (["mute", "deafen", "pushToTalk", "pushToMute"] as const).find((other) => {
      const held = preferences[`${other}Shortcut`];
      return other !== action && held !== null && bindingsOverlap(held, binding);
    }) ?? null
  );
}
export function desktopBindingLabel(binding: string, mouseName = "Mouse"): string {
  const names: Record<string, string> = {
    Control: "Ctrl",
    ControlLeft: "LCtrl",
    ControlRight: "RCtrl",
    AltLeft: "LAlt",
    AltRight: "RAlt",
    ShiftLeft: "LShift",
    ShiftRight: "RShift",
    Super: "Win",
    MetaLeft: "LWin",
    MetaRight: "RWin",
    Backquote: "`",
    Minus: "-",
    Equal: "=",
    BracketLeft: "[",
    BracketRight: "]",
    Backslash: "\\",
    IntlBackslash: "Intl \\",
    Semicolon: ";",
    Quote: "'",
    Comma: ",",
    Period: ".",
    Slash: "/"
  };
  return binding
    .split("+")
    .map(
      (part) =>
        names[part] ??
        part
          .replace(/^(Key|Digit)/, "")
          .replace(/^Mouse([345])$/, `${mouseName} $1`)
          .replace(/^Numpad/, "Numpad ")
    )
    .join(" + ");
}

declare global {
  interface Window {
    __VOXLY_DESKTOP_SETTINGS_V1__?: DesktopSettingsBridge;
  }
}

/** Only a completed browser approval can update the local startup preference. */
export async function rememberCompletedDesktopAuthentication(
  target: { __VOXLY_DESKTOP_SETTINGS_V1__?: DesktopSettingsBridge },
  outcome: string,
  current: () => boolean
): Promise<void> {
  if (outcome !== "approved" || !current() || !desktopSettingsAvailable(target)) return;
  try {
    await target.__VOXLY_DESKTOP_SETTINGS_V1__!.apply({ kind: "authenticationCompleted" });
  } catch {
    /* Local storage failure must not undo a successful sign-in. */
  }
}

declare global {
  interface Window {
    __VOXLY_DESKTOP_MEDIA_PERMISSIONS_V1__?: {
      version: 1;
      resetMicrophone(): Promise<boolean>;
      resetCamera(): Promise<boolean>;
    };
  }
}
