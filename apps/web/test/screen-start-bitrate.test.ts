import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  applyRemoteDescription,
  readsStartBitrateHint,
  screenStartBitrateKbps,
  withScreenStartBitrate
} from "../src/lib/screenStartBitrate.js";

const section = (mid: string, kind: string, lines: string[]) =>
  [`m=${kind} 9 UDP/TLS/RTP/SAVPF 96 97 102`, `a=mid:${mid}`, ...lines].join("\r\n") + "\r\n";
const video = [
  "a=rtpmap:96 VP8/90000",
  "a=rtpmap:97 rtx/90000",
  "a=fmtp:97 apt=96",
  "a=rtpmap:102 H264/90000",
  "a=fmtp:102 packetization-mode=1"
];
const head = "v=0\r\ns=-\r\n";
const audio = section("0", "audio", ["a=rtpmap:111 opus/48000/2", "a=fmtp:111 useinbandfec=1"]);
const camera = section("1", "video", video);
const screen = section("2", "video", video);
const sdp = head + audio + camera + screen;

describe("screen start bitrate", () => {
  it("hints every video codec of the screen section alone", () => {
    const hinted = withScreenStartBitrate(sdp, "2", 1500);
    assert.ok(hinted.startsWith(head + audio + camera));
    const changed = hinted.slice((head + audio + camera).length);
    assert.match(changed, /a=rtpmap:96 VP8\/90000\r\na=fmtp:96 x-google-start-bitrate=1500\r\n/);
    assert.match(changed, /a=fmtp:102 packetization-mode=1;x-google-start-bitrate=1500\r\n/);
    assert.match(changed, /a=fmtp:97 apt=96\r\n/);
    assert.equal(hinted.match(/x-google-start-bitrate/g)?.length, 2);
  });
  it("leaves a description alone when the section is unknown or not video", () => {
    assert.equal(withScreenStartBitrate(sdp, null, 1500), sdp);
    assert.equal(withScreenStartBitrate(sdp, "9", 1500), sdp);
    assert.equal(withScreenStartBitrate(sdp, "0", 1500), sdp);
  });
  it("shares one opening budget between viewers", () => {
    assert.deepEqual(
      [0, 1, 2, 3, 6].map((viewers) => screenStartBitrateKbps(viewers)),
      [1500, 1500, 1500, 1000, 500]
    );
    assert.equal(screenStartBitrateKbps(3, 2500), 500);
    assert.equal(screenStartBitrateKbps(3, 3000), null);
  });
  it("hints only engines that read it", () => {
    assert.equal(readsStartBitrateHint("Mozilla/5.0 AppleWebKit/537.36 Chrome/159.0.0.0 Safari/537.36"), true);
    assert.equal(readsStartBitrateHint("Mozilla/5.0 Gecko/20100101 Firefox/140.0"), false);
    assert.equal(readsStartBitrateHint("Mozilla/5.0 AppleWebKit/605.1.15 Version/18.0 Safari/605.1.15"), false);
  });
  it("applies the signalled description when the browser rejects the hint, and only then", async () => {
    const sender = {} as RTCRtpSender;
    const applied: string[] = [];
    const peer = {
      signalingState: "have-local-offer" as RTCSignalingState,
      getTransceivers: () => [{ sender, mid: "2" }] as RTCRtpTransceiver[],
      setRemoteDescription: async (description: RTCSessionDescriptionInit) => {
        applied.push(description.sdp!);
        if (description.sdp!.includes("x-google")) throw new Error("unsupported");
      }
    };
    await applyRemoteDescription(peer, { type: "answer", sdp }, null);
    assert.deepEqual(applied, [sdp]);
    await applyRemoteDescription(peer, { type: "answer", sdp }, { sender, kbps: 1500 });
    assert.equal(applied.length, 3);
    assert.equal(applied[2], sdp);
    peer.setRemoteDescription = async () => {
      peer.signalingState = "closed";
      applied.push("closed");
      throw new Error("closed");
    };
    await assert.rejects(applyRemoteDescription(peer, { type: "answer", sdp }, { sender, kbps: 1500 }));
    assert.equal(applied.filter((entry) => entry === "closed").length, 1);
  });
});
