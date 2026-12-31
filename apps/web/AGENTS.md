# Web Client Instructions

These instructions apply to `apps/web`. The repository-level `AGENTS.md` also
applies. Files under `src/lib` have additional media and helper guidance in
`src/lib/AGENTS.md`.

## Responsibilities and Structure

The web workspace owns the React application, routing, browser session state,
localized presentation, media UI, and client-side Socket.IO/WebRTC lifecycle.

- `src/App.tsx` is the small application composition root. It wires focused
  controllers together, mounts authenticated runtime audio once, and delegates
  route rendering; do not move feature markup or reusable algorithms into it.
- `src/app` owns route-level contracts plus focused session, workspace,
  realtime, and listener-preference lifecycle controllers. A controller must
  represent one lifecycle concern rather than hide the application in a
  catch-all hook.
- `src/features` owns route and domain surfaces for authentication, chat,
  voice presentation, and owner administration. Feature surfaces receive
  explicit feature props rather than the complete application shell contract.
- `src/components/shell` owns authenticated chrome shared across routes;
  `src/components/ui` owns small reusable presentation primitives and icons.
- `src/components` contains focused reusable UI surfaces.
- `src/lib` contains pure state helpers and browser integration modules.
- `src/api.ts` is the typed HTTP boundary.
- `src/socket.ts` is the typed Socket.IO client boundary.
- `src/lib/i18n.ts` is the source of English and Turkish UI strings.
- `src/styles.css` owns layout mechanics and interaction geometry;
  `src/visual-refresh.css` owns theme tokens and screen presentation, and the
  whole of the wide shell, the dock and the call area, geometry included.
- `test` uses the Node test runner after TypeScript compilation. Some tests
  intentionally assert source or CSS structure where browser geometry is not
  available.

Use React 19 and existing platform APIs. Do not add a component, menu, styling,
icon, animation, state-management, or media dependency without an explicit
requirement.

## Settings and External Preview Privacy

- The clock preference is Device-local and has exactly `Auto`, `12-hour`, and
  `24-hour`. `Auto` follows the browser's Device locale independently of the
  Voxly interface language. Every wall-clock surface uses the shared formatter;
  relative-time copy is unchanged.
- External preview choices are Device-local and keyed by Account. YouTube,
  X/Twitter, Vimeo, and Spotify start enabled and remain separately
  controllable; `Enable all` and `Disable all` only update those four values.
- A disabled Provider creates no iframe or other Provider resource until the
  viewer chooses `Show once`. That grant is preview-specific and lasts only for
  the current room/page lifecycle. The author/owner suppression flag wins and
  must never expose a reveal action.
- The disabled-preview row uses ordinary privacy language and links directly
  to the Privacy settings section. Instagram, Facebook, Threads, and every
  other Meta URL remain ordinary links with no Meta SDK, frame, image, metadata
  request, or CSP origin (ADR-0018).

## Authentication and Navigation

- Resolve session-dependent entry forms before mounting them. Protected startup
  keeps the current shell geometry until session, RTC, and server/room loading
  have resolved; recoverable errors must remain reachable. Desktop readiness
  follows that same boundary. Apply saved theme before mounting React.
- Invite, claim, Device-link, recovery, and desktop approval routes share the
  account-entry frame while retaining their separate authentication lifecycles.

- Route initial session lookup and successful invite/access/owner claims
  through the authentication request gate, including reconnect checks. A stale
  response must not overwrite a newly authenticated user; invalidate requests
  on unmount. Confirm a current reconnect-check 401 with one fresh `/api/me`
  lookup. Clear authentication only after a second current 401; retain it on
  successful verification or network/server failure. Generic 401 copy describes
  unavailable browser access without attributing it to another Device.
- Invite links carry the token in the fragment (`/invite#<token>`), which no
  request or proxy log sees; keep reading the older `/invite/<token>` shape, and
  replace the address with `/invite` once the invite screen holds the token.
- An invite route shows the invite card: the Server's letter mark and name,
  member and online counts, expiry and remaining uses, and one Join. A
  signed-in visitor joins with that one press; nothing is accepted on load.
  Share one in-flight accept per token, and use the returned `serverId` for
  both success and `already_server_member` navigation.
- After an existing user accepts an invite to another server, fetch the complete
  accessible server list and the invited server's rooms before leaving the
  invite surface. Replace the switcher state with that response, preserve the
  user's earlier server options, and open the invited server's first text room
  or first available room.
- Resolve the displayed invite target from the current server name at link-open
  time. Do not embed or retain a stale server name in the invite URL; fall back
  to generic invite copy when preview validation fails.
- When an authenticated invite is generically invalid, fall back to the first
  usable accessible server; keep the recoverable invite error surface when no
  active server exists. Never infer the invite's server in the browser.
- A card opened from a link has no token field: the token stays in component
  memory. Only `/invite` with no token shows a paste field.
- For a visitor with no session, Join first asks "new to Voxly" or "already
  have an account", as equals (`lib/inviteJoin.ts`). New asks for the nickname,
  plus Turnstile when configured, and only then accepts. Already runs the
  embedded `LinkCodeClaim`, with `RecoveryRedeem` as a quieter fallback whose
  cost is stated first. On success it accepts as that Account and reloads into
  the Server, because startup resolved the page as signed out (ADR-0036).
- Join never tries the desktop app: most members use a browser and have none.
  On a Windows browser with no session, "yes, I have an account" shows Open in
  the Voxly app above the Link code, and the card prepares the Invite hand-off
  as that screen opens, because a browser opens another app only from a press.
  The button opens `voxly://open?origin=…&launch=<id>`. The browser shows
  "opened" only when `GET /api/invite-launches/:id` says the app read the card;
  it never guesses from focus. After five seconds without an answer it points
  to the code, and a late answer still wins (ADR-0036).
- Inside the desktop app, a launch id is first asked about as an Invite
  hand-off. An Invite opens `/invite#launch=<id>` in the Account the app
  holds; only an unknown id continues as an ADR-0027 sign-in.
- `LinkCodeClaim` and `RecoveryRedeem` are parts, not screens. The `/link-device`
  and `/recover` screens frame them and keep their own full-reload behaviour.
- Concurrent access-claim requests for the same token share one Promise and one
  HTTP request. Remove failed requests from the cache so a real retry is
  possible.
- A successful access claim uses the returned `serverId`, refreshes RTC
  configuration, loads server and room state, then leaves `/access/claim`.
  Prefer the first text room, then any room, then the authenticated root.
- Remember last-used text and voice rooms independently per server in versioned
  local storage. Ignore malformed data and fall back when a remembered room no
  longer exists.
- Derive visible rooms, the current route room, history requests, and fallback
  navigation only from rooms belonging to the active server. A stale room list
  from the previously selected server must render no channel or message while
  the next server loads. Owner-panel navigation and the phone's logo open
  what `landingRoom` picks for that server, never a hard-coded room ID.
- Every Server's channel list is kept in memory (`lib/serverChannels.ts`),
  tagged with the Account that loaded it, so a switch draws from memory on the
  click and refreshes behind it. A list younger than `freshChannelsMs` is not
  fetched again; a reconnect refetches every stored list. Only a Server never
  loaded waits, and after the first workspace has drawn it waits inside the
  shell: the whole-app skeleton belongs to startup alone.
- The channel a switch opens (`landingRoom`) is one choice, shared by the click
  and by the background fetch of each other Server's opening channel history.
  That fetch never marks anything read: only the visit's own load sets the
  watermark `markRead` waits for. A text room whose history has not arrived
  shows loading rows, never the empty-room copy.
- When a channel leaves a member's list (deleted, turned Hidden, or the Server's
  access revoked), drop everything held for it: history, preload, context,
  watermark and outbox (`forgetRooms`). Read access does not outlive access.
- A room that closes the microphone overrides the join default as well as an
  explicit request, and the toggle refuses while the member is in it — the same
  guard owner mute uses. Show the control locked; an enabled control the server
  will not honour reads as a bug.
- In a browser, Idle marks a member and never moves them. The browser sees
  input only inside its own window, so a muted player in a fullscreen game and
  someone who walked away produce the identical signal, and no threshold
  separates them. The costs of confusing them are not symmetric: failing to flag
  an absent member leaves a stale name in a list, while acting on a present one
  pulls them out of the conversation and mutes them, in a window they are not
  looking at. A dot is the only consequence that guess earns.
- The desktop app removes the guess, so only there does a long Idle also park
  the member in their Server's AFK room (ADR-0040). The move waits for the
  Server's AFK timeout and never less than 30 minutes; it is measured from real
  input, so a locked machine shows Idle at once without hurrying the move. It is
  enabled by the first desktop activity signal, not by the bridge existing,
  because only Windows samples. It runs through the same join an owner's move
  uses, and a Server with no AFK room moves nobody.
- Moving a member between voice rooms is an owner action, taken deliberately,
  and it reaches the target as an instruction rather than a state change: the
  client owns the peer connections, so it carries the move out through the same
  join it would have performed itself.
- Idle is measured on the member's side, never from socket liveness: a tab that
  is open, connected, and untouched is exactly the case AFK exists for, and the
  server cannot tell that apart from someone listening. Speaking counts as
  presence. In the desktop app, input anywhere on the machine counts too, and a
  locked machine is Idle at once; that arrives as a fixed `active` or `away`
  through the voice bridge, and a browser keeps relying on its own window
  (ADR-0035). A new connection starts out online, so an idle that is still true
  is said again on reconnect.
- The idle window is the owner's setting for the server whose voice room the
  member occupies, not the one they happen to be looking at — voice outlives
  navigation.
- Away status is reported independently of the move: the directory dot applies
  to a member with no voice room to be moved out of. Send transitions only; the
  socket is not a heartbeat.
- Presence is four states in the member panel — online, Idle, Do Not Disturb,
  offline — each with its own colour, a shape that does not rely on colour, and
  an accessible name. Offline is the absence of a presence entry, so a status
  update may only modify a member already listed. Invisible is never one of
  them: the server reports an invisible member as offline, and only their own
  row and dock avatar say Invisible. Their own row sits under Offline, where
  everyone else sees it.
- The Status picker lives in the dock's account card as one row naming the
  current Status, which opens a flyout: Online directly, and Idle, Do Not
  Disturb and Invisible each through a duration submenu (15 minutes, 1, 8 and
  24 hours, 3 days, Forever). The client holds no copy of its own: it
  shows what the server last sent in `presence:choice`, and the server ends a
  timed Status. With Online picked, your own dot follows what the server
  measured, so you see the Idle everyone else sees.
- Unread state follows Server Message Notifications below. Its persistent
  private cursors do not expose read receipts to other members.

## Browser Compatibility Gate

- Run browser compatibility gates outside `App` so a blocked environment never
  starts session requests, Socket.IO, WebRTC, or authenticated application
  lifecycle hooks.
- Block only user agents containing the case-insensitive
  `Valve Steam GameOverlay` marker. Do not treat ordinary Chromium user agents
  or `Valve Steam Client` as the Shift+Tab overlay.
- The Steam GameOverlay surface is a non-dismissible full-screen explanation
  with equivalent English and Turkish copy. Direct users to copy the current
  address into a regular Chrome, Edge, Firefox, or Safari browser.

## Member and Owner Surfaces

- The member directory includes active memberships and presents online members
  before offline members. While loading, keep known live/current users visible.
- Directory and nickname updates may replace an existing online presence entry
  but must never add an offline member to the online list. Only authoritative
  presence snapshot/online events may promote a member to online.
- When an online snapshot has not loaded, derive the current user's fallback
  identity from the selected server directory before falling back to the global
  account nickname. Preserve the server-scoped self nickname while realtime is
  disconnected.
- Member-safe directory data is limited to user ID, nickname, Mention code, server role, the
  member's `roleIds`, and whether the account is a Bot. Do not reuse owner moderation
  records as a public directory response.
- A Bot is listed with the members it sits among, marked with a visible text
  badge and a title that says what it is — not an icon alone, which reads as
  decoration next to a nickname. It is named a Bot in the role line rather than
  a user, and it carries no second role tag.
- A Bot is left out of every member count, anywhere one is shown, while staying
  in the list itself. It is always present and never joined, so counting it
  inflates the one number a member reads as "how busy is it". A new surface that
  counts members inherits this rule; the count is over people, the list is not.
- Offer a Bot the voice actions it can be the subject of — mute, deafen and
  disconnect — and withhold the ones that presuppose a person: kick, ban, Roles,
  access link **and a move**. Do it in every surface that presents them:
  both sidebars and Server settings. The server refuses all five for a Bot, so
  offering them would be a menu of guaranteed errors — and the client hiding them
  is presentation, never the enforcement.
- A move is the one that reads like it belongs on the other list, so gate it on
  `canMovePerson` rather than on the voice answer beside it. The bot is
  summoned into a room by somebody in it and never pushed sideways; ADR-0010
  records what each half of a move would otherwise do. Mute and disconnect are
  honoured by the bot process itself (ADR-0009).
- The normal server switcher is navigation for owners and members. Creating a
  Server belongs to the owner panel's installation overview; deleting one to
  Server settings › Delete server, the Server owner's alone.
- Show the Voxly mark once in authenticated navigation: in the workspace rail
  on desktop and the top bar on narrow screens. The channel rail places the server name beside a visible invite action.
  Server switching uses letter avatars in the workspace rail; on phones, it
  opens alongside the channel drawer with an explicit close control. The active server
  name remains visible in the channel rail header, as the button that opens the
  server menu.
- A Server's icon in the workspace rail carries a speaker badge at its
  top-right, clear of the unread count at its bottom-right: `--success` green while the
  member is in one of that Server's voice channels, graphite while somebody
  else is, and none otherwise (`lib/serverVoiceActivity.ts`). It reads only the
  voice channels in that Server's own channel list, whose rosters the server
  sends only to members who may read the channel, so a Hidden channel never
  lights it. A Bot alone is not somebody in voice. The client asks for every
  loaded Server's rosters, not just the viewed one's, and the icon's
  accessible name says which of the two it is.
- **The server menu** (design decision 14) opens from the Server's name in the
  channel rail and from a right-click, Context Menu key or Shift+F10 on its
  icon in the workspace rail: one menu, keyed `server-menu:<id>`, rendered by
  the workspace rail. Its items come from `serverMenuItems`, read off the
  Server's reported `permissions` — Server settings when any section is
  reachable, Invite people on Create invites, Create channel and Create
  category on Manage channels — followed by the
  notification mutes. An item for a Server not on screen switches to it first.
  Invite people opens the rail's invite popover, and the create items open the
  channel organizer's form, so each has one implementation.
- **Server settings** (decisions 15 and 20) is a full-screen window over the
  shell, below the shared menu layer so a member menu inside it still draws on
  top. Its sections come from `serverSettingsSections`: Overview on Manage
  server; Roles on Manage roles; Members on Manage members, Voice moderation or
  Manage roles; Invites on Manage invites; Bans on Manage members; and, under
  an "Owner only" heading, Access links and Delete server. It recomputes
  them from the live `ServerSummary`, so a lost Permission closes its section
  and an empty list closes the window. Escape closes it unless a dialog or menu
  inside it is open. Under 900px it is two steps: the section list, then one
  section full-screen with a named back button that returns focus to that
  section's entry.
- Keep selected-server settings and destructive actions separate from the new
  server creation section. Creation fields affect only the new server.
- Members holding Manage channels get the rail's channel and category actions,
  dragging, the background create menu and the Channel access dialog, read from
  the summary's `permissions` exactly as the server checks them; a channel's
  own actions appear only on channels they can enter. They rename
  text and voice channels through the shared channel action menu
  and focused dialog. Acknowledged names update in place; IDs and calls survive.
- Uncategorized channels render under one text heading and one voice heading,
  preserving saved order within each type. Layout moves use that displayed order.
- Server settings › Overview owns server renaming. Trim and enforce
  the server's 2–64 character contract, update local navigation from the HTTP
  acknowledgement by changing only the summary's name, and apply scoped
  realtime name updates to the matching server summary without disturbing
  other memberships.
- Server settings › Invites (Manage invites) lists active invites only, with
  Revoke: the Inviter by nickname in that Server and Mention code, the label and
  short reference, uses, and a countdown to expiry that drops the row at zero.
  The ticking digits are hidden from assistive technology, which reads the date.
  Who joined with an invite is in the Audit log (ADR-0042). The invite composer
  offers "Never" only with Manage invites.
- Invites, access links, membership actions, and history operate on
  the Server whose settings are open; do not reintroduce a target selector.
- Invite expiry and maximum uses are independent selects. Show used/limit and
  remaining capacity from server counts; a partially used active invite remains
  revocable, while expired, exhausted, or revoked links are inactive.
- Default invite creation to one day and one use. Offer only the approved
  duration and capacity presets plus an independent unlimited option for each;
  do not recreate a client-side hours contract.
- Newly generated invite and access links are masked in owner surfaces by
  default. An accessible eye control may reveal and hide the complete link;
  copy actions always use the complete one-time value. Masking is presentation
  only and must not place a transformed value into the clipboard or API state.
- Every invite is created through the one composer in the rail's invite
  popover, which the server menu's Invite people also opens, so the label,
  expiry, capacity, and masked-link contracts have one implementation.
- A dashed "+" after the last server in the workspace rail opens the join
  dialog for every member. It only joins: one field, read by
  `parseInviteInput`. This Installation's Invite opens the invite card, so there
  is one Join path. Another Installation's Invite is named by its host and
  handed off (a new tab in a browser, the address to add from the Voxly home in
  the desktop app), never joined here (ADR-0036).
- The rail invite affordance appears only when the active server summary's
  `permissions` include `createInvites`. The client reads `permissions` and
  `rank` as the server reported them (`GET /api/servers`, refreshed from
  `GET /api/servers/:serverId/roles` on every `server:rolesChanged`) and never
  works a Permission out from Roles (ADR-0038). There is no per-member invite
  switch and no Inviters figure; a member's role line names their highest Role.
- The member list gathers online members of each Role shown separately under a
  `ROLE — n` heading, highest first, each member once under their highest such
  Role; everyone else online stays under Online and offline members under
  Offline (`groupOnlineByRole`). Names in the list and on chat messages take
  their Role colour (`memberColor`), and the Profile card and the dock's
  account card list the member's Roles as `RoleLabels`. Message rows and cards
  read the Roles from `ServerRolesContext`, provided by the app chrome.
- Giving or removing a Role, and saving a Role's editor, shows the change on
  the press and replaces it with the server's answer; a refusal takes back only
  the guess, never a refresh that landed meanwhile. Permissions themselves are
  never guessed: they arrive from the server as before.
- Roles are given from **Roles ›** in the shared member menu, in both sidebars
  and on the stage, through `memberRolesMenu` so the rows cannot differ. It
  appears only when the viewer holds Manage roles and the target is neither an
  owner nor a Bot and sits strictly below the viewer's rank, and only when some
  row is left to toggle. Every Role is listed highest first with a checkbox,
  a colour dot and its name; `@everyone` is ticked and locked ("Everyone has
  this role"), Admin is locked for anyone but the owner, and a Role at or
  above the viewer's rank is locked ("You can only manage roles below yours").
  A seeded Role with a null name shows its localized name: `@everyone`, Admin,
  and Davetçi / Recruiter.
- Server settings › Roles (Manage roles) lists the Roles highest first with
  their member counts (people only; `@everyone` counts everyone) and Create
  role, which makes "new role" and opens it. Movable Roles reorder by dragging
  and by named Move up / Move down buttons that give the same order
  (`moveRole`, `dropRole`); Admin and `@everyone` never move, and a Role at or
  above the viewer's rank neither moves nor is passed. Dragging runs from the
  row's grip on pointer events, never HTML5 drag, which touch never fires; the
  grip alone takes `touch-action: none`, so the rest of the row still scrolls.
  A move shows at once (`rolesInOrder`) and the next builds on it: one reorder
  is in flight at a time and only the latest waiting order follows it, so a
  quick second press neither repeats the first nor undoes it. The Role editor has the
  Role list with a back button and **+**, and tabs Display (name, a palette
  colour as a named radio, the separate-group switch, Delete with
  confirmation), Permissions (one named switch with its description per
  Permission, a search, Clear permissions) and Manage members (add and remove,
  by the same rule as Roles ›). `@everyone` shows Permissions alone. A Role the
  viewer cannot change shows why and disables its controls; Administrator's
  switch is the owner's alone, and a Permission the viewer does not hold
  cannot be switched on, saying why.
- Server and channel deletion keep exact-name confirmation and server-side
  protection against deleting the final owner server or final protected
  channel.
- A local user's row never has an output-volume slider. Remote voice
  participants share one listener-owned volume state across the stage, left
  rail, and right member panel.
- Ordinary members receive personal volume controls only. Disconnect, kick,
  ban, unban, and destructive channel actions remain permission-gated.
- Left-rail voice participants and right-panel directory members reuse the same
  member action menu and confirmation flow. Remote volume remains available to
  listeners; disconnect, kick, ban, and nickname actions appear only when the
  current server role and target member permit them.
- On a wide screen the dock is one card at the foot of the workspace and channel
  rails: connection, call buttons, then the account. It is a row of the shell's
  grid, not a fixed layer, so its real height is reserved and no channel is ever
  behind it; add no height constant to make room for it. The chat, the call and
  the member panel reach the window's foot. Rows with nothing to say take no
  space, and their live regions stay in the document.
- The dock's account chip is the avatar with the name this Server reads beside
  it and the Status under the name; either half opens the card, and both lines
  truncate. Under 560px the Status line goes and the name stays.
- The dock's account card reads like a profile card: avatar with its presence
  dot, nickname, and this Server's Mention code with an Owner badge; then a
  section with the Status row, Edit profile, Settings and (for owners) Owner
  panel; then Copy mention code and Log out, last. It closes on outside input
  and Escape, and counts its portalled Status flyouts as part of itself.
- The Profile dialog is reached from the card's Edit profile row and from the
  Profile entry at the top of Settings' navigation, which carries an
  external-link mark because it opens over Settings rather than switching
  section. It is a native modal `<dialog>` rendered as Settings' sibling, never
  inside it: React portal events bubble through the component tree, and Settings
  closes on a mousedown that reaches its backdrop. It answers Escape with
  `preventDefault`, so closing it leaves Settings open and the next Escape
  closes Settings.
- Settings offers the desktop app twice: a labelled row at the foot of the
  navigation, in reach from every section, and a card of its own above the
  Devices list. Both share one `useDesktopLaunch`, so opening Settings prepares
  one launch and shows one approval dialog. The navigation row appears only in a
  Windows browser and leaves under 720px, where the navigation is a scrolling
  strip; the card stays. Neither exists inside the desktop app. The buttons use
  `aria-disabled`, not `disabled`, so focus can return to them.
- The dialog previews the Profile on the left and lists every Server the
  Account belongs to on the right, each with its own nickname field whose
  placeholder is the account nickname. An emptied field saves as `null` and the
  account nickname shows through. Any unsaved field raises a Save/Reset bar, and
  every way out (close button, Escape, backdrop, cancel) is refused until the
  member saves or resets: the bar blinks red, shakes unless reduced motion is
  requested, and says why. A failed save keeps that row's edit and marks it.
- Kicked members disappear from Server settings › Members; banned members
  stay listed under › Bans for Manage members holders to unban.
- Nicknames are server-scoped presentation. A member may set or clear their own
  nickname on any Server they belong to; Manage members renames someone strictly
  below the viewer, never an owner. Keep the global account nickname unchanged and update directory,
  presence, voice, loaded messages, owner surfaces, and the local account chip
  from the effective server nickname.
- Renaming one member from a member menu uses the shared accessible nickname
  dialog. It and the Profile dialog both trim input to the server-enforced 2–32
  character contract and apply acknowledged HTTP and scoped realtime updates
  without duplicating cached users.
- The shared nickname dialog focuses and selects its input once when it mounts;
  the Profile dialog, which holds a field per Server, focuses its close button
  instead. Keep Escape
  handling in a separate lifecycle so parent or realtime rerenders never reset
  the user's selection, cursor position, or controlled input value.
- A member requests deletion from `Account & devices` by typing the global
  Account nickname and acknowledging permanence. Show pending, rejected, or
  cancelled state and the server-enforced retry wait; the Account stays usable
  until approval.
- The Installation owner alone sees global `Deletion requests` and `Accounts`
  sections. A new request produces one persistent danger notification and a
  pending-count badge; reloads may refresh the badge but must not replay the
  notification. Direct deletion requires the exact global nickname plus a
  second permanent-action confirmation.
- The owner panel covers the whole installation and nothing about one Server
  (decision 16): an installation overview (creating a Server), `Deletion
requests` and `Accounts`, under one `Installation` heading, with a label
  saying it covers every Server and no Target server picker. Only the
  Installation owner opens it; the account card offers it to them alone. Its
  `Back to chat` button and logo open what `landingRoom` picks, so they also
  work in a Server with only voice channels. An Account's details show the Invite each Membership
  joined through and the people its Invites brought in, grouped by Server;
  every name but a Deleted account's opens that Account, and the heading takes
  focus again.
- A Deleted message or reply author renders from the explicit shared deletion
  flag as localized `Deleted member` / `Silinmiş üye`, with a neutral avatar.
  Never retain or infer the former nickname in browser state after the scoped
  deletion event.

## Chat Interaction Contract

- The composer and message editor share the local emoji picker and Mention
  selector. Keep selection ranges through edits, trim rebasing, outbox retries
  and reply excerpts; editing a generated label turns it into ordinary text.
- Resolve person Mentions by identity, with nickname-only labels and Mention codes
  retained in suggestions and the Profile card. Include offline active people;
  derive online status only from authoritative presence. Collective labels use
  frozen server recipients for highlighting and preserve normal notification gates.
- The emoji picker is an `AnchoredPopover` beside the button that opened it:
  search on top, group tabs down the left, and the pointed emoji's name at the
  foot. It opens on Recently used, then every catalogue group under a
  sticky heading, with a tab per group that jumps to it and follows the scroll.
  A search folds the groups into one list matching English and Turkish words.
  Recently used is Device-local (`lib/recentReactions.ts`), holds catalogue
  glyphs only, and also feeds the message toolbar's three quick reactions.
- Message reactions use the shared catalogue and kind ceiling. At the ceiling,
  existing groups remain joinable and removable. Render reaction glyphs at 20px,
  counters at 12px, and controls at least 32px tall (44px on phones/touch).
  Wrap groups instead of widening the message viewport.
- Manage messages holders can clear one entire emoji group or every reaction in
  one click without a confirmation dialog; ordinary members can remove only
  their own. Gate pin and reaction-moderation controls on Manage messages.
- Pinning and unpinning ask first, showing the message (`PinConfirmDialog`);
  holding Shift skips the question. The pinned messages open as an
  `AnchoredPopover` under the header's pin button, with Jump and, for Manage
  messages holders, unpin on each entry.
- Pinned messages load independently of recent history. Old destinations open
  their own bounded context window, preserve scroll and unseen arrivals, and
  provide a return to latest. Context/pin fetches never advance read watermarks.
  Reaction snapshots reject older versions, including late HTTP responses.
- Preserve native context menus on message and preview-header anchors. Other
  message surfaces retain the permission-filtered custom menu and ellipsis.
- The message menu runs four quick reactions and Add reaction, then Edit and
  Reply, then Copy and Pin or Unpin, then the clearing and deleting rows, with a
  separator between groups.
- Because that menu replaces the browser's, it always carries Copy: "Copy
  selection" when the right-click came with a selection touching the message
  (read when the menu opens, and copied whole across messages), otherwise "Copy
  text", the body as it reads on screen. Welcome
  and Pin notices have no body and no Copy.
- Copying from the message list, by key or by menu, takes only what people
  wrote (`copiedMessages`): the selected part of each body, and each author's
  name once per run when several messages are selected. Times, the edited and
  pinned marks, reactions, reply quotes and previews are left out; a mark drawn
  inside a body carries `data-copy-skip`.
- Editing opens at the row's full width and its text's height, with the caret at
  the end, and grows to half the visible screen before scrolling inside.

- Enter sends a non-empty draft; Shift+Enter inserts a newline; IME composition
  never sends. The send button uses the same guarded submission path.
- A Draft lives in `lib/composerDrafts.ts` memory, per account and channel, so
  it outlives the channel-keyed chat screen. Never move it to `localStorage` or
  any other storage: an unsent message on disk reads as keystroke logging. Show
  no reminder or marker; an emptied composer keeps nothing to restore.
- Mention and emoji insertion go through the browser's own `insertText` so
  Ctrl+Z still reaches earlier typing; assigning a new value through React wipes
  the field's undo history. Undo and redo restore the Mentions a recent text
  had, so an undone deletion brings back a real Mention, not plain text.
- Submission never waits on the network. The draft clears immediately, the
  composer and send button stay enabled, and an in-flight message must not gate
  the next Enter; a gated composer discards keystrokes instead of queueing them.
- An unacknowledged message renders from the room outbox, not from history. It
  carries a local id so it can never collide with the `message:new` broadcast
  the author receives for their own write, and it is replaced by the server copy
  on acknowledgement.
- Deliveries are serial per room so composed order survives a slow link. A
  failure marks that message alone; it stays visible with localized retry and
  discard actions rather than disappearing or blocking the composer.
- An unsent message has no server id, so it offers no edit, delete, link, or
  rich-preview affordance.
- Message rows run the full width of the list. Their actions float over the
  row's top edge in a toolbar revealed on hover and focus: three quick
  reactions, Add reaction, Edit (when permitted), Reply and the ellipsis. It
  is one Tab stop with arrow keys along it, and it never reserves a strip of
  the row. The add-reaction chip appears only beside existing reactions.
- Reply is available to every reader, from the toolbar and from the same
  permission-filtered menu, which also offers Add reaction so reacting never
  depends on hover. Edit and delete stay gated.
- Consecutive messages from one author within seven minutes on the same local
  day share one avatar and name (`continuesGroup`); the gutter shows the time on
  hover and the row keeps its author and time for screen readers. A reply,
  Welcome notice, Pin notice or deleted author always starts a new group.
- A Welcome notice renders as one line in place of an author and body: an arrow
  where the avatar would be, the viewer's own sentence with the nickname set
  apart, and its time. Everyone but the member it welcomes gets one wave button,
  hidden once their wave is in the loaded history or the server answers 409. It
  offers no edit. A reply to a notice quotes what happened, not an empty body.
  The switch and channel live in Server settings › Overview.
- A Pin notice is one line too: a pin where the avatar would be and the viewer's
  own sentence, where "a message" jumps to the pinned message (plain text once
  that is deleted) and "pinned messages" opens the list. It offers reactions,
  reply and delete, never edit or pin.
- A reply renders its quote from `replyToMessageId`, not from `replyTo`. A
  target that has been deleted keeps the strip and says so; silently demoting
  the message to an ordinary one loses the fact that it was an answer.
- The quote is one clipped line and never wraps. Starting a reply focuses the
  composer; Escape and the strip's own control both cancel it.
- Jumping to a quoted message marks the destination as well as scrolling to it,
  and any selector built from a message id is escaped.

- Keep the header and composer stable. The message history is the only vertical
  scroll owner in the text room.
- Auto-scroll appended messages only when the reader is already within the
  near-bottom threshold. Otherwise preserve `scrollTop` and show the localized
  new-message control until the reader returns to the bottom.
- Room changes and initial history load start at the newest message. An edit or
  duplicate realtime delivery is not a new append and must not force scrolling.
- Message actions use the same permission-filtered custom menu from right-click
  and the hover/focus/touch ellipsis. Keep menus viewport-clamped and close them
  on outside input, Escape, or action selection.
- Keep message creation time unchanged after edits. Show the localized edited
  marker beside it and expose the full local edit date and time.
- A message created on the viewer's current local calendar day shows only its
  localized time. Older messages show a localized date containing day, month,
  year, and time; do not compare UTC date strings to decide whether it is today.
- Linkify only valid `http:` and `https:` URLs. Render them as React text and
  anchors with a new browsing context plus `noopener noreferrer`; never inject
  message HTML or turn other protocols into clickable content.
- A plain left click on this Installation's invite link (`parseInviteInput`
  says `here`) opens the invite card in place through history, never a new
  window: the desktop shell hands every new window to the default browser,
  where a cookieless join made a second Account (ADR-0036). Modified and
  middle clicks keep their native meaning; another Installation's invite is an
  ordinary link.
- Rich previews are derived from message links for the explicit YouTube,
  X/Twitter, Vimeo, and Spotify provider allowlist. Deduplicate provider items,
  render at most four previews per message, sandbox provider frames, and leave
  every unknown site as an ordinary link. This is link-preview presentation,
  not a webhook or server-side metadata fetch.
- A preview close action is visible only to the message author or a Manage
  messages holder. Require localized confirmation, keep the original link, and
  apply the server-acknowledged suppression so realtime viewers and later
  history loads agree. Multiple previews are suppressed independently.
- Preserve existing message ownership and moderation permissions in both the UI
  and API handling.

## Profile Card and Popovers

- A person's name or avatar opens their Profile card in chat, Mentions, notices,
  reaction details, the member list, voice rows and call tiles. Use
  `PersonButton` for a name; an avatar's click is a pointer shortcut beside it.
  Every member menu also starts with Profile, which is the way in from a camera
  tile, where a click enlarges the picture. A Deleted account opens nothing.
- `AppChrome` owns the one card and opens it through `ProfileCardContext`; do not
  mount another or thread props to it. It closes on navigation and drawer
  changes. What the directory knows draws at once; `fetchMemberProfile` fills
  in the rest, a failure offers a retry, and a 404 reads as a Former member.
- The card's ellipsis is the member's ordinary menu (`useMemberMenu`), so it can
  never offer a different set of actions. Mention appears only where the viewer
  can write and that person can read; your own card offers Edit profile instead.
- Draw a person's avatar with `Avatar`, or in a list with a box of its own with
  `avatarTint` and `is-tinted`. Its colour comes from the Account id
  (`avatarColor`) and is the same in every Server. Colour is a hint, never the
  only signal, and grey means nobody is behind it.
- `AnchoredPopover` is the one popover for the card, the pinned messages and the
  emoji picker. It sits just under `--layer-menu`, so a menu or confirmation
  opened from it draws above and answers Escape first. At 900px and below it is
  a sheet at the foot of the window: Tab stays inside it, and its scrim closes it
  on the click, so the tap never lands on what was covered. Closing gives focus
  back to what opened it; a popover opened from a menu row names that control in
  its anchor's `returnFocus`, because the row is gone by then. `ChatDialog` remains for reaction details
  and Music.

## Context Menus and Layering

- Sidebar rows with actions open the shared portal menu from secondary click or
  ellipsis. Server avatars omit the ellipsis: retain secondary click and keyboard
  menus, and expose Server notification actions through the server menu, which
  the Server-name header button opens at every width. Left-rail voice-participant rows are the deliberate exception on a
  fine pointer: hide their ellipsis in CSS to preserve status-icon symmetry,
  keep the row focusable, and open the same menu with secondary click, the
  Context Menu key, or Shift+F10. Rows without actions retain the browser
  context menu.
- Render that ellipsis into the document on every device and take it away with
  a pointer query, rather than withholding it from the markup. A coarse pointer
  has none of the three ways in above, and the row carries a member's own two
  silences, a listener's volume and an owner's moderation — so it gets the
  ellipsis back and the symmetry gives way. On a coarse pointer, sidebar
  triggers are 36 pixels, and the message toolbar shrinks to its ellipsis alone,
  always visible at 36 pixels: there is no hover to reveal the rest, and its
  menu carries every toolbar action.
- Compute row action availability from target-specific permissions after all
  filters are applied. Do not render an ellipsis or custom context menu when the
  resulting menu would contain no action.
- Anything portalled to the document body and opened from inside a drawer sits
  on `--layer-menu`, above `--layer-drawer`. Below it the surface still opens,
  still traps the next tap, and is drawn behind the drawer and its scrim — on a
  phone that reads as a control that does nothing. This covers the shared menu
  and the rail's invite popover; the dialogs above them keep `--layer-modal`.
  A small dialog is built on `ModalDialog` (`components/ui/Dialogs.tsx`), never
  a hand-drawn `confirm-backdrop`: the shell renders through `ModalPortal`,
  closes on Escape and outside presses unless busy, keeps Tab inside, and only
  the topmost modal answers a key. Drawn in place, a dialog shares the stacking
  context of whatever opened it — the rail's Join dialog was drawn under the
  channel sidebar, and one opened from the drawer lands taps on the scrim.
  `test/modal-dialog.test.tsx` fails any backdrop drawn without a portal. Dialogs focus once per opening; an effect keyed on a
  caller's inline `onCancel` re-runs on every realtime re-render and pulls
  focus out of the field being typed in, closing a phone's keyboard.
- Menu rows are a label with its mark at the right end, laid out as a centered
  flex row, so every label starts in one column whether or not its row has a
  mark. Related rows sit together and `MenuSeparator` divides the groups; rows
  that remove something come last, in the danger colour.
- Only one sidebar menu may be mounted at a time. Opening another replaces the
  current descriptor before the next overlay renders.
- Measure root menus and submenus against the viewport with Floating UI. Prefer
  a right submenu, then left, below, or above; constrain oversized panels and
  scroll inside them. Treat portalled submenu panels as part of their parent.
- Outside pointer input, Escape, navigation, drawer changes, and action
  selection close the menu. Escape in a submenu closes that submenu first. Escape restores focus to the ellipsis trigger when
  that trigger opened it.
- Keep the ellipsis keyboard- and touch-accessible, visible for coarse pointers,
  and exposed on hover/focus for fine pointers.
- Preserve the 4-pixel gap between a channel surface and its owner-action
  trigger. Long labels must truncate without displacing actions.
- A submenu of checkbox rows (Roles ›) stays open while its rows are toggled:
  a row calls its action and never closes the menu. Its rows are
  `menuitemcheckbox` with `aria-checked`; a locked row is `aria-disabled`
  rather than `disabled`, so arrow keys still reach it and its reason is read
  (`aria-describedby`) and shown on hover (`title`). → opens a panel of rows as
  it opens a flat list, ← and Escape close it back to its trigger, and Space
  toggles the focused row.
- Keep destructive confirmation state with the calling surface. The menu
  closes before its existing dialog opens.
- Owner nickname actions share the same secondary-click/ellipsis menus as
  member volume and moderation actions. Remote volume remains available to all
  listeners; renaming someone else takes Manage members and rank, and both restore focus after the
  dialog closes when an ellipsis opened the menu.
- Every action on a person is offered from the viewer's Permissions and rank
  through `canVoiceModerate` (mute, deafen, Bots included),
  `canModeratePerson` (kick, ban) and `canRenameMember`, which mirror the
  server's `outranks`: nobody acts on an owner, on themselves, or on someone at
  or above their rank. `canDisconnectMember` and `canMovePerson` ask Move members
  and no rank (ADR-0041). Server settings › Members lists active
  members with a Roles column and the same actions plus Roles ›; › Bans (Manage
  members) lists the banned with Unban.
- Disconnect, kick, and ban actions use this same shared menu from both
  sidebars. Keep one pending confirmation owner in the application chrome so
  labels, destructive copy, focus behavior, and execution cannot drift between
  the two surfaces.
- Account, audio-device, and stage-volume popovers are not part of the exclusive
  sidebar-menu coordinator.
- Keep audio-device settings in a viewport-clamped portal popover rather than
  expanding the channel rail. Opening the panel must not add another rail or
  page scrollbar; short viewports may scroll inside the popover itself.

## LIVE Watch and Voice Presentation

- `LIVE` means screen sharing only; camera alone never shows it. A live camera
  gets its own neutral rail status icon instead, beside mute and deafen.
- Speaking is shown as a ring on the avatar, in the rail and on the call
  surface alike, and never as a status chip. It changes several times a
  sentence, so a chip appearing and disappearing at that rate reads as flicker
  and a filled row arrives too abruptly to follow. Transition the ring.
- Every other participant state — the two silences, owner-enforced or their
  own, and the camera — is a mark at the end of the row, in the rail and on the
  stage alike. Labelled pills under the nickname cost the row a second line the
  moment anybody muted themselves, right-aligned their words under a
  left-aligned name, and wrapped once two were true. Keep the dropped label as
  the mark's accessible name and its tooltip, and let colour carry the only
  distinction a member acts on: danger for an owner's doing, muted for their
  own, and the accent reserved for the LIVE screen share.
- While a Call is running, the room's own speaker icon and its Call length,
  right of the room name, take the theme's `--success` green. That green is the
  rail's fourth colour and means only "a Call is running". Use the token, never
  a lighter literal: a light green on the white light-mode rail reads at about
  2:1. Participant rows gain no "mic on" mark; a mark on every row is what the
  rule above removed.
- The Call length counts from the server's elapsed time, never the member's
  own clock, as `m:ss` under an hour and `h:mm:ss` from one, in tabular digits
  so the label does not shift each second. When the row is tight the room name
  truncates; the Call length never shrinks or drops, at any breakpoint. It is
  not announced as it ticks: the room link's accessible name carries it in
  whole minutes. It shows in the rail only, not the room header or the dock.
- The call area (`.call-scene`) is dark in both themes, by redeclaring the theme
  tokens on it rather than colouring its parts, so shared controls
  work in it unchanged. Menus portal to the body, or to the call area in
  fullscreen, and take the theme they land in. A token a control inside it reads must be redeclared
  there too, or the light theme's value shows through.
- A stream is one component at every size (`StreamTile`): the name pill bottom
  left, the quality and red LIVE badges top right, the controls bottom right.
  Never add a separate stage component. Every tile renders from one flat keyed
  array, the enlarged one first: a second array or a sibling slot gives React a
  new parent key, which recreates the video and blacks out the picture.
- The quality badge states the height that is arriving, or for your own share
  the height being captured, never the sender's intent. It shows no frame rate:
  a still screen sends almost no frames and would look broken.
- Connecting, Reconnecting and Retry sit in the centre of the tile. Retry is its
  own button beside the picture's, so a failed stream can still be returned to
  the grid; in the grid its text is the one word that fits, and its name says the
  rest. An enlarged screen is never disabled by a lost connection either:
  shrinking it asks the server for nothing.
- Room and voice errors raised in fullscreen, and a Music refusal that missed its
  window, are shown inside the call area; the notification region is on the page
  it covers.
- Camera, screen share, Music and Leave stay in the dock for the whole call, and
  the call area draws the same set on the call. Both come from `CallControls`, so
  the copies cannot disagree. The dock puts Leave on the connection's line and
  the other three in one row; a narrow screen has one bottom bar with all of
  them instead.
- On a wide screen the dock keeps the microphone and headset beside the member's
  name. The call area's copy fades over a picture, and muting must never need
  looking for. Every copy is `VoiceToggles`, so a lock or an owner's mute reads
  the same in each.
- In the call area the buttons sit on the enlarged picture, between the name and
  the stream's controls, in two rows where the picture itself is narrow. With
  nothing enlarged they sit under the tiles and never fade. Under 900px the
  bottom bar has them, and the call area draws them only in fullscreen, which
  covers that bar. Moving or hiding them must keep keyboard focus.
- Fullscreen is the whole call area, not the video, so the people row, the menus
  and the call bar stay reachable. The picture fills the screen and people start
  hidden each time; the people button draws their row over the picture's foot in
  one line that scrolls sideways. It carries no border and ends with the stream.
- After three seconds without pointer movement the enlarged tile's badges and
  controls fade, and so does whatever of the people row is over the picture. They never fade for a coarse pointer, for keyboard focus, or
  while a menu or the volume popover is open, and a connection warning never
  fades at all.
- Rail status icons cover both moderation and media. Owner-enforced deafen
  replaces the self mute and deafen icons, but not the camera icon: a camera is
  a media fact rather than a moderation state.
- The LIVE trigger remains a compact, high-contrast red badge. Its accessible
  hover/focus/touch card opens beside the trigger, is not clipped by the rail,
  and uses no captured or fabricated thumbnail. Keep its icon and nickname
  stationary during opening; animate opacity only.
- The card stays open across pointer travel using the cancellable grace period
  and closes on focus exit, outside input, Escape, or source removal.
- Watch is one action: if necessary, join or move to the target voice room with
  `microphoneEnabled: true`, subscribe to that user's screen, and focus it on
  the stage. When already in that room, do not rejoin.
- Enlarging a camera gives it its own tile; the person's tile stays beneath it,
  because their menu is there. The small people button between the picture and
  the row hides everything in that row, other streams included, and the picture
  takes the space. Hidden, the button sits on the picture's foot and carries a
  LIVE mark when the row holds a stream. Enlarging scrolls the call surface to
  its top, never the page.
- Unwatched remote LIVE tiles use a neutral blurred CSS background with a
  localized Watch Stream action. The background carries neither an avatar nor
  captured stream imagery. Watch reuses `pendingLiveWatch` outside the active
  voice room and acknowledged subscription selection inside it.
- Stream viewing follows grid tile, stage, fullscreen. Clicking fullscreen video or
  exiting fullscreen retains the stage and subscription; clicking stage video
  returns to a watched tile with preview and audio continuing. Keep acknowledged
  subscriptions separate from stage presentation. Only Stop watching removes the
  subscription and restores Watch. Provide matching right-click and ellipsis
  menus with stream volume and icon-labelled Stop watching at every size.
  Stop watching suppresses playback immediately, including after a failed acknowledgement;
  show recoverable feedback and reject late Watch acknowledgements. Keep the
  volume and fullscreen controls independent of video clicks.
- Media previews, speaking rings, and selected stages require confirmed
  membership in the viewed voice room. Observers see identities and
  public camera/LIVE status only.
- When the middle screen source already belongs to the active voice room,
  subscribe and focus directly. Keep the existing local camera/source
  selection behavior separate and unchanged.
- If the source ends before activation, do not start a join. Surface existing
  localized recovery/error UI when joining or subscribing fails.
- Self-managed mute/deafen icons are neutral gray. Owner-enforced mute/deafen
  icons are red and take precedence; owner deafen alone shows only the red
  headset. Keep accessible localized names while remaining visually icon-only.
- Owner voice moderation is available for ordinary members in Server settings › Members
  regardless of presence and in participant menus while they are in voice.
- Move to and Disconnect follow Move members and not rank, so they are offered
  over anyone else in voice, the owner included; a Bot is offered Disconnect
  only (ADR-0041).
- Keep the left channel rail visually quiet: text/voice section headings do not
  show room totals, and voice-channel rows do not show participant totals.
  Actual voice participants and text-room unread badges remain visible.
- Channel names read at body size in the rail's muted colour beside their
  prefix glyph, brightening to the rail foreground on hover, selection and
  unread. Unread also takes a heavier weight and a pill at the rail's edge; the
  red count beside it is Mentions only, and a muted channel is dimmed. Inside
  the row sit a bell (mute or unmute that text channel, for every reader) and,
  for Manage channels holders, a gear opening the channel's menu; they follow
  the row rule below. Right-clicking a text channel works for every reader:
  Mark as read, Mute, Notification settings, then a manager's own actions. The
  Context Menu key or Shift+F10 on the row opens the same menu, and a reader
  without the gear has a menu trigger rendered always and shown only to a
  coarse pointer, so the menu has a keyboard and a touch way in for everyone. Category labels are small uppercase with the chevron
  after the name; owners get an always-visible "+" that creates a channel in
  that category, and the category ellipsis follows the row rule (hover or focus
  on a fine pointer, always shown on a coarse one). Voice participants hang
  under the channel name.
- Activating a voice-channel name is an entry action, not a browse action. Join
  immediately when disconnected, open the already-active room without a new
  join, and require one localized confirmation before moving from another
  voice room. Navigate only after the acknowledged join succeeds.
- The call surface is the sole voice-room scroll owner. The call area (the
  enlarged tile, the other tiles, then the call buttons) fills it in normal flow;
  do not add nested scrollbars or sticky sections. The call buttons alone are
  sticky, so a crowded channel does not push them off the screen.
- Music is a window, not part of the call area: a Queue grows with every paste
  and would push the people or the picture off the screen. `MusicWindow` holds
  it for the call rather than for the screen, so the button opens it from any
  channel. It closes when the call ends and never affects playback. A fullscreen
  call covers the page, so the window is drawn inside the fullscreen element.
  Closing it gives focus back to a Music button that is on screen, even when the
  one that opened it is gone, or else to the call's other buttons or the page,
  and a refusal that arrives after that is raised as
  a notification. The window holds the last refusal rather than the panel, so one
  that arrives after it was closed and opened again is read there.
- The Music window is the only scroll region around the panel, which adds none
  of its own. A search's Results stay bounded by _count_ — five, at
  `musicSearchResultsMax` — rather than by a height.
- Allow the stage to contract on short viewports without covering later
  sections, and to leave the people row on screen where the height
  allows. Fullscreen remains exempt from in-panel height bounds.
- The Music button is disabled until the authoritative snapshot confirms this
  Device is in the call, and is green while the published Queue is playing. An
  open window goes quiet the same way when the snapshot stops confirming it.
  Being in the channel is what entitles a member to summon, the server enforces
  that, and a control that could only ever be refused is worse than no control.
- Read whether the music is playing from the published Queue
  (`MusicQueueState.playing`), never from local state left over from a press and
  never from the bot's `speaking` flag on the voice snapshot. Both were answers
  to the same question and they disagree — the server clamps `speaking` off for
  a bot an owner has muted, while the Queue goes on playing, and the two arrive
  in separate messages. ADR-0006 records the choice; the practical part is that
  the buttons, the rows and the Queue all come out of one message, so nothing in
  the panel can contradict anything else in it. ADR-0009 retired one of the
  reasons — a mute really does silence the bot now — and left the choice
  standing on the rest.
- An owner's mute stays visible as the panel's resting sentence, not as the
  polarity of a button — and only while the Queue is playing. That is the one
  state where it explains anything: the Queue says a Track is running and the
  room hears nothing. Over a paused or empty Queue the silence needs no
  explaining. The sentence **reports** rather than instructs — the bot enforces
  its own silence (ADR-0009), so it no longer asks anyone to press Pause to
  finish the job — and the button keeps offering Pause, because a Queue nobody
  can hear is still a Queue a member may want to stop.
- Transport controls name the entry they act on. Skip carries the `entryId` the
  panel believes is playing and Remove carries the row's own — never a position
  — so a panel one message out of date skips nothing rather than skipping the
  Track that moved up into place.
- Disable the transport controls when nothing is queued. A visible, enabled
  control that does nothing is indistinguishable from a broken one.
- Play and Pause are one button whose label says which half it is, with no
  pressed state announced beside it: "Pause, pressed" leaves a listener working
  out the one thing the label has already told them.
- An icon-only control in a Queue row carries the Track's name in its accessible
  label, and a short `title` beside it, as the chat row controls do. A column of
  buttons all called "Remove" tells a screen-reader user nothing about which
  Track they are about to lose.
- A control that can take away the thing it acts on must catch the keyboard when
  it does. Skipping the last Track disables the button under the cursor and
  removing a row unmounts it; the browser then drops focus to the document and
  leaves a keyboard user at the top of the page. Restore it only for the
  member's _own_ press — the Queue also changes when somebody else acts, and
  pulling focus for that is worse than losing it.
- Render the Queue from what the bot published to the room (`music:queue`),
  never from a Track remembered out of an acknowledgement. The acknowledgement
  reaches the one member who asked; the Queue is what the other four are owed.
- Resolve each Requester's nickname here, from the room's members. The bot
  publishes ids on purpose — see ADR-0005 — and a Requester who has left is
  named by a stand-in sentence rather than by an id nobody can read.
- Show no Queue when no bot is in the room. The bot owns it, and a list left
  over from a Set that ended is a list of Tracks nobody is going to hear.
- Tell the playing Track apart by words as well as by styling. "Now playing" is
  a row anyone can read; a differently shaded background is not.
- Every refusal from `music:control` gets its own localized sentence. The whole
  output of this control is sound in someone else's headphones, so "nothing
  happened" is the one answer it cannot give.
- **The Set log is the room's, and it arrives inside the published Queue.**
  Read it with `musicSetLogRows` exactly as the entries are read with
  `musicQueueRows`, resolve each member's nickname here for the same reason the
  Requester's is resolved here, and name a member who has left with the same
  stand-in. Do not mistake it for the exception below: everyone in the channel
  must read the same explanation for the same silence, or a line answers one
  member's question and not the other four's. ADR-0008.
- **Three of the verbs name nobody, and their sentences must not.** A line whose
  `requestedByUserId` is `null` is the bot saying a Track would not play. Do not
  reach for `music.requesterUnknown` there — that stand-in is for a member who
  really was in the room and has gone, and putting it in front of a failure
  invents a person. The three sentences have no subject at all, which is what
  makes the empty field safe to read. ADR-0011.
- **The Set log goes last, below the transport controls.** Everything in this
  panel grows the window, but the Queue grows only when somebody adds while the
  log grows on every press anyone makes — including a pause that changes nothing
  else here. Anything above it drifts down under a member reaching for it, so
  the part that grows goes last and every control's position stays a function of
  the Queue alone. Bound the count at the wire (`musicSetLogMaxLines`), never
  with a height: the scroll-owner rule applies to it as it does to the Queue and
  to a search's Results.
- **The log is not a second live region.** This panel has one and it belongs to
  the member waiting for an answer to their own press; announcing every other
  member's action over the top of it would talk across that answer. Key each
  line by its `lineId` — two members pausing in turn produce two sentences that
  read identically.
- **One translation string per verb, carrying the whole sentence.** Turkish does
  not put these words in English's order, so a line assembled out of fragments
  in JSX would have to be reassembled per language. The five verbs must also
  read differently from one another in both languages; a log whose verbs read
  alike explains nothing.
- **A search's Results are the one thing in this panel that is not the room's.**
  Everything above is "read it from the published Queue"; this is the exception
  and ADR-0007 is why. They arrive on the asking member's own acknowledgement,
  they live in `useState` inside `MusicPanel`, and nothing merges them into
  `queues` or sends them anywhere. Do not move them into the room's state
  because the rule above says state comes from the room — that rule is about
  what five people must agree on, and a list one member is still choosing from
  is not that.
- One field and one submit take a name and a link alike. The browser does not
  inspect the string — which of the two it is is the bot's answer (ADR-0007) —
  so there is no second control, no second verb, and no URL input mode on a
  field that takes words as often as a link.
- A successful acknowledgement now has two shapes. Branch on `kind` rather than
  reading `track` and hoping; a Track was queued, or the bot is asking which of
  several was meant.
- The closest Result is offered first and takes the keyboard, so a member who
  pressed Enter to search presses Enter again for the obvious answer. Tab
  reaches the rest, Escape puts the list away and gives the field back — from
  anywhere in the panel, because a member goes back to the field to ask a
  different question — and typing in the field clears an answer that is being
  replaced, the sentence in the live region along with the list.
- **Mark the Result on offer in the row, not by leaving it to the focus ring.**
  Focus does move to it, but a member who submitted with the pointer gets that
  focus moved programmatically and browsers deliberately draw no ring for that;
  the "already selected" the design asks for would be invisible to exactly the
  people who did not use the keyboard. A border and its own line of text, as the
  playing Queue row already has, and in its accessible name too.
- A Result's control is the whole row and carries the Track in its accessible
  name — title, length and channel — for the same reason a Queue row's Remove
  does. The length is what catches an hour-long mix and the channel is what
  catches a cover, which is the entire reason a list is shown rather than the
  first hit being queued.
- Choosing a Result sends back the link the bot built, unread, on the same `add`
  a paste uses. Never construct a source's URL here.

- A private channel shows a muted lock beside its name with an accessible
  "Private channel" label. When `canEnter` is false the row is view-only: a
  Listed text channel opens without a composer or message actions, and a
  Listed voice channel lists its members but never joins, never offers Music,
  and shows no Call length. Manage channels holders set access — Roles first, then members, with Roles holding Administrator locked on — from the channel menu's Channel
  access dialog, and on the last step of creating a channel, after its type
  and name — both draw the same `ChannelAccessFields`. A channel chosen private
  there is created private in the same request, never created public and
  changed after; the move menu offers only channels the member can enter, and
  the Mention picker in a private channel offers only those who can read it
  (`canMemberRead`): entrants, and in a Listed channel every member.
  On a private channel the viewer can enter, the right member panel lists only
  those with access (`channelAudience`) under "Members with access", and follows
  the access as the room list refreshes. A Listed channel the viewer only reads
  keeps the whole Server's list: its access list never reaches them.
  Leaving the route when a refreshed room list no longer holds the viewed
  channel is how a member who lost a Hidden channel is moved off it.

## Controls, Icons, and Accessibility

- Functional UI icons are inline React SVG using `currentColor`; do not add an
  asset file for an icon already represented by a component. SVGs remain
  `aria-hidden` when the surrounding control supplies the accessible name.
- Microphone, deafen, camera, and screen-share dock controls use the same 44px
  hit area and 24px glyph on desktop, and the same 40px hit area and 24px glyph
  on mobile.
- Owner-enforced mute/deafen dock controls are red, disabled, and cannot be
  cleared by the affected member. Self-managed off controls remain gray.
- Never show the server round trip to a member as a number. It crosses the
  operator's proxy or CDN, voice does not, and members read it as their ping in
  the call. Outside a call the dock says nothing while the server is reachable
  and "Reconnecting" while it is not; an empty connection area gives its space
  to the channel list.
- In a call the dock is a button: signal bars, "Voice connected" or the problem
  by name, and the channel. The media path's own latency appears on hover or
  focus, and its popover holds latency, loss, route, the symptom and the
  diagnostics download. A second press on the button closes it. Alone in a channel it shows no figures. The live region
  carries the verdict only, never a changing number.
- After three seconds disconnected, make the app inert under the technical reconnect overlay; keep
  it open until the reconnected socket completes a successful probe.
- Probe immediately after connect and every five seconds with one request in
  flight and a 2.5-second ACK timeout. The probe decides only whether the server
  answers.
  While disconnected, disable only Socket.IO-dependent voice, join, and LIVE
  actions before the overlay threshold; HTTP-backed surfaces remain usable.
- Reconnect copy remains technical and localized: distinguish browser offline,
  unreachable server, and reconnect attempt. Rotate the existing Voxly mark
  unless reduced motion is requested, and close only after a fresh successful
  probe ACK for the current connection generation.
- Icons are filled: an object is a solid shape on the 24-unit grid (`SolidIcon`),
  with its details cut out of it rather than drawn in a second colour. Only marks
  that are lines by nature (plus, close, arrows, chevrons, lists, a chain link, the hash) are strokes,
  at the one weight `.ui-icon` sets. A struck-through icon leaves a gap either
  side of the line. Draw new ones here; do not copy another product's glyphs.
- Keep the screen-share icon a monitor with an up arrow, and show the struck-through
  monitor only when the action stops an active share.
- Voice-channel prefixes use the inline speaker icon, and text-channel prefixes
  the slanted hash glyph, rather than text such as `VC` or a typed `#`.
- Keep the channel prefix vertically centered with the channel
  name by using an inline-flex container, centered alignment, and a block-level
  icon glyph. Do not compensate with fragile per-icon offsets.
- Add English and Turkish strings together. Test both behavior and accessible
  labels when copy affects an interaction.
- Menus, popovers, dialogs, sliders, and custom controls must remain keyboard
  and touch operable, correctly labeled, focus-managed, and usable with reduced
  motion.
- Initialize settings focus once per opening and read current close handlers
  through refs. Device enumeration and voice updates preserve native selector
  nodes and focus; outside input and explicit close controls still dismiss.
- Voice diagnostics export stays local and anonymous. Browsers download JSON;
  desktop uses the dedicated Save As bridge defined in
  [ADR-0030](../../docs/adr/0030-desktop-diagnostics-save-requires-user-selection.md).
  Cancellation is quiet and save failures have bilingual recoverable feedback.
- General input and output levels are listener-account preferences shared across
  that user's servers and clamped to 0–200%. Input gain affects both published
  microphone audio and microphone monitoring. General output composes with
  member and screen-share levels and is clamped before playback.
- Notification cues sit in the audio settings popover below the output level:
  a master switch, then the level and the voice, message, and connection
  switches. Each switch is a labeled `role="switch"` control with its own
  generated label id. The cue level is a separate 0–100% preference and must
  not be presented as part of the general output level.
- Microphone monitoring uses the selected input, follows live input-level
  changes, and stops on panel close or cleanup. While monitoring in voice,
  acquire an acknowledged temporary deafen state, lock the dock deafen action,
  and restore only a state that monitoring itself changed; preserve users who
  were already deafened and never restore across a different room.

## Narrow Layout

The breakpoints are 1180px (rail and member-bar widths), 900px (the phone and
tablet layout: both sidebars become drawers behind the mobile top bar) and
560px (a small phone). Coarse-pointer rules are a separate axis and must not be
folded into a width: a touchscreen laptop is wide and cannot right-click.

- Under 900px the room header is not drawn, so `.main-panel` carries two rows
  rather than three. Leaving the three-row template in place hands the composer
  the track that grows and stops the message list at the height of its own
  messages.
- The room header's member-list button sits beside the pins button in text channels
  only, and the panel starts open. It is one choice for every channel, kept on
  the device and never sent to the server. A voice channel keeps the panel closed
  and draws no button. Under 900px the choice does nothing: members open from
  the top bar's drawer.
- Keep the pins entry point available in the text-room viewport's compact
  toolbar when the room header is hidden. Historical navigation shares that
  toolbar; neither control adds a growing track to the room grid.
- The composer grows to six lines, then scrolls internally; emoji and send
  controls remain aligned at the top with 44px targets and 8px insets. The
  field's heading goes off screen but stays in the document, the send control keeps its mark and drops its word, and the
  error line collapses while it is empty.
- On mobile, account, room/connection status, diagnostics and update
  status live in the left drawer. It shows no online count: the member panel
  already does, and the drawer's copy only repeated it. The bottom dock contains only a
  compact call-control row during calls; outside calls it reserves no space.
  Keep Join available in the voice surface or drawer. Dock height variables,
  composer spacing and safe areas must agree. Download desktop is a labeled
  action on wide screens only.
- A control may drop its label at a narrow width only when it already carries
  that same wording as an accessible name. Add the name in the same change, and
  from the translation tables — never a bare English literal.
- Nothing a member can only reach on one surface may be hidden by a width.
  Signing out lives behind the dock's account chip alone, which is why the chip
  survives 560px while the words beside it do not.
- Owner-dashboard sections scroll as a strip rather than dividing the width
  between them, and a table row folds into a card: who and the row's actions on
  the first line, the facts about them on the second. Cells stacked into one
  column draw a status pill as a full-width bar.

## Theme and Contrast

- The dark foundation is blue-black `#0B0D10`, with graphite panels and restrained
  silver controls. Keep warm brown out of tokens, surfaces, borders, and states.
- In explicit light mode the left channel rail is white with deep navy
  foreground. In explicit or system dark mode it uses the slate rail background
  with the shared off-white foreground.
- Rail cards, fields, borders, muted copy, member rows, and skeletons use the
  dedicated rail tokens rather than assuming the rail is always dark. Preserve
  readable foreground/background contrast for text, placeholders, icons,
  disabled states, and native selects in both themes.
- Role colour is the one text colour chosen in the app rather than by the
  theme (whoever holds Manage roles picks it), so it is admitted on purpose
  (design decision 12): a name takes its highest coloured Role's palette colour
  through `.role-tinted` in `visual-refresh.css`, mixed 50/50 toward `--fg` in
  `srgb-linear`, which keeps every `roleColors` entry at 4.5:1 or better on
  every light and dark surface a name sits on; a test pins it. Add a palette colour only with that
  check passing. Colour is never the only signal: Role labels carry the name.
- A theme change is incomplete if any text becomes indistinguishable from its
  surface. Keep structural CSS tests for the token contract and inspect both
  themes in a browser for geometry- and rendering-sensitive regressions.

## What Voxly Preview Takes

The next desktop app takes its words, colours, icons and sounds from here. After changing one
of them, run `npm run export:native -w @voxly/web` and commit what it writes to
`apps/native/app/src/web`. A test fails until then. Read "Look and Words" in
`apps/native/AGENTS.md` before renaming a class the export names.

It also takes the noise suppressor's worklet and the rule for speaking, as Rust of its own. The same
command writes what the ones here give for a few signals, and Preview's tests compare. After
changing either, change `apps/native/media/src/suppressor.rs` or `speaking.rs` too.

## Web Verification

Use focused compiled tests while iterating when possible. Before handing off a
web behavior change, run:

```sh
npm run test -w @voxly/web
npm run typecheck -w @voxly/web
npm run build -w @voxly/web
```

For styling or interaction changes, also inspect desktop, short-viewport, and
narrow/coarse-pointer behavior when a browser is available. Structural source
tests complement that check; they do not replace it for geometry-sensitive UI.

- Clicking focused stage video returns to the participant grid; clicking
  fullscreen video exits fullscreen while retaining the stage. Fullscreen and
  screen-volume controls retain their own actions. Unwatched screen thumbnails
  use neutral CSS blur and Watch; watched tiles show clear live video without
  a central share icon. Participant captions show mute/deafen only; the screen
  tile owns the share indicator.
- The dock avatar's account card owns Settings and Owner panel navigation. Do not duplicate
  those actions beside the avatar; the workspace rail keeps its Settings shortcut.

## Server Message Notifications

- Read cursors are private Account-wide state persisted by the server. A visit
  clears only a successfully loaded channel in a visible, focused window,
  through its delivered sequence watermark, and not before the notification
  snapshot has loaded (or failed), so the unread markers below can take where
  the unread run began. An explicit Mark as read — the channel menu or the
  new-messages bar — is the member's own say-so and moves the cursor through
  the channel's latest sequence in the snapshot, whether or not it was loaded.
  Reconnect snapshots never replay message cues.
- Arriving in a text channel with unread messages takes its read cursor and
  unread count once, before the visit marks it read, and again on returning to
  the window while the cursor is behind. A red divider with the first unread
  message's long date and a "NEW" tag sits before the first unread message not
  the reader's own; it stays until they leave the channel. A bar under the
  header says "N new messages since <time>" in the member's clock preference,
  or only the count when that message is not on the page; clicking it jumps
  there (loading context if needed) and it leaves once the divider has been in
  view or on Mark as read. Keep its wording in `lib/unreadMarkers.ts`.
- A Server's badge and a channel row's badge count Mentions only, display at
  most `9+`, and expose the full count to screen readers. Any other unread
  message is a pill at the rail's edge, on a Server icon only for a Server not
  on screen (ADR-0043). Keep these rules in `lib/serverNotifications.ts`.
- A mute (Server or channel) hides the pill and silences ordinary messages but
  never a Mention; only the Notification level Nothing hides the number and
  silences Mentions. The level decides sounds and desktop alerts.
- Timed mutes use server time. Expiry/unmute restores unread badges without
  replaying alerts. Personal notification mutes do not change voice moderation.
