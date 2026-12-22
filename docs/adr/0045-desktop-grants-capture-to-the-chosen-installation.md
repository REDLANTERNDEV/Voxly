# ADR-0045 — The desktop grants capture to the chosen Installation

- **Status:** accepted
- **Date:** 2026-12-22
- **Context:** supersedes
  [ADR-0029](0029-desktop-microphone-consent-stays-per-installation.md) and
  amends the media rule of
  [ADR-0025](0025-desktop-permission-recovery-and-frame-theme.md)

## Context

The first voice join and the first camera use showed WebView2's browser prompt,
which named a web address inside what looks like an ordinary application. A
member who refused it by accident had to find a reset in Settings. ADR-0029
records an earlier attempt to replace it with Voxly's own dialog, removed the
same day because it asked repeatedly.

## Decision

**Choosing an Installation is the consent to its calls.** The host grants
microphone and camera requests from that Installation's exact origin, in its own
WebView2 profile, without a prompt. A click is not required: a reconnect or a
changed device asks for the microphone without one.

**Blocks saved earlier are lifted when the Installation opens.** They came from
a prompt that no longer exists, and nothing in Voxly can create a new one.

Other origins, including a subdomain, another port or an embedded frame's own
site, are not granted. Home is not an Installation and is granted nothing.
Notifications still need a click. Other permission kinds keep WebView2's default,
and screen sharing still opens its source picker every time.

## Alternatives considered

**Keep the browser prompt.** It is a real second check, but it is answered once,
on the way into a call, and then never seen again.

**Ask in a Voxly dialog.** Tried and removed; see ADR-0029.

**Grant only the microphone.** The camera is more sensitive, but the same
operator's code asks for both, and the member turns each on with its own button.

**Respect earlier blocks.** Safer for someone who blocked on purpose, but it
leaves everyone who did so by accident with a call that fails.

## Consequences

- An Installation's operator, or anyone who can run script on its page, can open
  the microphone or camera without a prompt. ADR-0019 already treats that code as
  part of the application; this widens what it can reach.
- A member who blocked on purpose is unblocked by the update. Windows' privacy
  settings are the remaining way to refuse, and Windows shows when the microphone
  is in use.
- The reset actions in Settings stay for older shells and for a grant that could
  not be saved. After a reset, the next request is granted without asking.
