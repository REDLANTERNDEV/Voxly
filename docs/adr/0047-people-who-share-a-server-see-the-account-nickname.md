# ADR-0047 — People who share a Server see the account nickname

- **Status:** accepted
- **Date:** 2026-12-27
- **Context:** extends the member directory in `apps/server/AGENTS.md` and the
  Profile in [`CONTEXT.md`](../../CONTEXT.md)

## Context

Nicknames are not unique, so two members of one Server can read exactly the
same. Nothing on screen told them apart: every avatar was the same grey letter,
and the Mention code appeared only in Mention suggestions.

An Account already has a nickname of its own, chosen when it was made. A
Membership may cover it with another. Until now only the Account itself and the
owners could see what was underneath.

## Decision

**The Profile card shows the account nickname and the Mention code** under the
nickname this Server reads. It is opened from the person's name or avatar
wherever they appear.

**Any active member may ask, about any active member of the same Server.** The
answer is the account nickname, when they joined, and the Servers both people
are in. It never names a Server the reader is not in. A person who has left, was
removed or never belonged gets the same generic 404.

**It is asked for one person at a time**, when a card opens. The directory and
presence payloads do not carry it.

**Each Account has a fixed avatar colour**, derived from its id by every client.
Nine colours cannot be unique; the colour is a hint and the card is the answer.

## Alternatives considered

- **Unique usernames.** They would settle identity in one word, but every
  existing Account would have to pick one, collisions would have to be resolved
  for people who are not online, and Voxly has no sign-in name to attach it to.
- **The Mention code alone.** It is unique in a Server but means nothing to a
  reader, and differs in every Server the same person is in.
- **A marker beside repeated names in lists.** It adds noise to every row to
  answer a question asked now and then.

## Consequences

- This cannot be taken back. Somebody who took a different nickname in one
  Server to keep the two apart is now recognisable there by their account
  nickname.
- The account nickname is not unique either. Two people can share both names,
  and then the Mention code and the colour are what differ.
- Adding a field to the card is a disclosure to everyone who shares a Server,
  and is decided as one.
