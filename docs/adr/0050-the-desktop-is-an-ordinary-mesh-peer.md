# ADR-0050 — The native desktop is an ordinary mesh peer

- **Status:** accepted 2026-12-29, with
  [ADR-0049](0049-the-desktop-draws-its-own-interface.md)
- **Date:** 2026-12-28
- **Context:** applies the peer-to-peer rule of
  [ADR-0001](0001-music-bot-is-a-mesh-peer.md) to a desktop app without a browser

## Context

A desktop app without a browser engine has to bring its own WebRTC, microphone
processing, screen capture and playback. It joins calls whose other members are
browsers, and they must not need to know.

Capturing a game is also where a voice app can harm its member: anti-cheat
software watches for programs that reach into a game.

## Decision

**The desktop follows the browser's rules, not rules of its own.** It joins with
the same atomic join, offers and yields by the same comparison of ids, restarts
ICE before it rebuilds, and sends a picture only to those who asked for it. The
server learns nothing new, and no media passes through it.

**Google's `libwebrtc`, through LiveKit's published crate.** It is the code the
browsers in the same call are running. Only the WebRTC binding is used: there is
no LiveKit server or account.

**Capture uses only what Windows offers for capture.** Windows Graphics Capture
for a window, Desktop Duplication or the same for a whole screen, and WASAPI
process loopback for one program's sound. **Nothing is ever loaded into another
program, and no program's memory is read.** That rules out an in-game overlay.

**Voxly's own sound is never part of a share.** A share carries the chosen
program's sound, or everything except Voxly.

## Alternatives considered

- **`webrtc-rs`, or werift as the Music bot uses.** Both leave out echo
  cancellation, jitter handling and congestion control tuned against browsers.
- **Sending through a server that forwards one copy.** It would lower the
  sharer's processor use, and break the property that an operator's server never
  holds a conversation.
- **Hooking the game's graphics calls,** as recording programs can. It captures
  exclusive fullscreen best, and is what anti-cheat software looks for.

## Consequences

- Each viewer of a share has their own encoder. The browser pays the same, but
  has hardware encoders this library does not bring on Windows. Measured on
  Windows 11 with one viewer, software encoding was affordable: 86 MB and 0.7 to
  1.4% of the processor, against 400 MB and 1 to 2% for today's app. Three
  viewers were measured only on an Apple M4, where they took 110% of one core.
  If several viewers cost too much on Windows, a hardware encoder has to be
  added.
- Windows 10 draws a yellow border around a captured window that an app cannot
  remove.
- One program's sound needs Windows 10 version 2004. Microsoft documents a later
  build, and OBS uses it from 2004.
- An exclusive fullscreen game may show black in a window capture. Sharing the
  whole screen is the answer offered.
- The prebuilt library is downloaded while building. A release build has to pin
  and check what it downloaded.
