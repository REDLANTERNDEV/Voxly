import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { describe, it } from "node:test";

describe("connection health", () => {
  it("uses bounded probes, delayed overlays, generations, and complete cleanup", () => {
    const source = readFileSync("src/lib/useConnectionHealth.ts", "utf8");

    assert.match(source, /const probeIntervalMs = 5_000/);
    assert.match(source, /const probeTimeoutMs = 2_500/);
    assert.match(source, /const reconnectOverlayDelayMs = 3_000/);
    assert.match(source, /generationRef\.current \+= 1/);
    assert.match(source, /probeIdRef\.current \+= 1/);
    assert.match(source, /window\.clearInterval\(interval\)/);
    assert.match(source, /clearOverlayTimer\(\)/);
    assert.match(source, /clearProbeTimeout\(\)/);
  });
});
