# Optional Cloudflare configuration

Cloudflare is not required to self-host Voxly. When it is used, keep the web
application and TURN DNS records separate:

- `chat.example.com`: may be proxied through Cloudflare.
- `turn.example.com`: must be **DNS only** with the normal Cloudflare proxy
  disabled.

Cloudflare can provide DNS, HTTPS edge termination, WAF rules, coarse rate
limiting, WebSocket proxying, and optional Turnstile protection. It does not
replace Voxly's backend authorization.

Cloudflare JavaScript Detections may inject an inline script into HTML
responses. Voxly sends a fresh CSP script nonce on each response so Cloudflare
can authorize that script. Keep `script-src` free of `'unsafe-inline'`; the
Turnstile and configured analytics origins are already added by the application
policy. If a proxy or custom response-header rule replaces Voxly's
`Content-Security-Policy`, preserve the complete per-response header, including
its nonce, or JavaScript Detections will be blocked.

Do not apply Turnstile or interactive challenges to Socket.IO, room state,
voice signaling, or WebRTC traffic. If Turnstile is enabled, configure it only
for the low-frequency invite acceptance flow and set both values in `.env`:

```dotenv
TURNSTILE_SITE_KEY=public-site-key
TURNSTILE_SECRET_KEY=private-secret-key
```

Coturn must remain directly reachable because Cloudflare's normal HTTP proxy
does not carry arbitrary STUN/TURN UDP and TCP traffic.

## Latency

A proxied chat hostname adds Cloudflare's route to sign-in, messages and
signaling only. Voice, camera and screen media travel between members directly
or through Coturn and never cross the proxy, so the proxy does not change call
latency. Voxly shows a member the latency of the media path during a call, in
the voice connection details in the dock, and never the round trip to the server.
