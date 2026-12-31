/** Writes the export. Run it with `npm run export:native -w @voxly/web`. */
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { exportForNative, webSources } from "./export.js";
import { heardOnTheWeb } from "./heard.js";

const folder = "../native/app/src/web";
const files = exportForNative(webSources());
rmSync(folder, { recursive: true, force: true });
for (const [path, content] of files) {
  mkdirSync(dirname(join(folder, path)), { recursive: true });
  writeFileSync(join(folder, path), content);
}
console.log(`${files.size} files in apps/native/app/src/web`);

// Only its tests read this one.
const heard = "../native/media/tests/web/heard.json";
mkdirSync(dirname(heard), { recursive: true });
writeFileSync(heard, `${JSON.stringify(await heardOnTheWeb())}\n`);
console.log("What the web client hears, in apps/native/media/tests/web");
