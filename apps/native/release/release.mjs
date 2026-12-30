// The steps of a release that are no work for cargo. The workflows call it:
//
//   node release.mjs check                     the channel and version of a release
//   node release.mjs fetch <pin> <folder>      a pinned download, unpacked; says where
//   node release.mjs pack <nsis> <program> <output> [version]
//   node release.mjs prepare <installer> <output>
//
// `check` and `prepare` read PREVIEW_VERSION, PREVIEW_UPDATE_ENDPOINT,
// PREVIEW_UPDATE_PUBLIC_KEY and PREVIEW_RELEASE_BASE_URL. Nothing here publishes anything.

import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { verifyArtifact } from "../../desktop/scripts/release.mjs";

const here = (path) => fileURLToPath(new URL(path, import.meta.url));
const sha256 = (bytes) => createHash("sha256").update(bytes).digest("hex");
/** Installed programs refuse 256 MiB, and nobody can mend them from afar. */
const MOST = 128 * 1024 * 1024;

/** The same name as in client/src/updates. */
export const installerName = (version) => `voxly-preview-${version}-x64-setup.exe`;

export function ownVersion() {
  return readFileSync(here("../Cargo.toml"), "utf8").match(/^version = "([^"]+)"/m)[1];
}

function https(text, what) {
  const url = URL.canParse(text) ? new URL(text) : undefined;
  if (url?.protocol !== "https:" || url.username || url.password || url.search || url.hash)
    throw new Error(`${what} is not a plain https address`);
  return url;
}

export function checkChannel({ endpoint, key, version }) {
  https(endpoint, "The address of the updates");
  const lines = Buffer.from(key, "base64").toString("utf8").trim().split(/\r?\n/);
  const bytes = Buffer.from(lines[1] ?? "", "base64");
  if (!lines[0].startsWith("untrusted comment:") || bytes.length !== 42 || bytes.subarray(0, 2).toString() !== "Ed")
    throw new Error("The public key is not the content of a .pub file of the Tauri signer");
  if (!/^\d+\.\d+\.\d+$/.test(version) || version !== ownVersion())
    throw new Error(`The version of the release is not the one in apps/native/Cargo.toml, ${ownVersion()}`);
}

export function checkPin(pin, bytes) {
  if (bytes.length !== pin.bytes || sha256(bytes) !== pin.sha256)
    throw new Error("The download is not the pinned one. Nothing was unpacked");
}

/** Whether the build took in the channel it was given. Without it no update ever comes. */
export function checkProgram(bytes, channel) {
  for (const text of channel) {
    if (text && !bytes.includes(text)) throw new Error("The program was not built with the channel of this release");
  }
}

/** Everything that installed programs check is checked here first. */
export function prepare({ installer, signature, output, version, key, endpoint, base, source }) {
  const bytes = readFileSync(installer);
  if (bytes.length > MOST) throw new Error("The installer is larger than 128 MiB");
  const text = signature.trim();
  verifyArtifact(bytes, text, key);
  const comment = Buffer.from(text, "base64").toString("utf8").split(/\r?\n/)[2].slice("trusted comment: ".length);
  const name = installerName(version);
  const said = comment.split("\t");
  if (!said.includes(`file:${name}`) || !said.includes(`version:${version}`))
    throw new Error(`The signature is not for version ${version}`);
  const folder = https(base, "The folder of the release");
  if (!folder.pathname.endsWith("/")) throw new Error("The folder of the release has to end with /");
  const json = (value) => JSON.stringify(value, null, 2) + "\n";
  const files = {
    [name]: bytes,
    [`${name}.sig`]: text + "\n",
    "latest.json": json({
      version,
      platforms: { "windows-x86_64": { url: new URL(name, folder).href, signature: text } }
    }),
    "provenance.json": json({
      version,
      ...source,
      target: "x86_64-pc-windows-msvc",
      updateEndpoint: https(endpoint, "The address of the updates").href,
      updateKeySha256: sha256(key),
      downloads: JSON.parse(readFileSync(here("pins.json"), "utf8")),
      windowsSigning: "none"
    })
  };
  files.SHA256SUMS = Object.keys(files)
    .sort()
    .map((file) => `${sha256(files[file])}  ${file}\n`)
    .join("");
  mkdirSync(output, { recursive: true });
  if (readdirSync(output).length) throw new Error("The folder for the release is not empty");
  for (const [file, content] of Object.entries(files)) writeFileSync(join(output, file), content);
}

function run(program, args) {
  // What a program says goes beside the one line that a workflow reads.
  const { status, error } = spawnSync(program, args, { stdio: ["ignore", 2, 2] });
  if (error) throw error;
  if (status !== 0) throw new Error(`${program} ended with ${status}`);
}

async function fetchPinned(name, into) {
  const pin = JSON.parse(readFileSync(here("pins.json"), "utf8"))[name];
  if (!pin) throw new Error(`Nothing called ${name} is pinned`);
  const answer = await fetch(pin.url);
  if (!answer.ok) throw new Error(`${pin.url} answered ${answer.status}`);
  const bytes = Buffer.from(await answer.arrayBuffer());
  checkPin(pin, bytes);
  const folder = resolve(into, name);
  mkdirSync(folder, { recursive: true });
  if (readdirSync(folder).length) throw new Error(`${folder} is not empty`);
  const archive = resolve(into, `${name}.zip`);
  writeFileSync(archive, bytes);
  // The one that Windows brings along reads zip files. Git's does not.
  const tar = process.platform === "win32" ? join(process.env.SystemRoot, "System32", "tar.exe") : "tar";
  run(tar, ["-xf", archive, "-C", folder]);
  const [only, ...others] = readdirSync(folder);
  if (!only || others.length) throw new Error(`${name} should unpack to one folder`);
  return join(folder, only);
}

function pack(nsis, program, output, version = ownVersion()) {
  const { VOXLY_PREVIEW_UPDATE_ENDPOINT, VOXLY_PREVIEW_UPDATE_KEY } = process.env;
  checkProgram(readFileSync(program), [VOXLY_PREVIEW_UPDATE_ENDPOINT, VOXLY_PREVIEW_UPDATE_KEY]);
  mkdirSync(output, { recursive: true });
  const installer = resolve(output, installerName(version));
  run(join(nsis, "makensis.exe"), [
    "/V3",
    "/INPUTCHARSET",
    "UTF8",
    `/DVERSION=${version}`,
    `/DPROGRAM=${resolve(program)}`,
    `/DLICENSE=${here("../../../LICENSE")}`,
    `/DOUTPUT=${installer}`,
    here("voxly-preview.nsi")
  ]);
  return installer;
}

async function main([command, ...args]) {
  const {
    PREVIEW_VERSION: version = "",
    PREVIEW_UPDATE_ENDPOINT: endpoint = "",
    PREVIEW_UPDATE_PUBLIC_KEY: key = "",
    PREVIEW_RELEASE_BASE_URL: base = ""
  } = process.env;
  if (command === "check" && args.length === 0) {
    checkChannel({ endpoint, key, version });
    https(base, "The folder of the release");
  } else if (command === "fetch" && args.length === 2) {
    console.log(await fetchPinned(...args));
  } else if (command === "pack" && (args.length === 3 || args.length === 4)) {
    console.log(pack(...args));
  } else if (command === "prepare" && args.length === 2) {
    const [installer, output] = args;
    const { GITHUB_SHA: commit, GITHUB_REPOSITORY: repository, GITHUB_RUN_ID: run } = process.env;
    checkChannel({ endpoint, key, version });
    const signature = readFileSync(`${installer}.sig`, "utf8");
    const source = { commit, repository, run };
    prepare({ installer, signature, output, version, key, endpoint, base, source });
  } else {
    throw new Error("Use check, fetch, pack or prepare, as the top of this file says");
  }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) await main(process.argv.slice(2));
