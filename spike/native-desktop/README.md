# Native desktop proof

A throwaway program that answers one question before the rewrite in
[ADR-0049](../../docs/adr/0049-the-desktop-draws-its-own-interface.md) and
[ADR-0050](../../docs/adr/0050-the-desktop-is-an-ordinary-mesh-peer.md) goes further: can a
native Voxly window hold a real call with browser members, in one process, for less memory
than today's app and no more CPU?

It is not a product. It has no saved sign-in, tray, updates, chat, or Turkish text.

| Folder           | What it holds                                                 |
| ---------------- | ------------------------------------------------------------- |
| `crates/capture` | Finding and recording a screen, window or one program's sound |
| `crates/peer`    | Sign-in, Socket.IO, and the call; `headless` runs it bare     |
| `crates/app`     | The window (`voxly-preview`)                                  |
| `lab/call.mjs`   | A local call with three Chromium members                      |

## Get the Windows program

Every push to the `spike/native-desktop` branch builds it. On GitHub, open **Actions**, then the
newest **Native desktop proof** run, and download `voxly-preview-unsigned` from its page. You have
to be signed in to GitHub. The program is unsigned, so SmartScreen warns before the first start.

To build it on Windows instead, install Visual Studio Build Tools with the C++ workload and a
Windows SDK, then run `cargo build --locked --release -p voxly-spike-app` in this folder.
`rust-toolchain.toml` picks the Rust version.

## Check it on Windows 11

Start `voxly-preview.exe`, enter your Voxly address, and choose **Sign in with your browser**. A
page opens in the browser, where you have to be signed in. Press **Open in desktop**, allow it,
compare the number, and approve. A Link code from **Account & devices** works too, unless the
server uses Turnstile. The program forgets the sign-in when it closes; remove its Device afterwards.

The installed Voxly normally opens that link. While the program waits for it, three minutes at most,
it registers itself for your Windows user, and then removes that again. The installed app's own
registration is not touched. If the program is killed while it waits, start it once more to clean up.

Use three other members in browsers, on other computers if you can.

1. **Voice on speakers, not headphones.** Both sides sound clear, and nobody hears themselves.
2. **Camera and share.** A member's camera appears by itself. Watch a 720p share for a minute.
3. **Share a game.** Choose it in the picker while music plays in another program. The three
   viewers see the game, hear the game, and do not hear the music.
4. **Share a whole screen** with sound. Viewers hear everything except the call itself.
5. **No sharing bar and no yellow border** while sharing.
6. **Task Manager** shows one `voxly-preview` process and no WebView2 or Edge process under it.
7. **Picker.** Windows have names and previews. A minimized window has no preview,
   and shows viewers nothing until you restore it.

**Numbers** shows each connection, and **Copy** copies it as text without names. The log is
`%TEMP%\voxly-preview.log`; it holds no address, Link code, name or message.

## Measure both apps

Use the same computer, call and share for both. For each app, measure four situations:

1. Signed in, no call. Today's app: in the tray. The proof: minimized, because it has no tray.
2. In a call with three others.
3. Watching a 720p share, with the window visible.
4. Sharing the same game to three viewers.

Start each measurement in PowerShell from the repository root, with a new file name each time.
Today's app is `voxly-desktop`; check the name in Task Manager's Details tab.

```powershell
$id = (Get-Process voxly-preview).Id
./apps/desktop/scripts/measure-process-tree.ps1 -RootProcessIds $id -OutputPath proof-call.json
```

The proof passes when its memory is at most half of today's and its CPU is no higher, in all four.

## Results so far

### On Windows 11

One tester with two computers, a real Installation, December 2026. Read from Task Manager by eye,
as a share of the whole processor, with one other member in the call. These are rough.

| Situation     | Today's app     | This proof         |
| ------------- | --------------- | ------------------ |
| In a call     | 250 MB, 1 to 2% | 61 MB, 0.3%        |
| While sharing | 400 MB, 1 to 2% | 86 MB, 0.7 to 1.4% |

- Browser sign-in, clear voice both ways, and a shared browser window with its sound work.
- No Edge process, sharing bar or yellow border.
- A sound from another program did not reach the viewer.
- A word came back three times when the other computer's speakers stood in the same room as the
  tester's microphone, and only in that direction. In a simulation of that loop the word came back
  too. Without the loop it was sent once. Still to be confirmed by separating the two.
- Shared games (s&box, Counter-Strike 2) arrived; s&box was checked for picture and sound.
- Not tried yet: several viewers at once, two rooms with speakers.

### On a Mac

On an Apple M4, not Windows, with test devices and a synthetic 1080p source. These show that it
works. They say nothing about the comparison with today's app.

| Situation                | CPU, % of one core | Memory |
| ------------------------ | ------------------ | ------ |
| Signed in, no call       | 1                  | 98 MB  |
| Call with three browsers | 15                 | 106 MB |
| Watching a share         | 16                 | 130 MB |
| Sharing to three viewers | 110                | 257 MB |

Measured with the `lab` build. The window was covered, and GPUI does not draw a covered window, so drawing is not in
them. The share reached all three browsers at 720p and 30 frames per second in VP8. It was
encoded in software, once for each viewer.

## Test on this side

```bash
npm run build -w @voxly/server && npm run build -w @voxly/web
cd spike/native-desktop
cargo test -p voxly-spike-peer
cargo build --release -p voxly-spike-peer
node lab/call.mjs
```

Set `CHROMIUM` to a Chromium executable if Playwright's own is not installed. The header of
`lab/call.mjs` explains how to drive the real window instead.

## What it taught us

- GPUI 0.3.0 needs Rust 1.100 or later, and follows the latest release. The product's pin has to
  move with it.
- The library offers to receive H.264 variants it cannot decode, then refuses its own offer. The
  peer limits itself to codecs it can both send and receive.
- The server refuses a whole watch request over one member who has not returned yet, so the peer
  asks only for members who are back.

## Known gaps

- After a long outage the program keeps trying to come back. The browser's 12-second and
  10-minute limits are not here.
- Relay credentials are renewed for new connections and restarts. A call already running through
  the relay is not moved to the new ones.
- An owner's mute and deafen work, but the window does not show them.
- The offer rules are a second copy of those in `packages/shared`. The shared examples that
  ADR-0049 asks for come with the real app.
- Screen quality is fixed at the `high` profile. It does not step down for a slow viewer.
- A microphone or speaker changed during a call is not followed.
- Voxly's own noise suppressor is not here, only WebRTC's.
- The text fields only take typing, pasting and Backspace.
- While s&box is shared, viewers see the mouse pointer and the player does not, whether the window
  or the whole screen is shared. Today's app does the same. Counter-Strike 2, on the same engine, is fine in both apps and both ways. The suspect is
  Windows Graphics Capture, which is not proven. Whole screens now use Desktop Duplication to find
  out, and fall back when it is not available. Windows are still captured the old way.
- On Windows, several viewers at once have not been tried.
