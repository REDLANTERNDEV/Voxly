# ADR-0043 — The badge counts Mentions, and a mute does not silence one

- **Status:** accepted
- **Date:** 2026-12-15
- **Context:** amends the badge and mute rules of
  [Personal Server message notifications](../designs/2026-10-05-server-message-notifications.md)

## Context

A Server's icon summed every unread message into one number, and a mute hid
that number. In a busy Server the number was always there, so it stopped
meaning anything, and a mute hid the one message that was meant for you along
with everything else.

## Decision

**The number counts Mentions only:** unread messages whose frozen recipients
include you, which covers you by name, a Role you hold, `@everyone`, and `@here`
if you were online when it was sent. Any other unread message lights a pill at
the rail's edge, and only for a Server you are not looking at. A channel row
keeps its own pill and bold name and shows its own Mention count.

**A mute hides the pill and silences ordinary messages, but not a Mention.** A
Mention still counts, sounds and alerts. A member who wants nothing at all
picks the Notification level **Nothing**, the only setting that hides the
number.

**Each Server has a Notification level** — All messages (the default, as
before), Only mentions, or Nothing — and each text channel either follows it or
sets its own. A text channel can be muted on its own, too. The level governs
sound and desktop alerts. The mute governs the pill. Both are personal and
kept by the server.

The count is read from the recipients frozen on each Mention at send time,
so nothing new is written when a message is sent, and `@here` keeps meaning who
was online then.

## Consequences

- A muted Server can still show a red number. That is deliberate. To be fully
  silent, set its level to Nothing.
- Role Mentions became possible (each Role has an "Allow anyone to mention"
  switch, and Manage roles may Mention every Role). Without them a Mention
  badge would have missed the commonest way to reach a group.
- Do Not Disturb still silences every message cue, Mentions included (ADR-0035).
