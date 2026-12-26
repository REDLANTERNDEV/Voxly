// A share started during an audio-only call, over an emulated link.
import { chromium } from "@playwright/test";
import { writeFile } from "node:fs/promises";
const trialsPerLink = Number(process.env.VOXLY_TRIALS ?? 3);
const startKbps = Number(process.env.VOXLY_START_KBPS ?? 1500);
// Both peers live in one page, so an emulated latency counts about four times
// towards the round trip: 10 ms here is a 40 ms call.
const link = (mbps, packetLoss = 0, latency = 10) => ({
  latency,
  uploadThroughput: mbps * 125_000,
  downloadThroughput: mbps * 125_000,
  packetLoss
});
// `sharp` links have room for 720p and must reach it quickly.
const links = {
  loopback: { sharp: true },
  "20 Mbps": { sharp: true, conditions: link(20) },
  "5 Mbps": { sharp: true, conditions: link(5) },
  "3 Mbps": { sharp: true, conditions: link(3) },
  "2 Mbps": { conditions: link(2) },
  "1 Mbps": { conditions: link(1) },
  "20 Mbps, 2% loss": { conditions: link(20, 2) },
  "20 Mbps, 4% loss": { conditions: link(20, 4) },
  "20 Mbps, 9% loss": { conditions: link(20, 9) }
};
const wanted = process.env.VOXLY_LINKS?.split("|");
const seconds = Number(process.env.VOXLY_SECONDS ?? 14);
const concurrency = Number(process.env.VOXLY_CONCURRENCY ?? 3);
const browser = await chromium.launch({
  headless: true,
  args: ["--autoplay-policy=no-user-gesture-required"],
  ...(process.env.VOXLY_TEST_BROWSER_PATH ? { executablePath: process.env.VOXLY_TEST_BROWSER_PATH } : {})
});
const results = [];
let failed = false;
async function run({ name, trial, sharp, conditions }) {
  const context = await browser.newContext();
  const page = await context.newPage();
  await page.goto("http://127.0.0.1:1422/features.html");
  if (conditions) {
    const session = await context.newCDPSession(page);
    await session.send("Network.enable");
    await session.send("Network.emulateNetworkConditions", { offline: false, ...conditions });
  }
  const samples = await page.evaluate((options) => window.screenShareInCallBenchmark(options), { startKbps, seconds });
  await context.close();
  const first = samples.find((sample) => sample.height > 0);
  // The picture is only as good as it stays, so ask when 720p arrived for good.
  const last = samples.findLastIndex((sample) => sample.height < 720);
  const settled720Ms = samples[last + 1]?.atMs ?? null;
  const every2s = (key) => samples.filter((_, index) => index % 4 === 3).map((sample) => sample[key]);
  const summary = {
    link: name,
    trial,
    firstHeight: first?.height,
    firstFrameMs: first?.atMs,
    settled720Ms,
    lowMs: samples.find((sample) => sample.profile === "low")?.atMs ?? null,
    highMs: samples.find((sample) => sample.profile === "high")?.atMs ?? null,
    maxRttMs: Math.max(...samples.map((sample) => sample.rttMs)),
    audioLost: samples.reduce((sum, sample) => sum + sample.audioLost, 0),
    availableKbps: every2s("availableKbps").join(" "),
    fps: every2s("fps").join(" "),
    quantizer: every2s("quantizer").join(" ")
  };
  results.push({ ...summary, samples });
  console.log(JSON.stringify(summary));
  if (sharp && (settled720Ms === null || settled720Ms > 5_000)) failed = true;
}
try {
  console.log("Browser", browser.version(), "start hint", startKbps || "none");
  const queue = Object.entries(links)
    .filter(([name]) => !wanted || wanted.includes(name))
    .flatMap(([name, options]) =>
      Array.from({ length: trialsPerLink }, (_, index) => ({ name, trial: index + 1, ...options }))
    );
  const work = async () => {
    for (let job = queue.shift(); job; job = queue.shift()) await run(job);
  };
  await Promise.all(Array.from({ length: concurrency }, work));
  if (process.env.VOXLY_REPORT_PATH) await writeFile(process.env.VOXLY_REPORT_PATH, JSON.stringify(results, null, 2));
} finally {
  await browser.close();
}
if (failed) process.exitCode = 1;
