# Server Instructions

These instructions apply to `apps/server` in addition to the repository root
guidance.

## Responsibilities and Structure

The server workspace owns Fastify HTTP routes, cookie sessions, SQLite schema
and migrations, Socket.IO authorization and state, RTC configuration, static
web serving, and owner recovery CLIs.

- `src/app.ts` is the HTTP and realtime composition root. A route group that
  owns its own rules registers itself against the Fastify instance rather than
  handing handlers back here, the way `voice.ts` registers its own socket
  events; `docs/adr/0013-route-modules-register-their-own-routes.md` records the
  shape and why. What stays is composition: the plugins, the error handler, the
  Socket.IO server, the connection and presence registry, and the routes no
  domain module owns — health, config and RTC, `/api/me`, the four endpoints
  that mint or end a session (owner bootstrap, the owner claim, the bot
  exchange, logout), and the member directory with the membership-moderation
  routes. Those last are server-scoped and ask a Permission and, all but disconnect and
  move, rank (ADR-0038, ADR-0041); do not
  move them to `ownerPanel.ts`, which is the global role.
- `src/http.ts` owns the plumbing every route module shares, as `socket.ts` does
  for socket handlers: the `RouteContext` a route module is handed, the
  `RealtimeModeration` vocabulary it speaks to reach live state, the shared
  rate-limit tiers, and the preamble every server-scoped route runs —
  `requireOwnedServer` / `requireJoinedServer` / `requirePermittedServer`
  (one Permission, ADR-0038), plus the `serverIdParam`,
  `roomIdParam` and `userIdParam` path vocabulary. A new server-scoped route
  starts from that preamble rather than restating the guard order; the
  exceptions are routes that must answer a malformed body before a forbidden
  caller, which spell the steps out and say so in a comment. It decides nothing
  itself — `auth/sessions.ts` and `members.ts` still own the answers. Give a
  route group a new setting by adding a field here, not by passing it the whole
  `CreateVoxlyAppOptions`.
- `src/audit.ts` owns the one line every consequential action writes. The write
  joins the caller's transaction and never saves on its own, so an audit row can
  never outlive a rollback of the thing it describes.
- `src/servers.ts` owns a server and the rooms inside it: creation, rename,
  deletion, the room list, the AFK timeout, and the request handlers for all of
  them. A room only exists inside a server and the two lifecycles are one, so
  the last-room floor, the last-owner-server refusal and the single deletion
  transaction stay together here.
- `src/invites.ts` owns both ways into a server without an existing session:
  invites and access links. One module because they are one flow with two
  credentials — minting, listing, revoking, use counting, acceptance and the
  access claim — and the rules that keep them safe would otherwise be restated
  twice. The `/api/owner/invites` routes live here too: they are the same three
  operations with `defaultServerId` substituted for a path parameter, so
  splitting them would give the capacity ceiling and the active/inactive
  distinction two call sites in two modules. `revokeInvitesCreatedBy` is
  exported back to `app.ts`, which calls it from the two membership-moderation
  routes that take a member's outstanding links with them.
- `src/messages.ts` owns a message in a text room: the history, posting,
  editing, preview suppression, deletion, and the lookup and outward shape all
  five answer with. It also writes and publishes the Welcome notice that invite
  acceptance asks for, so `message:new` still has one owner. A route group with private helpers rather than a leaf —
  nothing outside message code reads a message row or emits `message:*`. The
  five routes deliberately do not share one preamble: reading, editing,
  suppressing and deleting answer a voice room with the same 404 as a missing
  room, before membership is consulted, while posting checks membership first
  and then refuses a real room with a 400. `test/messages.test.ts` pins that
  asymmetry; do not flatten it into one guard to tidy the file.
- `src/ownerPanel.ts` owns the global-owner panel: the user list, the session
  list, the global ban, and closing one session. "Owner" means the
  installation-wide `users.role` here, not server ownership, which is why these
  four do not use the `requireOwnedServer` preamble and membership moderation
  stays in `app.ts`. It is not owner recovery (`auth/ownerClaims.ts`) and not
  `/api/owner/invites` (`invites.ts`). Two things in it are recorded rather than
  endorsed, and `test/ownerPanel.test.ts` pins both: the ban answers 204 and
  writes its `user.banned` line even for an owner or a user id that names
  nobody, and `POST /api/owner/sessions/:sessionId/revoke` does the same for an
  unknown session; and the user list is default-server members while the session
  list is global, so an owner can see a session belonging to somebody they
  cannot ban from this panel. Fixing either changes what a caller and the audit
  log are told — a behaviour change with its own ticket, not a tidy-up.
- `src/accountDeletion.ts` owns both installation-wide Account deletion paths:
  a member's request and the Installation owner's direct action. It owns the
  pending request queue, complete Membership projections, the searchable
  Account directory, eligibility checks, revocation transaction, audit line,
  and post-commit realtime eviction. Keep it separate from `ownerPanel.ts`,
  whose older lists and global-ban behavior have a different scope and
  contract. ADR-0017 records why deletion preserves history instead of
  deleting the user row.
- `src/users.ts` owns the account itself: creating one, the name bounds, and
  `publicUser`, the whole outward shape of an account. A leaf rather than a
  route group, for the reason `rooms.ts` is one — four route groups read these
  three things, and a module importing them from `app.ts` would close a cycle.
  An account is global; a membership is per-server and belongs to `members.ts`.
- `src/turnstile.ts` owns the optional Cloudflare challenge: the operator's
  configuration and the verification an unauthenticated caller has to pass.
  Invite acceptance without a session is the only route that asks, and it
  receives the config through its `RouteContext`.
- `src/db/schema.ts` defines Drizzle table metadata.
- `src/db/database.ts` initializes SQLite and performs compatibility migrations.
- `src/auth` owns token hashing, owner-claim behavior, and sessions.
- `src/auth/sessions.ts` owns what a session is and how it is judged: minting a
  browser session, authenticating an HTTP request or a Socket.IO handshake,
  renewing one that is running down, revoking one or all of an account's, and
  every read and write of the session cookie. `bots.ts` mints the bot's own
  short-lived session, but it revokes through here and its sessions are read
  back by the same authentication, so the two remain one model (ADR-0003). Add
  a rule about sessions here rather than beside the route that noticed it.
  Authentication outcomes stay per call: never pass a failure through module-
  global state or require a caller to read it in a second step. All transports
  select the newest represented Session by SQLite insertion order, then its
  current credential; never use cookie-header order or fall back to an older
  Account after that Session is denied. Secure cookie names take precedence.
  Browser cookies have immutable token-specific names; read both legacy names
  and upgrade successful HTTP authentication. Clean only obsolete names the
  request presented, never an unseen successor. Superseded credentials must
  not be reissued during renewal. A confirmed retired credential after grace
  is rejected with `session_reused` and audited once as `session.stale_rejected`;
  do not revoke its successor or clear cookies on this rejection (ADR-0031).
  If replacement delivery was never confirmed, HTTP retries rotation and
  Socket.IO admits the Device under ADR-0016's recovery rule.
  `app.ts` registers `@fastify/cookie` and composes the routes; it decides
  nothing about sessions.
- `src/members.ts` owns membership lookups, the permission guards routes call,
  effective server identity, and presence status. Add an authorization rule
  there rather than inline in a route or socket handler. That includes the Role
  resolver (ADR-0038) — `permissionsFor`, `hasPermission`, `rankOf`,
  `outranks` and `requireServerPermission` — which every Server-scoped check
  asks rather than reading Roles itself.
- `src/roles.ts` owns the routes that read a Server's Roles and give or remove
  them, and the one rule (`mayChangeMemberRole`) that decides a Role change.
  `src/roleSeeds.ts` makes every Server's three Roles once, at creation and on
  upgrade; it is a leaf over the raw SQLite handle because `db/database.ts`
  runs it while opening the file.
- `src/voice.ts` owns live voice state: who is in which voice room, who is
  subscribed to whose camera or screen, media normalization, snapshot audience
  scoping, force-leave, room teardown, and RTC signal forwarding. It registers
  the `voice:*` and `rtc:signal` handlers itself; `app.ts` composes it and keeps
  presence, text rooms, and the moderation surface routes call.
- `src/bots.ts` owns the Music bot's account and the credential its process
  presents: the operator config, the constant-time token check, account seeding
  and creation, bot session minting, and deleting the bot sessions it retired.
- `src/music.ts` owns the Music bot's control plane: whether a member's request
  reaches the bot, and nothing about what the bot then does.
- `src/rooms.ts` owns the room row shape and the lookup both routes and voice
  authorize against. It stays a leaf that reaches for nothing live, so
  `servers.ts`, `voice.ts` and `music.ts` may all import it. Room _routes_
  belong in `servers.ts`; they need `io` and the realtime handles, and putting
  them here would buy a cycle back through `voice.ts`.
- `src/socket.ts` owns the plumbing every socket handler shares: the throwing
  guard, the optional-ack helper, and the per-user socket lookup.
- `src/rtcConfig.ts` produces authenticated browser ICE configuration.
- `src/security.ts` builds the response header policy every route shares.
- `src/analytics.ts` resolves the optional analytics provider and the origins
  its policy needs.
- `test/app.test.ts` covers HTTP, persistence, membership, and migrations.
- `test/realtime.test.ts` covers Socket.IO authorization, voice state, and the
  Music bot's presence and control relay.
- `test/members.test.ts` covers membership, permission, and presence rules
  directly, without an HTTP or socket round trip.
- `test/roles.test.ts` covers the seeding and the upgrade, the resolver, every
  refusal of a Role change, and that Role changes reach other clients.
- `test/voice.test.ts` covers the media, moderation, and snapshot-redaction
  rules the same way.
- `test/bots.test.ts` covers bot configuration, account seeding, and session
  minting the same way.
- `test/sessions.test.ts` covers session creation, authentication, renewal,
  revocation, and cookie attributes the same way.
- `test/servers.test.ts` covers room creation, the AFK timeout fallback, the
  name bounds, and the exact set of routes that module claims.
- `test/invites.test.ts` covers the invite presets, the bounded default expiry,
  hash-only token storage, use and active-link counting, what a member's
  revocation does and does not touch, and the exact set of routes that module
  claims.
- `test/messages.test.ts` covers the defensive read of the stored suppression
  list, the reply excerpt, the exact set of routes that module claims, and how
  each of the five answers a room that cannot hold the message.
- `test/ownerPanel.test.ts` covers the exact set of routes that module claims,
  the different scopes of its two lists, and what the ban and the session
  revocation do for a target that does not exist or is exempt.
- `test/users.test.ts` covers the name bounds, what creating an account writes,
  and that `publicUser` exposes four fields and nothing else.
- `test/audit.test.ts` covers what an audit line records and that it stays
  inside the caller's transaction.
- `test/http.test.ts` covers the shared route preamble: which callers it lets
  past, whether a refusal is 401 or 403, and the path vocabulary — including
  that a member id must be a UUID.

Keep SQL explicit and server-scoped. Prefer a small helper for repeated
authorization or normalization rules rather than duplicating subtly different
queries across endpoints.

## Database Compatibility

- SQLite files from earlier releases must remain usable. Add columns with the
  existing `addColumnIfMissing` migration pattern and choose safe defaults for
  legacy rows.
- Do not drop or reinterpret audit-relevant rows as an incidental cleanup. A
  person's revoked sessions are such rows; a bot's are not (see The Music Bot).
- Keep schema metadata, runtime initialization, SQL queries, and migration tests
  synchronized.
- Migrate `users.is_bot` additively with a `0` default, so every account in an
  existing installation stays a person.
- Migrate `users.deleted_at`, `users.deletion_source`, and
  `account_deletion_requests` additively. A Deleted account retains its user,
  Membership, message, reply, and audit rows; never backfill a translated
  tombstone nickname into storage.
- Migrate `invites.max_uses`, composite-keyed `invite_uses`, and membership
  `moderator_muted` / `moderator_deafened` / `can_invite` additively. Backfill legacy invite
  consumption once, retain the legacy first-use metadata, and preserve owner
  moderation values across restarts and membership lifecycle changes.
- Roles are additive: `roles`, `member_roles` and `servers.roles_seeded_at`.
  A Server is seeded once, marked by `roles_seeded_at`, so a restart never makes
  a second set or gives back a deleted Davetçi. The upgrade places every active
  human Membership with `can_invite` set in Davetçi and gives `@everyone`
  nothing; `can_invite` itself stays and is never read again (ADR-0038).
- Legacy user-to-default-server backfill runs only when introducing the
  `server_members` table to an older database. Routine startups and later
  migrations must never infer default-server membership from global `users`;
  doing so leaks members from one server into another.
- Operations described as atomic must complete their related validation and
  writes before publishing realtime state. Avoid partial external visibility.
- Never commit generated `.sqlite`, `-shm`, or `-wal` files.

## Authentication and Sensitive Tokens

- Invite, session, access-claim, and owner-claim tokens are stored only as
  hashes. Do not log or persist raw values.
- With `VOXLY_PUBLIC_URL` set, writes and Socket.IO handshakes whose `Origin` is
  present and foreign are refused (`originPolicy.ts`); Origin-less callers (the
  bot, CLIs) pass. Under HTTPS, browsers' unprefixed session cookies are ignored.
  See ADR-0032; keep new write routes and transports behind the same hook.
- A browser Session lasts 180 days, renewed on the 15-minute activity touch
  or within seven days of expiry. Renew the row, but write a cookie only for a
  current browser credential or its recovery replacement. Logout does not
  renew; it revokes accepted Sessions represented by the browser's credentials
  and clears presented names. A rejected stale credential cannot authorize
  revocation. Other Devices remain signed in.
- Diagnostic audit events may include a nullable Session id. Record safe reason
  codes and request identifiers, never token values or hashes. The diagnostic
  CLI opens SQLite read-only without migrations and uses explicit projections.
- Invite expiry and capacity are independent nullable limits. Count one use per
  account in `invite_uses`; preserve the legacy first-use columns as metadata.
- When supplied, invite expiry accepts only 30, 60, 360, 720, 1440, 10080, or
  43200 minutes, and capacity accepts only 1, 5, 10, 25, 50, or 100 uses;
  `null` means unlimited. Do not accept the removed `expiresInHours` shape or
  arbitrary numeric values as a compatibility shortcut.
- An authenticated active member may reopen the exact invite that they
  previously consumed. Return `already_server_member` with that invite's
  `serverId` without restoring membership or consuming another use.
- Keep unknown, expired, exhausted, revoked, repeated-by-a-removed-member, and
  orphaned invite responses generic. Validate capacity and insert the use in
  the same `BEGIN IMMEDIATE` transaction as membership activation.
- Access links expire after 15 minutes. Creating a replacement revokes every
  older unconsumed, unexpired, non-revoked claim for the same server and user
  before inserting the new claim.
- Preserve revoked and consumed claim rows for auditability. At most one active
  unused access link may exist per server/member pair.
- Unknown, expired, consumed, revoked, or orphaned access claims all return
  `access_claim_invalid`; do not disclose the underlying state.
- A successful access claim returns the claimed `serverId` with the current
  user so the client can leave the claim route.
- Keep owner bootstrap disabled over HTTP unless explicitly enabled. Owner
  recovery through the CLI must not create duplicate owners unintentionally.
- TURN shared secrets remain server-only. Issue short-lived credentials only to
  authenticated users and reject partial or unsafe TURN configuration.

## Account Lifecycle

- Only the Installation owner may approve, reject, or directly initiate
  Account deletion. Server ownership is a deletion blocker, not authority to
  perform the operation; Bots, Deleted accounts, the Installation owner, and
  every Account owning any Server are ineligible.
- Re-check deletion eligibility inside the same `BEGIN IMMEDIATE` transaction
  that marks the Account deleted and revokes access. Request review screens and
  nickname confirmation are staleable presentation, never the final guard.
- Account deletion clears global and Membership nicknames, ends Memberships,
  revokes sessions and retired token lineage, Device links, Recovery codes,
  Invites, access claims, and owner claims, while preserving history. Publish
  tombstone and terminal realtime events only after commit.
- A direct owner action with a pending member request is recorded as
  `request_approved`; without one it is `owner_initiated`. Cancellation and
  rejection keep the Account usable and enforce the same 24-hour retry wait.
- Deleted authentication stays indistinguishable from an ordinary invalid
  session for an offline caller. Live Devices receive the typed deletion reason
  before their sockets close; do not expose the former nickname in that event.

## Membership and Moderation

- Every server-scoped route and event requires an active, non-banned,
  non-removed membership; each action then asks its Permission
  (`requirePermittedServer`, `requireServerPermission`), and an action on a
  person also `outranks`, except disconnect and move (ADR-0041). Only deleting
  the Server and access links stay with the owner (`requireOwnedServer`, decision 10).
- Permissions add up (ADR-0038): `@everyone` plus every Role a member holds,
  with Administrator implying every other one. The owner holds them all and
  stands one above the highest Role; a Bot holds none, whatever a row says.
  Rank is the position of a member's highest Role and decides only whom they
  may act on — strictly below them. The server answers both; `GET
/api/servers` and `GET /api/servers/:serverId/roles` report the caller's
  `permissions` and `rank` so the client never works them out.
- Giving or removing a Role needs Manage roles, a target strictly below the
  actor, and a Role strictly below the actor's own highest. Only the owner gives,
  removes or changes Admin; `@everyone` is never given or removed; a Bot and
  an owner are never the subject. Every one of these refusals is the same
  generic 403 `forbidden`. A change that leaves nothing to do writes nothing.
- Roles are created (`POST …/roles`), edited (`PATCH …/roles/:roleId`),
  reordered (`PUT …/roles/order`, naming every movable Role top first) and
  deleted on Manage roles. A new Role goes just above `@everyone`; positions
  stay dense with `@everyone` at 0 and Admin on top. A Server holds at most 50
  Roles (`role_limit_reached`) and a name is 1–32 characters. Anyone but the
  owner changes, moves or deletes only Roles strictly below their own highest,
  never Admin, and never switches Administrator on or off, nor switches on any Permission they
  do not hold themselves (so Manage roles alone cannot promote its holder); `@everyone` keeps
  its name, colour and grouping, Admin always keeps Administrator
  (`role_field_fixed`), Admin and `@everyone` cannot be deleted
  (`role_fixed`). A colour is one of the shared `roleColors` or none. A change, or a reorder, that changes nothing writes nothing. Every
  change is audited (`role.created` / `.updated` / `.reordered` / `.deleted`),
  emits `server:rolesChanged`, and revokes the Invites of anyone it left
  without Create invites.
- A Role change is audited (`role.given` / `role.removed`), refreshes the
  member's identity (`server:memberUpdated` with `roleIds`), and emits
  `server:rolesChanged` to the Server room. Removing a Role that leaves the
  member without Create invites revokes the Invites they issued, as revoking
  the old grant did. Listing and revoking every invite, and creating one that
  never expires, take Manage invites (ADR-0038), so a member who may only
  invite can add people but cannot audit or undo anyone's links.
- Every channel and category route — create, rename, delete, the layout and
  Channel access — runs on Manage channels through `requirePermittedServer`.
  A channel's own routes (rename, Channel access, delete) also need the holder
  to be able to enter it: a Hidden one answers 404 and a Listed one 403, so
  Manage channels can never add its holder to a Private channel. The layout
  names the channels its sender can see; a Hidden one keeps its category and
  place.
- A Server's invite list carries its active Invites and each one's creator,
  resolved per Server, with a Deleted account's nickname and Mention code
  withheld; it is the same for everyone holding Manage invites and never says
  who joined. Joining writes `invite.used` to the Audit log inside the accept
  transaction, and older joins are written from `invite_uses` when the database
  opens (ADR-0042). Reading the list, by anyone
  allowed to, deletes that Server's past invites nobody joined through 30 days
  after they stopped being active; an Invite with any use is
  kept while its Server exists. No scheduled job does this (ADR-0034).
- An Account's owner details add, per Membership, the Invite it joined through
  and the people that Account's Invites brought in. `requireOwner` guards it:
  the installation-wide trail is the Installation owner's alone.
- Banning or kicking deletes the Membership's Roles, so a member who later
  returns through a new invite holds none of them; Account deletion does the
  same for every Server. The Installation-wide ban leaves them, inert, as it
  leaves Channel access.
- Accepting a valid invite as an existing active member returns the target
  `serverId` and leaves its remaining capacity unchanged. Reopening a previously
  consumed invite never restores a removed or banned membership.
- A user account is global but each membership is independent and
  server-scoped. When an existing user accepts a valid available invite to a
  different server, add or reactivate only that target membership, consume the
  invite, preserve every other active membership, and return the invited
  `serverId`. The authenticated server list must then expose both memberships.
- Kicking sets `removed_at`, revokes effective access, disconnects realtime
  membership, and excludes the user from owner member lists. A kicked user may
  return through the existing invite flow.
- Banning is distinct from kicking. Banned users remain visible to Manage
  members holders so they can be unbanned, and existing sessions must not restore access.
- Moderator mute/deafen are independent, persistent membership flags. Voice
  moderation updates them, on someone strictly below the actor; owner/self
  targets are rejected.
  Neither kick, ban, rejoin, channel movement, nor restart clears these flags.
- The member directory is available to active members and exposes only active
  users' `userId`, `nickname`, `mentionCode`, `role`, `roleIds`, and Bot flag. Omit banned/removed
  memberships and all moderation/session fields.
- Membership changes emit the existing directory/access events to the correct
  server rooms. Do not broadcast server-scoped data globally.
- Preserve exact-name destructive confirmation at the client and enforce final
  owner-server/channel protections on the server.
- Server deletion remains atomic while preserving global identities and audit
  history that other servers still need. Delete dependent `invite_uses` before
  deleting that server's invites.
- Server names are trimmed to 2–64 characters, persisted before publication,
  and updated only by an active member holding Manage server, as are the AFK
  timeout and the Welcome notice (`requirePermittedServer`). Deleting the
  Server and access links stay the Server owner's for good
  (ADR-0038). Record the rename in the audit log and emit the typed update only to
  the renamed server room.
- Invite links identify an invite, not a cached server name. Preview a valid,
  unexhausted, unrevoked, unexpired invite by joining its current server row so an
  older link shows the latest name after a rename. Keep every invalid preview
  response generic.
- A valid preview also carries `memberCount` and `onlineCount` from
  `serverHeadcount`: active human Memberships only (no Bot, ended or banned
  Membership, or Deleted account), and online read from live connections with
  Invisible passed by (ADR-0036). Compute them only after the invite is known
  to be valid, so an invalid token never learns a count.
- An Invite hand-off (`invite_launches`, additive) lets a browser give a valid
  Invite to the desktop app by a public id: ten minutes, one join, spent inside
  the acceptance transaction. Preview and accept take `inviteToken` or
  `inviteLaunchId`, exactly one, so acceptance keeps one boundary. Reading the
  preview by id marks it opened, which the browser polls; every unknown or
  spent id gets one generic answer (ADR-0036).
- Store an optional nickname override on `server_members`; the global user
  nickname remains the fallback. An active member may set a trimmed 2–32
  character override for themselves, or clear it with `null`; an empty string
  is still malformed. Someone else's takes Manage members over a member strictly
  below the actor, never an owner.
- Every action on a person runs on its Permission and rank (ADR-0038):
  Manage members for kick, ban, unban and another's nickname; Voice moderation
  for moderator mute and deafen; each also needs `outranks`, which reads a
  banned member (to unban) but not one who left. Move members covers disconnect
  and move over anyone but the actor, with no rank (ADR-0041).
  Manage messages covers pinning, clearing reactions, preview suppression and
  deleting another member's message, with no rank: a message is not a person.
  `GET …/members` (Server settings › Members and › Bans) opens to Manage
  members, Voice moderation or Manage roles; it lists the banned only to
  Manage members, who may unban them.
- `GET /api/servers` reports the caller's own override (or `null`) and Mention
  code on each Membership, and nothing about anyone else's.
- Every server-scoped directory, owner list, message, presence, and voice shape
  uses the effective membership nickname. After an update, refresh active voice
  snapshots and emit the typed member update only to that server room.

## The Music Bot

The decision behind this section is recorded in
`docs/adr/0003-music-bot-service-account-credentials.md`. Change the shape of the
credential there first.

- Every server carries exactly one Music bot account: a `users` row with
  `is_bot = 1` and an ordinary active `server_members` row with the `member`
  role. Server creation makes one, and startup seeds one into every server that
  has none — additively, so a deployment upgrading into the feature gets them.
- Seeding is keyed on whether the server has _any_ bot membership, banned and
  removed ones included. That keeps it safe on every restart and stops an
  operator who removed one by hand from being handed it back.
- Give a bot account a UUID. Every server-scoped moderation route validates
  `userId` as a UUID, so a readable id would make the bot unmuteable.
- Delete a bot's retired sessions after each credential exchange, in small steps
  with pauses between them. The exchange repeats every minute and retires one
  session per server, so rows that are only revoked accumulate without end, and
  one large delete blocks the whole process on a slow disk. These rows are the
  exception to keeping audit-relevant ones: they record a process renewing its
  credential, not anyone signing in.
- `is_bot` is presentation and moderation policy, never a permission. No
  authorization decision may branch on it: the bot is authorized exactly like the
  member it is. The one exception is Roles: a Bot holds none, so its
  Permissions are always empty and no Role action targets it (ADR-0038,
  ADR-0010), not even `@everyone`'s, so a Role can never give a Bot more than a
  person has.
- Refuse kick, ban, access-link creation, **and a voice move** for a bot target
  with `cannot_moderate_bot`; a Role is refused for a Bot with the generic 403
  every other Role refusal gives (ADR-0038). A move is the surprising
  one and ADR-0010 records why: the bot goes where it is summoned, so the
  arriving half would place it in a room nobody there asked for it — bypassing
  the live-voice-membership door below — and the leaving half would destroy that
  room's Queue from a control that says nothing about destroying one. Refusing
  also keeps the audit honest: unrefused, the route answers 204 and writes
  `voice.moved` for a move no client carried out.
- Voice mute, deafen and disconnect stay available. They mean the same thing for
  a bot, and it honours them itself off the voice snapshot, because media is
  peer-to-peer and the server cannot silence packets it never sees (ADR-0009).
- `VOXLY_BOT_TOKEN` is held in memory only, compared on digests with
  `timingSafeEqual`, and never persisted or logged. Unset, `POST /api/bot/sessions`
  is not registered at all and the bot accounts simply appear offline.
- The exchange returns one freshly minted session per bot account plus the
  session cookie's name, and retires that account's earlier sessions, so at most
  one bot credential per account is live. Bot sessions are short-lived by design;
  the process re-authenticates rather than holding one open.

`src/music.ts` is the bot's control plane: it decides whether a member's request
reaches the bot, and nothing more. What the bot then does goes back through
`voice:join`, `voice:setMediaState` and `rtc:signal`, where the ordinary checks
apply to it unchanged.

- Voice commands authenticate the requesting connection through
  `VoiceRealtime.isVoiceSocketMember`: room, holder session, joined socket room,
  and media instance must match. Another Device on the same Account is an
  observer until it joins. Apply this check to music, media updates, visual
  subscriptions, direct snapshot detail, and RTC signaling.
- `music:control` is authorized against _live voice membership_, not server
  membership. Being in the room is the permission — it is what makes it the
  asker's room to change — and the answer comes from `VoiceRealtime` rather than
  from a second copy of the map.
- Authorize once, here. A bot that re-decided who was allowed to ask would be a
  second copy of a rule the server owns, and the one that drifted would be the
  one nobody could audit.
- Forward only to that server's bot account, never to the room. The command is
  an instruction to one member, and the rest of the channel learns what happened
  from the voice snapshot like they learn anything else.
- Distinguish `no_music_bot` from `bot_offline`. Only the second is worth
  waiting out, and a control whose entire output is sound in someone else's
  headphones cannot afford to fail silently.
- Refuse the AFK room. It mutes everyone in it, the bot included, so a Summon
  there could only ever produce a silent participant.
- Bound an `entryId` and interpret nothing else about it. Which entry a skip or
  a removal refers to is the bot's knowledge; a stale one is a request the bot
  succeeds at without moving the Queue, and a second opinion here would refuse
  members the bot would have agreed with.

`music:publish` is the one thing that travels the other way, and it is
authorized rather than relayed. Read `docs/adr/0005-the-bot-publishes-the-queue.md`
before changing it.

- The publisher must **be that server's own Music bot account** and must **still
  be in the voice room**. Both answers come from the server — the account from
  the database, the membership from `VoiceRealtime` — so neither is a claim the
  publisher makes about itself. A member publishing a Queue, or another server's
  bot publishing into this one, is `not_authorized`.
- Validate and bound the payload like any other input. It is relayed to every
  member of the room and its strings came from YouTube, not from anyone Voxly
  authenticated.
- Deliver to `voice:<roomId>`, never to the server room. Who queued what is the
  business of the people listening, on the same footing as speaking state.
- **Store nothing.** The bot is the single source of truth and republishes when
  the room's roster changes, so a member joining mid-Set is told by the bot. A
  server-side copy would be a second Queue that can differ from the Queue.

## Messages and Rooms

- Mentions carry validated UTF-16 ranges and explicit same-Server identities.
  Only active human members may be newly targeted. Freeze collective recipients
  from active Memberships and live connections when the label is introduced;
  preserve retained labels' recipients on edit and never replay notifications.
  Resolve names on read and anonymize generated labels for Deleted accounts.
  Every Mention reaches only people who can read the channel
  (`roomReaderIds`): in a Hidden channel its entrants, in a Listed one every
  member, since a Listed channel is readable view-only by all (ADR-0037).
  A Role Mention is accepted for a Role of this Server other than `@everyone`
  when the Role is `mentionable` or the author holds Manage roles; its
  recipients are the Role's active human holders who can read the channel.
  Its label must be `@` and the Role's name; a Role still unnamed may carry any
  wording a client gives it (`seededRoleNames`), so keep that list and the
  web's `role.admin` and `role.recruiter` translations the same.
  A message carries at most 50 Mentions, 2 collective labels and 5 Role Mentions, because each
  collective label stores its own recipient snapshot; resolve a message's
  person Mentions in one lookup, not one per label.
- `GET /api/servers/:serverId/members/:userId/profile` answers any active member
  about any active member: account nickname, join date and mutual Servers, where
  both Memberships are active: none for a Bot or for yourself. Everyone else is
  one generic 404. Keep these
  fields out of the directory and presence payloads (ADR-0047).
- Mention codes are persisted once per Membership with a Server-scoped unique
  index and collision retries. Backfill missing codes without changing existing
  ones; reactivation and nickname updates preserve them.
- Message reactions use the shared Unicode allowlist and kind ceiling. Admission
  and insertion share one transaction; an existing emoji group stays joinable
  at the ceiling. Own add/remove is idempotent, while clearing a group or all
  reactions requires active Server ownership. Persist versioned full snapshots
  before publishing them only to the text room.
- Pins require Manage messages to write and active Membership to read.
  Resolve pins independently of recent history; context reads deliver the target
  plus up to 50 live messages on either side, without a read watermark. Delete
  dependent reactions and pins with their message and invalidate open pin lists.
- Pinning writes a Pin notice (`message_pinned`) in the pin's own transaction,
  only when the message was not already pinned, and publishes it after commit
  like any new message, so a Private channel's notice reaches only its readers.
  It is authored by the member who pinned and points at the message through
  `reply_to_message_id`. It cannot be pinned or edited. Its author or a Manage
  messages holder may delete it; that never unpins, and unpinning never
  deletes it.

- A Welcome notice is written inside the invite acceptance transaction, after
  the Membership is active, so it sits past the joiner's read baseline and is
  unread only for others. It goes to the owner's chosen text channel while that
  is still one of the server's, otherwise to the top text channel in sidebar
  order, and to none when notices are off or no text channel exists. A rejoin
  after a kick is welcomed again; the Music bot never joins through an invite.
  `servers.welcome_notices` (default on) and `servers.welcome_room_id` and
  `messages.kind` are additive. Notices cannot be edited; deletion, reactions,
  pins and replies follow the ordinary rules.
- Waving is its own route, checked once per member per notice in the same
  transaction that writes the wave. The member it welcomes cannot wave, and only
  a notice can be waved at.
- Persist messages only in text rooms and enforce server membership before
  history, create, edit, or delete operations.
- Message bodies remain trimmed, non-empty, and capped at 2,000 characters.
- Members may edit/delete their own messages; Manage messages holders may
  delete other users' messages but do not gain edit ownership.
- Keep creation time stable on edit and set `editedAt` separately.
- Persist suppressed rich-preview keys with each message as a bounded list with
  an additive legacy-safe default. Only the message author or a Manage messages
  holder in that message's server may suppress one key, and the operation must still
  require active membership in the text room's server.
- Preview suppression keeps the message body unchanged, persists before
  acknowledgement, and emits the updated message only to that room. The server
  never fetches link metadata, executes webhooks, accepts arbitrary embed HTML,
  or treats client-side preview visibility as authorization.
- Room and server deletion must remove or invalidate dependent live state and
  notify affected clients without leaking events to unrelated servers.
- A reply stores only the id it answers. The quoted excerpt is resolved at read
  time, joined on the same room and excluding deleted rows, so a quote can never
  disclose a message the reader could not otherwise fetch, and an edit or a
  rename is reflected without rewriting stored replies.
- Reject a reply whose target is not a live message in the same room. Deleting
  the target afterwards leaves the reply intact with a null quote; it does not
  delete or rewrite the answer.
- Excerpts are trimmed server-side. A full 2,000-character body must not be sent
  again behind every reply to it.
- A room flagged `is_afk` closes the microphone for everyone in it, owners
  included, and the mute cannot be lifted from inside — leaving the room is how
  it is released. Enforce it inside `normalizeVoiceMedia` rather than at any call
  site, so join, later media changes, and moderation recalculation all apply it;
  an unmute that reached only one of those paths reopened the microphone.
- Server enforcement stops the indicator, not the sound: media flows peer to
  peer, so the client must also hold the local track closed. Neither half is
  sufficient alone.
- A Move members holder may move any other member between voice rooms of
  their Server. The server
  cannot join for them, so it emits `voice:moveTo` and the target's client uses
  the ordinary join path — which carries the AFK mute and the previous room's
  departure with it. Scope the target room to the server and require the member
  to already be in voice there, so a move can never place someone in a room they
  hold no membership for.
- The AFK timeout is per server, set on Manage server, and restricted to the shared option
  list; legacy rows with no value read as the default. Changing it emits to the
  whole server room, because every member runs their own idle clock.
- Measured idle is per connection. A member is Idle only when every one of
  their sockets says so, and dropping an idle socket has to re-publish the
  derived status rather than leave it stale. A measured status never adds or
  removes a member from the online list — that is what online and offline mean.
- A picked Status belongs to the Account and is stored on `users` with its
  expiry. It outranks the measurement: picked Idle or Do Not Disturb wins, and
  the measurement applies only while Online is picked. The server ends a timed
  Status itself and re-reads a lapsed one as Online. `presence:choice` goes only
  to that member's own sockets (ADR-0035).
- Invisible is absence. An invisible member is left out of every other member's
  snapshot, announced with `presence:serverOffline`, never announced on a new
  connection, and passed by when `@here` recipients are frozen; only their own
  snapshot includes them. Every change in what others see — measured idle, a
  picked Status, an expiry, a dropped connection — goes through one transition
  that re-reads memberships at emit time.
- Every server carries exactly one AFK voice room, flagged by `rooms.is_afk`.
  Seeding runs for existing servers too, additively, so a deployment upgrading
  into the feature is not left with nowhere to park idle members. It skips
  servers that already have one, so it is safe to re-run and an owner who
  deletes theirs is not given it back on the next restart.
- The AFK room is otherwise an ordinary room: renameable, movable, deletable,
  and counted by the last-room floor. The server enforces nothing about who may
  be in it and needs no dedicated move endpoint — being parked is a normal
  `voice:join`, which already handles leaving the previous room atomically.
- Channel renaming uses owner-scoped PATCH, the existing 2–64 character name
  contract, in-place persistence, and an audit event. Preserve room IDs,
  category/order, messages, AFK status, and live membership.
- Every change to a server's room list is announced on `server:roomsChanged` to
  that server's room, creation included. Members hold a cached room list, so a
  route that mutates rooms and stays silent leaves a new channel invisible until
  each client reloads. Only a deletion carries `deletedRoomId`, which moves
  viewers off a room that no longer exists.

- Private channels (ADR-0037) have one rule, `roomAccess` in `members.ts`:
  Server owners, Administrator holders, members on a channel's `room_access`
  list and members holding a Role on its `room_access_roles` list may enter it
  (ADR-0038); a Bot never through a Role;
  everyone else of an active Membership may read a Listed channel and nothing
  of a Hidden one. Every channel route asks it — read routes need `canRead`,
  writes and reactions need `canEnter` — and the room list, unread state,
  Mention recipients and `message:new` audiences are filtered by it. Never
  check access at write time or copy it onto messages.
- `roomEntrantIds` works out the same answer as `roomAccess` for a whole
  Server in a few queries, because every message in a Private channel asks;
  `test/role-channel-access.test.ts` holds the two to the same set. Change
  them together.
- The access route runs on Manage channels, takes `roleIds` beside `userIds`
  (never `@everyone` or another Server's Role: `access_role_invalid`), strips
  owners and Bots from the list, and
  refuses the AFK room and the Welcome notice channel; neither may become
  private, and a private channel may not be chosen for either. Losing access
  evicts in the same request: voice members get `room_access_revoked`, and
  sockets that may no longer read leave the text room. Kick, ban and Account
  deletion clear that Membership's grants. A Role change — given, removed, its
  Administrator switched on or off, or the Role deleted (which also leaves every Channel
  access) — re-applies every Private channel of the Server the same way, emits
  `server:roomsChanged`, and starts anyone it let in with the channel read.

## Atomic Voice and Realtime State

- `voice:join` accepts a typed `VoiceJoinRequest` and requires an ACK. Do not
  accept the legacy room-ID-only form.
- Validate that the target is an existing voice room and that the user has
  active access before changing membership.
- Normalize requested media before storing it: `deafened: true` forces
  `mic: false`; either mic-off or deafen forces `speaking: false`; every new
  membership starts with `speaking: false`.
- Owner mute additionally forces `mic: false` and `speaking: false`. Owner
  deafen does not alter the member's microphone state. Apply this normalization
  on both join and every media-state update.
- Build the ACK and emitted snapshot from the same authoritative
  `VoiceMemberState`. Never publish a temporary default `mic: true` state.
- A user account remains in at most one voice room globally. Moving rooms must
  clean the previous membership and visual subscriptions.
- Keep visual publisher limits and subscription authorization server-side.
  Signals are forwarded only between active members of the same voice room.
- Full speaking state is visible only to sockets joined to that voice room.
  Other active server sockets receive the same snapshot with `speaking:false`.
- A direct `voice:snapshot` acknowledgement follows the same rule: return full
  state only when that requesting socket is in the room, otherwise redact every
  member's speaking flag. Never forward RTC signaling unless sender and target
  are both active members of the same voice room.
- `connection:probe` is an authenticated ACK-only liveness event. It carries no
  data and must not bypass the existing Socket.IO session middleware.
- Kicks, bans, channel deletion, server deletion, explicit leave, and socket
  cleanup must remove affected voice/subscription state and notify clients with
  the existing typed reasons.

- A private voice channel's `voice:joined`, `voice:left` and outside snapshot go
  only to sockets that may see it. Listed observers receive members but never
  `callLengthMs`; Hidden ones receive nothing, and a direct snapshot request
  for one answers with an empty roster, exactly as a missing channel does. `voice:join` needs `canEnter` or the
  channel's summon allowance, which a member with access creates by sending a
  music command and which lets the Music bot in for that Set — never a branch
  on `is_bot`. An owner move to a channel the member cannot enter is refused.

## Optional Third-Party Providers

Turnstile and analytics are operator options. Both are resolved at startup from
environment variables, both are published to the browser through `/api/config`,
and both need the response policy widened for the origins they use.

- Resolve a provider into _both_ of its origins: the host serving its script and
  the host receiving its data. These coincide often enough to look like one
  field, and they are not the same thing. `src/analytics.ts` records where each
  provider reports; a provider added without that entry produces a deployment
  that loads its script and records nothing.
- Prefer pinning a tag's destination over letting it derive one. Where the
  provider accepts an explicit endpoint — a Umami `data-host-url`, a gtag
  `transport_url` — send the value the policy was built from, so the two cannot
  drift apart.
- Only replace a provider's default endpoints with an operator-supplied one
  where that tag has no other destination to fall back to. Otherwise allow both;
  a redundant origin costs nothing next to events dropped in the browser.
- Fail at startup on a half-configuration rather than degrading to a disabled
  provider. An operator who set two of three values wants the third, not
  silence. An option that only adds to a provider, such as
  `ANALYTICS_TRACK_APP`, is not half of one: with the provider's own values
  blank it is ignored with a warning, so the documented way to turn analytics
  off can never stop the server from starting.
- Keep the disabled path inert: with nothing configured, the emitted policy must
  be byte-identical to one from a build without the option, and no origin may
  leak into it.

## Server Verification

Run:

```sh
npm run test -w @voxly/server
npm run typecheck -w @voxly/server
npm run build -w @voxly/server
```

Realtime tests bind `127.0.0.1`; request local-listen permission in restricted
sandboxes instead of treating `listen EPERM` as an assertion failure.

Add migration coverage for schema evolution, HTTP tests for authorization and
response shape, and realtime tests for authoritative state and audience scope.

## Personal Message Notifications

- Notification settings and private room read cursors belong to the authenticated
  Account, with active Membership required for every scoped read or write.
- Assign monotonic room message sequences in the message insertion transaction.
  Advance read cursors with `max`, bounded by the room's latest sequence.
- Introduce sequences and baseline existing histories exactly once. Baseline
  membership activation/reactivation in its transaction; restart never clears
  unread messages. Count only live messages by other Accounts past the cursor.
- Publish personal read/settings invalidations only to that Account's authorized
  sockets after persistence. Message deletion invalidates the Server's summaries.
- Notification mutes are separate from owner voice mute/deafen. Store expiration
  using server time; expiry preserves unread messages and replays no alerts.
- Each room reports a `mentionCount`, counted from the recipients frozen on its
  messages' Mentions, never recomputed from current membership (ADR-0043).
- A Server's Notification level lives on the Membership; a text channel's own
  level and mute in `room_notification_settings`, deleted with the channel.
  Both endpoints accept partial changes and answer with the Account's snapshot.
