import { readFile } from "node:fs/promises";
import { resolve } from "node:path";
import { noiseGateHighPassFrequency, noiseGateHighPassQ } from "../../src/lib/noiseGate.js";
import {
  createAudibleActivityState,
  updateAudibleActivity,
  voiceActivityReleaseMs,
  voiceActivitySampleMs
} from "../../src/lib/voiceActivity.js";
import { volumeGain } from "../../src/lib/voiceVolume.js";
import { HOP, SAMPLE_RATE, loadSuppressor, noise, run, speech } from "../../test/suppressorSignals.js";

/**
 * What the web client's own suppressor and speaking rule answer to signals that Voxly
 * Preview's tests make again. Its Rust copies are compared with these answers.
 */
export interface Heard {
  suppressor: { every: number; parts: Part[]; answers: number[] };
  /** In hertz, with the suppressor and without. */
  highPass: { on: number; off: number; q: number };
  speaking: { window: number; rule: RuleCase[]; signals: SignalCase[] };
}

/** One after the other through one processor. Lengths are in blocks of 128 samples. */
interface Part {
  blocks: number;
  noise?: { amplitude: number; seed: number };
  speech?: number;
  hum?: number;
  whistle?: number;
  enabled: boolean;
}

/** `levels` are `[from, to, level]`, sampled at the web's interval. `changes` are `[at, speaking]`. */
interface RuleCase {
  name: string;
  levels: [number, number, number][];
  changes: [number, boolean][];
}

interface SignalCase {
  name: string;
  /** Each lasts a second. `null` is silence. */
  seconds: (Omit<Part, "blocks" | "enabled"> | null)[];
  volume: number;
  changes: [number, boolean][];
}

const parts: Part[] = [
  // A hum, and a whistle that gets louder for longer than two windows of the noise estimate,
  // which follows it. Anything less even than a hum passes for speech, and holds the estimate.
  { blocks: 700, hum: 0.1, whistle: 0.005, enabled: true },
  { blocks: 1300, hum: 0.1, whistle: 0.02, enabled: true },
  { blocks: 400, noise: { amplitude: 0.02, seed: 1 }, enabled: true },
  { blocks: 600, noise: { amplitude: 0.02, seed: 7 }, speech: 0.2, enabled: true },
  { blocks: 40, noise: { amplitude: 0.02, seed: 12 }, enabled: false },
  { blocks: 100, noise: { amplitude: 0.02, seed: 13 }, enabled: true },
  { blocks: 60, enabled: true },
  { blocks: 400, noise: { amplitude: 0.05, seed: 3 }, enabled: true },
  { blocks: 300, speech: 0.6, enabled: true }
];

/** An answer is kept for one block in so many. What a block sounds like depends on all before it. */
const every = 41;

function signal(length: number, part: Omit<Part, "blocks" | "enabled"> | null) {
  const samples = part?.noise ? noise(length, part.noise.amplitude, part.noise.seed) : new Float32Array(length);
  if (part?.speech) speech(length, part.speech).forEach((sample, index) => (samples[index] += sample));
  for (const [frequency, amplitude] of [
    [150, part?.hum ?? 0],
    [2000, part?.whistle ?? 0]
  ] as const) {
    // prettier-ignore
    if (!amplitude) continue;
    for (let index = 0; index < length; index += 1) {
      samples[index] += Math.sin((2 * Math.PI * frequency * index) / SAMPLE_RATE) * amplitude;
    }
  }
  return samples;
}

/** In steps of 16-bit sound, which is what a call carries. */
async function suppressor(): Promise<Heard["suppressor"]> {
  const processor = new (await loadSuppressor())();
  const answers: number[] = [];
  let block = 0;
  for (const part of parts) {
    processor.port.onmessage?.({ data: { enabled: part.enabled } });
    const output = run(processor, signal(part.blocks * HOP, part));
    for (let at = 0; at < output.length; at += HOP, block += 1) {
      if (block % every !== every - 1) continue;
      for (const sample of output.subarray(at, at + HOP)) answers.push(Math.round(sample * 32_768));
    }
  }
  return { every, parts, answers };
}

/** Feeds a level at each sampling time and writes down when the answer changes. */
function follow(samples: Iterable<[number, number]>) {
  let state = createAudibleActivityState();
  const changes: [number, boolean][] = [];
  for (const [now, level] of samples) {
    const { speaking } = state;
    state = updateAudibleActivity(state, level, now);
    if (state.speaking !== speaking) changes.push([now, state.speaking]);
  }
  return changes;
}

const ruleCases: Omit<RuleCase, "changes">[] = [
  { name: "a low steady hiss", levels: [[0, 120_000, 0.001]] },
  { name: "a silent microphone", levels: [[0, 1000, 0]] },
  { name: "below the level that starts it", levels: [[0, 2000, 0.0007]] },
  {
    name: "above the level that ends it",
    levels: [[0, 100, 0.0009], [100, 3000, 0.0006], [3000, 4000, 0.0004]] // prettier-ignore
  },
  {
    name: "a pause of exactly the release",
    levels: [[100, 101, 0.001], [99 + voiceActivityReleaseMs, 100 + voiceActivityReleaseMs, 0], [100 + voiceActivityReleaseMs, 101 + voiceActivityReleaseMs, 0]] // prettier-ignore
  },
  {
    name: "pauses between syllables",
    levels: Array.from({ length: 12 }, (_, index) => [index * 200, index * 200 + 200, index % 2 ? 0 : 0.02])
  }
];

function ruleCase({ name, levels }: Omit<RuleCase, "changes">): RuleCase {
  const samples: [number, number][] = [];
  for (const [from, to, level] of levels) {
    for (let now = from; now < to; now += voiceActivitySampleMs) samples.push([now, level]);
  }
  return { name, levels, changes: follow(samples) };
}

const voice = { speech: 0.2 };
const hiss = { noise: { amplitude: 0.05, seed: 1 } };
const faint = { noise: { amplitude: 0.001, seed: 5 } };
const signalCases: Omit<SignalCase, "changes">[] = [
  { name: "a voice between silences", seconds: [null, voice, voice, null], volume: 100 },
  { name: "a voice at input 0%", seconds: [null, voice, voice, null], volume: 0 },
  { name: "a steady hiss", seconds: [hiss, hiss, null, hiss, null], volume: 100 },
  { name: "a faint hiss", seconds: [faint, faint], volume: 100 },
  { name: "a faint hiss made louder", seconds: [faint, faint, null], volume: 200 },
  { name: "a quiet voice", seconds: [{ speech: 0.002 }, null, { speech: 0.0005 }, null], volume: 100 }
];

/** How many of the last samples the web client's analyser holds. */
async function analysedSamples() {
  const source = await readFile(resolve("src/lib/useVoiceMedia.ts"), "utf8");
  const sizes = [...source.matchAll(/analyser\.fftSize = (\d+)/g)].map((match) => Number(match[1]));
  if (sizes.length !== 1) throw new Error("useVoiceMedia.ts no longer sets one size for its analyser");
  return sizes[0]!;
}

function signalCase({ name, seconds, volume }: Omit<SignalCase, "changes">, analysed: number): SignalCase {
  const samples = seconds.flatMap((part) => [...signal(SAMPLE_RATE, part)]);
  const levels: [number, number][] = [];
  const step = (voiceActivitySampleMs * SAMPLE_RATE) / 1000;
  for (let end = step; end <= samples.length; end += step) {
    let sum = 0;
    for (let index = Math.max(0, end - analysed); index < end; index += 1) sum += samples[index]! ** 2;
    levels.push([(end * 1000) / SAMPLE_RATE, Math.sqrt(sum / analysed) * volumeGain(volume)]);
  }
  return { name, seconds, volume, changes: follow(levels) };
}

export async function heardOnTheWeb(): Promise<Heard> {
  const window = await analysedSamples();
  return {
    suppressor: await suppressor(),
    highPass: { on: noiseGateHighPassFrequency(true), off: noiseGateHighPassFrequency(false), q: noiseGateHighPassQ },
    speaking: {
      window,
      rule: ruleCases.map(ruleCase),
      signals: signalCases.map((signals) => signalCase(signals, window))
    }
  };
}
