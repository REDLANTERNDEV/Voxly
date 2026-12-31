# ADR-0052 — Voxly Preview updates itself from a channel of its own

- **Status:** accepted
- **Date:** 2026-12-30
- **Context:** keeps the rules of ADR-0028 and says what is different for
  [Voxly Preview](0049-the-desktop-draws-its-own-interface.md)

## Context

ADR-0028 says when the desktop looks for updates, who agrees to them and why it is installed for
the whole computer. All of that holds for Preview. Tauri did the rest for today's app: the
updater, the installer and the hand-over between them. Preview has no Tauri.

## Decision

**Its own channel, key and environment.** The two apps stand beside each other, so neither may
ever offer its installer to the other. Preview has the channel release `preview-stable`, versions
`preview-vVERSION`, a key of its own and the GitHub environment `preview-production`. The address
and the public key are given to the build. A build with neither asks for nothing, and a build with
one of them fails.

**The signature names the file and the version.** A manifest is not signed. Without the version in
the signature, whoever controls the address could offer an old genuine installer as a new one.

**The program checks twice, and the second time where only administrators can write.** A download
waits in the member's own folder, where any of their programs can change it. So the member's
program asks Windows for a second copy of itself with an administrator's rights. That one reads
the file once, checks those bytes again, writes them below Program Files and starts them there. It
trusts nothing it is told, because any program could start it.

**The running program stays until the new one is in place.** Today's app hands over to a copy of
itself that shows the card. Preview asks for consent first, then ends calls and shows the card
itself, while the installer renames the program that runs and puts the new one in its place.
Whoever refuses Windows' question loses nothing, not even their call. If copying fails, the old
name comes back.

**Removing it leaves every member's files.** The uninstaller has an administrator's rights, and
the members' folders belong to their own programs. Such a program could turn a deletion there to
another place while it happens. So the uninstaller deletes only what the installer put in place
and the entries for links and notifications, and says before it starts which folders stay.

**The build has no key.** Several jobs build, test and try the installer. Another, behind the
environment's reviewer, only signs what came out. Neither publishes.

## Consequences

- An update still costs one question from Windows.
- The old program file stays until the next installation, or until Windows restarts if it was still
  in use.
- Losing the key means that installed copies need a new installer by hand.
- When Preview replaces today's app, one of the two channels has to lead to the other. That is not
  decided here.
