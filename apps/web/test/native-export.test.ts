import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, it } from "node:test";
import { isDeepStrictEqual } from "node:util";
import { createElement } from "react";
import { declared, hexOf, parseColor, parseRules, substitute } from "../scripts/native-export/css.js";
import { exportForNative, webSources } from "../scripts/native-export/export.js";
import { heardOnTheWeb } from "../scripts/native-export/heard.js";

const folder = "../native/app/src/web";
const run = "Run `npm run export:native -w @voxly/web`.";
const text = (path: string, sources = webSources()) => String(exportForNative(sources).get(path));

describe("what Voxly Preview takes from the web client", () => {
  it("is exported as the web client is now", () => {
    const expected = exportForNative(webSources());
    const found = readdirSync(folder, { recursive: true, withFileTypes: true })
      .filter((entry) => entry.isFile())
      .map((entry) => join(entry.parentPath, entry.name).slice(folder.length + 1));
    assert.deepEqual(found.sort(), [...expected.keys()].sort(), run);
    for (const [path, content] of expected) {
      const same = readFileSync(join(folder, path)).equals(Buffer.from(content));
      assert.ok(same, `apps/native/app/src/web/${path} is out of date. ${run}`);
    }
  });

  it("answers the desktop's test signals as the web client does now", async () => {
    const found = JSON.parse(readFileSync("../native/media/tests/web/heard.json", "utf8"));
    const now = JSON.parse(JSON.stringify(await heardOnTheWeb()));
    assert.ok(isDeepStrictEqual(found, now), `heard.json is out of date. ${run}`);
  });

  it("follows a change to a word, a token, a rule, an icon or a sound", () => {
    const sources = webSources();
    const words = { ...sources.words, tr: { ...sources.words.tr, "common.cancel": "Boş ver" } };
    assert.match(
      text("words.rs", { ...sources, words }),
      /COMMON_CANCEL: Word = Word \{ en: "Cancel", tr: "Boş ver" \}/
    );

    const token = { ...sources, styles: sources.styles.replaceAll("--surface: #12161b", "--surface: #123456") };
    assert.match(text("look.rs", token), /surface: Colour\(0x123456ff\)/);
    const rule = { ...sources, styles: `${sources.styles}\n.audio-switch.is-on { background: #123456; }` };
    assert.match(text("look.rs", rule), /switch_on: Colour\(0x123456ff\)/);

    const HashIcon = () => createElement("svg", { className: "ui-icon", viewBox: "0 0 24 24", "aria-hidden": true });
    const icon = { ...sources, icons: { ...sources.icons, HashIcon } };
    assert.notEqual(text("icons/hash.svg", icon), text("icons/hash.svg"));
    const thinner = { ...sources, styles: `${sources.styles}\n.ui-icon { stroke-width: 1; }` };
    assert.match(text("icons/hash.svg", thinner), /stroke-width="1"/);

    const sound = { ...sources, asset: (path: string) => Buffer.from(path) };
    assert.equal(text("sounds/mute.wav", sound), "sounds/mute.wav");
  });

  it("refuses what it cannot follow instead of leaving the desktop behind", () => {
    const sources = webSources();
    const renamed = { ...sources, styles: sources.styles.replaceAll(".audio-switch", ".toggle") };
    assert.throws(() => exportForNative(renamed), /no "background" for "\.audio-switch" any more/);
    const unknown = { ...sources, styles: `${sources.styles}\n:root { --new-kind: 3 apples; }` };
    assert.throws(() => exportForNative(unknown), /not a colour/);
    const RoundIcon = ({ size }: { size: number }) =>
      createElement("svg", { className: "ui-icon", viewBox: "0 0 24 24", "aria-hidden": true }, `${size}`);
    assert.throws(() => exportForNative({ ...sources, icons: { RoundIcon } }), /"round" is drawn in a way/);
  });

  it("mixes colours as Chromium does", () => {
    // Each was read back from Chromium.
    for (const [mixed, expected] of [
      ["color-mix(in oklab, #cbd2d9, #111317 18%)", "0xa5abb2ff"],
      ["color-mix(in srgb-linear, #d93f3f 50%, #f2f4f7)", "0xe6b8baff"],
      ["color-mix(in srgb, #d93f3f 82%, black)", "0xb23434ff"],
      ["color-mix(in oklab, #ffffff, transparent 32%)", "0xffffffad"],
      // A grey border has no hue to bend the red toward.
      ["color-mix(in oklch, #c93445, #cbd2d9 44%)", "0xd77f80ff"]
    ] as const) {
      assert.equal(hexOf(parseColor(mixed)), expected, mixed);
    }
    assert.equal(hexOf(parseColor("rgb(8 10 13 / 78%)")), "0x080a0dc7");
    assert.throws(() => parseColor("color-mix(in lch, red, blue)"), /Cannot mix/);
  });

  it("reads the declaration that wins outside media queries", () => {
    const rules = parseRules(`
      .a, .b { color: var(--x, #fff); /* color: #000; */ }
      @media (max-width: 1px) { .b { color: #111; } }
      @keyframes k { from { color: #222; } }
      .b { background: url("a;b{}"); }`);
    assert.equal(declared(rules, ".b", "color"), "var(--x, #fff)");
    assert.equal(
      substitute(
        "var(--x, #fff)",
        new Map([
          ["--x", "var(--y)"],
          ["--y", "#123"]
        ])
      ),
      "#123"
    );
    assert.equal(substitute("var(--x, #fff)", new Map()), "#fff");
    assert.throws(() => substitute("var(--gone)", new Map()), /--gone is not set/);
  });
});
