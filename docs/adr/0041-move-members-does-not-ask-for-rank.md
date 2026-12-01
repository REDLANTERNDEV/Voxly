# ADR-0041 — Move members is its own Permission, and does not ask for rank

- **Status:** accepted
- **Date:** 2026-12-01
- **Context:** amends [ADR-0038](0038-roles-add-up-and-rank-only-decides-who-manages-whom.md);
  leaves [ADR-0009](0009-the-bot-waits-and-silences-itself.md) and
  [ADR-0010](0010-the-music-bot-is-summoned-never-moved.md) as they are

## Context

ADR-0038 put mute, deafen, disconnect and move under one Permission, Voice
moderation, each bound by rank. Owners looked for disconnecting and moving in
the list of Permissions and did not find them, and an Admin could not move the
Server owner or another Admin out of a voice channel, which read as a missing
right rather than as a rule.

## Decision

**Move members** joins the closed list: moving a member to another voice
channel, and disconnecting them from one. Voice moderation keeps moderator mute
and deafen. Administrator and the Server owner hold both.

**Moving and disconnecting do not ask for rank.** A holder may act on anyone
else in voice, the owner and other Admins included, as in Discord. Neither
takes anything from the person: they can rejoin at once. Mute, deafen, kick, ban,
another's nickname and every Role action stay bound by rank, because those last.

What does not change: nobody acts on themselves this way; a move still needs the
target to be in voice in that Server and able to enter the destination
(ADR-0037); the Music bot may be disconnected and is never moved.

**The upgrade gives Move members, once, to every Role holding Voice
moderation,** so nobody loses a right. `servers.move_members_split_at` marks a
Server as done, and a Server made later is marked when it is seeded, so a
restart never gives back what someone switched off.

## Consequences

- An Admin can disconnect the owner. The Audit log names who did.
- A Role that should only mute has to have Move members switched off after the
  upgrade.
