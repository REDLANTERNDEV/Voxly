# ADR-0049 — The desktop draws its own interface

- **Status:** accepted 2026-12-29, after a proof was measured on Windows
- **Date:** 2026-12-28
- **Context:** replaces the "reuse its web interface" half of
  [ADR-0019](0019-desktop-keeps-native-authority-local.md), and reverses the
  native interface rejected in
  [ADR-0044](0044-home-exists-only-while-it-is-needed.md)

## Context

The desktop app shows each Installation's web client in WebView2. Four
complaints about it have one cause, the browser engine: Chromium's own bar
during a screen share, a picker that does not look like Voxly, Edge processes in
Task Manager, and the memory and processor time of a second browser. ADR-0044
trimmed the last one. The other three have no documented setting.

Bundling a browser engine under Voxly's name would answer the bar, the picker
and the process name, and keep the memory.

## Decision

**The desktop app draws its own interface, in Rust with GPUI, in one process.**
No webview shows any part of Voxly. An Installation supplies data, never code.

**One webview exception: a video a member presses play on.** Players such as
YouTube's only run in a browser. The card in chat is drawn natively. Pressing
play opens a system webview for that one video, with no access to Voxly's
session or to native commands, and closing the video ends it.

**Members move only when nothing is missing.** The new app is distributed beside
the current one, under its own identity, until every member and owner screen
exists in it. Until then the current app receives fixes only.

**A mismatch is said out loud.** The interface no longer arrives with the
Installation, so the two can be different versions. The Installation states its
contract version. A desktop app that cannot speak it says which side needs the
update and offers the browser.

Update trust ([ADR-0028](0028-desktop-distribution-keeps-update-trust-bundled.md))
does not change.

## What was measured

A proof signed in to a real Installation and called browsers from Windows 11.
Task Manager was read by eye, with one other member in the call, so the numbers
are rough:

| Situation     | Today's app     | The proof          |
| ------------- | --------------- | ------------------ |
| In a call     | 250 MB, 1 to 2% | 61 MB, 0.3%        |
| While sharing | 400 MB, 1 to 2% | 86 MB, 0.7 to 1.4% |

There was no Edge process, sharing bar or yellow border. The proof had no chat,
so the finished app will need more than this. It became Voxly Preview in
`apps/native`, whose `README.md` has the method and what is still untried.

## Alternatives considered

- **Keep WebView2 and hide the symptoms.** Microsoft documents no way to rename
  its processes, and nothing in it removes the browser's sharing bar.
- **Electron or CEF.** They fix the name and the picker, but still run a browser
  engine per app, so memory stays where it is and the installer grows.
- **A smaller native toolkit such as egui, Slint or iced.** None was found to
  have shipped a large chat-like interface with live video on Windows. Zed has,
  with GPUI and the same media library.
- **A native media helper beside the webview.** It fixes sharing and leaves Edge
  in Task Manager, with two processes to keep in step.

## Consequences

- Every member-facing feature is built twice, once for the web and once for the
  desktop. This is the cost ADR-0044 declined, and it does not go away.
- Wire types and peer rules exist in two languages. `packages/shared` stays the
  source, and examples checked from both sides have to catch a difference.
- An operator's script no longer runs inside the desktop app. The capability
  boundary ADR-0019, ADR-0020, ADR-0022 and ADR-0024 built around it has nothing
  left to contain.
- An interface fix reaches desktop members through a desktop release, not
  through an operator's upgrade.
- The desktop app must hold the session itself, and follow its rotation, which
  the webview's cookie store did for it.
- GPUI is pre-1.0. Its version is pinned exactly and upgraded on purpose.
- Accessibility comes from GPUI's own support, and needs its own testing with
  Narrator rather than inheriting a browser's.
- Turnstile only runs in a browser, so where an operator uses it, the pages it
  guards finish there.
