import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { describe, it } from "node:test";

describe("desktop native trust boundary", () => {
  it("keeps bundled capabilities local and denies plugin-wide permissions", () => {
    const config = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8"));
    const capability = JSON.parse(readFileSync("src-tauri/capabilities/shell.json", "utf8"));
    assert.deepEqual(config.app.security.capabilities, ["local-shell"]);
    assert.deepEqual(capability.windows, ["shell"]);
    assert.deepEqual(capability.webviews, ["shell"]);
    assert.equal(capability.local, true);
    assert.equal(capability.remote, undefined);
    assert.equal(config.app.withGlobalTauri, false);
    assert.ok(
      capability.permissions.every(
        (permission: string) =>
          !permission.includes("default") &&
          !permission.includes("opener:") &&
          !permission.includes("updater:") &&
          !permission.includes("shell:") &&
          !permission.includes("global-shortcut:")
      )
    );
  });

  it("generates ACL permissions and checks the caller for every custom command", () => {
    const native = readdirSync("src-tauri/src/shell")
      .filter((name) => name.endsWith(".rs"))
      .map((name) => readFileSync(`src-tauri/src/shell/${name}`, "utf8"))
      .join("\n");
    const runtime = readFileSync("src-tauri/src/shell/runtime.rs", "utf8");
    const declared = [...native.matchAll(/#\[tauri::command\]\s*(?:pub\(super\) )?async fn (\w+)/g)].map(
      (match) => match[1]
    );
    const handler = runtime.split("tauri::generate_handler![")[1].split("])")[0];
    const registered = [...handler.matchAll(/super::\w+::(\w+)/g)].map((match) => match[1]);
    assert.deepEqual(registered.sort(), declared.sort());
    const build = readFileSync("src-tauri/build.rs", "utf8");
    assert.match(build, /AppManifest::new\(\)\.commands/);
    const commands = [
      ...native.matchAll(
        /#\[tauri::command\]\s*(?:pub\(super\) )?async fn (\w+)\((?:(?!#\[tauri::command\])[\s\S])*?\{\s*trusted_shell\(&window\)\?;/g
      )
    ].map((match) => match[1]);
    const settingsCommands = [
      ...native.matchAll(
        /#\[tauri::command\]\s*(?:pub\(super\) )?async fn (\w+)\((?:(?!#\[tauri::command\])[\s\S])*?\{\s*trusted_settings\(&window, &shell\)\.await\?;/g
      )
    ].map((match) => match[1]);
    assert.equal(commands.length + settingsCommands.length + 12, (native.match(/#\[tauri::command\]/g) ?? []).length);
    assert.match(native, /async fn report_call_state/);
    assert.match(native, /report_caller_matches\(/);
    assert.match(native, /same_origin\(origin, url\)/);
    assert.match(native, /shell.reports.receive\(generation, request, report\)/);
    for (const name of [
      "minimize_installation",
      "reset_notification_permission",
      "reset_microphone_permission",
      "reset_camera_permission",
      "set_installation_theme",
      "show_desktop_notification",
      "close_desktop_notification",
      "read_desktop_update",
      "save_voice_diagnostics"
    ]) {
      const body = native.slice(native.indexOf(`async fn ${name}`)).split("#[tauri::command]")[0];
      assert.match(body, /report_caller_matches/);
      assert.ok(build.includes(`"${name}"`));
    }
    const review = native
      .slice(native.indexOf("async fn review_desktop_update"))
      .split("pub(crate) fn publish_update_state")[0];
    assert.match(review, /read_desktop_update\(window, shell, updates\)\.await\?/);
    assert.doesNotMatch(review, /installer|confirmed|download/);
    assert.ok(build.includes('"review_desktop_update"'));
    assert.match(native, /async fn activate_installation/);
    assert.match(native, /window\.unminimize\(\)/);
    const minimize = native.slice(native.indexOf("async fn minimize_installation")).split("#[tauri::command]")[0];
    assert.match(minimize, /inner\.loading/);
    assert.match(minimize, /window\.minimize\(\)/);
    assert.doesNotMatch(minimize, /destroy\(|hide\(|open_url\(|set_focus\(/);
    const capability = JSON.parse(readFileSync("src-tauri/capabilities/shell.json", "utf8"));
    for (const command of [...commands, ...settingsCommands]) {
      assert.ok(build.includes(`"${command}"`));
      assert.ok(capability.permissions.includes(`allow-${command.replaceAll("_", "-")}`));
    }
  });

  it("gives the remote Installation only its own call settings", () => {
    const settings = readFileSync("src-tauri/src/shell/settings.rs", "utf8");
    const command = settings.split("pub(super) async fn desktop_settings(")[1].split("async fn apply(")[0];
    // Refused before any work, and every answer to a remote caller redacted.
    assert.match(command, /if remote && !remote_permits\(&operation\)/);
    assert.match(command, /result\.map\(for_remote\)/);
  });

  it("hands waiting requests only to the local Home", () => {
    const home = readFileSync("src-tauri/src/shell/home.rs", "utf8");
    assert.match(home, /async fn take_home_requests\([\s\S]*?\{\s*trusted_shell\(&window\)\?;/);
    assert.doesNotMatch(readFileSync("src-tauri/src/platform.rs", "utf8"), /home-requests/);
  });

  it("turns off browser shortcuts and menu items in both windows without swallowing keys", () => {
    for (const file of ["platform.rs", "shell/home.rs"]) {
      assert.match(readFileSync(`src-tauri/src/${file}`, "utf8"), /browser_surface::apply\(&window\)/);
    }
    const surface = readFileSync("src-tauri/src/browser_surface.rs", "utf8");
    assert.match(surface, /SetAreBrowserAcceleratorKeysEnabled\(false\)/);
    const keys = surface.split("unsafe fn disable_shortcuts(")[1].split("unsafe fn trim_menu(")[0];
    assert.match(keys, /SetIsBrowserAcceleratorKeyEnabled\(false\)/);
    // A handled key never reaches the page, which records shortcuts itself.
    assert.doesNotMatch(keys, /SetHandled/);
  });

  it("keeps the voice intent bridge separate from native authority", () => {
    const source = readFileSync("src-tauri/src/platform.rs", "utf8");
    assert.match(source, /\.data_directory\(data\.join\("profiles"\)\.join\(&saved.id\)\)/);
    assert.match(source, /\.on_navigation/);
    assert.match(source, /same_origin/);
    assert.match(source, /NewWindowResponse::Deny/);
    assert.match(source, /add_capability/);
    assert.match(source, /\.local\(false\)/);
    assert.match(source, /\.remote\(format!/);
    assert.match(source, /\.webview\(&label\)/);
    assert.match(source, /\.permission\("allow-report-call-state"\)/);
    assert.match(source, /\.permission\("allow-activate-installation"\)/);
    assert.match(source, /\.permission\("allow-minimize-installation"\)/);
    assert.match(source, /installation_label\(generation\)/);
    assert.doesNotMatch(source, /permission\(".*(?:updater|opener|shortcut|filesystem)/);
    assert.match(source, /initialization_script\(&bootstrap\)/);
    const bootstrap = readFileSync("src-tauri/src/voice-bridge.js", "utf8");
    assert.doesNotMatch(bootstrap, /invoke|ipc|postMessage|__TAURI__/);
    assert.match(readFileSync("src-tauri/src/shell/runtime.rs", "utf8"), /open_js_links_on_click\(false\)/);
  });
});
