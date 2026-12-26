export type ScreenQualityProfile = "low" | "startup" | "high";
/**
 * Ceilings sit well above what each profile needs. WebRTC raises its estimate
 * only a little past what is really being sent, so a ceiling near the next
 * profile's requirement would hold a recovering viewer down for good.
 */
export const screenQualityProfiles = {
  low: { scaleResolutionDownBy: 2, maxFramerate: 15, maxBitrate: 1_500_000 },
  startup: { scaleResolutionDownBy: 1, maxFramerate: 15, maxBitrate: 3_000_000 },
  high: { scaleResolutionDownBy: 1, maxFramerate: 30, maxBitrate: 3_000_000 }
} as const;
/** The estimate at which a profile looks good rather than merely fits. */
export const requiredBitrate = { low: 0, startup: 1_120_000, high: 2_400_000 } as const;
/** WebRTC's own estimate is still climbing for about this many opening samples. */
export const openingSamples = 10;
export interface ScreenQualitySample {
  loss?: number;
  rttMs?: number;
  availableBitrate?: number;
  bandwidthLimited?: boolean;
}
export interface ScreenQualityState {
  profile: ScreenQualityProfile;
  samples: number;
  congestion: number;
  healthy: number;
  bandwidth: number;
  reduced: boolean;
}
export function initialScreenQuality(): ScreenQualityState {
  return { profile: "startup", samples: 0, congestion: 0, healthy: 0, bandwidth: 0, reduced: false };
}
const levels: ScreenQualityProfile[] = ["low", "startup", "high"];
/**
 * `reduced` marks a viewer whose link has shown congestion, and makes the way
 * back slower. A low estimate while the share opens is only the climb from
 * WebRTC's ~300 kbps start: the picture shrinks so it can move at all, but the
 * viewer is not marked, and full resolution returns as soon as it fits.
 */
export function stepScreenQuality(state: ScreenQualityState, sample: ScreenQualitySample): ScreenQualityState {
  const opening = state.samples < openingSamples && !state.reduced;
  const next = { ...state, samples: state.samples + 1, bandwidth: sample.bandwidthLimited ? state.bandwidth + 1 : 0 };
  const index = levels.indexOf(state.profile);
  const loss = sample.loss ?? 0;
  const rttMs = sample.rttMs ?? 0;
  const estimate = sample.availableBitrate;
  const hard = loss >= 0.12 || rttMs >= 500;
  const troubled = hard || loss >= 0.05 || rttMs >= 300;
  const short =
    estimate === undefined
      ? // Without an estimate this is the only hint, and every opening shows it.
        !opening && next.bandwidth >= 2
      : estimate < requiredBitrate[state.profile];
  const congested = troubled || short;
  const roomAbove = index < 2 && (estimate === undefined || estimate >= requiredBitrate[levels[index + 1]]);
  // The estimate already accounts for loss, so steady light loss with proven
  // room is no reason to stay small. Without one, ask for a cleaner link.
  const recovered = estimate === undefined ? loss <= 0.02 && rttMs <= 200 : rttMs <= 200;
  next.congestion = congested ? state.congestion + 1 : 0;
  next.healthy = !congested && roomAbove && (!state.reduced || recovered) ? state.healthy + 1 : 0;
  const sustained = hard || next.congestion >= 2;
  // Loss or delay marks the link even at the smallest picture, where there is
  // nothing left to reduce.
  if (sustained && troubled) next.reduced = true;
  if (sustained && index > 0) {
    next.profile = levels[index - 1];
    next.reduced ||= !opening;
  } else if (next.healthy >= (state.reduced ? 3 : 2)) next.profile = levels[index + 1];
  if (next.profile !== state.profile) {
    next.congestion = 0;
    next.healthy = 0;
    next.bandwidth = 0;
  }
  return next;
}

/** Report is scoped by RTCRtpSender.getStats(), then linked by remoteId/transportId. */
export function screenSenderSample(report: readonly Record<string, unknown>[]): ScreenQualitySample | null {
  const outbound = report.find(
    (entry) => entry.type === "outbound-rtp" && (entry.kind === "video" || entry.mediaType === "video")
  );
  if (!outbound) return null;
  const remote = report.find((entry) => entry.id === outbound.remoteId && entry.type === "remote-inbound-rtp");
  const transport = report.find((entry) => entry.id === outbound.transportId && entry.type === "transport");
  const pair = report.find(
    (entry) =>
      entry.type === "candidate-pair" &&
      (entry.id === transport?.selectedCandidatePairId ||
        entry.selected === true ||
        (entry.nominated === true && entry.state === "succeeded"))
  );
  const number = (value: unknown) =>
    typeof value === "number" && Number.isFinite(value) && value >= 0 ? value : undefined;
  const rtt = number(remote?.roundTripTime) ?? number(pair?.currentRoundTripTime);
  return {
    loss: number(remote?.fractionLost),
    rttMs: rtt === undefined ? undefined : rtt * 1000,
    availableBitrate: number(pair?.availableOutgoingBitrate),
    bandwidthLimited: outbound.qualityLimitationReason === "bandwidth"
  };
}
export interface ScreenConnectionWarningState {
  warning: boolean;
  bad: number;
  healthy: number;
}
export function stepScreenConnectionWarning(
  state: ScreenConnectionWarningState,
  sample: Pick<ScreenQualitySample, "loss" | "rttMs"> | null
): ScreenConnectionWarningState {
  if (!sample || (sample.loss === undefined && sample.rttMs === undefined)) return { ...state, bad: 0, healthy: 0 };
  const bad = (sample.loss ?? 0) >= 0.05 || (sample.rttMs ?? 0) >= 300;
  const next = { warning: state.warning, bad: bad ? state.bad + 1 : 0, healthy: bad ? 0 : state.healthy + 1 };
  if (next.bad >= 2) next.warning = true;
  if (next.healthy >= 3) next.warning = false;
  return next;
}
