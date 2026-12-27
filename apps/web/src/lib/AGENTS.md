# Web Library and Media Instructions

These instructions apply to browser helpers under `apps/web/src/lib` and add
detail to `apps/web/AGENTS.md` and the repository root instructions.

## Module Design

- Prefer deterministic pure helpers for transitions, selectors, parsing,
  clamping, and request state. Keep browser side effects in explicit lifecycle
  adapters.
- Keep cleanup idempotent. A stale callback, acknowledgement, timer, track
  event, or peer event must not mutate a replacement generation.
- Treat unsupported browser optimizations as recoverable unless the underlying
  feature cannot safely continue.
- Preserve typed boundaries through `api.ts`, `socket.ts`, and
  `@voxly/shared`; do not create untyped parallel event shapes.

## Atomic Voice Membership

- All explicit joins, room moves, LIVE joins, and reconnects use the
  acknowledged `voice:join` request. Do not restore the old string-only join or
  a join-then-correct-media sequence.
- Compute effective media from observable tracks:
  - `mic` is true only when mic control is on, deafen is off, and an audio track
    is both `enabled` and `live`.
  - `camera` and `screen` are true only when their controls are on and the
    corresponding video track is `live`.
  - `deafened` comes from the local control.
  - `speaking` starts false and changes only through voice activity.
- The server ACK is authoritative. Reconcile local controls with the returned
  `VoiceMemberState`; do not report a join as complete on timeout or rejection.
- Voice-join and visual-subscription requests use deterministic five-second
  timeouts and settle once even if a late ACK arrives.
- Pending joins hold the deployment reload guard before capture or ACK awaits.
  Cancellation invalidates the attempt; stale completions cannot release a
  replacement's guard or publish newly acquired capture.
- A failed microphone or camera capture reports through `captureErrorKey`. Only
  a refusal may be described as permission; a missing or busy device says so.
- Receive-only joins must not request microphone permission. Intentional normal
  and LIVE joins may start mic-on only after a live enabled track is ready.
- An owner move is not an intentional join: `moveTo` carries the member's own
  mute, deafen and pre-mute preferences into the join (`moveJoinOptions`), and
  no join enables the microphone before its ACK while deafened or owner-muted,
  because the previous room's peers are still connected until the snapshot.
- Keep voice-channel activation as a deterministic transition: disconnected
  targets join directly, the active target opens, and a different active room
  requires move confirmation. The UI must navigate only after a successful
  acknowledged join.

## Peer Negotiation

- Who offers, and who yields when both offer at once, come from `@voxly/shared`.
  `voiceNegotiation.ts` re-exports them and must not define its own copy.
- Every offer carries an audio section. A member who sends no audio adds a
  `recvonly` transceiver first, because an answerer cannot add a section the
  offer left out. With nothing else to publish the offer would carry no sections
  at all and deadlock the pair — the answer is not applicable, the offerer stays
  in `have-local-offer`, later offers collide with it, and recovery rebuilds the
  same empty offer; with a camera it looks healthy and is simply never heard.
  Keep the check on the one path that reaches `createOffer`.
- Re-check the offer generation, the tracked peer, and the signaling state after
  every `await` in the offer path. A peer's own offer can arrive during
  `createOffer` and move the connection out from under the result.

## Reconnect and Recovery

- Keep the voice resume window at ten minutes from the first disconnect. Saving
  state again must not extend that original deadline.
- Keep loss, audible concealment, and timing correction diagnostic while audio
  progresses; let the browser adapt without replacing the peer. Request media
  recovery after two consecutive confirmed stalls while microphone speech is
  expected, retaining the 15-second cooldown across peer replacements. Fresh
  measured decoder progress settles that recovery even if quality remains
  `breaking`. Preserve independent failed/disconnected transport recovery.
- Recovery is single-flight and ordered: acknowledged join, snapshot refresh,
  then acknowledged visual-subscription restoration.
- Retry failed or timed-out recovery after two seconds while connected and
  before the deadline. Repeated Socket.IO connect events may trigger immediate
  work but must not create parallel attempts or timers.
- Preserve selected visual targets while retrying. Mark recovery complete only
  after join and visual subscriptions both succeed.
- Manual leave, room or user change, disconnect generation change, cleanup, or
  deadline expiry cancels timers and makes late results stale. Expiry uses the
  safe leave path and clears room and target state.
- Watched ongoing screens own a ten-second decoded-first-frame deadline,
  independent of transport connectivity. Sustained muted/ended tracks require
  four seconds before repair; static content is not a fault. Restore acknowledged
  subscriptions and request media recovery at most every fifteen seconds per
  publisher. Bound continuous faults to ten minutes, then expose Retry without
  leaving voice. Stop watching, share stop, publisher departure, room changes and
  cleanup cancel the screen owner; a restarted share requires a new Watch.
- Keep recovery mechanics separate from playback presentation. Previously decoded
  ongoing screens retain their last picture during repair and remain quiet for
  five seconds from the first interruption. Repeated peer replacements preserve
  that deadline. Then show a small Reconnecting overlay until playback resumes.
  Initial Watch still shows Connecting; quality reduction alone does not.
- Retain the watched screen picture only in a bounded in-memory canvas, sampled
  at most once per second plus live-track teardown. Never overwrite it from a
  muted or ended track. Stop watching, share termination, departure, room changes and
  cleanup release it. Keep screen audio on its existing independent owner.
- A lost route is repaired in place: the offerer restarts ICE, and the answerer
  sends `ice-restart-request` rather than `recovery-request`, which would replace
  a connection the offerer is already restarting. Keep the rebuild for a stall
  on a working route, for a peer this side has already replaced, and as the
  escalation when the restart does not settle (`requestPeerRecovery` modes
  `media`, `rebuild` and `restart`). The Music bot answers a restart request
  with a rebuild; see `apps/bot/AGENTS.md`.
- A Socket.IO outage is not by itself an interruption. Peer media does not
  travel through the socket, so live peers, camera and screen keep running for
  `voiceSignalingGraceMs`, kept inside the server's 15-second seat hold. Only an
  outage that outlasts it closes peers and stops camera and screen. A socket the
  server or client closed on purpose gets no grace.
- An offer or recovery request made during that outage is kept, not emitted:
  socket.io would flush it on reconnect before the rejoin, and the server
  refuses a signal from a socket not yet back in the voice room. After a
  successful rejoin each peer's kept signal goes once, only to the same
  connection, and an offer only while it still waits for its answer. The hold
  lasts until that rejoin, not until the socket reconnects: the socket is back
  first, and the server refuses its signals until the rejoin lands. It lifts
  as soon as the server acknowledges the rejoin, before the visual
  subscriptions are restored, so a failed restore cannot hold signals through
  its retry. A leave, or a join of its own, lifts the hold and drops what it
  kept.
- The hold covers only what the dropped side sends. An offer sent to it while
  the server holds its seat is acknowledged and delivered nowhere, so an
  offerer that receives an ICE restart request while its offer still waits for
  an answer sends that offer again instead of ignoring the request or waiting
  out the restart deadline (`resendLocalOffer`). It still restarts too: that is
  a no-op while a restart is under way, and restarts ICE when the unanswered
  offer was only a renegotiation. A resent offer can be answered twice, so an
  answer that finds no offer waiting is dropped, not applied.
- Schedule the TURN credential refresh against the clock, never with one long
  timer: timers stop while a computer sleeps, and a Device that wakes with
  expired credentials cannot use the relay (`scheduleRtcConfigRefresh`).
- A TURN credential refresh applies the new servers to every peer but restarts
  only routes that may run through a relay: a relayed route, and one whose
  statistics cannot be read, since a relay left on expiring credentials drops
  while a needless restart is silent. A route known to be direct never uses
  the credentials. The restart goes through `recoverPeer`, so it has the same
  deadline and escalation as any lost route; it counts as settled only once the
  ICE username has changed, because the route never stopped being connected.
  That holds at every point that can settle it — the deadline and both
  connection-state handlers — through `credentialRestartUnproven`. Because the
  route still carries audio, the pair is not shown as reconnecting during that
  restart; only a real loss or a failed restart shows it.
- Diagnostics keep every non-periodic event (socket, peer, recovery, RTC
  configuration) in their own bounded list, so hours of samples cannot evict
  the cause of a failure.
- Camera and local screen publishing stay off after an interruption — a
  signaling outage that outlasted `voiceSignalingGraceMs`, or a reload that
  resumes the call — until the user explicitly restarts them. A blip inside
  the grace is not an interruption and leaves them running. Restore
  microphone/deafen state from effective live-track state and the stored
  microphone preference.
- A camera or screen is published to the voice channel it was started in.
  Switching to another voice channel — by the member, an owner's move, or the
  desktop app parking an idle member — ends both, as a leave would: the join
  tells the new channel they are off and stops them before the new channel's
  snapshot makes its peers. A refused switch keeps them in the channel the
  member is still in, and a rejoin of the same channel keeps them.

## Deafen and Microphone State

- Desktop mute intent uses the existing microphone action only for a connected
  call with a live microphone track. Preserve deafen, owner, and room locks;
  shortcuts do not join voice or request microphone permission (ADR-0020).

- Deafen immediately disables local microphone tracks and publishes
  `deafened: true`, `mic: false`, and `speaking: false`.
- Store the pre-deafen mic preference separately from the observable mic-off
  state. Undeafen restores mic-on only if that preference was true and a live
  microphone track still exists.
- A previously muted user remains muted after undeafen. An ended or disconnected
  microphone invalidates a pending restore preference.
- Undeafen never creates a stream or requests permission for a receive-only
  user. Normal microphone-toggle behavior remains independent.
- Leave and a fresh join reset room-scoped restoration state so preference does
  not leak between sessions.
- Owner mute stores a separate pre-moderation microphone preference, disables
  the published track, and acknowledges mic/speaking off. On owner unmute,
  restore only when that preference was on and the existing track is live.
- Clearing self-deafen while owner-muted must keep both the local control and
  every microphone track off before and during the server acknowledgement; do
  not briefly republish the saved pre-deafen preference.
- Owner deafen never changes the local microphone track or self-managed deafen
  state. It suppresses participant microphone playback only; screen-share audio
  remains governed by its existing subscription and volume path.
- Microphone testing treats automatic deafen as a room-scoped lease. Start
  playback only after deafen is acknowledged, restore undeafened state only
  when the lease changed it in the same active room, and preserve an existing
  user-selected deafen state. A failed test start must release its lease.

## Notification Sounds

- Cues are static files under `public/sounds` played through short-lived
  `HTMLAudioElement` instances, one cached per cue. Apply the shared output
  device before playback so a cue never escapes to the system default after the
  listener chose another sink. A missing file, a revoked device, or a blocked
  autoplay policy degrades to silence and never surfaces an error.
- Derive arrivals and departures by diffing the active room's voice snapshot,
  not from a separate event. Treat it as an audible roster only when that
  snapshot contains the listener; the server also sends room snapshots to
  observers, and a stale local room id is not proof of membership. A room
  change or the first confirmed snapshot in a room only establishes the
  baseline, so joining a populated room announces nobody. Exclude the listener
  from that roster; their own transition is the join or leave cue.
- Self join and leave follow the active room id. Reconnect and recovery keep
  that id, so restoring a session stays silent.
- Derive screen-share start and stop cues from the same confirmed active-room
  snapshot. Include the publisher so everybody in the voice room hears the
  transition, while the first snapshot only establishes a baseline. A member
  leaving while sharing gets the peer-leave cue rather than a stacked stop cue.
- Deafen implies a microphone change; play only the deafen cue for that
  transition. While deafened, every cue stays silent except the two that report
  the deafen state itself. Owner-enforced deafen silences cues the same way.
- Message cues follow the unread rule: never the listener's own message, and
  never the room already on screen in a focused window. A Welcome notice counts
  as unread but plays no cue and raises no desktop alert: a join pings nobody.
  A Pin notice does the same.
- Do Not Disturb silences the message cue and its desktop alert together,
  mentions included, at the top of the message path. It never reaches voice,
  screen-share or connection cues: a member in a call keeps hearing it. Unread
  state is unaffected (ADR-0035).
- Preferences are per account in local storage: a master switch, a level
  clamped to 0–100%, and one switch per category. The level is independent of
  the general output level, which governs voice playback.
- Repeats of the same cue inside a short window are dropped rather than
  restarted, so a burst of arrivals produces one sound instead of a stutter.

## Analytics

- `analytics.ts` loads nothing until `/api/config` reports a provider, and then
  only while the public landing page is mounted, or for a signed-in member when
  `trackApp` is also set. A deployment that configured none must issue no
  request to any analytics host.
- An app open always reports `/app`, a fixed title and no referrer (ADR-0048).
  The tag's own values for all three can name a server or room. Report one per
  page load, plus one when a member returns to the page on a later day, and
  never add an account, server or room to it. A blocked attempt uses up its day,
  so an ad blocker is not asked again on every return.
- Never send the address or referrer the Umami tag holds, on any page. It reads
  both once, when it loads, and a member can be signed out onto the landing page
  without a reload, so a later view would carry the room or access link it
  loaded on. Every view goes through the one helper that replaces them.
- Keep automatic route tracking off. Umami patches `history` when left alone and
  would report authenticated in-app paths, which carry server and room IDs; the
  landing view and the app open are reported explicitly instead. gtag does not follow SPA
  navigation on its own, so its `config` call is that view.
- Pass the deployment's reported endpoint to the tag in whatever form that
  provider expects — Umami's `data-host-url`, gtag's `transport_url`. Left to
  itself a tag derives its own destination, which can differ from the origin the
  server allowed, and every event is then dropped by the browser rather than by
  us.
- Keep the bootstrap out of inline `<script>`; the strict `script-src` policy
  carries no `'unsafe-inline'`. gtag reads its commands from the `arguments`
  object the canonical snippet pushes, so forward that rather than an array.
- A blocked, unreachable, or misconfigured analytics host is not an application
  error. Swallow the failure and never cache a failed load, so the next view can
  try again.

## Microphone Gain and Monitoring

- Apply the user input level through one Web Audio source and `GainNode` before
  branching to independent voice-publication and local-monitor destinations.
  Keep deafen free to disable the published track without silencing the monitor
  branch.
- Reuse the active microphone's monitor branch during a voice session. Open a
  separate selected-device capture only when no active microphone graph exists,
  and dispose that capture when an active graph replaces it.
- Input levels are integer-clamped from 0% to 200%, persisted per account, and
  applied live to both voice publication and monitoring. Resume the processing
  context from the initiating user action and fail safely when Web Audio cannot
  be created.
- Stop raw capture, generated destination tracks, graph nodes, and contexts
  exactly once across stop, device replacement, permission failure, component
  cleanup, logout, and stale async completion. Watch the raw device stream for
  disconnects; a generated destination track may remain live after its source
  ends.
- Capture processing is fixed, not preference-driven: noise suppression, gain
  control, and echo cancellation are all requested on, as plain booleans so an
  unsupported device degrades instead of rejecting the capture. Never send an
  `exact` form. Screen audio uses its own capture policy below rather than
  microphone noise suppression, gain control, or echo cancellation.
- The browser constraint cannot carry the user's suppression preference. Chrome
  runs one processing module per capture, echo cancellation engages it, and
  `noiseSuppression: false` does not reliably disengage the suppressor inside
  it, so the toggle was inaudible on the most common browser. The constraint
  also cannot be changed on a live track, so honouring it meant releasing the
  device and reopening it — seconds of delay, published silence in between, and
  no fallback if the reopen failed.
- The preference therefore drives a stage in the capture graph: a high-pass
  followed by a downward expander gated by an adaptive-floor estimator.
  It applies on the next audio block and never disturbs the capture. Turning it
  off changes values on that graph rather than its shape — the filter is
  bypassed and the expander held open, never unwired.
- The expander closes to a floor, not to silence, and every gain change is
  ramped rather than assigned. A gate that closes fully chops the room in and
  out, and a stepped gain is a discontinuity, which is audible as a click.
- The expander measures the filtered signal before its own gain, so its reading
  never chases the reduction it just applied.
- A device change re-captures. It holds both captures at once, so a failed
  reopen always leaves the previous microphone to fall back to; record the
  device each graph was opened with so unchanged settings never reopen it.
  Preserve mute, deafen, and owner-mute on the replacement track.
- If a selected microphone briefly disappears from the device list, retain its
  saved selection and show it as unavailable instead of silently selecting the
  system default. Unexpected capture loss records the selected device and prior
  microphone intent. Settled device scans permit single-flight automatic recovery
  of that device, respecting current mute/deafen, owner/room and desktop hold gates.
  Consume a recovery attempt per event, retain one event arriving during capture,
  and dispose stale results after manual actions, replacement, device change or
  departure. Healthy activation clears only resolved microphone errors and warnings;
  failed recovery remains manually retryable. Silence never diagnoses capture failure.
- Support means "can this browser build the graph", not "does it advertise the
  constraint". Probe for an audio context.
- The preference is stored per account in local storage and defaults off: the
  browser's native suppression remains requested on, while Voxly's additional
  filter is opt-in. The preference applies to both voice publication and the
  microphone test. A microphone test that owns its capture applies the
  preference to its own graph; a shared monitor branch inherits the voice
  graph, including its suppression stage, and must not open a second device.

- Automatic capture-health warnings observe raw track availability and processing
  state on the existing graph. Ordinary silence and zero samples never imply a
  fault. Debounce temporary failures for five seconds, exclude intentional
  publication gates and background suspension, and reset on graph replacement.
  An ended source remains unpublished until explicitly restarted.

## Speaking Detection

- Speaking detection reads float time-domain samples, never the 8-bit view: one
  step of that view is coarser than the levels a quiet speaker produces, so
  quiet speech quantized to zero and never armed the gate.
- The analysis window must be longer than the sampling interval, so consecutive
  reads overlap. A short window sampled infrequently leaves most of the signal
  unexamined and drops out between syllables.
- Samplers that need the 25 ms interval run on `startSampleClock`, never on a
  page timer. A hidden page's timers can slow to one a second, and both a
  background tab and a desktop window out of sight (ADR-0044) are hidden pages.
- The member ring identifies whose microphone is carrying sound, not only who
  is speaking. Keep a low absolute audibility guard so steady background hiss
  remains attributable instead of being learned away as room noise. Apply the
  member's input gain to the measured level so a silent 0% publication cannot
  light the ring and boosted sound is represented.
- Keep hysteresis and a release window so a syllable gap does not flicker the
  indicator. Noise suppression has a separate adaptive-floor decision because
  its job is to attenuate steady noise while the ring's job is to reveal its
  source whenever it remains in the published microphone signal.

## Remote Streams and Audio Output

- Key remote streams by user and media kind. A camera, screen, and microphone
  from one user must not overwrite each other.
- An `ended` handler may remove state only when the current entry still
  references the stream that registered it. Wrap a standards-valid streamless
  remote track in a `MediaStream` so it receives a consumer.
- Each remote microphone or screen-audio stream owns one persistent hidden
  `HTMLAudioElement`, which remains attached to the original remote stream and
  is its native hardware playback sink whenever native playback succeeds.
- From 0% through 100%, use native element volume. Above 100%, keep the native
  element playing and current but mute its hardware output only after a shared
  `AudioContext` successfully routes
  `MediaStreamAudioSourceNode -> GainNode -> AudioContext.destination`.
- If native playback is rejected for a late remote stream, route it through
  the existing running context unlocked at voice join, at the requested volume
  including 0–100%. Keep the native element attached and muted while this
  fallback is audible. Retry native playback on user activation and return to
  native output through 100% once it succeeds. Report playback blocked only
  when neither path works; an unavailable, suspended, or unroutable context
  retains the native retry control. Apply deafen and publisher mute to both
  paths, and never create a context to bypass a missing user activation.
- Never attach a processed destination stream to the native element and never
  play native and context output audibly at the same time. When native playback
  has succeeded, returning to 100% disconnects boost and immediately unmutes
  the live native path without replacing `srcObject` or calling `play()` again.
- Volume is listener-owned, integer-clamped from 0% to 200%, and persisted per
  listener for users. Temporary screen-stream levels disappear with the stream.
- The per-account general output level multiplies participant, screen-share,
  and microphone-test playback levels, with the effective result clamped back
  to 0–200% before reaching the existing native/boost output path.
- A suspended context, setup failure, or unsupported/rejected non-default sink
  must disconnect the graph and restore native volume capped at 100%. If native
  playback is also blocked, retain its user-activation retry.
- Apply the selected speaker to active and future native elements and to the
  boost context when supported. Commit a remembered output selection only
  according to the existing successful/unsupported routing contract.
- On autoplay `NotAllowedError`, keep the element mounted and register it for
  the global user-activation retry. Other playback errors remain observable.
- Cleanup pauses the element, clears `srcObject`, unregisters blocked/output
  state, and disconnects only Voxly-created nodes. Never stop receiver-owned
  remote tracks.
- Deafen mutes participant microphone streams, not subscribed screen-share
  audio. Screen audio still obeys its own volume, unsubscribe, and leave state.
- Independently mute receiver playback for an owner-muted publisher even if a
  stale or modified peer still supplies an audio track.

## Connection Health Lifecycle

- Keep Socket.IO timers/listeners in a lifecycle hook. Probe immediately after connect and then every five seconds.
- Allow only one 2.5-second ACK wait at a time. The probe reports whether the
  server answers, not how fast: its round trip is not kept or shown.
- Increment a connection generation on reconnect and ignore late ACKs or
  timers from an older generation. Cleanup disconnect delays, probe intervals,
  ACK timeouts, and socket listeners idempotently.
- Start the blocking overlay only after three continuous seconds disconnected.
  A reconnect alone does not dismiss it; wait for the first successful probe in
  the current generation.

## Voice Quality Measurement

- The Socket.IO round trip and the voice path are different connections and
  must never stand in for each other. Report the media inside a call, and no
  server round trip anywhere: behind a proxy such as Cloudflare it reads as a
  ping problem the call does not have, and green beside audibly broken audio it
  hides one it does.
- Sample `getStats` on the live peer connections, not on a snapshot of them.
  Keep counters per peer connection and rebuild the map from the current peers
  each tick, so a peer that leaves takes its totals with it and a reconnected
  one is measured from its own zero.
- Normalise every rate by `jitterBufferEmittedCount`, never by elapsed wall
  clock. A throttled background tab samples less often, and dividing by time
  reports that throttling as a network fault.
- Subtract `silentConcealedSamples` from `concealedSamples`. Discontinuous
  transmission conceals silence by design and is inaudible.
- Floor every counter delta at zero. `packetsLost` is signed and a receiver may
  revise it downwards when a packet it had given up on arrives.
- Grade a room by its worst peer, not its average. One rough speaker ruins a
  call, and an average over four peers divides that fault by four.
- Name the symptom rather than the figure in the signal itself, and keep the
  figures in the detail. A member can confirm or deny "the voice is breaking
  up"; they can do nothing with a percentage. Separate loss from jitter — both
  are heard as crackle and they have different remedies — and separate speeding
  up from slowing down, which are the words members actually use.

## Screen Sharing

- Request `restrictOwnAudio: true` as an optional screen-audio constraint to
  exclude playback from the sharing Voxly document. Keep it non-exact so an
  unsupported runtime can still capture. Treat exclusion as unverified until
  returned track settings and an audible peer test establish the behavior;
  receiver-side playback cannot reliably unmix call audio already captured by
  another member. Preserve local call playback while sharing.
- Capture screen video at an ideal and maximum 1280x720 and 30 FPS.
- Set screen video `contentHint` to `detail` and apply
  `degradationPreference = "maintain-resolution"` only to the sender carrying
  the matching screen video track.
- Adapt each viewer's screen-video sender independently. Start at capture
  resolution (up to 720p)/15 FPS, promote to 720p/30 FPS once the estimate shows
  2.4 Mbps, and fall to 360p/15 FPS when it stays below 1.12 Mbps. Keep every
  ceiling well above what the next profile requires: WebRTC raises its estimate
  only a little past what is sent, so a tight ceiling traps a viewer below it.
- Sample every second for the first ten samples, then every two. Two samples
  promote or reduce; one with loss >=12% or RTT >=500 ms reduces at once. While a share opens, a low estimate shrinks the picture
  without marking the link `reduced`; loss or delay does mark it, at the smallest picture too, and recovery
  then takes three healthy samples.
- Chromium senders open with an `x-google-start-bitrate` hint (ADR-0046). Add it
  only to the description applied locally, never to one being signalled, and
  keep its value fixed for the life of a sender.
- Keep adaptive controller cleanup generation-safe and idempotent across
  unsubscribe, peer replacement, track end, share stop, leave, and hook
  cleanup. A late async result must not mutate a replacement sender.
- Screen connection warnings require two measured loss >=5% or RTT >=300ms
  samples, clear after three healthy samples, and remain a small accessible
  icon. Low resolution alone is not connection evidence. Keep screen diagnostics
  bounded, memory-only, and free of identities, addresses, or media.
- A rejected or unsupported stats or `setParameters` call is non-fatal and
  falls back to browser-native adaptation. Never affect microphone, camera, or
  screen-audio senders.
- Do not add other browser-specific bitrate SDP, simulcast/SVC, a manual
  quality selector, 1080p/60fps mode, thumbnail capture, or server-side media
  processing without a new design.

## Viewed-Room State

- Keep a missing voice snapshot distinct from a known empty snapshot.
- A known snapshot always wins, including an empty one.
- Fall back to the local participant only while the viewed room snapshot is
  missing and the viewed room is the active WebRTC room.
- A direct route may still render a viewed voice room without moving media, but
  activating a sidebar voice-channel name follows the join/move transition
  above rather than browsing. A different empty viewed room never renders the
  local user there. Media streams and visual subscriptions remain scoped to the
  active WebRTC room.

## Library Tests

Add focused tests for state machines and failure paths before changing media
lifecycle behavior. At minimum preserve coverage for effective media,
acknowledgement timeout, stale-generation cleanup, reconnect ordering, deafen
restoration, output fail-open behavior, stream identity, screen sender
configuration, and viewed-room selection.

Run:

```sh
npm run test -w @voxly/web
npm run typecheck -w @voxly/web
```
