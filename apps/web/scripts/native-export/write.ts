/** Writes the export. Run it with `npm run export:native -w @voxly/web`. */
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { exportForNative, webSources } from "./export.js";

const folder = "../native/app/src/web";
const files = exportForNative(webSources());
rmSync(folder, { recursive: true, force: true });
for (const [path, content] of files) {
  mkdirSync(dirname(join(folder, path)), { recursive: true });
  writeFileSync(join(folder, path), content);
}
console.log(`${files.size} files in apps/native/app/src/web`);
