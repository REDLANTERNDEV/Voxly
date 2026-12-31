import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

/** The real worklet and what the tests play to it, here and in Voxly Preview. */

export const HOP = 128;
export const SAMPLE_RATE = 48_000;

export interface Processor {
  port: { onmessage: ((event: { data: unknown }) => void) | null };
  process(inputs: Float32Array[][], outputs: Float32Array[][]): boolean;
}

export type ProcessorConstructor = new (options?: { processorOptions?: { enabled?: boolean } }) => Processor;

/**
 * The worklet runs in its own realm and is loaded by URL, so it cannot import
 * from the bundle. Stubbing the realm's globals lets the DSP be exercised for
 * real here rather than only asserted structurally.
 */
export async function loadSuppressor(): Promise<ProcessorConstructor> {
  const scope = globalThis as unknown as Record<string, unknown>;
  scope.sampleRate = SAMPLE_RATE;
  scope.AudioWorkletProcessor = class {
    port = { onmessage: null, postMessage() {} };
  };
  scope.registerProcessor = (_name: string, processor: unknown) => {
    scope.voxlySuppressor = processor;
  };
  // A module runs once, however often it is imported.
  await import(pathToFileURL(resolve("src/worklets/noise-suppressor.worklet.js")).href);
  return scope.voxlySuppressor as ProcessorConstructor;
}

export function run(processor: Processor, signal: Float32Array) {
  const output = new Float32Array(signal.length);
  for (let offset = 0; offset + HOP <= signal.length; offset += HOP) {
    const input = [[signal.subarray(offset, offset + HOP)]];
    const sink = [[new Float32Array(HOP)]];
    processor.process(input, sink);
    output.set(sink[0]![0]!, offset);
  }
  return output;
}

export function noise(length: number, amplitude: number, seed = 1) {
  const samples = new Float32Array(length);
  let state = seed;
  for (let index = 0; index < length; index += 1) {
    state = (state * 1103515245 + 12345) & 0x7fffffff;
    samples[index] = ((state / 0x7fffffff) * 2 - 1) * amplitude;
  }
  return samples;
}

/**
 * Stands in for a voice: a tone complex under a 3 Hz syllable envelope with real
 * gaps. The modulation matters — an unmodulated tone is, to any spectral method,
 * indistinguishable from a steady hum, and every denoiser removes it.
 */
export function speech(length: number, amplitude: number) {
  const samples = new Float32Array(length);
  for (let index = 0; index < length; index += 1) {
    const seconds = index / SAMPLE_RATE;
    const envelope = Math.max(0, Math.sin(2 * Math.PI * 3 * seconds));
    const carrier =
      Math.sin((2 * Math.PI * 220 * index) / SAMPLE_RATE) +
      0.6 * Math.sin((2 * Math.PI * 440 * index) / SAMPLE_RATE) +
      0.3 * Math.sin((2 * Math.PI * 880 * index) / SAMPLE_RATE);
    samples[index] = carrier * envelope * amplitude;
  }
  return samples;
}
