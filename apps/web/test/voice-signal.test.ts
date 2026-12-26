import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { readFileSync } from "node:fs";
import { voiceSignalPresentation } from "../src/app/presentation.js";
import { translate, type LanguageCode, type TranslationKey } from "../src/lib/i18n.js";
import type { VoiceQuality } from "../src/lib/useVoiceQuality.js";

/**
 * The dock once showed the Socket.IO round trip. That crosses the operator's
 * proxy, voice does not, and members read the number as their ping in the call.
 * These pin the rule that no server latency reaches a member, and that in a call
 * the media path's own latency stays in the detail.
 */
const translator = (language: LanguageCode) => (key: TranslationKey, values?: Record<string, string | number>) =>
  translate(language, key, values);
const t = translator("en");

const measuring: VoiceQuality = {
  grade: "measuring",
  symptom: "none",
  reading: null,
  transport: null,
  recoveryRequests: [],
  clearPeers: []
};

function quality(overrides: Partial<VoiceQuality> = {}): VoiceQuality {
  return {
    grade: "unstable",
    symptom: "speedUp",
    reading: {
      grade: "unstable",
      symptom: "speedUp",
      lossPercent: 0,
      concealedMs: 4,
      spedUpMs: 26,
      slowedDownMs: 0,
      bufferMs: 62
    },
    transport: null,
    ...overrides,
    recoveryRequests: overrides.recoveryRequests ?? [],
    clearPeers: overrides.clearPeers ?? []
  };
}

const live = { socketState: "live", serverAnswering: true } as const;
const inCall = { othersPresent: true };
const relayed = { rttMs: 210, candidateType: "relay", candidatePairState: "succeeded" };

describe("dock connection signal", () => {
  it("says nothing outside a call while the server is reachable", () => {
    assert.equal(voiceSignalPresentation(live, measuring, null, t), null);
    assert.equal(voiceSignalPresentation({ ...live, socketState: "connecting" }, measuring, null, t), null);
  });

  it("names a lost connection outside a call, without a number", () => {
    for (const language of ["en", "tr"] as const) {
      for (const state of ["offline", "reconnecting"] as const) {
        const signal = voiceSignalPresentation({ ...live, socketState: state }, measuring, null, translator(language));
        assert.equal(signal?.value, translator(language)("connection.reconnecting"));
        assert.equal(signal?.detail, null);
      }
    }
  });

  it("says so when the server stops answering before the socket notices", () => {
    const silent = { ...live, serverAnswering: false };
    assert.equal(voiceSignalPresentation(silent, measuring, null, t)?.value, t("connection.reconnecting"));
    // In a call the dock reports the media, which does not cross the server.
    assert.equal(voiceSignalPresentation(silent, quality({ grade: "clear" }), inCall, t)?.value, "Voice connected");
  });

  it("never puts a latency in the verdict, only in the detail", () => {
    for (const grade of ["measuring", "clear", "unstable", "breaking"] as const) {
      const signal = voiceSignalPresentation(live, quality({ grade, transport: relayed }), inCall, t);
      assert.doesNotMatch(signal?.value ?? "", /\d|ms/);
      assert.equal(signal?.detail?.latency, "210 ms");
      assert.equal(signal?.detail?.route, "Through TURN");
    }
  });

  it("separates connected, measuring, unstable and breaking", () => {
    const tones = (["clear", "measuring", "unstable", "breaking"] as const).map(
      (grade) => voiceSignalPresentation(live, quality({ grade }), inCall, t)?.tone
    );
    assert.deepEqual(tones, ["good", "neutral", "fair", "poor"]);
  });

  it("shows no figures while nobody else is there to measure", () => {
    const signal = voiceSignalPresentation(live, quality({ transport: relayed }), { othersPresent: false }, t);
    assert.equal(signal?.value, "Voice connected");
    assert.deepEqual(signal?.detail, { latency: null, loss: null, route: null, note: t("voiceQuality.alone") });
  });

  it("distinguishes an active recovery attempt in both languages", () => {
    for (const language of ["en", "tr"] as const) {
      const recovering = voiceSignalPresentation(live, quality({ recovering: true }), inCall, translator(language));
      assert.equal(recovering?.value, translator(language)("voiceQuality.recovering"));
      assert.equal(recovering?.tone, "fair");
    }
  });

  it("carries the symptom and the loss in the detail, in Turkish as well", () => {
    const signal = voiceSignalPresentation(live, quality({ transport: relayed }), inCall, translator("tr"));
    assert.equal(signal?.value, "Dalgalı");
    assert.match(signal?.detail?.note ?? "", /hızlanması/);
    assert.equal(signal?.detail?.loss, "%0.0");
    assert.equal(signal?.detail?.route, "TURN üzerinden");
  });
});

describe("voice signal generations", () => {
  it("does not reuse candidates after a peer replacement", () => {
    const source = readFileSync("src/lib/useVoiceMedia.ts", "utf8");

    assert.match(source, /pendingCandidatesRef = useRef<Map<string, \{ generation: number/);
    assert.match(source, /pending\?\.generation === peerGeneration/);
    assert.match(source, /isCurrentPeer\(peerUserId, peer, peerGeneration\)/);
  });
});
