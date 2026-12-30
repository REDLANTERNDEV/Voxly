/**
 * What Voxly Preview takes from the web client: words, colours, icons and
 * sounds, as the files of `apps/native/app/src/web`. The desktop never types
 * any of them itself, and `test/native-export.test.ts` fails while that folder
 * differs from what this makes.
 */
import { readFileSync } from "node:fs";
import type { ReactElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { roleColors } from "@voxly/shared";
import * as Icons from "../../src/components/ui/Icons.js";
import { BrandLockup } from "../../src/components/ui/Navigation.js";
import { NotificationMark } from "../../src/components/ui/Notifications.js";
import { avatarColor, avatarColors } from "../../src/lib/avatarColor.js";
import { languageLabel, translations } from "../../src/lib/i18n.js";
import { notificationSoundSources } from "../../src/lib/notificationSounds.js";
import {
  declared,
  hexOf,
  parseColor,
  parseRules,
  splitTop,
  substitute,
  variables,
  type Rgba,
  type Rule
} from "./css.js";

/** Everything the export reads that is not a module, so a test can change one of them. */
export interface WebSources {
  styles: string;
  words: Record<keyof typeof translations, Record<keyof typeof translations.en, string>>;
  icons: Record<string, unknown>;
  /** A file under `public`. */
  asset: (path: string) => Buffer;
}

export type Exported = Map<string, string | Buffer>;

/** From the web workspace, which is where its scripts and tests run. */
export function webSources(): WebSources {
  return {
    // In the order `main.tsx` imports them.
    styles: ["styles", "visual-refresh"].map((name) => readFileSync(`src/${name}.css`, "utf8")).join("\n"),
    words: translations,
    icons: Icons,
    asset: (path) => readFileSync(`public/${path}`)
  };
}

export function exportForNative(sources: WebSources): Exported {
  const rules = parseRules(sources.styles);
  return new Map([
    ["mod.rs", `${head}pub mod icons;\npub mod look;\npub mod sounds;\npub mod words;\n`],
    ["words.rs", wordsFile(sources.words)],
    ["look.rs", lookFile(rules)],
    ...iconFiles(sources, rules),
    ...soundFiles(sources)
  ]);
}

const head = `// Exported from the web client. Do not edit.\n// Run \`npm run export:native -w @voxly/web\` after changing the web client.\n\n`;

/** `chat.emojiPicker` and `--surface-2` as Rust names. */
const snake = (name: string) =>
  name
    .replace(/^--/, "")
    .replace(/([a-z0-9])([A-Z])/g, "$1_$2")
    .replace(/[.-]/g, "_")
    .toLowerCase();
const constant = (name: string) => snake(name).toUpperCase();

function rustString(text: string) {
  if (/\p{Cc}/u.test(text)) throw new Error(`A control character in "${text}"`);
  return `"${text.replace(/["\\]/g, "\\$&")}"`;
}

function unique(names: string[]) {
  const twice = names.find((name, index) => names.indexOf(name) !== index);
  if (twice) throw new Error(`Two things would both be called ${twice}`);
}

// Words

function wordsFile(words: WebSources["words"]) {
  const keys = Object.keys(words.en) as Array<keyof typeof words.en>;
  unique(keys.map(constant));
  const lines = keys.map((key) => {
    const [en, tr] = [words.en[key], words.tr[key]];
    if (en === undefined || tr === undefined) throw new Error(`"${key}" is missing in one language`);
    return `pub const ${constant(key)}: Word = Word { en: ${rustString(en)}, tr: ${rustString(tr)} };\n`;
  });
  const names = (["en", "tr"] as const).map((code) => `${code}: ${rustString(languageLabel(code))}`).join(", ");
  return [
    head,
    "use crate::words::Word;\n\n",
    ...lines,
    "\n/// Each language by its own name.\n",
    `pub const LANGUAGE_NAMES: Word = Word { ${names} };\n`,
    "\n#[cfg(test)]\npub const ALL: &[Word] = &[\n",
    ...keys.map((key) => `    ${constant(key)},\n`),
    "];\n"
  ].join("");
}

// Colours

/**
 * Colours that a rule works out rather than a token holds, each from the rule
 * that wins in the browser. The names are the desktop's.
 */
const parts: Record<string, [selector: string, property: string]> = {
  primary: [".btn-primary", "background"],
  primary_text: [".btn-primary", "color"],
  primary_hover: [".btn-primary:hover:not(:disabled)", "background"],
  ghost_border: [".btn-ghost", "border-color"],
  ghost_hover: [".btn-ghost:hover:not(:disabled)", "background"],
  ghost_hover_border: [".btn-ghost:hover:not(:disabled)", "border-color"],
  danger_button: [".btn-danger", "background"],
  danger_button_text: [".btn-danger", "color"],
  danger_button_hover: [".btn-danger:hover:not(:disabled)", "background"],
  leave: [".btn-danger.dock-leave", "background"],
  leave_text: [".btn-danger.dock-leave", "color"],
  leave_hover: [".btn-danger.dock-leave:hover:not(:disabled)", "background"],
  focus_line: [".btn:focus-visible", "outline"],
  focus_outline: [":focus-visible", "outline"],

  icon_button: [".icon-btn", "background"],
  icon_button_border: [".icon-btn", "border-color"],
  icon_button_hover: [".icon-btn:hover:not(:disabled)", "background"],
  icon_button_hover_border: [".icon-btn:hover:not(:disabled)", "border-color"],
  icon_button_on: [".icon-btn.is-active", "background"],
  icon_button_on_border: [".icon-btn.is-active", "border-color"],
  icon_button_on_line: [".icon-btn.is-active", "box-shadow"],
  icon_button_off: [".icon-btn.is-off", "background"],
  icon_button_off_text: [".icon-btn.is-off", "color"],
  icon_button_silenced: [".icon-btn.control-icon.is-self-off", "background"],
  icon_button_silenced_text: [".icon-btn.control-icon.is-self-off", "color"],
  icon_button_silenced_hover: [".icon-btn.control-icon.is-self-off:hover:not(:disabled)", "background"],
  icon_button_enforced: [".icon-btn.is-danger-state", "background"],
  icon_button_enforced_text: [".icon-btn.is-danger-state", "color"],
  icon_button_enforced_border: [".icon-btn.is-danger-state", "border-color"],
  icon_button_enforced_ring: [".icon-btn.is-danger-state", "box-shadow"],

  switch: [".audio-switch", "background"],
  switch_border: [".audio-switch", "border"],
  switch_knob: [".audio-switch > span", "background"],
  switch_on: [".audio-switch.is-on", "background"],
  switch_on_knob: [".audio-switch.is-on > span", "background"],

  checkbox: ['.channel-access-list input[type="checkbox"]', "background"],
  checkbox_border: ['.channel-access-list input[type="checkbox"]', "border"],
  checkbox_on: ['.channel-access-list input[type="checkbox"]:checked', "background"],
  checkbox_tick: ['.channel-access-list input[type="checkbox"]:checked::after', "border-left"],

  slider: ['.audio-level-control input[type="range"]', "accent-color"],
  slider_label: [".audio-level-control > span", "color"],
  slider_value: [".audio-level-control strong", "color"],

  choices: [".theme-options", "background"],
  choices_border: [".theme-options", "border"],
  choice_text: [".theme-option", "color"],
  choice_on: ['.theme-option[aria-pressed="true"]', "background"],
  choice_on_border: ['.theme-option[aria-pressed="true"]', "border-color"],
  choice_on_line: ['.theme-option[aria-pressed="true"]', "box-shadow"],
  choice_on_text: ['.theme-option[aria-pressed="true"]', "color"],

  count_text: [".badge", "color"],
  unread: [".unread-badge", "background"],
  unread_text: [".unread-badge", "color"],
  mentions: [".rail .unread-badge.mention-badge", "background"],
  mentions_text: [".rail .unread-badge.mention-badge", "color"],
  tag_border: [".account-card-badge", "border"],
  tag_text: [".account-card-badge", "color"],
  pill_border: [".status-pill", "border"],
  pill_online_border: [".status-pill.online", "border-color"],
  pill_warn_border: [".status-pill.warn", "border-color"],
  pill_warn_text: [".status-pill.warn", "color"],
  pill_danger: [".status-pill.danger", "background"],
  pill_danger_border: [".status-pill.danger", "border-color"],
  pill_danger_text: [".status-pill.danger", "color"],
  pill_live: [".status-pill.live", "background"],
  pill_live_border: [".status-pill.live", "border-color"],
  live_badge: [".stream-tile-badge.is-live", "background"],
  live_badge_text: [".stream-tile-badge", "color"],
  tile_pill: [".call-scene", "--tile-pill"],

  avatar: [".avatar", "background"],
  avatar_border: [".avatar", "border"],
  avatar_text: [".avatar", "color"],
  avatar_tinted_text: [".avatar.avatar.is-tinted", "color"],
  speaking_ring: [".voice-channel-user.is-speaking .avatar", "box-shadow"],
  presence_ring: [".presence-dot", "border"],
  presence_online: [".presence-dot.is-online", "background"],
  presence_idle: [".presence-dot.is-idle", "background"],
  presence_dnd: [".presence-dot.is-dnd", "background"],
  presence_dnd_bar: [".presence-dot.is-dnd::after", "background"],
  presence_offline: [".presence-dot.is-offline", "background"],
  presence_invisible: [".presence-dot.is-invisible", "background"],
  presence_invisible_ring: [".presence-dot.is-invisible", "box-shadow"],

  bot_tag: [".member-role-tag.is-bot", "background"],
  bot_tag_border: [".member-role-tag.is-bot", "border"],
  bot_tag_text: [".member-role-tag.is-bot", "color"],
  account_row_hover: [".account-card-row:hover", "background"],
  nickname_changed: [".profile-server-row.is-changed", "border-color"],
  profile_backdrop: [".profile-dialog::backdrop", "background"],

  role_label_border: [".role-label", "border"],
  role_dot_plain: [".member-role-dot.is-plain", "box-shadow"],
  member_row_hover: [".member-row:hover", "background"],
  message_hover: [".message:hover", "background"],

  channel_hover: [".channel-item:hover", "background"],
  category_empty: [".channel-category-empty", "border"],
  server_voice_own: [".server-voice-badge.is-self", "background"],
  server_voice_own_icon: [".server-voice-badge.is-self", "color"],
  server_voice_others: [".server-voice-badge.is-occupied", "background"],
  server_voice_others_icon: [".server-voice-badge.is-occupied", "color"],
  reconnect_backdrop: [".reconnect-overlay", "background"],
  rail_live: [".voice-live-trigger", "background"],
  rail_live_text: [".voice-live-trigger", "color"],

  field: [".input", "background"],
  field_hint: [".input::placeholder", "color"],

  confirm_backdrop: [".confirm-backdrop", "background"],
  dialog_backdrop: [".chat-dialog-backdrop", "background"],
  unsaved_refused: [".unsaved-bar.is-blocked", "background"],

  tooltip: [".screen-connection-warning > span", "background"],
  tooltip_border: [".screen-connection-warning > span", "border"],
  tooltip_text: [".screen-connection-warning > span", "color"],

  notice_border: [".notification-card", "border-color"],
  notice_message: [".notification-message", "color"],
  notice_count_text: [".notification-count", "color"],
  notice_close: [".notification-close", "color"],
  notice_close_hover: [".notification-close:hover", "background"],
  notice_close_hover_text: [".notification-close:hover", "color"],

  loading_line: [".skeleton-line", "background"],
  loading_rail_line: [".skeleton-rail .skeleton-line", "background"]
};

/** The shadows that are not `--shadow`: the name in Rust, and the rule that casts it. */
const shadows: Record<string, string> = {
  menu_shadow: ".context-menu",
  dialog_shadow: ".chat-dialog",
  profile_shadow: ".profile-dialog",
  unsaved_shadow: ".unsaved-bar"
};

const tones = ["danger", "warning", "success", "neutral"] as const;

function lookFile(rules: readonly Rule[]) {
  const light = variables(rules, ":root");
  const dark = new Map([...light, ...variables(rules, ':root[data-theme="dark"]')]);
  // The call area keeps one palette in both themes, laid over what surrounds it.
  const scene = new Map([...settled(dark), ...variables(rules, ".call-scene")]);
  const looks = { LIGHT: light, DARK: dark, SCENE: scene };

  const colours = new Map(Object.entries(looks).map(([name, tokens]) => [name, coloursOf(rules, tokens)]));
  const names = [...colours.get("LIGHT")!.keys()];
  unique(names);
  const out = [head, "use crate::look::{Colour, Shadow};\n\n"];
  out.push(
    "#[derive(Clone, Copy)]\npub struct Look {\n",
    ...names.map((name) => `    pub ${name}: Colour,\n`),
    `    /// Text in a Role's colour, in the order of \`ROLE_COLOURS\`.\n    pub role_names: [Colour; ${roleColors.length}],\n`,
    "    pub shadow: Shadow,\n",
    ...Object.keys(shadows).map((name) => `    pub ${name}: Shadow,\n`),
    "}\n"
  );
  for (const [look, tokens] of Object.entries(looks)) {
    const roleNames = roleColors.map((color) => ruleColour(rules, tokens, ".role-tinted", "color", { "--role-color": color })); // prettier-ignore
    out.push(
      `\npub const ${look}: Look = Look {\n`,
      ...names.map((name) => `    ${name}: ${rustColour(colours.get(look)!.get(name)!)},\n`),
      `    role_names: [${roleNames.map(rustColour).join(", ")}],\n`,
      `    shadow: ${rustShadow(substitute(tokens.get("--shadow")!, tokens))},\n`,
      ...Object.entries(shadows).map(
        ([name, selector]) =>
          `    ${name}: ${rustShadow(substitute(declared(rules, selector, "box-shadow"), tokens))},\n`
      ),
      "};\n"
    );
  }

  const avatar = (color: string) => ruleColour(rules, light, ".avatar.avatar.is-tinted", "background", { "--avatar-color": color }); // prettier-ignore
  out.push(
    `\n/// The Role palette, as the server names each colour.\npub const ROLE_COLOURS: [(&str, Colour); ${roleColors.length}] = [\n`,
    ...roleColors.map((color) => `    (${rustString(color)}, ${rustColour(parseColor(color))}),\n`),
    `];\n\n/// What a letter avatar is filled with.\npub const AVATARS: [Colour; ${avatarColors.length}] = [${avatarColors.map((color) => rustColour(avatar(color))).join(", ")}];\n`,
    `\n/// The same before an avatar darkens it, for the banner behind one.\npub const BANNERS: [Colour; ${avatarColors.length}] = [${avatarColors.map((color) => rustColour(parseColor(color))).join(", ")}];\n`,
    "\n/// Which of `AVATARS` the web client gives an Account.\n#[cfg(test)]\npub const AVATAR_CASES: &[(&str, usize)] = &[\n",
    ...avatarIds.map((id) => `    (${rustString(id)}, ${avatarColors.indexOf(avatarColor(id))}),\n`),
    "];\n\n"
  );
  // The desktop always has the wide layout.
  const wide = new Map([...light, ...variables(rules, ":root", "@media (min-width: 901px)")]);
  for (const [name, value] of wide) {
    const text = substitute(value, wide);
    const length = text.match(/^([\d.]+)px$/)?.[1];
    if (length) out.push(`pub const ${constant(name)}: f32 = ${Number(length).toFixed(1)};\n`);
    else if (name.startsWith("--font-")) {
      const families = splitTop(text, ",").map((family) => rustString(family.replace(/^"|"$/g, "")));
      out.push(`pub const ${constant(name)}: &[&str] = &[${families.join(", ")}];\n`);
    }
  }
  return out.join("");
}

const avatarIds = ["", "a", "b", "ada", "Şule", "🙂", "5f0c1e7a-1c0b-4c55-9d27-0a6f5a1f2b3c", "00000000-0000-4000-8000-000000000001"]; // prettier-ignore

/** Variables with their own variables already in place, as a page hands them down. */
const settled = (tokens: ReadonlyMap<string, string>) =>
  new Map([...tokens].map(([name, value]) => [name, substitute(value, tokens)]));

/** Tokens that hold no colour. A new kind of token has to be placed here or in `lookFile`. */
const notColours = /^--(font-|layer-|shadow$)/;

function coloursOf(rules: readonly Rule[], tokens: ReadonlyMap<string, string>) {
  const found = new Map<string, Rgba>();
  const root = variables(rules, ":root");
  for (const name of root.keys()) {
    const text = substitute(tokens.get(name)!, tokens);
    if (notColours.test(name) || /^[\d.]+px$/.test(text)) continue;
    found.set(snake(name), parseColor(text));
  }
  for (const [name, [selector, property]] of Object.entries(parts)) {
    if (found.has(name)) throw new Error(`Two colours would both be called ${name}`);
    found.set(name, ruleColour(rules, tokens, selector, property));
  }
  for (const tone of tones) {
    const own = { "--notification-tone": declared(rules, `.notification-${tone}`, "--notification-tone") };
    found.set(`notice_${tone}`, ruleColour(rules, tokens, ".notification-timer", "background", own));
    found.set(`notice_${tone}_mark`, ruleColour(rules, tokens, ".notification-mark", "background", own));
    found.set(`notice_${tone}_mark_border`, ruleColour(rules, tokens, ".notification-mark", "border", own));
  }
  return found;
}

/** The one colour in a declaration, which may also hold lengths and a line style. */
function ruleColour(
  rules: readonly Rule[],
  tokens: ReadonlyMap<string, string>,
  selector: string,
  property: string,
  own: Record<string, string> = {}
): Rgba {
  const value = substitute(declared(rules, selector, property), new Map([...tokens, ...Object.entries(own)]));
  const colours = splitTop(value, " ").filter((part) => !/^(-?[\d.]+(px)?|solid|dashed|inset)$/.test(part));
  // `rgb(8 10 13 / 78%)` and `color-mix(…)` stay whole: their spaces are inside brackets.
  if (colours.length !== 1) throw new Error(`"${value}" for "${selector}" does not hold one colour`);
  return parseColor(colours[0]!);
}

const rustColour = (color: Rgba) => `Colour(${hexOf(color)})`;

function rustShadow(text: string) {
  const [x, y, blur, color, ...rest] = splitTop(text, " ");
  const length = (value = "") => {
    if (!/^-?[\d.]+(px)?$/.test(value)) throw new Error(`"${text}" is not a shadow this knows how to read`);
    return parseFloat(value).toFixed(1);
  };
  if (!color || rest.length > 0) throw new Error(`"${text}" is not a shadow this knows how to read`);
  return `Shadow { x: ${length(x)}, y: ${length(y)}, blur: ${length(blur)}, colour: ${rustColour(parseColor(color))} }`;
}

// Icons

function iconFiles({ icons, asset }: WebSources, rules: readonly Rule[]): Exported {
  const line = (property: string) => declared(rules, ".ui-icon", property);
  const attributes = ["fill", "stroke", "stroke-linecap", "stroke-linejoin", "stroke-width"]
    .map((property) => `${property}="${line(property)}"`)
    .join(" ");
  const drawn = new Map<string, string>();
  const add = (name: string, icon: ReactElement) => {
    const markup = renderToStaticMarkup(icon);
    const root = markup.match(/^<svg class="ui-icon[^"]*" viewBox="([\d ]+)" aria-hidden="true">/);
    if (!root || /undefined|NaN/.test(markup))
      throw new Error(`The icon "${name}" is drawn in a way this cannot export`);
    const [, , width, height] = root[1]!.split(" ");
    // React numbers the masks of a page. Each of these is a file of its own.
    const body = markup.slice(root[0].length).replace(/(id="|url\(#)[^")]+/g, "$1cut");
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="${root[1]}" ${attributes}>${body}\n`;
    if ((drawn.get(name) ?? svg) !== svg) throw new Error(`Two icons would both be called ${name}`);
    drawn.set(name, svg);
  };
  for (const [name, Icon] of Object.entries(icons)) {
    if (!name.endsWith("Icon") || name === "SolidIcon" || typeof Icon !== "function") continue;
    const draw = (props: object) => (Icon as (props: object) => ReactElement)(props);
    const file = name.slice(0, -4).replace(/([a-z])([A-Z])/g, "$1-$2").toLowerCase(); // prettier-ignore
    if (name === "ChevronIcon") {
      for (const direction of ["down", "right", "up"])
        add(`${file}-${direction}`, <Drawn draw={draw} props={{ direction }} />);
      continue;
    }
    const [on, off] = [false, true].map((value) => <Drawn draw={draw} props={{ off: value }} />);
    add(file, on!);
    if (renderToStaticMarkup(on!) !== renderToStaticMarkup(off!)) add(`${file}-off`, off!);
  }
  for (const tone of tones) add(`notice-${tone}`, <NotificationMark tone={tone} />);

  const files: Exported = new Map([...drawn].map(([name, svg]) => [`icons/${name}.svg`, svg]));
  const marks = [
    ...renderToStaticMarkup(<BrandLockup />).matchAll(/class="brand-mark-image-(on-\w+)" src="\/([^"]+)"/g)
  ];
  if (marks.length !== 2) throw new Error("The brand mark is not drawn once for each theme any more");
  for (const [, on, source] of marks) files.set(`icons/brand-${on}.svg`, asset(source!));

  const names = [...files.keys()].map((path) => path.slice("icons/".length, -".svg".length));
  unique(names.map(constant));
  return files.set(
    "icons.rs",
    [
      head,
      "use crate::look::Icon;\n\n",
      ...names.map((name) => `pub const ${constant(name)}: Icon = Icon("${name}");\n`),
      "\npub const FILES: &[(&str, &[u8])] = &[\n",
      ...names.map((name) => `    ("${name}", include_bytes!("icons/${name}.svg")),\n`),
      "];\n"
    ].join("")
  );
}

/** Icons may use hooks, so they are drawn as components. */
function Drawn({ draw, props }: { draw: (props: object) => ReactElement; props: object }) {
  return draw(props);
}

// Sounds

function soundFiles({ asset }: WebSources): Exported {
  const sounds = Object.entries(notificationSoundSources);
  const files: Exported = new Map(sounds.map(([, source]) => [source.slice(1), asset(source.slice(1))]));
  const lines = sounds.map(([key, source]) => `pub const ${constant(key)}: &[u8] = include_bytes!("${source.slice(1)}");\n`); // prettier-ignore
  return files.set("sounds.rs", [head, ...lines, `\n#[cfg(test)]\npub const ALL: &[&[u8]] = &[${sounds.map(([key]) => constant(key)).join(", ")}];\n`].join("")); // prettier-ignore
}
