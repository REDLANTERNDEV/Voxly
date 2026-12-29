# The native desktop app

- **Date:** 2026-12-29
- **Status:** approved; built one issue at a time on the `native-desktop` branch
- **Tracker:** [the parent issue](https://github.com/REDLANTERNDEV/Voxly/issues/58)
- **Decisions:** [ADR-0049](../adr/0049-the-desktop-draws-its-own-interface.md),
  [ADR-0050](../adr/0050-the-desktop-is-an-ordinary-mesh-peer.md),
  [ADR-0051](../adr/0051-game-activity-is-on-and-names-only-known-games.md)

## Problem

The desktop app shows the web client in WebView2. That brings Chromium's sharing bar, a picker that
does not look like Voxly, Edge processes in Task Manager, and a second browser's memory. The
replacement draws its own interface in Rust with GPUI, in one process.

## What the proof showed

A proof signed in to a real Installation and called browsers. On Windows 11, read
from Task Manager by eye, with one other member in the call:

| Situation     | Today's app     | The proof          |
| ------------- | --------------- | ------------------ |
| In a call     | 250 MB, 1 to 2% | 61 MB, 0.3%        |
| While sharing | 400 MB, 1 to 2% | 86 MB, 0.7 to 1.4% |

There was no Edge process, sharing bar or yellow border. A shared program was sent with its own
sound and nothing else's. The proof is now `apps/native`, and
[its `README.md`](../../apps/native/README.md) has the method and what is still untried.

## Decisions

- **Everything before the switch.** The new app is **Voxly Preview**, with its own identity beside
  today's app, until every screen below exists in it. Today's app gets fixes only.
- **Order:** foundation, calls and sharing, chat, settings and administration, Game activity, switch.
- **Windows first.** Windows code sits behind a boundary so macOS and Linux can follow. Windows 11
  is tested. Windows 10 22H2 is built and marked untested.
- **The same look and words** as the web client: colours, icons, sounds, English and Turkish.
- **Turnstile runs only in a browser.** Where an operator uses it, a step it guards finishes there.
- **No overlay, and nothing loaded into a game.**
- **Members sign in once more** at the switch. A WebView2 session cannot be moved.

## Architecture

```text
apps/native/
  app        GPUI interface: windows, screens, components, words, theme
  client     HTTP, session, Socket.IO, state for Servers, chat and presence
  media      libwebrtc mesh, microphone, playback, sharing, voice quality
  platform   tray, shortcuts, notifications, updates, capture, game detection
  contract   wire types and the peer rules from packages/shared
```

Only `app` may depend on GPUI, so the others are tested without a window. `contract` depends on none
of them.

- `packages/shared/src/index.ts` stays the contract. JSON examples checked by TypeScript are read by
  Rust tests, so a difference fails a test instead of a call.
- Words, theme values, icons and sounds are exported from the web client by a script. They are never
  typed in twice.
- The desktop is an ordinary mesh peer. It sends the Installation's `Origin` and follows session
  rotation (ADR-0015, ADR-0016, ADR-0031, ADR-0032, ADR-0033).
- `gpui` is pinned exactly and upgraded on purpose. It needs a recent Rust, so the toolchain pin
  moves with it.

## What a version difference means

The interface no longer arrives with the Installation. `/api/config` therefore states a contract
version. An Installation that states none is treated as speaking the contract of this document's
date, so the app works against servers that have not been updated. When one side is too old, the app
says which, and offers the browser.

## Where each part of today's app goes

Issue numbers in this document are the two-digit numbers in the issue titles, not GitHub's own.
A part is finished when the native app does what the web client does, not when a screen exists.

| Part of the web client or today's desktop app                                                                                                                                                                                                                                                                 | Issue |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----- |
| `Icons`, `Primitives`, `Avatar`, `RoleLabels`, `RoleTintedName`, `InviterName`, `Notifications`, `Navigation`, `AppShellSkeleton`, `i18n`, theme tokens, `appearance.rs`                                                                                                                                      | 03    |
| `Dialogs`, `ContextMenu`, `MenuSubmenu`, `AnchoredPopover`, `ChatDialog`, `UnsavedChangesBar`                                                                                                                                                                                                                 | 04    |
| Home (`home.rs`, `installations.rs`), `AuthEntryFrame`, `AuthScreens`, `DesktopBrowserSignIn`, `LinkDeviceScreen`, `LinkCodeClaim`, `RecoverScreen`, `RecoveryRedeem`, `RecoveryCode`, `ClaimScreens`, `TurnstileWidget`, `useDesktopLaunch`, `DesktopLaunchDialog`, `OpenInDesktop`, `trust.rs`, `launch.rs` | 05    |
| `WorkspaceRail`, `ServerSwitcher`, `ChannelRail`, `AppChrome`, `AppRoutes`, `AuthenticatedAppSurface`, reconnect overlay, `ClientUpdateNotice` (as a version message)                                                                                                                                         | 06    |
| `MemberPanel`, `AccountCard`, `AccountStatusMenu`, `ProfileCard`, `ProfileDialog`, `PersonButton`, `system_activity.rs`                                                                                                                                                                                       | 07    |
| `tray.rs`, `window_placement.rs`, `deep_links.rs`, `settings.rs`, `call_state.rs`, `DesktopSettings`, `platform.rs`, `mod.rs`, `runtime.rs`                                                                                                                                                                   | 08    |
| `updates.rs`, `update_card.rs`, `update_installer.rs`, `update_commands.rs`, `installation.rs`, `ApplicationUpdateStatus`                                                                                                                                                                                     | 09    |
| `VoiceDock`, `CallControls`, voice joins, moves, moderation and recovery, `voice.rs`                                                                                                                                                                                                                          | 10    |
| `AudioControls`, `AudioDeviceSettings`, `NotificationSoundSettings`, speaking, volumes, noise suppression                                                                                                                                                                                                     | 11    |
| `shortcuts.rs`, `input_bindings.rs`, `mouse_hook.rs`, `remote_shortcuts.rs`                                                                                                                                                                                                                                   | 12    |
| `VoiceRoomScreen`, `VoicePresentation`, `StreamTile`, `StageMemberActions`, `SidebarMenus`, `CallLength`, cameras                                                                                                                                                                                             | 13    |
| Screen picker, capture, share sound, per-viewer quality                                                                                                                                                                                                                                                       | 14    |
| `LiveStreamPopover`, `StreamActions`, watching, fullscreen, screen recovery                                                                                                                                                                                                                                   | 15    |
| Connection popover, voice quality, `diagnostics.rs`                                                                                                                                                                                                                                                           | 16    |
| `MusicWindow`, `MusicPanel`                                                                                                                                                                                                                                                                                   | 17    |
| `TextRoomScreen`, `MessageItem`, `MessageBody`, `ReplyQuote`                                                                                                                                                                                                                                                  | 18    |
| `ChatComposerInput`, `PendingMessageItem`, `MessageToolbar`                                                                                                                                                                                                                                                   | 19    |
| `EmojiPicker`, `MessageReactions`, `PinnedMessages`, `PinConfirmDialog`                                                                                                                                                                                                                                       | 20    |
| `MessagePreview`, `ExternalPreviewSettings`                                                                                                                                                                                                                                                                   | 21    |
| `NotificationMenuItems`, `DesktopNotificationSettings`, `native_notifications.rs`, `notification_commands.rs`                                                                                                                                                                                                 | 22    |
| `SettingsDialog`, `DeviceSettings`, `LinkDeviceDialog`, `RecoverySettings`, `AccountDeletionSettings`                                                                                                                                                                                                         | 23    |
| `InviteScreen`, `InviteComposer`, `InviteQuickAction`, `JoinServerDialog`, `ChannelOrganizer`, `ChannelAccessDialog`                                                                                                                                                                                          | 24    |
| `ServerSettingsWindow`, `ServerMembersSection`, `ServerInvitesSection`, `ServerAccessSections`, `ServerAuditLogSection`                                                                                                                                                                                       | 25    |
| `ServerRolesSection`                                                                                                                                                                                                                                                                                          | 26    |
| `OwnerPanel`, `OwnerServerContext`, `OwnerAccountSections`                                                                                                                                                                                                                                                    | 27    |

Not carried over, because only a browser needs them: `BrowserCompatibilityGate`, `DesktopAppSettings`
(the offer to install the app), analytics, `browser_surface.rs`, `memory.rs` and every script that
bridges WebView2 to the shell. The narrow phone layout is not carried over either; the window has a
minimum size.

## Known problems

- **s&box hides its pointer from the player while it is shared.** Today's app does the same, and
  Counter-Strike 2 does not. Whole screens now use Desktop Duplication, which has not been tried on
  Windows. Issue 14 owns the result.
- **An echo** was heard with one computer's speakers beside the other's microphone. A simulation of
  that loop reproduces it. Issue 00 confirms it with headphones.
- **Every feature is built twice from now on.** A web feature added while this work runs has to be
  added here too. Issue 29 compares the two before anyone is moved.

## How the work runs

1. Issues are done in order, one session each, on `native-desktop`.
2. A session reads its issue, the comments on the issue before it, and this document.
3. The work is one commit once its checks pass. The maintainer pushes. `main` is not touched.
4. The session ends with a comment on the issue: what was built, what was decided, what could not be
   tried, and the commit. A lasting rule goes in `apps/native/AGENTS.md`, not only in the comment.
5. An issue that does not fit in one session is split in two. It is never closed half done.

### Checks for every issue

- `cargo fmt --check`, `cargo test --locked`, `cargo clippy -- -D warnings`
- The live call test with real browsers, whenever sign-in, realtime or media changed
- `npm run typecheck && npm test`, whenever TypeScript changed
- The Windows build on GitHub, after the maintainer pushes

Only a person at a Windows 11 computer can judge real devices, games, Task Manager, the installer,
updates and Narrator. Those results are recorded on the issue.
