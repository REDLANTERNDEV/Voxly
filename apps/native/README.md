# Voxly Preview

The next desktop app, which draws its own interface instead of showing the web client
([ADR-0049](../../docs/adr/0049-the-desktop-draws-its-own-interface.md),
[ADR-0050](../../docs/adr/0050-the-desktop-is-an-ordinary-mesh-peer.md)). It is built one issue at
a time after [the design](../../docs/designs/2026-12-29-native-desktop.md), and lives beside today's
Voxly under its own name until nothing is missing from it.

So far it remembers addresses, keeps a member signed in on Windows, shows their Servers and
channels with who is in voice and who else is a member, with their Status and Profile cards, and
holds a call with its sound settings and cues, in English and Turkish and in both themes. It has an icon beside the clock, runs
once, opens `voxly:` links, and has an installer and signed updates. It has no chat. Errors
of a share are still in English only.
[AGENTS.md](AGENTS.md) has the rules for changing it and the commands that check it.

## Get the Windows program

Every push to the `native-desktop` branch that changes it builds it. On GitHub, open **Actions**,
then the newest **Voxly Preview for Windows** run, and download `voxly-preview-installer-unsigned`
from its page, or `voxly-preview-unsigned` for the program without an installer. You have to be
signed in to GitHub. Neither has a Windows certificate, so SmartScreen warns before the first start.
Neither has a channel, so they never ask for updates.
[Desktop releases](../../docs/desktop-releases.md#voxly-preview-releases) says how a version that
does is made.

The installer puts Preview into Program Files for everyone who uses the computer, and changes nothing
in an installed Voxly. Removing it under **Settings → Apps** removes the program, its Start menu entry
and, for whoever is signed in to Windows, its entries for links and notifications. Everyone's
sign-ins, addresses and settings stay, in the folder `app.voxly.preview` in their `%APPDATA%` and
in the one in their `%LOCALAPPDATA%`. So does the log, `%TEMP%\voxly-preview.log`. The uninstaller
says so before it starts. Delete them yourself if you want them gone.

To build it on Windows instead, install Visual Studio Build Tools with the C++ workload and a
Windows SDK, then run `cargo build --locked --release -p voxly-app` in this folder.
`rust-toolchain.toml` picks the Rust version.

## Check it on Windows 11

Start `voxly-preview.exe`, enter your Voxly address, press **Connect**, and choose **Sign in with
browser**. A page opens in the browser, where you have to be signed in. Press **Open in desktop**,
allow it, compare the number, and approve. A Link code from **Account & devices** works too, unless
the server uses Turnstile. Your name at the bottom left opens a card that says as whom you are
signed in. **Log Out** there ends the sign-in when you are done.

While today's Voxly is installed, it opens that link. Preview borrows the link for your Windows
user while it waits for it, ten minutes at most, and then gives it back. The installed app's own
registration is not touched. If Preview is killed while it waits, the next link still reaches the
installed app: it starts Preview, which cleans up and passes the link on. Starting Preview or
signing out of Windows cleans up too. If you move or delete the program file right after such a
kill, links do nothing until you sign out of Windows.

Without the installed Voxly, Preview registers the link for your Windows user when it starts, and
that stays. To remove it, delete `HKEY_CURRENT_USER\Software\Classes\voxly`.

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
8. **Staying signed in.** Close the program and start it again, then restart Windows and start it
   once more. Both times it opens your Installation without a new sign-in. The files in
   `%LOCALAPPDATA%\app.voxly.preview\sessions` show nothing readable. Ending the program in Task
   Manager does not sign you out either.
9. **From the browser.** **Lost every device?** and **New here?** open the browser. **Open in app**
   under **Account & devices** there brings you back signed in. Try it with Turnstile on too.
10. **Beside the installed Voxly.** With both open, each has its own taskbar button and name. After
    Preview has signed in, a `voxly:` link opens the installed app again. Press **Sign in with
    browser**, end Preview in Task Manager before you approve, and open a `voxly:` link: the
    installed app opens it. Do the same once more and start Preview before the link.
11. **Links without the installed Voxly**, for a Windows user or on a computer where it is not
    installed. **Open in app** in the browser reaches Preview while it runs, while it is hidden,
    and while it is closed. An address that is not saved is asked about first, and so is one that
    would leave the Installation you have open. Before you are signed in, Preview asks whether you
    want to be, with the address and your nickname. **Cancel** there, or quitting, leaves you
    signed out, and the browser's list of devices has no new one. **Sign in with browser** in
    Preview does not ask this.
12. **One copy.** Start the program again while it runs, is minimized, and is hidden. Each time the
    same window comes to the front, and Task Manager shows one `voxly-preview`.
13. **The icon beside the clock.** Closing the window leaves the icon and a running call. A click
    brings the window back and a right click opens the menu, also by keyboard (Windows+B) and with
    Narrator. The rows are in the program's language. Restart Explorer in Task Manager: the icon
    returns.
14. **Quitting.** In a call, while joining and while sharing, **Quit…** asks once, also from a
    hidden window. Cancel leaves the call as it was. Then turn on **Quit Voxly when closing the
    window** on Home, and close with the button and with Alt+F4.
15. **Signing out of Windows** in a call asks nothing, and the others see the member leave.
16. **Place.** Move and resize the window, quit, and start again: it is where it was, also maximized
    and on a second monitor. Unplug that monitor while the window there is visible, minimized,
    maximized and hidden: each time it comes back where you can reach it. Change the scale in the
    display settings, and use two monitors with different scales.
17. **Title bar.** Resting on the maximize button shows the snap layouts, Windows+arrow keys snap
    the window, and a right click on the title bar opens its menu.

18. **Installer.** Install Preview, sign in, and restart Windows. It is in the Start menu with its
    icon, you are still signed in, and a link from the browser opens it when today's Voxly is not
    installed. Task Manager shows one app called Voxly Preview without Edge, and an installed Voxly
    works as before. Start the installer again while Preview runs: it asks you to quit Preview.
19. **Taking an update**, with two versions of one channel. The dock, Home and the icon's menu offer
    it, and nothing is installed by itself while Preview is open. In a call it asks first. Refuse
    Windows' question: the call goes on. Accept it: the card shows, the new version opens without
    administrator rights, and the sign-in, addresses and settings are there. Open a link while the
    card says that it installs: the new version opens it. Then quit, publish one more and start
    Preview: the card installs it before the window opens, once you accept Windows' question.
20. **Removing it.** The uninstaller says which folders stay. Afterwards the program, its folder and its Start
    menu entry are gone, what it named is still there, and an installed Voxly still opens links.
21. **Mute and deafen.** The others hear you only while the microphone button is not red. Mute,
    deafen and undeafen: you are still muted.
22. **What an owner does.** An owner mutes and deafens you: both buttons have a red ring and cannot
    be pressed. They stay so when an owner moves you, and after the network was gone for five
    seconds and for a minute. Nobody hears you for a moment. Once lifted, you are heard as before.
23. **Devices.** Unplug the microphone in a call: you stay, and the window says so. Plug it in: you
    are heard again without a press. Do the same with the speakers or headphones, and choose
    another default microphone and speaker in Windows: the call follows.
24. **Microphone blocked.** Turn off microphone access for desktop apps under **Settings → Privacy &
    security → Microphone**, and join: you are in, hear the others, and the window says where to
    allow it. Allow it and press the microphone button.
25. **AFK.** On a Server with an AFK channel and 15 minutes, be in another channel and touch nothing:
    you are moved there once and muted. Input in any other program counts as being there.
26. **Echo.** Two computers with speakers, in two rooms, both not muted: neither hears itself.
27. **Choosing devices.** Your name → **Voice & audio** lists what Windows has, and follows what you
    plug in. In a call, choose another microphone and another output: the others hear no gap or
    click, and neither do you. Unplug a chosen microphone: it stays chosen, says that it is
    unavailable, and nobody hears you through another one. Plug it in: you are heard again.
28. **Levels.** Move the input and the general output between 0% and 200% while somebody speaks. At
    0% input your ring never lights. Right-click somebody in the member list, set their volume, and
    find the same one in the channel. With several people at 200%, nothing crackles.
29. **Noise suppression.** With a fan or a keyboard beside you, turn it on and off in a call: the
    others hear the noise go and your voice stay, without a gap.
30. **Speaking.** Your ring in the browsers lights as you speak and goes out as you stop, also with a
    quiet voice.
31. **Listen to microphone**, in a call and outside one, with headphones: you hear yourself, the
    others do not hear you, and Mute and Deafen cannot be pressed. Close the dialog: you are as
    muted as before. Try it muted, deafened, and muted by an owner. Quit meanwhile: it asks first.
32. **Cues.** Each comes from the chosen output: joining and leaving, others joining and leaving, mute,
    deafen, a share, and a lost connection of some seconds. A return after a short loss makes no sound
    of a join. Deafened, you hear only your own. The switches and the level work at once.
33. **Kept.** Quit and start again: everything in **Voice & audio** and each member's volume is as it
    was, also after signing out and in. Another account there has its own.

**Numbers** shows each connection, and **Copy** copies it as text without names. The log is
`%TEMP%\voxly-preview.log`; it holds no address, Link code, name or message.

## Measure both apps

Use the same computer, call and share for both. For each app, measure four situations:

1. Signed in, no call, both hidden in the tray.
2. In a call with three others.
3. Watching a 720p share, with the window visible.
4. Sharing the same game to three viewers.

Start each measurement in PowerShell from the repository root, with a new file name each time.
Today's app is `voxly-desktop`; check the name in Task Manager's Details tab.

```powershell
$id = (Get-Process voxly-preview).Id
./apps/desktop/scripts/measure-process-tree.ps1 -RootProcessIds $id -OutputPath preview-call.json
```

The goal is that Preview's memory is at most half of today's and its CPU is no higher,
in all four.

## Results so far

### On Windows 11

One tester with two computers, a real Installation, December 2026. Read from Task Manager by eye,
as a share of the whole processor, with one other member in the call. These are rough, and were
taken with the proof this program started as.

| Situation     | Today's app     | Preview            |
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

Hidden and idle, signed in and without a call, it used 0.3% of one core and 84 MB, over 30 seconds
of `lab/hidden.mjs`. The screen was locked, so there is no figure for the same window in sight.

## Known gaps

- Moving a relayed call to new credentials has not been tried with a real relay.
- The camera and Music buttons in the dock have their places and do nothing yet.
- Screen quality is fixed at the `high` profile. It does not step down for a slow viewer.
- The cue for a message has its switch, and is heard once messages can be read here.
- Only Windows keeps a sign-in. Elsewhere the program says that it was not saved.
- While s&box is shared, viewers see the mouse pointer and the player does not, whether the window
  or the whole screen is shared. Today's app does the same. Counter-Strike 2, on the same engine, is fine in both apps and both ways. The suspect is
  Windows Graphics Capture, which is not proven. Whole screens now use Desktop Duplication to find
  out, and fall back when it is not available. Windows are still captured the old way.
- On Windows, several viewers at once have not been tried.
