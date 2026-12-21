import { voiceActivitySampleMs } from "./voiceActivity.js";

/** The part of `Worker` the clock uses. */
interface ClockWorker {
  onmessage: ((event: MessageEvent) => unknown) | null;
  onerror: ((event: ErrorEvent) => unknown) | null;
  postMessage(message: unknown): void;
  terminate(): void;
}

export interface SampleClockOptions {
  intervalMs?: number;
  createWorker?: () => ClockWorker;
  setInterval?: (handler: () => void, ms: number) => unknown;
  clearInterval?: (handle: unknown) => void;
  now?: () => number;
}

/** Calls the handler on every tick until the returned function is called. */
export type SampleClock = (handler: () => void) => () => void;

/**
 * The clock microphone samplers run on. A hidden page's timers can slow to one
 * a second, in a background tab and in a desktop window that is out of sight
 * (ADR-0044), so the time is kept in a worker, shared by every sampler. The
 * page's own timer is used until the worker's first tick, and for good where no
 * worker can run.
 */
export function createSampleClock(options: SampleClockOptions = {}): SampleClock {
  const intervalMs = options.intervalMs ?? voiceActivitySampleMs;
  const createWorker =
    options.createWorker ??
    // Vite only emits the worker as its own file when it sees this literal form.
    (() => new Worker(new URL("../worklets/sample-clock.worker.js", import.meta.url), { type: "module" }));
  const schedule = options.setInterval ?? ((handler: () => void, ms: number) => setInterval(handler, ms));
  const unschedule =
    options.clearInterval ?? ((handle: unknown) => clearInterval(handle as ReturnType<typeof setInterval>));
  const now = options.now ?? (() => performance.now());
  const handlers = new Set<() => void>();
  let stopSource: (() => void) | null = null;
  let lastTickAt = -Infinity;

  const tick = () => {
    lastTickAt = now();
    for (const handler of [...handlers]) {
      try {
        handler();
      } catch (error) {
        // One failing sampler must not cost the others their tick.
        reportError(error);
      }
    }
  };

  const startSource = () => {
    let timer: unknown = null;
    const startTimer = () => {
      timer ??= schedule(tick, intervalMs);
    };
    const stopTimer = () => {
      if (timer === null) return;
      unschedule(timer);
      timer = null;
    };
    startTimer();
    stopSource = stopTimer;

    let worker: ClockWorker;
    try {
      worker = createWorker();
    } catch {
      return;
    }
    let ended = false;
    const endWorker = () => {
      ended = true;
      worker.terminate();
    };
    stopSource = () => {
      stopTimer();
      endWorker();
    };
    worker.onmessage = () => {
      if (ended) return;
      stopTimer();
      // Unlike a timer's, a worker's ticks queue up behind a busy page.
      if (now() - lastTickAt >= intervalMs / 2) tick();
    };
    worker.onerror = () => {
      if (ended) return;
      endWorker();
      startTimer();
    };
    worker.postMessage(intervalMs);
  };

  return (handler) => {
    // Wrapped, so the same function started twice is two samplers.
    const entry = () => handler();
    handlers.add(entry);
    if (!stopSource) startSource();
    return () => {
      if (!handlers.delete(entry) || handlers.size > 0) return;
      stopSource?.();
      stopSource = null;
    };
  };
}

export const startSampleClock = createSampleClock();
