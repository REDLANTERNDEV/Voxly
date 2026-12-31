# Voxly Preview Instructions

These instructions apply to `apps/native` in addition to the repository root
guidance. [ADR-0049](../../docs/adr/0049-the-desktop-draws-its-own-interface.md)
and [ADR-0050](../../docs/adr/0050-the-desktop-is-an-ordinary-mesh-peer.md) hold
the why, and [the design](../../docs/designs/2026-12-29-native-desktop.md) holds
the plan and its order. `apps/desktop` is today's app and is a separate program:
it gets fixes only, and nothing here may change it.

## Crates

| Crate      | What it holds                                                                                                                                                                                       | Uses                            |
| ---------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------- |
| `app`      | The GPUI interface; the program is `voxly-preview`                                                                                                                                                  | all the others                  |
| `client`   | Sign-in, HTTP, Socket.IO, the call's state; `headless` runs it bare                                                                                                                                 | `media`, `platform`, `contract` |
| `media`    | The libwebrtc mesh, microphone, noise suppressor, speaking, mixer, cues, sent pictures, call numbers                                                                                                | `platform`, `contract`          |
| `platform` | Capture, input and locking, the shortcuts' keys, the `voxly:` link, the one copy, icon beside the clock, window, encryption, files, language, microphone permission, title bar, Preview's own names | none of ours                    |
| `contract` | Wire types and the peer rules of `packages/shared`                                                                                                                                                  | none of ours                    |

- **Only `app` may depend on GPUI**, directly or through another crate, so that
  everything else is tested without a window. `contract/tests/boundaries.rs`
  reads `Cargo.lock` and fails with the path that leads to GPUI. It also keeps
  `contract` free of the other crates. Do not add an exception to it.
- `media` knows no server. What a server says reaches it through `client`.
- Calls to one operating system's own interfaces live only in `platform`, with a
  stand-in for other systems, so the rest builds and runs on a Mac. Elsewhere a
  Windows condition may choose what to show or start, but calls nothing of
  Windows itself.
  `platform` depends on neither GPUI nor libwebrtc, which is what lets its
  Windows code be type-checked from a Mac.
- Events and HTTP requests go through the types of `contract`: `Realtime::emit`
  takes a `ClientEvent`, `request` and `ask` one that is `Acknowledged`,
  `ServerEvent::read` gives what arrived, and `Session::ask` takes a `Route`. Do
  not write an event name, a path or a JSON field in `client`; nothing would
  check it.

## Look and Words

The web client is the source of what Preview looks like and says.
`apps/web/scripts/native-export` writes `app/src/web`: the words in both languages, the
colours of both themes and of a call, the Role palette, the icons and the sounds. It also writes
`media/tests/web/heard.json`, which "Sound" explains. Never edit either.

- After changing any of these on the web, run `npm run export:native -w @voxly/web` and commit
  what it writes. `npm run test -w @voxly/web` fails while it is out of date, and says so.
- To use another colour of a web rule, name its selector and property in `parts` in
  `export.tsx`. It stops when a selector no longer exists.
- `words.rs` holds the few words that only Preview says, each in English and Turkish. A test
  refuses one that the web already has. Another refuses colours, icons and readable text typed
  anywhere else in `app`. One lowercase word looks like an ID, so that test cannot find it.
  The log and the Numbers lines are in English. What goes wrong with an address or a sign-in is
  a `Trouble`, and why a session ended is a `Why`; `entry.rs` gives each its words. What does not
  work about a call is a `CallTrouble`, which `app.rs` gives its words. Errors of a share are still
  English; the issues for sharing own them.
- `look(cx)`, `say(word, cx)` and `fonts(cx)` follow the member's choice, or the computer's.
  Ask for them while drawing and keep no copy. A call takes `SCENE` in both themes, so a part
  gets its `Look` from the caller.
- Voxly ships no font. The web names fonts of the computer, and Preview takes the first of them
  that is installed. Adding a font file means adding its licence.
- `parts` has the pieces screens are made of. Build a control on `Control`: it gives the role,
  the name, Tab, Enter, Space, the corners and the focus mark. Each needs an ID of its own.
  `with_animation` and `with_spring` stand still with reduced motion; anything that moves
  another way has to ask `cx.reduce_motion()`.
- GPUI draws a border over what is inside it, fades each layer on its own, and drops one of two
  elements with the same ID from the screen reader's tree in release builds.
  It has no call that says a control is disabled, a dialog is modal or text is selected: write
  those on the raw node with `a11y_synthetic_children` and `parent_node()`, as `Control` does.
- An element with `track_focus` is a Tab stop only if its handle has `.tab_stop(true)`.
- Key bindings run before key listeners. Tab, Shift+Tab and Escape are actions, so a part that
  needs one of them for itself takes it with `on_action`.
- Not copied: letter spacing, the short colour fades, the pulse of a control someone else
  holds, and the burst when a member silences themselves.

### Fields, Menus and Dialogs

- Every text a member types goes through `parts/field`. `text.rs` holds the text, the selection
  and undo, and moves by what a reader sees as one character. While an input method composes,
  only it may change the text, and Tab and Escape are its own.
- `Field::set_saved` is for what the server says: it leaves alone a text the member has edited.
  `Field::set` replaces whatever is there.
- A window's view is wrapped in `layers::root`, which draws menus, popovers and dialogs over it.
  Open them only as a `Layer`, with `Menu::open`, `Question`, `Rename` or `Titled`. Each needs a
  key of its own.
- Every way out goes through `layers::leave`, which asks the layer's `guarded` first. With
  unsaved changes that is `Unsaved::may_leave`, beside an `UnsavedBar`. `layers::close` asks
  nobody: only whoever opened the layer calls it.
- The focus returns to what had it. Name a control with `otherwise` when that can go meanwhile,
  or later, as a member's row does, or with `back_to` when it must be another one.
- A menu asks for its rows at every frame. Give each row the ID of what it is about, never its
  position, or an update moves the choice. A row the member may not use is `locked` with the
  reason, and one with nothing to act on is `disabled`.
- `Row::level` is a level inside a menu: left and right move it, up and down go on to another row.
  `Menu::open_choices` lists the choices of a control below it, and `Picker` is that control.
- Names and titles of what stays open are `Said`, read at every frame, so that they follow a
  change of language.
- What can be higher than the window scrolls with `parts/scrolled`, so that the keyboard reaches
  all of it.
- Put what opens beside something at a `Place`. `parts/place.rs` alone decides where there is
  room. `Menu::open_aside` and `Layer::aside` try the sides first, for what must not cover the
  list it came from.
- A mark that says something, such as a presence dot, needs its word in the name of the control
  that holds it.
- `parts/pages.rs` has the headings, quiet lines and cards of dialogs. A heading needs its level:
  2 for the title, `SECTION` below it.

A new part, or a new state of one, belongs in `app/src/gallery.rs` and in `lab/gallery.mjs`,
which saves pictures of it beside the web client's own, in both themes and languages. Look at
them before handing over:

```bash
npm run build:tests -w @voxly/web
(cd apps/native && cargo build --locked -p voxly-app --features lab)
node apps/native/lab/gallery.mjs <folder for the pictures>
```

`cargo run --locked -p voxly-app -- --gallery` opens the gallery by itself. Builds for members
do not contain it. With `--lab` the program neither reads nor saves a person's choices.

## Contract

`packages/shared/src/index.ts` is the source. `contract` is the Rust copy, under
the same type names. Both are tested against `packages/shared/examples`, so a
change on one side alone fails a test that names the event, field, union member,
route or rule.

- After changing the shared types, run `npm run test -w @voxly/shared` first. It
  says what the examples lack. Then run `cargo test --locked -p voxly-contract`,
  which says what Rust lacks. Change the examples, never the check.
- Add an event to `server_events!` or `client_events!`, there with `->` only if
  it is acknowledged, and a route to `DesktopRequests` in `packages/shared` and
  to `routes!`. The tests read these lists, and the program can use nothing
  outside them.
- What the desktop leaves out is listed with a reason in
  `examples/not-in-desktop.json`. Take a name off when its issue copies the type.
- A union of words uses `words!`. It keeps a word it does not know, so a newer
  server's new word does not make the whole event unreadable. A union told apart
  by a tag, such as `PeerSignal`, and the media kinds have no such fallback: the
  whole event is dropped and logged. Weigh that before leaving the version alone.
- A rule that every peer must apply alike runs the cases in `examples/rules.json`
  in both languages. Text is ordered and counted in UTF-16 units, as JavaScript
  does.
- `version::SPOKEN` is the range of contract versions this app works with; its end
  is `contractVersion` in `packages/shared`. Raise that number only for a change
  an older app cannot live with. Keep older ones in the range while the app can
  still talk to them. An Installation that states none speaks version 1.
- `Session::open` and `Session::claim` check the version before they send
  anything else, and the client checks again after every connect. A new way in
  has to call `Session::check_version` first too.

## Versions

- `gpui` and `gpui_platform` are pinned exactly and upgraded on purpose. GPUI
  follows recent Rust: 0.3.0 needs 1.100. The Rust version is written in
  `rust-toolchain.toml` and in `.github/workflows/native-windows.yml`; change
  both in the same commit as GPUI.
- `libwebrtc` is pinned in `media` only, and the others reach it through
  `voxly_media`. A new version can change which codecs exist, so rerun the live
  call test. `cpal`, `reqwest`, `tokio-tungstenite` and `windows-capture` are
  pinned exactly too. Always build with `--locked`.
- Run Cargo inside `apps/native`. The linker settings libwebrtc needs are in
  `.cargo/config.toml`, which Cargo finds by the current folder.
- The version of Preview is `version` in `Cargo.toml` here, three numbers and
  nothing else. Every crate takes it from there.
- What GitHub's builds download is in `release/pins.json` with its size and
  SHA-256. With a new `libwebrtc`, change its address there too; a test in
  `media` names the one the crate wants. On your own computer the crate still
  downloads it by itself, unchecked.

## Identity

Voxly Preview and an installed Voxly must be able to run side by side.

- The names that another program or Windows can find come from
  `platform/src/identity.rs`: the name members read, the application ID, the
  data folder, the single-instance name, the program file, the log file and the
  registry key. `release/voxly-preview.nsi` repeats some, and a test compares the
  two. Another compares them with `apps/desktop/src-tauri/tauri.conf.json`. Add a new
  name there, not where it is used. Two names have to stay elsewhere: the
  program file, again in `app/Cargo.toml`, and the user agent that a member sees among
  their Devices, in `client/src/session.rs`.
- The data folder holds `settings.json`, the language, theme and closing a member chose,
  `installations.json`, the addresses they remembered, and `places.json`, the
  last channel and the folded categories by Installation, Account and Server, as
  IDs. `places.json` has only remembered addresses. An entry goes when the
  address is forgotten or the session is over, and stays when the program closes
  or the connection is lost. It is written change by change, because another
  copy may have written the rest. A value this version does not know is kept
  when it saves. Write such files with `files::replace`.
- `sound.json` holds how things sound and the member's shortcuts by Installation and Account, and
  is in the local application data, because it names devices of one computer. It holds no secret.
  Only the member's own "forget this address" removes it. It stays after signing out, as on the
  web, and after a session that ended by itself.
- Both files go through `client/src/drawer.rs`, which tells a missing file from one that another
  program holds and one that is damaged. A held file is never written over: what could not be
  written to `sound.json` waits for the next change or the end. A damaged one is written anew
  with the mark `lost`, so that the member can save again. While `sound.json` is held, or has
  the mark above an Account without a part of its own, that Account's shortcuts count as lost,
  and nobody is heard by mistake until a microphone mode is chosen again. Never make defaults of
  a file that is there and could not be read.
- Only one copy runs. `instance::take_place` comes before the log, the links and
  the window. A later copy hands over its link, or asks the first to show itself,
  and ends. The place belongs to whoever holds the lock on `instance.lock`, which
  the system lets go of when a program dies, so never decide by whether a file is
  there. What a script or the gallery starts stands apart: it takes no place, and
  has no icon beside the clock and no links.

## Links

Installations only ever open `voxly:`, so both programs share it.
`platform/src/links.rs` decides who opens it. ADR-0027 and ADR-0036 have the forms.

- With today's app installed, the link is its own. Preview has an entry for the
  current Windows user only while a sign-in waits, ten minutes at most.
  `Listening` gives it back when it is dropped, however the sign-in ends, and
  links that came meanwhile for another address go on to today's app.
- Without today's app the entry is Preview's and stays.
- Every entry of Preview carries its mark, and only one with the mark is changed
  or removed. Never write below `HKEY_LOCAL_MACHINE`.
- `Links::settle` runs at every start and end. After a kill the entry is still
  there: the next link then starts Preview, which gives the entry back and starts
  today's app with that link, without a window. The borrowed entry is volatile
  too, so signing out of Windows removes it.
- `OpenLink::read` comes before anything else is done with a link. One that it
  refuses is neither opened, saved nor passed on, and no server is asked about it.
  An unfamiliar address is asked about, and so is any link that would leave an open
  Installation. A second link never replaces a question or a sign-in that has begun.
- Whoever is signed in needs no link to sign in with, but it may carry an Invite and looks the
  same. `Voxly::ask_about_link` asks the server and says so if it does. Any other link says
  nothing, and neither does a question without an answer or one during a sign-in elsewhere.
- A link that the member did not start asks before it signs them in, and names the
  address and the Account. Until they agree the session is `session::Unasked`: on no
  disk, with no address saved and no new default, and ended on the server however it
  is let go of. A sign-in that began in this window asks nothing more.
- `Voxly::entered` is where the open Installation is left. It asks again when a call
  began since the member set out, and turning back gives up what was under way.
- A link and anything taken from it stay out of the log, and what holds one that
  is not read yet has no `Debug`.
- The tests use `links::pretend`. The one for Windows writes under a scheme of
  its own, never `voxly`.

## Window and Tray

`app/src/desk.rs` is what the window asks of the computer around it, and
`app/src/app/around.rs` decides. `docs/desktop.md` has the behavior, ADR-0022 the
calls and ADR-0044 the hidden window.

- Closing hides, or quits when the member chose that. It also quits when no icon
  is there to bring the window back. Before it hides, `close_sound_and_shortcuts` ends a
  microphone test, a recording and the listing of devices. Never leave that to a page that is
  let go of, because a hidden window draws no frame.
- Every way to quit goes through `Voxly::may_quit`, which asks once. What would be
  lost goes into `what_would_end`, a microphone test as well, since ADR-0022 counts
  it. The question speaks of a call only when `would_end_a_call`. Nothing is let go of
  before the member has agreed. Windows itself ending the session asks nothing.
- `Voxly::end` settles the call, what is saved, the links and the icon. It may run twice. It
  waits until the server has heard that the member left, for two seconds at most, because the
  program is gone right after.
- GPUI draws no window that cannot be seen. Do no work for one either: pictures
  are not converted while it is hidden. Calls, lists and messages go on.
- Windows calls back into the window from `ShowWindow` and `SetWindowPos`. Call
  `window::Handle` from a task, never while GPUI is busy with the window.
- `window.json` is in the local application data, because monitors belong to one
  computer. The place counts from the corner of its monitor. `placement::Area`
  says what still counts as in reach.
- "Check for updates" shows the window and looks. A program without a channel says that it has
  no updates. See Installer and Updates.

## Installer and Updates

ADR-0052 has the why and ADR-0028 the member's side. `docs/desktop-releases.md` has the steps of
a release. `client/src/updates` checks and downloads, `platform/src/setup.rs` asks Windows,
`app/src/update.rs` has the card and the order of things, and `release` the installer.

- The channel comes from `VOXLY_PREVIEW_UPDATE_ENDPOINT` and `VOXLY_PREVIEW_UPDATE_KEY` at build
  time, through `UpdateChannel::built_in`. Never write an address or a key into the source.
  Without them, or when this is not the installed program, there is no `Updater` and so no request.
- `UpdateChannel::check` is the only judge of a file: signature, file name and version. Keep it in
  front of every use, and check again whatever has been where a member's program can write.
- `--install-update` runs with an administrator's rights, and any program can start it. It takes
  a version and a file, and says nothing but whether it worked. Give it nothing more to trust.
- Nothing of a call ends before Windows' question is answered with yes.
- What reaches the program while an update is installed waits in `finish`. A link goes to the
  version that starts next, so do not let anything else take what arrives.
- With `/UPDATE` the installer renames the program that runs, and leaves starting it to that
  program. It ends with 2 when it refuses or fails, and then the old program is still in place.
- The installer and the uninstaller have an administrator's rights, so neither touches a file in a
  member's folders: a program of the member could turn the deletion elsewhere. A test holds this.
  When Preview writes something for a member in a new place, name it in what the uninstaller says
  it keeps.
- Tests make throwaway keys with `voxly-client`'s feature `pretend`. No key belongs in the
  repository, not even one for tests.
- `release/check-installer.ps1` installs, updates and removes Preview on GitHub's Windows
  computer. It refuses to run anywhere else.

## Sign-in and Sessions

`client/src/session.rs` owns a session and `client/src/keep.rs` its file. The
server's rules are in ADR-0014 to 0016, ADR-0031, ADR-0033 and
`apps/server/src/auth/sessions.ts`.

- **Store first, then use.** A new token is on the disk before anything is sent
  with it, and is reported to the server only five minutes later. Until then the
  old one still signs in, so a crash in between signs nobody out.
- Each sign-in takes a turn from `Keep`. Only the newest writes or removes the
  file, and only while the file holds what that session wrote.
- One refusal ends nothing. `Session::standing` asks a second time with the same
  token, and then looks for a newer one on the disk. A lost connection, a 5xx or
  a file that cannot be read just now is `Unknown`, which clears nothing.
- A session is written only through a `Locker`, one file for each Installation,
  bound to its origin. On Windows that is DPAPI for the current user. Elsewhere
  there is none, nothing is written, and the member is told. Never add one that
  does not encrypt.
- Sessions are in the local application data and addresses in the roaming one. A
  roaming profile can carry the DPAPI keys along, and two computers with one
  session would retire each other's token and be one Device in the list. An
  address does no harm on another computer.
- Forgetting an address leaves its session. Signing out leaves the address, and
  counts only once the server has answered. Each says so first.
- An unsaved address from a link is asked about before anything is sent to it,
  and saved only once the member is signed in there.
- Home is open beside a call. The open Installation is left only when the member
  is in at another one.
- With Turnstile on, a Link code, Recovery and an Invite are used in the browser,
  which then opens this app. Never show Turnstile or ask for a Recovery code here.

## Servers and Channels

ADR-0037 and `apps/web/AGENTS.md` hold what a member may see. In `client`, `lists.rs` asks the
server for the lists, `workspace.rs` holds what the window shows, `places.rs` remembers the last
channel and the folded categories, and `health.rs` watches the connection. `app/src/app` draws
them: `rail.rs`, `page.rs`, `dock.rs` and `reconnect.rs`.

- The window keeps no list of its own. Every `ClientEvent` goes to `Workspace::hear` first, and
  drawing reads from there.
- What the member can no longer see goes with everything held for it: `Known::forget` is the one
  place. Anything new that is kept for a channel, a Server or its members is dropped there too,
  and a dialog that names one closes.
- `Workspace` belongs to one Account at one Installation. Another gets a new one.
- An event such as `server:roomsChanged` only says to ask again. Each question has a number, and
  an answer to any but the newest is dropped, as is one for a Server that is gone.
- The answer to `Realtime::ask_who_is_in_voice` arrives as an event in its place among the
  others, so that an older one cannot undo a newer.
- Join only when `Workspace::can_enter` says so. Without a connection nobody can be let in,
  and a second press would ask twice. The only call button left then is the one that leaves.
- A lost connection ends no session: after it, only `Session::standing` decides that. The
  overlay comes after three seconds and never keeps the member from Home. What fails while the
  client catches up goes to the log and is tried again: the window already says that it
  reconnects.
- A question about the open Installation closes on the way Home.
- What a member's row in the rail and their tile in the call say comes from `rail::statuses` and
  `rail::is_heard`, so that nobody looks different in two places.
- A Listed voice channel shows who is there and says why it does not open. It gives no Call
  length, no LIVE and no way in. Who speaks is shown to those in the call only.
- A row's ID comes from what it is about. What marks a Server reaches over its button, so it is
  drawn beside it, and a scrolled element cuts off what leaves it.
- The web's reconnect overlay cannot be read in the light theme. Preview uses the theme's own
  text there, and does not copy that.

## Members, Status and Profile Cards

ADR-0035, ADR-0040 and ADR-0047 hold the why. In `client`, `roster.rs` holds who is in a Server
and `idle.rs` when the member is Idle. `platform/activity.rs` sees input. `app/src/app` draws them:
`members.rs`, `account.rs`, `profile.rs` and `nicknames.rs`.

- Only presence says that somebody is online. A directory, a Role or a nickname changes how a
  member looks and never whether they are there, and an update without a Status keeps the known one.
- Invisible comes from the member's own choice in `Workspace` and shows on their own row and
  avatar only. Never write it into the roster.
- With Online picked, the member's own mark is what the server measured. It alone knows whether
  every one of their connections is Idle.
- `platform::activity` says that there was input or that the computer was locked. Never let it
  say what was typed, where, or in which program. Outside Windows it sees nothing, and only
  input in the window counts.
- Beginning to speak counts as input, and going on does not: somebody may talk while they lock the
  computer.
- Only a change of Idle is sent, and it is said once more after a connect if it is still true.
  Locking makes the member Idle at once but does not bring the move to the AFK room closer:
  `Idle::moves_to` counts real input, and only where input in every program is seen. The
  move is a join like an owner's, so it keeps the member's own mute and deafen.
- Every name or face that opens a Profile card goes through `opens_profile` with a `Whose`. A
  Deleted account opens nothing, and an open card closes when its Account is deleted. That is not
  a Former member, whose card says that they left.
- A Profile is asked for one person at a time, and an answer about somebody else is dropped.
  `member_not_found` means a Former member; any other failure can be tried again. The card names
  only Servers that the member is in too.
- A Bot has its tag and is in no count of members.
- Unsaved nicknames refuse every way out until they are saved or reset. Home stays in reach
  without a connection, so they are kept there, and asked about before another Installation or
  closing the window would lose them.
- Dates are written by `dates.rs`, in the member's language.

## Calls

- The desktop is an ordinary mesh peer: the same join, the same comparison of
  ids to decide who offers, an ICE restart before a rebuild. When a rule here
  and in `apps/web/src/lib` differ, the difference is a bug.
- One task owns the state of a call, and `client/src/call.rs` is all of it. It never waits: a
  request gets a ticket and the answer comes back as an event, or the ticket runs out. Each
  connection takes its signals from its own queue, in order, so a slow peer does not hold up
  the others.
- The rules are pure and tested without a network: `controls.rs` for the microphone and the
  headset, `outage.rs` for the time after a lost connection, `held.rs` for signals that wait,
  `relays.rs` for credentials, and `media/src/recovery.rs` and `stalls.rs` for one connection.
  Change a rule there, not where it is used.
- Only `Voice::use_microphone` turns the microphone and deafen, and it asks `Controls`, then
  `Holds` for a shortcut that is held, and whether the member tests their microphone: then nobody
  hears them. The microphone is silent until the server let the member in, and nothing but a press,
  a join, a move or such a test opens it. Undeafening waits for the server's yes, and while the
  member is away nobody undeafens or goes live, since an owner may have muted them meanwhile. A deafen without
  an answer stays, and only a refusal of the deafen itself undoes it. `client/tests/voice.rs`
  writes down every instant at which the member could be heard: extend it with any new way to
  restore something.
- A switch keeps the old call until the server has let the member into the new one. A camera
  and a share end there, and after an interruption that ended the connections.
- After a lost connection the member joins again for ten minutes from the first loss. Signals
  wait for that join. Connections stay for twelve seconds and end at once when the server closed
  the socket on purpose. Whoever returns after that has a new media instance. What was watched
  is asked for again once the server has said who is there. Unlike on the web, a channel that is
  gone or closed to the member ends the call at once, because trying again cannot help.
- A leave without a connection is said on the next one. Otherwise the server holds the place for
  a member who is connected again, and the others see them in the channel. So a program that
  finds its member in a channel from before it started gives that place back once. The server
  ignores that when another Device holds the call.
- Whoever an owner muted is not played, whatever still arrives from them.
- Sound devices are followed in `media/src/devices.rs`, on a thread of their own. One that is
  lost comes back by itself with what the member had. One that did not open is tried again
  only when asked. A call goes on without a microphone or a speaker, and says so.
- `Devices::Pretend` is a computer whose devices a test plugs, unplugs and refuses, and it
  notes what happened to the microphone.
- In the dock, what an owner or the AFK room did is red and cannot be pressed. The member's
  own mute and deafen look as they do on the web.
- Offer only codecs that can be both sent and received. libwebrtc lists H.264
  variants for receiving that it cannot decode, and then refuses its own offer.
- Ask to watch only members who are back in the channel. The server refuses the
  whole request over one who has not returned.
- When the server refuses a share, stop capturing at once.
- Capture uses only what Windows offers for it. Load nothing into another
  program and read no program's memory. A share never carries Voxly's own sound.
- Each viewer of a share has a separate software encoder. Measure processor use
  with several viewers after changing anything on that path.

## Sound

`media` makes and measures sound, `client/src/sound.rs` keeps the settings, `client/src/cues.rs`
says which cue is heard, and `app/src/app/sound.rs` has the dialog. The web's rules are in
`apps/web/src/lib/AGENTS.md`. Those about autoplay, blocked playback and two ways to the speakers
are about browsers and have no part here: a level is a plain factor in the mixer.

- **Nothing in a call is made anew for a setting.** A level, a device and the suppressor change in
  the sound that runs. A level glides, the suppressor fades, and a new device starts beside the old
  one. Tests look at every sample around such a change; extend them with a new one.
- The microphone's way: libwebrtc's own processing, the high-pass, the measure of speaking, the
  suppressor, the input level, the mute. The suppressor is the web's worklet, number for number.
  The web's `noiseGate.ts` is for browsers without a worklet, so it is not here.
- `media/tests/heard.rs` compares the suppressor and speaking with what the web's own code gave for
  the same signals. That is `heard.json`, which the export writes and a web test holds up to
  date. A failure on either side means that the two differ: change both. Only what follows another
  device is Preview's own: `Suppressor::learn_anew` keeps a voice from passing for noise there.
- Speaking is measured with the input level and before the suppressor, as on the web, and told to
  the server only when it changes. At 0% nobody ever speaks.
- The mixer adds up everybody in more than 16 bits and turns the whole down before it would clip.
  The general level does not change the cues, which have their own.
- A picked microphone that is missing stays picked, is waited for, and no other takes its place:
  nobody should be heard through one they did not choose. Without the picked speakers the
  computer's own are used until those are back. One that does not open leaves the one before in use.
- **A test of the microphone** deafens the member first and waits for the server's yes, so nobody
  hears them and they hear only themselves. Meanwhile it alone decides, and Mute and Deafen do
  nothing. Afterwards only its own deafen is taken back, and not while an owner deafens or the
  server is away. It goes along to another channel, because only the end of the test takes it back.
  The dialog that started it ends it.
- A cue is looked up in `Cues`, which has one test for each of the web's rules. The way back into a
  call makes none, and neither does a loss too short for the window to show. Message cues and alerts
  have their rule there too: `Reading`, `message_is_heard` and `Alerts`.
- Tests use `Devices::Pretend`, which records what would be played, by device. Play nothing
  through the real speakers.

## Shortcuts

ADR-0020 holds what a shortcut may do. In `platform/src/shortcuts`, `hook.rs` sees keys and mouse
buttons on Windows, `gates.rs` says which shortcut is held, and `recorder.rs` what the member
presses to choose one. In `client`, `shortcuts.rs` has the settings and their rules, and `holds.rs`
what a held shortcut does to the microphone. `app/src/app/shortcuts.rs` has the dialog.

- **Nothing typed is kept.** The hook compares each key with the modifiers and the keys of the
  shortcuts, and forgets every other at once. Others are read only while the member records, only
  with Voxly in front and the focus on the field. All of it goes as the recording ends, but for a
  chord that is taken, which the dialog names until it closes. No key is written to the log at any
  level. Nothing that holds one has `Debug`, and the settings print none: `client/tests/secrecy.rs`
  checks both.
- **The hook takes no key away.** It always passes on what it got, also a shortcut and while the
  member records. Every key of the computer waits for its thread, so it does no more there than
  compare and send. There is a hook only during a recording and in a call with a shortcut. A
  recording has one for the mouse too, a call only when a shortcut has a button of it.
- What decides knows nothing of Windows and is tested on every computer. Add a rule there and not
  in `hook.rs`.
- A shortcut never joins a call and never opens a microphone. Whatever blocks the button in the dock
  blocks the shortcut: an owner, the AFK room, a test of the microphone, a lost connection.
- Each recording has a number. News of an earlier one may still be on its way when the next begins,
  and the window ignores it.
- `Holds` only takes away from what `Controls` allows. Every lock, deafen, move, lost connection,
  test, recording and changed shortcut ends a push to talk, and it needs a new press. The release
  delay makes longer what was there and begins nothing.
- **A doubt is silence.** Windows does not say that a key went up while the lock screen or an
  administrator's window has the keyboard. So the hook's thread looks at held keys every 50 ms, and
  a push to talk ends when its key is up. A push to mute goes on until the keyboard can be seen
  again, and begins as well when only a look shows it. After a second without a word from that
  thread nobody is heard by either.
  Without a hook, an open microphone goes on and in both other modes nobody hears the member.
- Another program's hook can take a key for itself, and Windows never counts it as down. That looks
  like a release nobody saw: a push to talk ends, a push to mute goes on until the hook hears of its
  end, and mute and deafen take the repeats for one press.
- Windows counts a left Control as down while AltGr is. `Gates::seen` leaves it out.
- Beside a key, a shortcut begins only without any other kind of modifier. Once held, others change
  nothing. A shortcut of modifiers alone goes with any other key.
- `OwnVoice::on` is what the member's mute and the locks say, and `heard` what others get. The dock
  and the cues follow `on`, so that push to talk makes no cue at every press.
- GPUI does not register for raw input. A program that does gets no keys in a keyboard hook while
  its own window is in front (ADR-0020): check that when GPUI is upgraded.
- `Keys::Pretend` is a keyboard that a test presses. It can lose a release, go behind the lock
  screen, refuse and hang.

## Privacy

- The log and the numbers a member copies hold no address, Link code, cookie,
  name or message. An HTTP error names the path, the status and the server's
  error code. An error from below HTTP can name the host, so it goes through
  `Session::without_address` before it is logged.
- Every program starts its log with `voxly_client::start_log`. At `trace` the
  WebSocket library would write its request, and that holds the session.
- A type that holds a session, cookie or launch secret does not implement
  `Debug`. List a new one in `client/tests/secrecy.rs`. Signals do, and carry connection passwords: never log one.
- The types of a Server, a channel, a category, a Role, a person, a message, a Mention and who is
  in a call have no `Debug` either, and neither has a server's event or how things sound: a member
  can lose sight of a channel, what somebody is called is not for others to read, and a log stays.
- Installations are reached over HTTPS. Plain HTTP is for loopback only.
  Redirects are not followed.

## Checks

Run in `apps/native`:

```bash
cargo fmt --check
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
```

`cargo test --locked -p voxly-contract` alone needs no libwebrtc and takes seconds.
The first debug build of the rest compiles libwebrtc's C++ glue slowly. GitHub runs the last
two with `--release`, which also shares its build with the live call test.

`cargo test --locked --workspace` runs all of the tests. A release build leaves out those in
the `tests.rs` files of `app`, because GPUI records what they read only with debug
assertions. So GitHub also runs `cargo test --locked --profile checked -p voxly-app`, a release
build with debug assertions, which runs all of the app's.

After changing sign-in or sessions, also try them against a real server, with
Turnstile off and on. It starts its own, moves time by changing what that server
wrote down, and throws it away. From the repository root:

```bash
npm run build -w @voxly/server && node apps/native/lab/session.mjs
```

After changing the lists, the rails, members, Status or the Profile card, try them on a real
server too. It creates, renames, moves and deletes channels, changes presence, nicknames and
Roles, takes access away, holds an answer back and restarts, and searches the tree for screen
readers and the loudest log for Hidden channels:

```bash
npm run build -w @voxly/server && node apps/native/lab/rail.mjs
```

The top of `lab/rail.mjs` explains how to take pictures of the window beside the web client's.

After changing what happens while the window is hidden, measure it. The script fails when a
hidden window is drawn. With a locked screen it has no window in sight to compare with, and says so:

```bash
npm run build -w @voxly/server
(cd apps/native && cargo build --locked --release -p voxly-app --features lab)
node apps/native/lab/hidden.mjs
```

After changing sign-in, realtime or media, run the live call test from the
repository root. It puts the `headless` program in a call with three real
Chromium members on a server of its own, and throws all of it away:

```bash
npm run build
(cd apps/native && cargo build --locked --release -p voxly-client)
node apps/native/lab/call.mjs
```

- It has parts, each with a server of its own: `controls`, `routes`, `outages`, `music` and
  `media`. Name some to run only those. `media` measures, so it runs alone.
- `lab/between.mjs` stands between the server and Voxly Preview. It cuts the connection, holds
  signals back so that offers cross, and loses the routes that voice takes.
- `music` runs the real Music bot with programs that stand in for yt-dlp and ffmpeg. It needs
  neither, and proves nothing about fetching.
- Set `CHROMIUM` to a Chromium executable if Playwright's own is not installed.
- The macOS firewall allows programs by path. If it is on and does not list
  `apps/native/target/release/headless`, connections can go out through the
  router instead of staying on the Mac, and a share arrives too slowly to pass.
  Allow the program in the firewall settings; do not lower what the test asks.
- Its browsers start with `--disable-audio-output`, so nothing depends on this computer's speakers.
  They still measure what arrives from each member, and one who is not heard still fails it.
- The top of `lab/call.mjs` explains how to drive the real window instead.

After changing something in `release`, run its tests from the repository root. The installer itself
is built only by the Windows workflow, which checks it too:

```bash
npm run test:native:release
```

To type-check the Windows code from another system, with that Rust target
installed:

```bash
cargo check --locked -p voxly-platform --all-targets --target x86_64-pc-windows-msvc
```

`.github/workflows/native-windows.yml` builds, uploads and checks Preview and its installer after
every push to `native-desktop` that touches it. Only a person at a Windows 11
computer can judge real devices, games, Task Manager, running beside an
installed Voxly, and Narrator. [README.md](README.md) has the steps. Say in the
issue what was not tried.

Its jobs run side by side and keep compiled dependencies for the next run, without Voxly's own
crates. A release neither reads nor writes that cache. Whatever changes the result and Cargo does
not notice belongs in the cache's name, as the runner image and the libwebrtc pin do.
