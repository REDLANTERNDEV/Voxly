# ADR-0044 — Home exists only while it is needed

- **Status:** accepted; the rejected native interface superseded by
  [ADR-0049](0049-the-desktop-draws-its-own-interface.md) in Voxly Preview
- **Date:** 2026-12-21
- **Context:** amends the "local chooser remains available" rule of
  [ADR-0019](0019-desktop-keeps-native-authority-local.md), and the "no
  heartbeat" and "never trigger a native action" rules of
  [ADR-0022](0022-desktop-call-reports-grant-no-actions.md)

## Context

Home and each Installation have their own WebView2 data folder, because
ADR-0019 isolates Installations from each other and from the local shell.
WebView2 runs a separate set of browser processes for every data folder in use.
Opening an Installation only hid Home, so a second browser engine kept running
behind a window nobody was looking at, in calls and in games alike.

Nothing told WebView2 that a window hidden in the tray could use less memory,
either. Nor that it was hidden at all: hiding or minimizing a window doesn't
reach the webview inside it, so the page went on being drawn in the tray.

## Decision

**Home exists while it is visible, or while no Installation is ready.** Once an
Installation shows itself, or the member closes Home while one is open, Home's
window is destroyed and its browser processes end with it. Answering a shortcut
confirmation returns to the Installation, and releases Home if it came back
only to ask; a Home the member had open stays. The tray, a shortcut
confirmation, an update review, a `voxly://` link, or Quit builds it again.
Bringing the Installation forward from the tray or a notification leaves a Home
the member still has open.

An Installation whose page never reported ready does not count as open:
launching it again replaces its window, and Home stays.

**A request to Home is held by native code until Home takes it.** An event sent
to a page that is still loading is lost, so events only say that something is
waiting. Each request is taken once, and never by a Home that is closing. A
Quit or update review the member closes Home on is dropped, not kept for later.

**A hidden Installation stops drawing, in a call too.** Once its page has
reported ready, Voxly sets WebView2's `IsVisible` to follow the window: off in
the tray or minimized, on again when it is shown. This reads only the native
window, so it asks the page nothing. A watched screen share stays subscribed,
because its audio and picture share one subscription and the member may still be
listening.

**A hidden Installation outside a call asks WebView2 for its low memory
target.** Hidden means in the tray or minimized. The target returns to normal
when the window is seen again, and in any call. A page that does not report its
call state counts as being in one.

This narrows ADR-0022 in one place. Native code asks for a call report every 15
seconds while the window is hidden, and the answer may set that same window's
memory target. It may do nothing else. Native code still asks and the page only
answers, so there is no page-side heartbeat, and no answer is kept. A page that
lies about its call changes only its own memory use.

**Quit always works.** If Home cannot be rebuilt to ask, an explicit Quit exits
without asking.

## Alternatives considered

- **A native interface instead of WebView2.** It would remove the browser
  engine, but it means a second implementation of chat, voice, video and screen
  sharing, and it gives up the one shared interface ADR-0019 chose.
- **One data folder for Home and every Installation.** They could share browser
  processes, at the cost of the isolation ADR-0019 put first, and members would
  be signed out by the move.
- **`TrySuspend` for the hidden Installation.** It pauses scripts, so messages
  and notifications would stop arriving.
- **The low memory target during a hidden call.** Windows may move the page's
  memory to disk, which risks gaps in the audio.

## Consequences

- A page that isn't drawn counts as hidden, and its timers can slow to one a
  second. Microphone sampling therefore keeps time in a worker. An Installation
  whose server has not been updated to that web client works, but while the
  window is hidden its speaking ring can lag, and if its noise suppressor could
  not load, the fallback gate can open late and clip the start of speech.
- A window that is only covered, by a game for example, is not hidden and is
  still drawn.
- Home opens with a short delay when an Installation is already open.
- Text typed into Home and not submitted is gone once Home closes.
- The low memory target is best effort. The first moment after the window
  returns can be slower.
- The call check runs every 15 seconds while the window is hidden, so a call
  that starts by itself can spend that long on the low target.
- The saving has to be measured on Windows, over the whole process tree. No
  figure is claimed until it is in the
  [acceptance record](../desktop-windows-acceptance.md).
