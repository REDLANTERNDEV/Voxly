import assert from "node:assert/strict";
import test from "node:test";
import { createSampleClock } from "../src/lib/sampleClock.js";

function fixture(options: { workers?: boolean } = {}) {
  let now = 0;
  const workers: Array<{
    onmessage: (() => void) | null;
    onerror: (() => void) | null;
    posted: unknown[];
    terminated: number;
    postMessage(message: unknown): void;
    terminate(): void;
  }> = [];
  const timers = new Map<number, () => void>();
  let timerId = 0;
  const clock = createSampleClock({
    intervalMs: 25,
    now: () => now,
    createWorker: () => {
      if (options.workers === false) throw new Error("blocked");
      const worker = {
        onmessage: null,
        onerror: null,
        posted: [] as unknown[],
        terminated: 0,
        postMessage(message: unknown) {
          this.posted.push(message);
        },
        terminate() {
          this.terminated += 1;
        }
      };
      workers.push(worker);
      return worker;
    },
    setInterval: (handler) => {
      timers.set(++timerId, handler);
      return timerId;
    },
    clearInterval: (handle) => {
      timers.delete(handle as number);
    }
  });
  return {
    clock,
    workers,
    timers,
    workerTick(elapsed = 25) {
      now += elapsed;
      workers.at(-1)!.onmessage?.();
    },
    timerTick() {
      now += 25;
      for (const handler of [...timers.values()]) handler();
    }
  };
}

test("every sampler shares one worker, which ends with the last of them", () => {
  const f = fixture();
  let first = 0;
  let second = 0;
  const stopFirst = f.clock(() => first++);
  const stopSecond = f.clock(() => second++);
  assert.equal(f.workers.length, 1);
  assert.deepEqual(f.workers[0].posted, [25]);

  f.workerTick();
  assert.deepEqual([first, second], [1, 1]);
  assert.equal(f.timers.size, 0, "a page timer beside the worker would sample twice");

  stopFirst();
  stopFirst();
  f.workerTick();
  assert.deepEqual([first, second], [1, 2]);
  assert.equal(f.workers[0].terminated, 0);

  stopSecond();
  assert.equal(f.workers[0].terminated, 1);

  f.clock(() => first++);
  assert.equal(f.workers.length, 2, "a later capture starts the clock again");
});

test("a page that cannot start a worker samples on its own timer", () => {
  const f = fixture({ workers: false });
  let ticks = 0;
  const stop = f.clock(() => ticks++);
  f.timerTick();
  assert.equal(ticks, 1);
  stop();
  assert.equal(f.timers.size, 0);
});

test("a worker that fails to load hands over to the page timer once", () => {
  const f = fixture();
  let ticks = 0;
  const stop = f.clock(() => ticks++);
  const worker = f.workers[0];
  const lateTick = worker.onmessage;
  f.workerTick();
  assert.equal(f.timers.size, 0);
  ticks = 0;
  worker.onerror?.();
  assert.equal(worker.terminated, 1);
  assert.equal(f.timers.size, 1);
  lateTick?.();
  assert.equal(ticks, 0, "the ended worker must not tick beside the timer");
  f.timerTick();
  assert.equal(ticks, 1);
  stop();
  assert.equal(f.timers.size, 0);
});

test("the page timer samples until a slow worker's first tick", () => {
  const f = fixture();
  let ticks = 0;
  const stop = f.clock(() => ticks++);
  f.timerTick();
  f.timerTick();
  assert.equal(ticks, 2, "a stalled download must not stop sampling");
  f.workerTick(1);
  assert.equal(ticks, 2, "the hand-over must not sample twice");
  assert.equal(f.timers.size, 0);
  f.workerTick();
  assert.equal(ticks, 3);
  stop();
  assert.equal(f.workers[0].terminated, 1);
});

test("stopping before the worker's first tick ends both sources", () => {
  const f = fixture();
  f.clock(() => undefined)();
  assert.equal(f.timers.size, 0);
  assert.equal(f.workers[0].terminated, 1);
});

test("a failing sampler is reported without stopping the others", (t) => {
  const reported: unknown[] = [];
  const previous = globalThis.reportError;
  globalThis.reportError = (error) => void reported.push(error);
  t.after(() => {
    globalThis.reportError = previous;
  });
  const f = fixture();
  const failure = new Error("sampler");
  let ticks = 0;
  f.clock(() => {
    throw failure;
  });
  f.clock(() => ticks++);
  f.workerTick();
  assert.equal(ticks, 1);
  assert.deepEqual(reported, [failure]);
});

test("ticks queued behind a busy page are dropped instead of replayed", () => {
  const f = fixture();
  let ticks = 0;
  f.clock(() => ticks++);
  f.workerTick(500);
  for (let queued = 0; queued < 20; queued++) f.workerTick(0);
  assert.equal(ticks, 1);
  f.workerTick(25);
  assert.equal(ticks, 2);
});
