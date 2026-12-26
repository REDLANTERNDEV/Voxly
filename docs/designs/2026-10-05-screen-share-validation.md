# Screen adaptation and interaction validation

The per-viewer controller uses the profiles and thresholds from
[the existing design](2026-07-15-smart-invite-and-adaptive-screen-share.md).
Sender ceilings do not guarantee delivered dimensions. Low resolution alone
never enables the connection warning.

## Measurements on October 5, 2026

A single 60-second headless Brave trial used one moving 1280×720 canvas at
30 FPS, sent concurrently to two independent loopback WebRTC peers. One used
native motion-first adaptation; the other used the production sender controller.
The fixture measured actual video dimensions rather than treating parameter
changes as delivery. Sampling was once per second.

| Path     | First received 720p |
| -------- | ------------------- |
| Native   | 25.247 seconds      |
| Adaptive | 24.246 seconds      |

Both paths initially delivered 180p while Chromium reported bandwidth limitation.
The adaptive path honored the startup and low frame-rate ceilings and ultimately
reached the high profile. This one trial does **not** demonstrate a meaningful
startup improvement or resolve the reported 30-second delay. Browser bandwidth
estimation still controls delivered quality.

The existing authenticated two-browser voice lab passed one join cycle with
8-second recording windows, mute, background playback, suppression, synthetic
screen audio, and native speech comparison. These synthetic fixtures do not
certify the OS capture picker, actual desktop WebViews, or headset behavior.

Deterministic tests cover profile thresholds, healthy recovery, sender isolation,
unsupported statistics/parameters, stale results, cleanup, and warning hysteresis.
Menu browser checks cover all four edges at 1200×800, 680×360, and 360×260,
resizing, long lists, keyboard selection, child-first Escape, outside click,
focus restoration, touch selection, fullscreen portal hosting, and warning hover/focus details. Real-app
notification browser checks cover two authenticated Devices, badge capping,
per-channel clearing, mute/backlog restoration, reload, failed settings writes, and failed history.
Headless Chromium treats separate contexts as focused; the background Device's
blur is explicitly simulated for that check.

## Measurements on December 26, 2026

`screen-in-call-check.mjs` measures what the trial above did not: a share started
five seconds into an audio-only connection, with emulated links, in headless
Chrome 159. The trials last 14 seconds, two to five per link; "sharp" is when 720p arrived
for good. The quantizer is VP8's at two seconds, where 127 is the worst.

| Link             | Before                                   | After ([ADR-0046](../adr/0046-a-share-opens-above-webrtcs-own-guess.md)) |
| ---------------- | ---------------------------------------- | ------------------------------------------------------------------------ |
| 3 Mbps and above | 720p, quantizer about 105, 30 FPS at 4 s | 720p, quantizer 25 to 50, 30 FPS at 2 s                                  |
| 2 Mbps           | 720p, quantizer about 105                | 720p, quantizer about 75; one run in five fell to 360p                   |
| 1 Mbps           | 360p from 4 s                            | 360p from 2 s, choppier for the first 10 s                               |
| 2% loss          | 360p from 4 s, no 720p within 14 s       | 720p at 6.5 to 9.5 s in four runs of five                                |
| 4% loss          | 360p, no 720p                            | 360p, no 720p                                                            |

A later run of three trials per link matched this table, except that one of the
three 3 Mbps trials dropped to 360p at 2 s and had not returned to 720p when the
trial ended.

No voice packets were lost on any link without emulated loss. Both peers share
one page and one emulated link, so the speeds are approximate. This does not
cover TURN, real Wi-Fi, several viewers at once or the desktop WebViews.

## Reproducing the browser checks

Build with `npm run build`. Start the fixture server in a second terminal:

```sh
npm run dev:ux-check -w @voxly/web
```

Then run with an installed Chromium-family executable if Playwright's browser
is unavailable:

```sh
VOXLY_TEST_BROWSER_PATH='/path/to/browser' node apps/web/scripts/desktop-ux/features-check.mjs
VOXLY_TEST_BROWSER_PATH='/path/to/browser' VOXLY_SCREEN_BENCHMARK=1 node apps/web/scripts/desktop-ux/features-check.mjs
VOXLY_TEST_BROWSER_PATH='/path/to/browser' node apps/web/scripts/desktop-ux/screen-in-call-check.mjs
VOXLY_TEST_BROWSER_PATH='/path/to/browser' node apps/web/scripts/desktop-ux/notifications-check.mjs
```

The optional benchmark writes sanitized metrics to
`/private/tmp/voxly-screen-benchmark.json`; no tokens, candidates, or SDP are saved.
The notification check creates and disposes an in-memory installation.

## Remaining acceptance work

The local Docker daemon is unavailable. Direct/TURN comparisons under actual
network impairment therefore remain unverified; use the isolated setup in
[the voice lab](../../scripts/voice-lab/README.md) rather than shaping the host.
Repeat the first-minute comparison with a healthy viewer and a constrained
viewer concurrently, and include a viewer joining an existing share. Validate
actual browser and desktop clients, zoom, safe diagonal hover travel,
and voice continuity under those conditions before claiming the delay resolved.
