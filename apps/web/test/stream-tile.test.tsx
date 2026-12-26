import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { renderToStaticMarkup } from "react-dom/server";
import { StreamTile } from "../src/features/voice/StreamTile.js";
import type { StageSource } from "../src/features/voice/VoicePresentation.js";
import { translate } from "../src/lib/i18n.js";

const stream = { id: "screen", getAudioTracks: () => [] } as unknown as MediaStream;

function render(source: Partial<StageSource>, props: Partial<Parameters<typeof StreamTile>[0]> = {}) {
  return renderToStaticMarkup(
    <StreamTile
      source={{
        key: "publisher:screen",
        kind: "screen",
        ownerId: "publisher",
        ownerName: "Alex",
        ownerIsLocal: false,
        connectionWarning: false,
        height: 720,
        stream,
        target: { publisherUserId: "publisher", kind: "screen" },
        connectionStatus: "ready",
        ...source
      }}
      selected
      watched
      enlarged={false}
      fullscreen={false}
      disabled={false}
      retryDisabled={false}
      media={undefined}
      moderation={undefined}
      buttonRef={null}
      onActivate={() => {}}
      onUnwatch={() => {}}
      onVolume={() => {}}
      onToggleFullscreen={() => {}}
      t={(key, values) => translate("en", key, values)}
      {...props}
    />
  );
}

describe("stream tile", () => {
  it("shows an unwatched stream as a Watch action with no picture and no claimed quality", () => {
    const html = render({ stream: null }, { selected: false, watched: false });
    assert.match(html, /Watch stream — Alex/);
    assert.match(html, />LIVE</);
    assert.doesNotMatch(html, /<video|<canvas|720p|Fullscreen|Stream options/);
  });

  it("keeps the same caption, badges, and menu when it is enlarged, and adds the viewing controls", () => {
    const small = render({});
    const large = render({}, { enlarged: true, volume: 100 });
    for (const html of [small, large]) {
      assert.match(html, /<strong>Alex<\/strong>/);
      assert.match(html, /Stream quality: 720p/);
      assert.match(html, />LIVE</);
      assert.match(html, /Stream options — Alex/);
    }
    assert.doesNotMatch(small, /Fullscreen|Stream volume/);
    assert.match(large, /Fullscreen/);
    assert.match(large, /Stream volume/);
  });

  it("offers no fullscreen control where the browser has none to give", () => {
    const html = render({}, { enlarged: true, onToggleFullscreen: undefined });
    assert.doesNotMatch(html, /Fullscreen/);
    assert.match(html, /Stream options/);
  });

  it("offers Retry as its own button, so a failed stream can still be shrunk", () => {
    const html = render({ connectionStatus: "failed" }, { enlarged: true, onRetry: () => {} });
    assert.match(html, /<button class="stream-tile-notice is-action"[^>]*>Connection failed/);
    assert.match(html, /<button class="voice-stream-watch"[^>]*aria-label="Remove Alex from stage"/);
    assert.doesNotMatch(html, /720p/);
  });

  it("fits Retry in a small tile, and says there what it does by name", () => {
    const failed = { connectionStatus: "failed", connectionWarning: true } as const;
    const small = render(failed, { onRetry: () => {} });
    assert.match(small, /<button class="stream-tile-notice is-action"[^>]*aria-label="Connection failed[^>]*>Retry</);
    assert.doesNotMatch(small, /screen-connection-warning/, "a failed stream is not merely slow");
    assert.match(render({ connectionWarning: true }), /screen-connection-warning/);
  });

  it("shows a neutral tile for your own share from another Device", () => {
    const html = render({ ownerIsLocal: true, stream: null, height: undefined }, { watched: false });
    assert.match(html, /stream-unwatched-background/);
    assert.doesNotMatch(html, /Connecting|<video|Watch stream/);
  });

  it("carries the call's controls between the name and its own, in the window and in fullscreen", () => {
    assert.doesNotMatch(render({}, { enlarged: true }), /call-bar/);
    for (const fullscreen of [false, true]) {
      const html = render({}, { enlarged: true, fullscreen, callBar: <div className="call-bar-controls" /> });
      assert.match(html, /voice-tile-caption[\s\S]*call-bar-controls[\s\S]*stream-tile-controls/);
    }
  });
});
