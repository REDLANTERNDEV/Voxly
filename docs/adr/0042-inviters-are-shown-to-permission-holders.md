# ADR-0042 — Inviters are shown to Permission holders, and joins are in the Audit log

- **Status:** accepted
- **Date:** 2026-12-01
- **Context:** supersedes the owner-only half of
  [ADR-0034](0034-the-invite-trail-is-owner-only-and-never-cut.md) and the
  Invite rule in [ADR-0039](0039-the-audit-log-is-read-narrowed-not-written-narrowed.md);
  amends [ADR-0038](0038-roles-add-up-and-rank-only-decides-who-manages-whom.md), which kept the trail with the owner

## Context

The Invite trail had its own tab in Server settings, for the owner alone, beside
an Invites tab that showed the same links without saying whose they were. Since
Roles arrived, the people who run a Server are often not its owner, and they
could neither tell whose link was in use nor who a newcomer came with.

## Decision

**Server settings › Invites lists active invites only,** to anyone holding Manage
invites: the Inviter, label and short reference, uses, and the time left. There
is no Invite trail tab.

**Joining through an Invite writes an Audit log line,** `invite.used`: who
joined, the Inviter, and the Invite's label and id. It is written in the same
transaction as the join. Joins from before are written once, dated when they
happened, from `invite_uses`.

**View audit log shows the Inviter too.** The reader no longer has to be the
owner to see who created an Invite.

What stays from ADR-0034: an Invite anybody joined through is never deleted while
its Server exists, an unused past one goes after 30 days, a Deleted account is
only ever `Deleted member`, and the trail across Servers stays the Installation
owner's, in Accounts.

An Invite is named by its short reference everywhere. Its usable code is stored
only as a hash, so neither list could show it, and the log must not.

## Consequences

- A member who was given Manage invites or View audit log now sees Inviters,
  past ones included. Taking this back would read as hiding something, which is
  why it is recorded here.
- A member with Create invites alone still sees nothing of this, not even who
  used their own links.
- Past invites are no longer listed. Who joined with them is in the Audit log.
