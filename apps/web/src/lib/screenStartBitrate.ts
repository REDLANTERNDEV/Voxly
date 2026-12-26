const nativeStartKbps = 300;
/** Total a sharer may open with at one time. */
const startBudgetKbps = 3_000;
const startPerViewerKbps = 1_500;
const videoCodec = /^a=rtpmap:(\d+) (?:VP8|VP9|H264|H265|AV1)\//i;

/**
 * Several viewers share one uplink, so they share one opening budget too.
 * `openingKbps` is what viewers who are still opening were already given; with
 * too little left to beat WebRTC's own start, there is no hint.
 */
export function screenStartBitrateKbps(viewers: number, openingKbps = 0) {
  const kbps = Math.min(
    startPerViewerKbps,
    Math.floor(startBudgetKbps / Math.max(1, viewers)),
    startBudgetKbps - openingKbps
  );
  return kbps > nativeStartKbps ? kbps : null;
}

/** Only Chromium reads the hint. Other engines keep their own ramp. */
export function readsStartBitrateHint(userAgent: string) {
  return /\b(?:Chrome|Chromium)\/\d/.test(userAgent);
}

/**
 * Ask this browser's own sender to open the screen's section at `kbps`.
 *
 * For the description about to be applied locally, never for one being
 * signalled: the hint is about what this side sends. A description without the
 * section, or without a codec the hint applies to, comes back unchanged.
 */
export function withScreenStartBitrate(sdp: string, mid: string | null, kbps: number) {
  if (mid === null) return sdp;
  const sections = sdp.split(/(?=^m=)/m);
  return sections
    .map((section) => {
      const lines = section.split("\r\n");
      if (!lines[0].startsWith("m=video ") || !lines.includes(`a=mid:${mid}`)) return section;
      const hint = `x-google-start-bitrate=${kbps}`;
      const codecs = lines.flatMap((line) => videoCodec.exec(line)?.[1] ?? []);
      const described = new Set(codecs.filter((type) => lines.some((line) => line.startsWith(`a=fmtp:${type} `))));
      return lines
        .flatMap((line) => {
          const type = videoCodec.exec(line)?.[1];
          // VP8 has no parameters of its own, so it has no line to extend.
          if (type && !described.has(type)) return [line, `a=fmtp:${type} ${hint}`];
          const parameters = /^a=fmtp:(\d+) /.exec(line)?.[1];
          return parameters && described.has(parameters) ? [`${line};${hint}`] : [line];
        })
        .join("\r\n");
    })
    .join("");
}

type RemotePeer = Pick<RTCPeerConnection, "getTransceivers" | "setRemoteDescription" | "signalingState">;

/**
 * Apply what a viewer signalled, with the opening hint for the screen this side
 * sends them. The hint is an optimization, so a browser that rejects the edited
 * description still gets the one that was signalled.
 */
export async function applyRemoteDescription(
  peer: RemotePeer,
  description: { type: "offer" | "answer"; sdp: string },
  hint: { sender: RTCRtpSender; kbps: number } | null
) {
  if (hint) {
    const mid = peer.getTransceivers().find((transceiver) => transceiver.sender === hint.sender)?.mid ?? null;
    const sdp = withScreenStartBitrate(description.sdp, mid, hint.kbps);
    if (sdp !== description.sdp) {
      const signalingState = peer.signalingState;
      try {
        await peer.setRemoteDescription({ type: description.type, sdp });
        return;
      } catch (error) {
        // Closed, replaced or already moved on: not something the hint caused.
        if (peer.signalingState !== signalingState || signalingState === "closed") throw error;
      }
    }
  }
  await peer.setRemoteDescription(description);
}
