import {
  initialScreenQuality,
  openingSamples,
  screenQualityProfiles,
  screenSenderSample,
  stepScreenQuality
} from "./screenQuality.js";
import { readsStartBitrateHint, screenStartBitrateKbps } from "./screenStartBitrate.js";
import { safeScreenStats, voiceDiagnostics } from "./voiceDiagnostics.js";

/** One sender generation; at most one async measurement/parameter write is in flight. */
export class ScreenQualityController {
  private state = initialScreenQuality();
  private disposed = false;
  private busy = false;
  private configured = false;
  private timer: ReturnType<typeof setTimeout> | undefined;
  constructor(
    private readonly sender: RTCRtpSender,
    private readonly track: MediaStreamTrack,
    private readonly current: () => boolean,
    private readonly peer?: RTCPeerConnection
  ) {}
  get opening() {
    return !this.disposed && this.state.samples < openingSamples;
  }
  private live() {
    return !this.disposed && this.current() && this.sender.track === this.track && this.track.readyState === "live";
  }
  start() {
    if (this.timer || this.disposed) return;
    void this.sample(false);
    this.schedule();
    this.track.addEventListener("ended", this.end);
  }
  /** The opening seconds are when a viewer is waiting, so look twice as often. */
  private schedule() {
    this.timer = setTimeout(
      () => {
        void this.sample(true);
        if (!this.disposed) this.schedule();
      },
      this.opening ? 1_000 : 2_000
    );
  }
  private end = () => this.dispose();
  dispose() {
    this.disposed = true;
    clearTimeout(this.timer);
    this.timer = undefined;
    this.track.removeEventListener("ended", this.end);
  }
  private async apply() {
    if (!this.live()) return false;
    const parameters = this.sender.getParameters() as RTCRtpSendParameters & {
      degradationPreference?: "maintain-resolution";
    };
    // Some browsers expose no encodings until negotiation; retry at the next sample.
    if (!parameters.encodings?.length) return false;
    parameters.degradationPreference = "maintain-resolution";
    for (const encoding of parameters.encodings) Object.assign(encoding, screenQualityProfiles[this.state.profile]);
    await this.sender.setParameters(parameters);
    return this.live();
  }
  async sample(advance = true) {
    if (this.busy || !this.live()) return;
    this.busy = true;
    try {
      if (!this.configured) {
        this.configured = await this.apply();
        if (!this.configured || !this.live()) return;
      }
      if (!advance) return;
      let report: Record<string, unknown>[] | null = null;
      try {
        report = [];
        (await this.sender.getStats()).forEach((entry) => report!.push(entry as Record<string, unknown>));
      } catch {
        report = null;
      }
      if (!this.live()) return;
      // No outbound media yet is not evidence of a healthy connection.
      const sample = report === null ? {} : screenSenderSample(report);
      if (report)
        voiceDiagnostics.record(
          "screen",
          {
            direction: "send",
            profile: this.state.profile,
            capture: {
              width: this.track.getSettings().width,
              height: this.track.getSettings().height,
              frameRate: this.track.getSettings().frameRate
            },
            video: safeScreenStats(report),
            sample
          },
          this.peer
        );
      if (sample === null) return;
      const next = stepScreenQuality(this.state, sample);
      const changed = next.profile !== this.state.profile;
      this.state = next;
      if (changed) await this.apply();
    } catch {
      this.dispose(); /* A rejected parameter set falls back to browser-native adaptation. */
    } finally {
      this.busy = false;
    }
  }
}

interface ScreenSenderEntry {
  peer: RTCPeerConnection;
  sender: RTCRtpSender;
  track: MediaStreamTrack;
  controller: ScreenQualityController;
  /** Undecided until the first negotiation, then fixed for this sender. */
  startKbps?: number | null;
}

/** Repeated track synchronization retains startup/recovery state for a viewer. */
export class ScreenQualityOwner {
  private entries = new Map<string, ScreenSenderEntry>();
  constructor(private readonly hinted = () => readsStartBitrateHint(navigator.userAgent)) {}
  sync(userId: string, peer: RTCPeerConnection, sender: RTCRtpSender | null, track: MediaStreamTrack | null) {
    const previous = this.entries.get(userId);
    if (previous?.peer === peer && previous.sender === sender && previous.track === track) return;
    previous?.controller.dispose();
    this.entries.delete(userId);
    if (!sender || !track) return;
    const entry: ScreenSenderEntry = {
      peer,
      sender,
      track,
      controller: null as unknown as ScreenQualityController
    };
    entry.controller = new ScreenQualityController(
      sender,
      track,
      () => this.entries.get(userId) === entry && peer.connectionState !== "closed",
      peer
    );
    this.entries.set(userId, entry);
    entry.controller.start();
  }
  /**
   * The opening bitrate for one viewer's sender. Chromium restarts its estimate
   * when the value changes, so a share already running keeps the one it began
   * with however many viewers come and go. A sender first negotiated while its
   * link is being recovered gets none.
   */
  startHint(userId: string, peer: RTCPeerConnection, recovering: boolean) {
    const entry = this.entries.get(userId);
    if (!entry || entry.peer !== peer) return null;
    if (entry.startKbps === undefined) {
      const opening = [...this.entries.values()].filter((other) => other.controller.opening);
      const givenKbps = opening.reduce((sum, other) => sum + (other.startKbps ?? 0), 0);
      entry.startKbps = recovering || !this.hinted() ? null : screenStartBitrateKbps(opening.length, givenKbps);
    }
    return entry.startKbps === null ? null : { sender: entry.sender, kbps: entry.startKbps };
  }
  release(userId: string) {
    this.entries.get(userId)?.controller.dispose();
    this.entries.delete(userId);
  }
  clear() {
    for (const userId of this.entries.keys()) this.release(userId);
  }
}
