/**
 * Just enough CSS to know the exact colour a rule gives: which declaration of a
 * selector comes last, what its variables hold, and what `color-mix` makes of
 * them. Anything it does not know is an error, never a guess.
 */

/** Red, green, blue and alpha from 0 to 1, in sRGB. */
export type Rgba = readonly [number, number, number, number];
type Triple = [number, number, number];

export interface Rule {
  selectors: string[];
  declarations: Map<string, string>;
  /** The `@media` or similar around it, or null for a rule that always applies. */
  within: string | null;
}

const squeeze = (text: string) => text.replace(/\s+/g, " ").trim();

/** Splits at a separator that is not inside brackets or quotes. */
export function splitTop(text: string, separator: "," | ";" | " "): string[] {
  const parts: string[] = [];
  let depth = 0;
  let quote = "";
  let part = "";
  for (const character of text) {
    if (quote) {
      if (character === quote) quote = "";
    } else if (character === '"' || character === "'") quote = character;
    else if ("([".includes(character)) depth++;
    else if (")]".includes(character)) depth--;
    else if (character === separator && depth === 0) {
      parts.push(part);
      part = "";
      continue;
    }
    part += character;
  }
  return [...parts, part].map((item) => item.trim()).filter(Boolean);
}

export function parseRules(source: string): Rule[] {
  const css = source.replace(/\/\*[\s\S]*?\*\//g, " ");
  const rules: Rule[] = [];
  const read = (start: number, end: number, within: string | null) => {
    let from = start;
    while (from < end) {
      const open = css.indexOf("{", from);
      if (open < 0 || open >= end) return;
      let close = open + 1;
      for (let depth = 1; depth > 0; close++) {
        if (css[close] === "{") depth++;
        else if (css[close] === "}") depth--;
        else if (css[close] === undefined) throw new Error("A CSS block is not closed");
      }
      const head = squeeze(css.slice(from, open).split(";").at(-1)!);
      if (head.startsWith("@")) {
        if (!/^@(keyframes|font-face|property)/.test(head)) read(open + 1, close - 1, head);
      } else {
        const declarations = new Map<string, string>();
        for (const item of splitTop(css.slice(open + 1, close - 1), ";")) {
          const colon = item.indexOf(":");
          declarations.set(item.slice(0, colon).trim(), squeeze(item.slice(colon + 1)));
        }
        rules.push({ selectors: splitTop(head, ",").map(squeeze), declarations, within });
      }
      from = close;
    }
  };
  read(0, css.length, null);
  return rules;
}

/** The last value a selector gives a property, outside any media query. */
export function declared(rules: readonly Rule[], selector: string, property: string): string {
  const rule = rules
    .filter((item) => item.within === null && item.selectors.includes(selector) && item.declarations.has(property))
    .at(-1);
  if (!rule) throw new Error(`The web client has no "${property}" for "${selector}" any more`);
  return rule.declarations.get(property)!;
}

/** Every custom property a selector sets, later ones winning. */
export function variables(rules: readonly Rule[], selector: string, within: string | null = null) {
  const found = new Map<string, string>();
  for (const rule of rules) {
    if (rule.within !== within || !rule.selectors.includes(selector)) continue;
    for (const [name, value] of rule.declarations) if (name.startsWith("--")) found.set(name, value);
  }
  return found;
}

/** Puts the values of variables in place of `var(...)`. */
export function substitute(value: string, known: ReadonlyMap<string, string>): string {
  let text = value;
  for (;;) {
    const start = text.indexOf("var(");
    if (start < 0) return text;
    let end = start + 4;
    for (let depth = 1; depth > 0; end++) {
      if (text[end] === "(") depth++;
      else if (text[end] === ")") depth--;
      else if (text[end] === undefined) throw new Error(`Unclosed var() in "${value}"`);
    }
    const [name, ...fallback] = splitTop(text.slice(start + 4, end - 1), ",");
    const found = known.get(name!) ?? (fallback.length > 0 ? fallback.join(", ") : undefined);
    if (found === undefined) throw new Error(`${name} is not set where "${value}" reads it`);
    text = text.slice(0, start) + found + text.slice(end);
  }
}

const named: Record<string, Rgba> = {
  white: [1, 1, 1, 1],
  black: [0, 0, 0, 1],
  transparent: [0, 0, 0, 0]
};

/** A colour whose variables are already in place. */
export function parseColor(text: string): Rgba {
  const value = text.trim();
  if (named[value]) return named[value];
  const hex = value.match(/^#([0-9a-f]{3}|[0-9a-f]{6}|[0-9a-f]{8})$/i)?.[1];
  if (hex) {
    const digits = hex.length === 3 ? [...hex].map((digit) => digit + digit).join("") : hex;
    const at = (index: number) => parseInt(digits.slice(index * 2, index * 2 + 2) || "ff", 16) / 255;
    return [at(0), at(1), at(2), at(3)];
  }
  const rgb = value.match(/^rgba?\((.*)\)$/)?.[1];
  if (rgb) {
    const parts = rgb.split(/[\s,/]+/).filter(Boolean);
    const [red, green, blue, alpha = 1] = parts.map((part) =>
      part.endsWith("%") ? Number(part.slice(0, -1)) / 100 : Number(part)
    );
    const found: Rgba = [red! / 255, green! / 255, blue! / 255, alpha];
    if (parts.length >= 3 && parts.slice(0, 3).every((part) => !part.endsWith("%")) && found.every(Number.isFinite))
      return found;
  }
  const mix = value.match(/^color-mix\((.*)\)$/)?.[1];
  if (mix) return mixColors(splitTop(mix, ","));
  throw new Error(`"${text}" is not a colour this knows how to read`);
}

const toLinear = (value: number) => (value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4);
const fromLinear = (value: number) =>
  value <= 0.0031308 ? value * 12.92 : 1.055 * Math.max(0, value) ** (1 / 2.4) - 0.055;
const times = (matrix: readonly Triple[], [a, b, c]: Triple) =>
  matrix.map((row) => row[0] * a + row[1] * b + row[2] * c) as Triple;

// https://bottosson.github.io/posts/oklab/
function toOklab(rgb: Triple): Triple {
  const cones = times(
    [
      [0.4122214708, 0.5363325363, 0.0514459929],
      [0.2119034982, 0.6806995451, 0.1073969566],
      [0.0883024619, 0.2817188376, 0.6299787005]
    ],
    rgb.map(toLinear) as Triple
  );
  return times(
    [
      [0.2104542553, 0.793617785, -0.0040720468],
      [1.9779984951, -2.428592205, 0.4505937099],
      [0.0259040371, 0.7827717662, -0.808675766]
    ],
    cones.map(Math.cbrt) as Triple
  );
}

function fromOklab(lab: Triple): Triple {
  const cones = times(
    [
      [1, 0.3963377774, 0.2158037573],
      [1, -0.1055613458, -0.0638541728],
      [1, -0.0894841775, -1.291485548]
    ],
    lab
  ).map((value) => value ** 3) as Triple;
  return times(
    [
      [4.0767416621, -3.3077115913, 0.2309699292],
      [-1.2684380046, 2.6097574011, -0.3413193965],
      [-0.0041960863, -0.7034186147, 1.707614701]
    ],
    cones
  ).map(fromLinear) as Triple;
}

const same = (value: Triple) => value;
const spaces: Record<string, { to: (rgb: Triple) => Triple; from: (value: Triple) => Triple }> = {
  srgb: { to: same, from: same },
  "srgb-linear": { to: (rgb) => rgb.map(toLinear) as Triple, from: (value) => value.map(fromLinear) as Triple },
  oklab: { to: toOklab, from: fromOklab },
  oklch: { to: toOklab, from: fromOklab }
};

/** `color-mix`: https://drafts.csswg.org/css-color-5/#color-mix */
function mixColors([method, first, second]: string[]): Rgba {
  const space = method?.replace(/^in /, "") ?? "";
  if (!spaces[space] || !first || !second) throw new Error(`Cannot mix "${[method, first, second].join(", ")}"`);
  const read = (part: string) => {
    const share = part.match(/^(.*\S)\s+([\d.]+)%$/);
    return { color: parseColor(share ? share[1]! : part), share: share ? Number(share[2]) / 100 : undefined };
  };
  const [a, b] = [read(first), read(second)];
  let left = a.share ?? 1 - (b.share ?? 0.5);
  let right = b.share ?? 1 - left;
  const sum = left + right;
  const scale = Math.min(1, sum);
  [left, right] = [left / sum, right / sum];

  const alpha = a.color[3] * left + b.color[3] * right;
  if (alpha === 0) return [0, 0, 0, 0];
  const one = spaces[space].to(a.color.slice(0, 3) as Triple);
  const other = spaces[space].to(b.color.slice(0, 3) as Triple);
  // Weighted by alpha, so mixing with `transparent` fades a colour without darkening it.
  const blend = (x: number, y: number) => (x * a.color[3] * left + y * b.color[3] * right) / alpha;
  let mixed = one.map((value, index) => blend(value, other[index]!)) as Triple;
  if (space === "oklch") {
    // Around the shorter arc. A grey, or nothing at all, has no hue of its own and takes the other's.
    // Chromium counts far more colours as grey than the specification does, and it is what members see.
    const polar = ([, x, y]: Triple, opacity: number) => ({
      chroma: Math.hypot(x, y),
      hue: opacity === 0 || Math.hypot(x, y) <= 0.02 ? undefined : Math.atan2(y, x)
    });
    const [from, to] = [polar(one, a.color[3]), polar(other, b.color[3])];
    const start = from.hue ?? to.hue ?? 0;
    let turn = (to.hue ?? start) - start;
    if (turn > Math.PI) turn -= 2 * Math.PI;
    if (turn < -Math.PI) turn += 2 * Math.PI;
    const [chroma, hue] = [blend(from.chroma, to.chroma), start + turn * right];
    mixed = [mixed[0], chroma * Math.cos(hue), chroma * Math.sin(hue)];
  }
  const [red, green, blue] = spaces[space].from(mixed);
  const clamp = (value: number) => Math.min(1, Math.max(0, value));
  return [clamp(red), clamp(green), clamp(blue), alpha * scale];
}

/** `0xRRGGBBAA`. */
export function hexOf(color: Rgba): string {
  const byte = (value: number) =>
    Math.round(value * 255)
      .toString(16)
      .padStart(2, "0");
  return `0x${color.map(byte).join("")}`;
}
