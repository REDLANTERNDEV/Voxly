import assert from "node:assert/strict";
import { chmod, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, it, type TestContext } from "node:test";
import type { BotEnvironment } from "../src/config.js";
import { resolveTrack, searchTracks } from "../src/stream.js";

/** A stand-in for yt-dlp that warns unless told not to, prints its arguments as its error, then fails. */
async function refusingExtractor(t: TestContext): Promise<BotEnvironment> {
  const directory = await mkdtemp(join(tmpdir(), "voxly-extractor-"));
  t.after(() => rm(directory, { recursive: true, force: true }));
  const extractorPath = join(directory, "yt-dlp");
  await writeFile(
    extractorPath,
    `#!${process.execPath}
const args = process.argv.slice(2);
if (!args.includes("--no-warnings")) console.error("WARNING: [youtube] challenge solving failed. Private video?");
console.error("ERROR: refused " + args.join(" "));
process.exitCode = 1;
`
  );
  await chmod(extractorPath, 0o755);
  return { serverUrl: "", token: "", extractorPath, encoderPath: "ffmpeg", extractorClient: "" };
}

describe("asking the extractor", () => {
  it("gives yt-dlp a JavaScript runtime and logs why a link was refused", async (t) => {
    const lines: string[] = [];
    const result = await resolveTrack(await refusingExtractor(t), "https://example.test/watch", (line) =>
      lines.push(line)
    );

    assert.deepEqual(result, { ok: false, error: "extractor_failed" });
    // The solver's own failure is a warning, and the error after it names no cause.
    assert.equal(lines.length, 2);
    assert.match(lines[0], /^yt-dlp: WARNING: .*challenge solving failed/);
    assert.match(lines[1], /^yt-dlp: ERROR: refused /);
    assert.ok(lines[1].includes(`--js-runtimes node:${process.execPath}`));
  });

  it("logs why a search was refused", async (t) => {
    const lines: string[] = [];
    const result = await searchTracks(await refusingExtractor(t), "a song", (line) => lines.push(line));

    assert.deepEqual(result, { ok: false, error: "extractor_failed" });
    assert.match(lines[0], /^yt-dlp: WARNING: /);
    assert.match(lines[1], /^yt-dlp: ERROR: refused /);
  });
});
