import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { describe, it } from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { MicIcon, ScreenIcon } from "../src/components/ui/Icons.js";
import { readAppSource } from "./app-source.js";

describe("screen share control", () => {
  it("is a monitor with an upward arrow, and a struck-through monitor to stop", () => {
    const start = renderToStaticMarkup(createElement(ScreenIcon, { off: false }));
    const stop = renderToStaticMarkup(createElement(ScreenIcon, { off: true }));
    const arrow = /M12 14\.3V7/;
    const strike = /m3 3 18 18/;

    assert.match(start, arrow);
    assert.doesNotMatch(start, strike);
    assert.match(stop, strike);
    assert.doesNotMatch(stop, arrow);
  });

  it("gives every filled glyph its own mask, so one icon leaving the page cannot blank another", () => {
    const html = renderToStaticMarkup(
      createElement("div", null, createElement(MicIcon, { off: true }), createElement(MicIcon, { off: true }))
    );
    const ids = [...html.matchAll(/<mask id="([^"]+)"/g)].map((match) => match[1]);
    assert.equal(new Set(ids).size, 2);
    for (const id of ids) assert.ok(html.includes(`mask="url(#${id})"`));
  });

  it("keeps every compact media control visually symmetric", () => {
    const app = readAppSource();
    const styles = readFileSync("src/styles.css", "utf8");
    const visual = readFileSync("src/visual-refresh.css", "utf8");

    assert.doesNotMatch(app, /className="screen-share-control"/);
    assert.match(styles, /\.dock-controls\s+\.control-icon\s*\{[^}]*height:\s*44px[^}]*width:\s*44px/s);
    assert.match(styles, /\.dock-controls\s+\.control-icon\s+\.ui-icon\s*\{[^}]*height:\s*24px[^}]*width:\s*24px/s);
    assert.match(styles, /\.dock-leave\s+\.ui-icon\s*\{[^}]*height:\s*24px[^}]*width:\s*24px/s);
    assert.match(visual, /\.dock-controls\s+\.control-icon\s*\{[^}]*height:\s*44px;[^}]*width:\s*44px;/s);
    assert.match(
      visual,
      /@media\s+\(max-width:\s+900px\)\s+\{[\s\S]*?\.dock-controls\s+\.control-icon\s+\{\s+height:\s+40px;\s+min-height:\s+40px;\s+width:\s+40px;\s+\}/
    );
    assert.doesNotMatch(styles, /\.dock-controls\s+\.screen-share-control/);
  });

  it("shows the cancellation stroke only while the local share is active", () => {
    const app = readAppSource();
    const dock = app.match(/function\s+VoiceDock[\s\S]*?\n}\n\nfunction\s+ConfirmDialog/)?.[0] ?? "";

    assert.match(dock, /<ScreenIcon\s+off=\{props\.controls\.screenShare\.on\}\s+\/>/);
    assert.doesNotMatch(dock, /<ScreenIcon\s+off=\{!props\.controls\.screenShare\.on\}\s+\/>/);
  });
});
