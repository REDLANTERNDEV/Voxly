import assert from "node:assert/strict";
import { createHash, generateKeyPairSync, sign } from "node:crypto";
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { checkChannel, checkPin, checkProgram, installerName, ownVersion, prepare } from "./release.mjs";

const folder = mkdtempSync(join(tmpdir(), "voxly-release-"));
after(() => rmSync(folder, { recursive: true }));

const base64 = (text) => Buffer.from(text).toString("base64");

/** A throwaway key, and what `tauri signer` makes with one. */
function signer() {
  const { publicKey, privateKey } = generateKeyPairSync("ed25519");
  const raw = publicKey.export({ format: "der", type: "spki" }).subarray(-32);
  const id = createHash("sha256").update(raw).digest().subarray(0, 8);
  return {
    key: base64(
      `untrusted comment: minisign public key\n${Buffer.concat([Buffer.from("Ed"), id, raw]).toString("base64")}\n`
    ),
    sign(bytes, comment) {
      const signature = sign(null, createHash("blake2b512").update(bytes).digest(), privateKey);
      const all = sign(null, Buffer.concat([signature, Buffer.from(comment)]), privateKey);
      const line = Buffer.concat([Buffer.from("ED"), id, signature]).toString("base64");
      return base64(`untrusted comment: signature\n${line}\ntrusted comment: ${comment}\n${all.toString("base64")}\n`);
    }
  };
}

test("installed programs look for the name that a release gives its installer", () => {
  const program = readFileSync(new URL("../client/src/updates/mod.rs", import.meta.url), "utf8");
  const [, name] = program.match(/pub fn file_name\(version: Version\) -> String \{\s*format!\("([^"]+)"\)/);
  assert.equal(name.replace("{version}", "1.2.3"), installerName("1.2.3"));
});

const maintainer = signer();
const installer = Buffer.from("MZ an installer");
const says = (version, name = installerName(version)) => `timestamp:1\tfile:${name}\tversion:${version}`;
let candidates = 0;

/** What the workflow does after signing, with something changed. */
function candidate(change = {}) {
  const own = join(folder, `candidate-${candidates++}`);
  const file = join(folder, `installer-${candidates}`);
  const bytes = change.installer ?? installer;
  writeFileSync(file, bytes);
  prepare({
    installer: file,
    signature: change.signature ?? maintainer.sign(bytes, says("1.2.3")),
    output: own,
    version: "1.2.3",
    key: maintainer.key,
    endpoint: "https://updates.example/latest.json",
    base: "https://updates.example/1.2.3/",
    source: { commit: "abc", repository: "someone/voxly", run: "7" },
    ...change.release
  });
  return own;
}

test("a candidate holds what installed programs ask for", () => {
  const output = candidate();
  assert.deepEqual(readdirSync(output).sort(), [
    "SHA256SUMS",
    "latest.json",
    "provenance.json",
    "voxly-preview-1.2.3-x64-setup.exe",
    "voxly-preview-1.2.3-x64-setup.exe.sig"
  ]);
  const read = (name) => readFileSync(join(output, name), "utf8");
  const manifest = JSON.parse(read("latest.json"));
  assert.equal(manifest.version, "1.2.3");
  const { url, signature } = manifest.platforms["windows-x86_64"];
  assert.equal(url, "https://updates.example/1.2.3/voxly-preview-1.2.3-x64-setup.exe");
  assert.equal(signature, read("voxly-preview-1.2.3-x64-setup.exe.sig").trim());
  const sums = read("SHA256SUMS").trim().split("\n");
  assert.equal(sums.length, 4);
  assert.ok(
    sums.includes(`${createHash("sha256").update(installer).digest("hex")}  voxly-preview-1.2.3-x64-setup.exe`)
  );
  assert.equal(JSON.parse(read("provenance.json")).commit, "abc");
});

test("nothing is prepared that an installed program would refuse", () => {
  const refused = {
    "signed by another key": { signature: signer().sign(installer, says("1.2.3")) },
    "another file": { signature: maintainer.sign(Buffer.from("MZ another"), says("1.2.3")) },
    "another version": { signature: maintainer.sign(installer, says("1.2.4")) },
    "another name": { signature: maintainer.sign(installer, says("1.2.3", "voxly-setup.exe")) },
    "no version": { signature: maintainer.sign(installer, `timestamp:1\tfile:${installerName("1.2.3")}`) },
    unsigned: { signature: "" },
    "too large": { installer: Buffer.alloc(128 * 1024 * 1024 + 1) },
    "a folder that is not https": { release: { base: "http://updates.example/1.2.3/" } },
    "a folder without its end": { release: { base: "https://updates.example/1.2.3" } }
  };
  for (const [what, change] of Object.entries(refused)) {
    assert.throws(() => candidate(change), undefined, what);
    assert.ok(!existsSync(join(folder, `candidate-${candidates - 1}`, "latest.json")), what);
  }
});

test("a release needs a whole channel, and a version that is the program's own", () => {
  const good = { endpoint: "https://updates.example/latest.json", key: maintainer.key, version: ownVersion() };
  checkChannel(good);
  for (const wrong of [
    { endpoint: "" },
    { endpoint: "http://updates.example/latest.json" },
    { endpoint: "https://someone@updates.example/latest.json" },
    { key: "" },
    { key: "a path/to/the.pub" },
    { version: "99.0.0" },
    { version: "" }
  ]) {
    assert.throws(() => checkChannel({ ...good, ...wrong }), undefined, JSON.stringify(wrong));
  }
});

test("a download that is not the pinned one is refused", () => {
  const bytes = Buffer.from("what was pinned");
  const pin = { bytes: bytes.length, sha256: createHash("sha256").update(bytes).digest("hex") };
  checkPin(pin, bytes);
  assert.throws(() => checkPin(pin, Buffer.from("what was sinned")), /not the pinned/);
  assert.throws(() => checkPin(pin, bytes.subarray(1)), /not the pinned/);
});

test("a program that was built without the channel is not packed", () => {
  const channel = ["https://updates.example/latest.json", maintainer.key];
  const program = Buffer.from(`MZ ${channel[0]} and ${channel[1]}`);
  checkProgram(program, channel);
  checkProgram(Buffer.from("MZ"), [undefined, ""]);
  assert.throws(() => checkProgram(Buffer.from(`MZ ${channel[0]}`), channel));
  assert.throws(() => checkProgram(Buffer.from("MZ"), channel));
});

/**
 * The installer and the uninstaller have an administrator's rights. In a folder where the member's
 * programs can write, one of them could turn a deletion to somewhere else while it happens.
 */
test("nothing is deleted where a member's programs can write, and what stays is named", () => {
  const script = readFileSync(new URL("voxly-preview.nsi", import.meta.url), "utf8");
  const lines = script.split("\n").map((line) => line.trim());
  const code = lines.filter((line) => line !== "" && !/^(;|LangString )/.test(line));
  const members = /APPDATA|TEMP|\$(PROFILE|DOCUMENTS|DESKTOP)|SetShellVarContext\s+current/i;
  assert.deepEqual(
    code.filter((line) => members.test(line)),
    []
  );

  const uninstaller = code.slice(code.indexOf("Function un.onInit"));
  const removals = uninstaller.filter((line) => /^(Delete|RMDir|Rename)\b/i.test(line));
  assert.ok(removals.length > 5);
  for (const line of removals) {
    assert.match(line, /^\w+ (\/\w+ )?"(\$INSTDIR["\\]|\$SMPROGRAMS\\\$\{NAME\}\.lnk")/, line);
  }

  for (const language of ["ENGLISH", "TURKISH"]) {
    const keeps = lines.find((line) => line.startsWith(`LangString KEEPS \${LANG_${language}}`));
    for (const what of ["%APPDATA%\\${ID}", "%LOCALAPPDATA%\\${ID}", "%TEMP%\\${LOG}"]) {
      assert.ok(keeps.includes(what), `${language}: ${what}`);
    }
  }
});
