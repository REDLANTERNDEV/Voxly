import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  initialScreenQuality,
  openingSamples,
  requiredBitrate,
  screenQualityProfiles,
  stepScreenQuality,
  screenSenderSample,
  stepScreenConnectionWarning
} from "../src/lib/screenQuality.js";
import { ScreenQualityController, ScreenQualityOwner } from "../src/lib/screenQualityController.js";
import { safeScreenStats } from "../src/lib/voiceDiagnostics.js";

function harness() {
  const profiles: RTCRtpSendParameters[] = [];
  const track = {
    kind: "video",
    readyState: "live",
    getSettings: () => ({ width: 1280, height: 720 }),
    addEventListener() {},
    removeEventListener() {}
  } as unknown as MediaStreamTrack;
  const sender = {
    track,
    getParameters: () => ({ encodings: [{}] }),
    setParameters: async (parameters: RTCRtpSendParameters) => {
      profiles.push(parameters);
    },
    getStats: async () => new Map([["video", { type: "outbound-rtp", kind: "video" }]])
  } as unknown as RTCRtpSender;
  return { track, sender, profiles };
}
describe("screen quality", () => {
  it("promotes startup after two usable samples and requires three samples after congestion", () => {
    let state = stepScreenQuality(initialScreenQuality(), {});
    assert.equal(state.profile, "startup");
    state = stepScreenQuality(state, {});
    assert.equal(state.profile, "high");
    state = stepScreenQuality(state, { loss: 0.12 });
    assert.equal(state.profile, "startup");
    assert.equal(state.reduced, true);
    state = stepScreenQuality(state, {});
    state = stepScreenQuality(state, {});
    assert.equal(state.profile, "startup");
    state = stepScreenQuality(state, {});
    assert.equal(state.profile, "high");
  });
  it("limits sustained congestion, capacity and profile bounds", () => {
    let state = initialScreenQuality();
    for (let i = 0; i < 2; i++) state = stepScreenQuality(state, { rttMs: 300 });
    assert.equal(state.profile, "low");
    assert.equal(state.reduced, true);
    for (let i = 0; i < 10; i++) state = stepScreenQuality(state, { loss: 0.5 });
    assert.equal(state.profile, "low");
    for (let i = 0; i < 10; i++) state = stepScreenQuality(state, { availableBitrate: 1_000_000 });
    assert.equal(state.profile, "low");
  });
  it("reaches full quality in two samples on a link that proves it has room", () => {
    let state = initialScreenQuality();
    for (const availableBitrate of [2_800_000, 3_100_000]) state = stepScreenQuality(state, { availableBitrate });
    assert.equal(state.profile, "high");
  });
  it("shrinks a starved opening and restores it as soon as the climb fits", () => {
    let state = initialScreenQuality();
    // Light steady loss throughout: the estimate has already accounted for it.
    const step = (kbps: number) => (state = stepScreenQuality(state, { availableBitrate: kbps * 1000, loss: 0.03 }));
    step(300);
    assert.equal(step(320).profile, "low");
    assert.equal(state.reduced, false);
    step(700);
    step(1_200);
    assert.equal(step(1_600).profile, "startup");
    step(2_500);
    assert.equal(step(2_900).profile, "high");
  });
  it("remembers loss that arrives once the picture is already smallest", () => {
    let state = initialScreenQuality();
    for (let i = 0; i < 2; i++) state = stepScreenQuality(state, { availableBitrate: 500_000 });
    assert.equal(state.profile, "low");
    assert.equal(state.reduced, false);
    state = stepScreenQuality(state, { availableBitrate: 500_000, loss: 0.15 });
    assert.equal(state.reduced, true);
    for (let i = 0; i < 2; i++) state = stepScreenQuality(state, { availableBitrate: 2_000_000 });
    assert.equal(state.profile, "low");
    assert.equal(stepScreenQuality(state, { availableBitrate: 2_000_000 }).profile, "startup");
  });
  it("stays at full resolution while a climb without an estimate reports itself limited", () => {
    let state = initialScreenQuality();
    for (let i = 0; i < 2; i++) state = stepScreenQuality(state, { bandwidthLimited: true });
    assert.equal(state.profile, "high");
    state = { ...initialScreenQuality(), samples: openingSamples };
    for (let i = 0; i < 3; i++) state = stepScreenQuality(state, { bandwidthLimited: true });
    assert.equal(state.profile, "low");
  });
  it("never holds a recovering viewer below the estimate it must reach", () => {
    // WebRTC lets an estimate run about half past what is being sent.
    const { low, startup } = screenQualityProfiles;
    assert.ok(low.maxBitrate * 1.5 > requiredBitrate.startup);
    assert.ok(startup.maxBitrate * 1.5 > requiredBitrate.high);
  });
  it("links only the sender's remote and selected transport measurements", () => {
    assert.deepEqual(
      screenSenderSample([
        { type: "outbound-rtp", kind: "video", remoteId: "r", transportId: "t" },
        { id: "r", type: "remote-inbound-rtp", fractionLost: 0.02, roundTripTime: 0.1 },
        { id: "t", type: "transport", selectedCandidatePairId: "p" },
        { id: "p", type: "candidate-pair", availableOutgoingBitrate: 3_000_000 }
      ]),
      { loss: 0.02, rttMs: 100, availableBitrate: 3_000_000, bandwidthLimited: false }
    );
    assert.equal(screenSenderSample([{ type: "outbound-rtp", kind: "audio" }]), null);
  });
  it("warns after two bad samples, clears after three healthy samples, and does not invent missing readings", () => {
    let state = { warning: false, bad: 0, healthy: 0 };
    state = stepScreenConnectionWarning(state, { loss: 0.05 });
    assert.equal(state.warning, false);
    state = stepScreenConnectionWarning(state, { rttMs: 300 });
    assert.equal(state.warning, true);
    state = stepScreenConnectionWarning(state, null);
    assert.equal(state.warning, true);
    state = stepScreenConnectionWarning(state, { loss: 0 });
    state = stepScreenConnectionWarning(state, { loss: 0 });
    assert.equal(state.warning, true);
    state = stepScreenConnectionWarning(state, { loss: 0 });
    assert.equal(state.warning, false);
  });
  it("applies isolated profiles and falls back when stats are unavailable", async () => {
    const { sender, track, profiles } = harness();
    sender.getStats = async () => {
      throw new Error("unsupported");
    };
    const controller = new ScreenQualityController(sender, track, () => true);
    await controller.sample(false);
    await controller.sample();
    await controller.sample();
    assert.equal(profiles[0].encodings[0].scaleResolutionDownBy, 1);
    assert.equal(profiles[0].encodings[0].maxFramerate, 15);
    assert.equal(
      (profiles[0] as RTCRtpSendParameters & { degradationPreference: string }).degradationPreference,
      "maintain-resolution"
    );
    assert.equal(profiles[1].encodings[0].scaleResolutionDownBy, 1);
    controller.dispose();
    await controller.sample();
    assert.equal(profiles.length, 2);
  });
  it("does not retry rejected parameters or apply late stats after disposal", async () => {
    const a = harness();
    let attempts = 0;
    a.sender.setParameters = async () => {
      attempts++;
      throw new Error("unsupported");
    };
    const rejected = new ScreenQualityController(a.sender, a.track, () => true);
    await rejected.sample();
    await rejected.sample();
    assert.equal(attempts, 1);
    const b = harness();
    const controller = new ScreenQualityController(b.sender, b.track, () => true);
    await controller.sample(false);
    await controller.sample();
    let resolve!: (report: RTCStatsReport) => void;
    b.sender.getStats = () =>
      new Promise((done) => {
        resolve = done;
      });
    const pending = controller.sample();
    controller.dispose();
    resolve(new Map([["video", { type: "outbound-rtp", kind: "video" }]]) as unknown as RTCStatsReport);
    await pending;
    assert.equal(b.profiles.length, 1);
  });
  it("reuses a viewer generation and releases it on unsubscribe", async () => {
    const a = harness(),
      owner = new ScreenQualityOwner();
    const peer = { connectionState: "connected" } as RTCPeerConnection;
    owner.sync("viewer", peer, a.sender, a.track);
    await new Promise((resolve) => setTimeout(resolve, 0));
    owner.sync("viewer", peer, a.sender, a.track);
    await new Promise((resolve) => setTimeout(resolve, 0));
    assert.equal(a.profiles.length, 1);
    owner.sync("viewer", peer, null, null);
    owner.clear();
  });
  it("fixes one opening bitrate per viewer sender, and gives a recovering link none", () => {
    const viewers = [harness(), harness(), harness()].map((entry, index) => ({
      ...entry,
      id: `viewer-${index}`,
      peer: { connectionState: "connected" } as RTCPeerConnection
    }));
    const owner = new ScreenQualityOwner(() => true);
    const [first, second, third] = viewers;
    owner.sync(first.id, first.peer, first.sender, first.track);
    assert.equal(owner.startHint(first.id, first.peer, false)?.kbps, 1_500);
    owner.sync(second.id, second.peer, second.sender, second.track);
    owner.sync(third.id, third.peer, third.sender, third.track);
    assert.equal(owner.startHint(third.id, third.peer, false)?.kbps, 1_000);
    assert.equal(owner.startHint(first.id, first.peer, true)?.kbps, 1_500);
    assert.equal(owner.startHint(second.id, second.peer, true), null);
    assert.equal(owner.startHint(second.id, second.peer, false), null);
    assert.equal(owner.startHint(second.id, first.peer, false), null);
    assert.equal(owner.startHint("nobody", first.peer, false), null);
    owner.clear();
    // Viewers arriving one by one still open within the one budget.
    const hints = viewers.map((viewer) => {
      owner.sync(viewer.id, viewer.peer, viewer.sender, viewer.track);
      return owner.startHint(viewer.id, viewer.peer, false)?.kbps ?? null;
    });
    assert.deepEqual(hints, [1_500, 1_500, null]);
    owner.clear();
    const other = new ScreenQualityOwner(() => false);
    other.sync(first.id, first.peer, first.sender, first.track);
    assert.equal(other.startHint(first.id, first.peer, false), null);
    other.clear();
  });
  it("divides the opening budget only between viewers who are still opening", async () => {
    const owner = new ScreenQualityOwner(() => true);
    const peer = { connectionState: "connected" } as RTCPeerConnection;
    const join = (id: string, entry = harness()) => {
      owner.sync(id, peer, entry.sender, entry.track);
      return owner.startHint(id, peer, false)?.kbps ?? null;
    };
    const settle = async (id: string) => {
      const controller = (
        owner as unknown as { entries: Map<string, { controller: ScreenQualityController }> }
      ).entries.get(id)!.controller;
      await new Promise((resolve) => setTimeout(resolve, 0));
      for (let i = 0; i < openingSamples; i++) await controller.sample();
      assert.equal(controller.opening, false);
    };
    for (let i = 0; i < 9; i++) {
      assert.equal(join(`settled-${i}`), 1_500);
      await settle(`settled-${i}`);
    }
    // A sender that refuses its parameters stops being watched, and stops counting.
    const refused = harness();
    refused.sender.setParameters = async () => {
      throw new Error("unsupported");
    };
    assert.equal(join("refused", refused), 1_500);
    await new Promise((resolve) => setTimeout(resolve, 0));
    assert.equal(join("late"), 1_500);
    assert.equal(join("later"), 1_500);
    assert.equal(join("last"), null);
    owner.clear();
  });
  it("reduces only the congested viewer and restores quality after sustained healthy measurements", async () => {
    const healthy = harness(),
      constrained = harness();
    let congested = true;
    healthy.sender.getStats = async () =>
      new Map([
        ["v", { id: "v", type: "outbound-rtp", kind: "video", remoteId: "r" }],
        ["r", { id: "r", type: "remote-inbound-rtp", fractionLost: 0, roundTripTime: 0.05 }]
      ]) as unknown as RTCStatsReport;
    constrained.sender.getStats = async () =>
      new Map([
        ["v", { id: "v", type: "outbound-rtp", kind: "video", remoteId: "r" }],
        ["r", { id: "r", type: "remote-inbound-rtp", fractionLost: congested ? 0.2 : 0, roundTripTime: 0.05 }]
      ]) as unknown as RTCStatsReport;
    const a = new ScreenQualityController(healthy.sender, healthy.track, () => true);
    const b = new ScreenQualityController(constrained.sender, constrained.track, () => true);
    for (let i = 0; i < 4; i++) {
      await a.sample();
      await b.sample();
    }
    assert.equal(healthy.profiles.at(-1)!.encodings[0].maxFramerate, 30);
    assert.equal(healthy.profiles.at(-1)!.encodings[0].scaleResolutionDownBy, 1);
    assert.equal(constrained.profiles.at(-1)!.encodings[0].scaleResolutionDownBy, 2);
    congested = false;
    for (let i = 0; i < 6; i++) await b.sample();
    assert.equal(constrained.profiles.at(-1)!.encodings[0].scaleResolutionDownBy, 1);
    assert.equal(constrained.profiles.at(-1)!.encodings[0].maxFramerate, 30);
    a.dispose();
    b.dispose();
  });
  it("exports only allowlisted video measurements", () => {
    const stats = safeScreenStats([
      {
        type: "outbound-rtp",
        kind: "video",
        frameWidth: 1280,
        id: "secret",
        trackIdentifier: "secret",
        sdp: "secret",
        qualityLimitationReason: "bandwidth"
      }
    ]);
    assert.deepEqual(stats, [{ type: "outbound-rtp", frameWidth: 1280, qualityLimitationReason: "bandwidth" }]);
  });
});
