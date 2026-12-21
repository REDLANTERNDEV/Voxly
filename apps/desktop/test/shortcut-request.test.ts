import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { runInNewContext } from "node:vm";
import { ModuleKind, ScriptTarget, transpileModule } from "typescript";
import { translate } from "../src/i18n.js";
import { presentShortcutRequest, shortcutRequestText, type ShortcutRequest } from "../src/shortcutRequest.js";

const request: ShortcutRequest = {
  id: 4,
  action: "mute",
  binding: "Control+Shift+KeyM",
  origin: "https://chat.example.com"
};

test("a remote shortcut request names the action, keys and Installation in both languages", () => {
  const english = shortcutRequestText(request, (key) => translate("en", key));
  assert.match(
    english,
    /^https:\/\/chat\.example\.com asks to set “Mute \/ unmute microphone” to Ctrl \+ Shift \+ M\./
  );
  const turkish = shortcutRequestText(request, (key) => translate("tr", key));
  assert.match(turkish, /Ctrl \+ Shift \+ M/);
  assert.notEqual(english, turkish);
  assert.match(
    shortcutRequestText({ ...request, binding: null }, (key) => translate("en", key)),
    /asks to remove the “Mute \/ unmute microphone” shortcut/
  );
});

test("only the member's Confirm accepts a remote shortcut request", async () => {
  for (const confirmed of [true, false]) {
    const answers: unknown[] = [];
    await presentShortcutRequest(
      request,
      async () => ({ accept: confirmed, trust: false }),
      async (id, accept, trust) => answers.push([id, accept, trust]),
      (key) => translate("en", key)
    );
    assert.deepEqual(answers, [[4, confirmed, false]]);
  }
});

test("don't ask again travels only with a Confirm", async () => {
  for (const [accept, expected] of [
    [true, true],
    [false, false]
  ] as const) {
    const answers: unknown[] = [];
    await presentShortcutRequest(
      request,
      async () => ({ accept, trust: true }),
      async (id, accepted, trust) => answers.push([id, accepted, trust]),
      (key) => translate("en", key)
    );
    // Cancelling with the box ticked trusts nothing.
    assert.deepEqual(answers, [[4, accept, expected]]);
  }
  for (const language of ["en", "tr"] as const)
    assert.ok(translate(language, "shortcutRequestTrust") && translate(language, "shortcutTrustRevoke"));
  assert.notEqual(translate("en", "shortcutRequestTrust"), translate("tr", "shortcutRequestTrust"));
  assert.notEqual(translate("en", "shortcutTrustRevoke"), translate("tr", "shortcutTrustRevoke"));
});

test("the Home dialog shows request text as text and only the shell may answer", () => {
  const main = readFileSync("src/main.ts", "utf8");
  const dialog = main.slice(
    main.indexOf("function confirmShortcutRequest"),
    main.indexOf("// Reached only for a saved")
  );
  assert.match(dialog, /element\("shortcut-request-body"\)\.textContent = text;/);
  assert.doesNotMatch(dialog, /innerHTML|insertAdjacentHTML/);
  assert.match(dialog, /accept: dialog\.returnValue === "confirm"/);
  // The box starts unticked on every request.
  assert.match(dialog, /element<HTMLInputElement>\("shortcut-request-trust"\)\.checked = false;/);
  const html = readFileSync("index.html", "utf8");
  assert.match(html, /id="shortcut-request-dialog"[\s\S]*?<button\s+value="cancel"\s+autofocus/);
  const shell = JSON.parse(readFileSync("src-tauri/capabilities/shell.json", "utf8"));
  assert.ok(shell.permissions.includes("allow-answer-shortcut-request"));
  // The remote Installation's capability must never be able to answer itself.
  assert.doesNotMatch(readFileSync("src-tauri/src/platform.rs", "utf8"), /answer-shortcut-request/);
  const settings = readFileSync("src-tauri/src/shell/settings.rs", "utf8");
  assert.match(settings, /if !trusted \{\s*return request_remote_shortcut\(&app, &shell, &action, binding\)\.await;/);
  // Trust never skips the check that the keys were really pressed.
  assert.match(settings, /authorize_remote_binding\(binding, recorded_chord\(\)\)\?;\s*let trusted/);
});

test("Voxly's own window does not hide keys from the shortcut hook", () => {
  // While a process registered for raw keyboard input is in front, Windows
  // skips its low-level keyboard hook: a recording in Voxly saw no keys.
  const runtime = readFileSync("src-tauri/src/shell/runtime.rs", "utf8");
  assert.match(
    runtime,
    /tauri::Builder::default\(\)(?:\s*\/\/[^\n]*)*\s*\.device_event_filter\(tauri::DeviceEventFilter::Always\)/
  );
});

test("a request that replaces an open one stays on screen until the member answers it", async () => {
  const source = readFileSync("src/main.ts", "utf8");
  const start = source.indexOf("let cancelShortcutRequest");
  const javascript = transpileModule(source.slice(start, source.indexOf("\n}\n", start) + 3), {
    compilerOptions: { target: ScriptTarget.ES2022, module: ModuleKind.None }
  }).outputText;
  const settled = () => new Promise<void>((resolve) => setImmediate(resolve));
  const trust = { checked: false };
  const dialog = Object.assign(new EventTarget(), {
    open: false,
    returnValue: "",
    showModal() {
      this.open = true;
    },
    // Like a browser, which reports a close in a later task.
    close(value: string) {
      this.open = false;
      this.returnValue = value;
      setImmediate(() => dialog.dispatchEvent(new Event("close")));
    }
  });
  const context: Record<string, any> = {
    document: { activeElement: null },
    element: (id: string) =>
      id === "shortcut-request-dialog" ? dialog : id === "shortcut-request-trust" ? trust : { textContent: "" }
  };
  runInNewContext(javascript, context);
  const answers: unknown[] = [];
  const ask = (name: string) =>
    void context
      .confirmShortcutRequest(name)
      .then((answer: { accept: boolean; trust: boolean }) => answers.push([name, answer.accept, answer.trust]));

  ask("first");
  trust.checked = true;
  ask("second");
  await settled();
  await settled();
  assert.deepEqual(answers, [["first", false, false]]);
  assert.ok(dialog.open);
  assert.equal(trust.checked, false);

  dialog.close("confirm");
  await settled();
  await settled();
  assert.deepEqual(answers.slice(1), [["second", true, false]]);
});
