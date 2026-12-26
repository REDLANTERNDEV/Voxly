# ADR-0046 — A share opens above WebRTC's own guess

- **Status:** accepted
- **Date:** 2026-12-26
- **Context:** replaces the "no browser-specific starting-bitrate SDP" rule and
  the profile thresholds of
  [the adaptive screen share design](../designs/2026-07-15-smart-invite-and-adaptive-screen-share.md)

## Context

Members watched a share as a blur for its first 10 to 15 seconds. WebRTC opens
every connection near 300 kbps and climbs. In a Call that has carried only
audio, that guess is still in place when somebody starts sharing.

Measured in Chrome 159 with a share started five seconds into an audio-only
connection ([numbers](../designs/2026-10-05-screen-share-validation.md)):

- Clean links kept 720p, but compressed as hard as the encoder allows for four
  seconds, because the opening profile capped the bitrate at 1.4 Mbps.
- With 2% to 4% packet loss the estimate climbed slowly. The controller halved
  the resolution at four seconds, and the smaller profile's 700 kbps ceiling
  then held it there: WebRTC raises its estimate only a little past what is
  being sent, and leaving that profile needed 1.12 Mbps.

Simply ignoring low estimates while the share opened was tried and was worse.
A starved link kept 720p at two to five frames a second.

## Decision

**Tell Chromium where to start.** The sharer adds `x-google-start-bitrate` to
the screen's video section of the viewer's description as it applies it. That is
1.5 Mbps per viewer, within 3 Mbps for all the viewers still opening; one with
too little left gets no hint. The value is
fixed for the life of that sender, because changing it restarts the estimate.

**It never crosses the wire.** The signalled SDP and the shared contract are
unchanged, so clients of any version interoperate. Browsers that do not read
the hint are not given it, and one that rejects the description gets the
original. A sender first negotiated during recovery gets no hint: its
connection has just shown trouble.

**Shrink fast, return fast.** The controller samples every second while a share
opens. A low estimate there still shrinks the picture, so that it moves, but it
does not mark the link as congested. Profile ceilings sit well above what the
next profile requires.

## Alternatives considered

- **A gentler hint.** 800 kbps and 1 Mbps did no better on a 1 Mbps link and
  worse on the rest.
- **`x-google-min-bitrate`.** A floor ignores real congestion, and the
  microphone shares the connection.
- **A warm-up video section in every Call.** It would give an earlier estimate at
  the cost of traffic nobody asked for, on every pair, in every Call.

## Consequences

- A link with room for 720p is sharp in about two seconds.
- On an uplink of about 1 Mbps, and occasionally at 2 or 3 Mbps, the opening
  overshoots, and the estimate takes longer to come back than it would without
  the hint. The picture is small and choppy meanwhile. No voice packets were
  lost in those runs.
- At 2% loss 720p usually takes six to ten seconds. Without the change it never
  arrived within fourteen, and with it one run in eight did not either.
- From about 4% loss 720p may not arrive at all. No hint changes that.
- The hint is a Chromium convention rather than a standard. Without it sharing
  works as before, with a slower start.
