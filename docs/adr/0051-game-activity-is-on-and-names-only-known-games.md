# ADR-0051 — Game activity is on by default and names only known games

- **Status:** proposed; nothing in Voxly sends it yet
- **Date:** 2026-12-28
- **Context:** adds to what [ADR-0035](0035-a-status-is-held-by-the-server-and-invisible-is-absence.md)
  lets other members see

## Context

Voxly can offer the running game first when a member starts a share, and can
show the people they share a Server with what they are playing. The first needs
nothing to leave the machine. The second does, from a product whose members
chose to host their own.

A setting that starts off is one most members never find.

## Decision

**It is on by default, and says so once.** The first time a game would be shown,
the app tells the member that it is on and where to turn it off. Turned off,
nothing is sent, and the share picker still lists games on that machine.

**Only a recognised game is ever named.** The desktop app compares the path of
the program in front with the games Steam, Epic and Xbox have installed on that
machine, or with a program the member added. Anything else is not sent, in any
form: no title, no path, no "something unknown".

**The path is all it reads.** Voxly opens no game's memory, loads nothing into
it, and asks for no elevated rights to see it. If a game hides its path, it is
not detected.

**The server passes it on and forgets it.** It is held in memory for as long as
the connection lasts, never written down or put in a log, sent only to people
who share a Server, and withheld while the member is Invisible.

## Alternatives considered

- **Off by default.** Safer, and close to not building it. The one-time notice
  and the closed list of games are what the default rests on instead.
- **Sending the window title or program name when no game matches.** A title can
  hold a document, a person or a site.
- **A list of games kept by Voxly.** It would need a maintained service, which a
  self-hosted product should not depend on.

## Consequences

- A game from no known launcher is not shown until the member adds it.
- No one can promise that anti-cheat software ignores Voxly. Reading a program's
  path is the lightest method there is, and it can be turned off.
- A browser never reports Game activity, but shows other members'.
