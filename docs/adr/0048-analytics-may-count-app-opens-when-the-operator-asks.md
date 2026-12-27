# ADR-0048 — Analytics may count app opens when the operator asks

- **Status:** accepted
- **Date:** 2026-12-27
- **Context:** widens the landing-page-only analytics rule

## Context

Analytics reported only the public landing page, because in-app addresses carry
server and room IDs. A signed-in member never sees that page. An operator whose
group used Voxly every day therefore saw zero visitors, and reasonably took the
analytics for broken.

## Decision

**A separate switch, off by default.** `ANALYTICS_TRACK_APP=true` counts app
opens. Configuring a provider alone still covers only the landing page, so an
upgrade never starts counting members by itself.

**An open, not a journey.** Voxly reports one view per page load, and another
when a member returns on a later day to a page that stayed open, because the
desktop app can run for days. Nothing reports where a member goes or what they
do.

**Everything that could name a place is replaced.** The address is always
`/app`, the title always `Voxly`, and the referrer empty. The Umami tag fills
all three from the page otherwise. No account identifier is sent, so visitors
are devices rather than members.

**The landing view chooses its address too.** The tag reads the page address once,
when it loads. Once it may load in a room or on an access link, a member signed
out onto the landing page without a reload would have sent that address from
there. The landing view therefore always reports `/`.

**Umami only.** A GA4 property can record browser-history changes from its own
settings, outside Voxly's control, and those carry the real addresses. Voxly
refuses to start with the switch on for Google Analytics. With no provider at all
the switch is ignored with a warning, because blanking the provider is how
analytics are turned off.

## Considered and rejected

- **Counting by default.** Members did not agree to it, and operators would not
  know it had started.
- **Reporting routes with the IDs removed.** It answers more than was asked and
  one missed route would leak an ID.

## Consequences

- The provider's script runs on signed-in pages when the switch is on. The
  operator is trusting that host with the app, not only the landing page.
- Counts are approximate: one member on two devices is two visitors, and
  blocked requests are missing. A blocked open is not tried again until the next
  day or page load.
- Operators are asked to tell their members.
