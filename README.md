# Voxly

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="apps/web/public/brand/svg/voxly-logo-horizontal-light.svg" />
  <img src="apps/web/public/brand/svg/voxly-logo-horizontal-dark.svg" alt="Voxly" />
</picture>

Voxly is a small, self-hosted text and WebRTC voice chat application for
private groups. It provides invite-only accounts, server-scoped rooms,
presence, moderation, camera and screen sharing without depending on a hosted
chat or TURN provider.

## Screenshots

![Chat Interface](docs/screenshots/chat.png)

![Voice Call](docs/screenshots/screen-share.png)

## Features

- Invite-only accounts and persistent browser sessions
- Text and voice rooms with live Socket.IO presence
- Microphone, camera, screen sharing, and optional screen audio
- Per-account notification sounds for voice, messages, and connection changes
- Owner CLI for initial access and recovery
- SQLite storage with a single Node.js application container
- Optional self-hosted Coturn fallback for restrictive networks
- English and Turkish interface

## Requirements

For local development:

- Node.js 22.13 or later
- npm

For self-hosting:

- A Linux server with Docker Engine and Docker Compose
- A domain name and an HTTPS reverse proxy such as Nginx or Caddy
- Optional: a second DNS hostname for Coturn

## Local development

The experimental Windows-first Tauri client has a separate
[desktop development guide](docs/desktop.md) and
[Windows acceptance procedure](docs/desktop-windows-acceptance.md). It does not
change the requirements for self-hosting the application.

```sh
npm install
npm run build -w @voxly/server
DATABASE_PATH=./voxly.sqlite VOXLY_PUBLIC_URL=http://127.0.0.1:5173 \
  npm run start -w @voxly/server
```

In another terminal:

```sh
npm run dev -w @voxly/web
```

Create the first owner and open the one-use URL printed by the command:

```sh
DATABASE_PATH=./voxly.sqlite VOXLY_PUBLIC_URL=http://127.0.0.1:5173 \
  npm run owner:create -w @voxly/server -- --nickname "Owner"
```

## Docker quick start

```sh
cp .env.example .env
docker compose up -d --build app
docker compose exec app npm run owner:create -w @voxly/server -- --nickname "Owner"
```

The application binds to `127.0.0.1:3000` by default. Put Nginx, Caddy, or an
equivalent HTTPS reverse proxy in front of it before exposing it publicly.

The Music bot is a separate service, off unless asked for: set `VOXLY_BOT_TOKEN`
and `COMPOSE_PROFILES=music` in `.env`, then `docker compose up -d --build`. See
[Running the Music bot](docs/self-hosting.md#running-the-music-bot).

For a complete production walkthrough, including DNS, TLS, Nginx/Caddy,
backups, updates, and troubleshooting, see
[Self-hosting Voxly](docs/self-hosting.md).

For reliable WebRTC connections across mobile, corporate, and carrier-grade
NAT networks, deploy the optional TURN overlay described in
[Self-hosting Coturn](docs/turn.md).

## Repository layout

```text
apps/server       Fastify, Socket.IO, SQLite, and owner CLI
apps/web          React and Vite client
apps/bot          Music bot process: joins voice rooms as a peer and plays audio
packages/shared   Shared event and DTO types
docs              Operator and deployment documentation
infra             Runnable reverse-proxy and Coturn examples
compose.yaml      Core application deployment (host-installed proxy)
compose.external-proxy.yaml  Alternative for container-managed proxies
compose.turn.yaml Optional Coturn overlay
Dockerfile        Production images: the application, and the Music bot
```

Use `compose.yaml` when Nginx or Caddy runs on the host. Use
`compose.external-proxy.yaml` when the HTTPS proxy is itself a container managed
outside this project — Dokploy, Coolify, CapRover, or a hand-run Traefik. See
[Self-hosting Voxly](docs/self-hosting.md#container-managed-proxy).

## Configuration

Docker Compose reads `.env` from the repository root. Start from
[`.env.example`](.env.example) and never commit the resulting `.env` file.

| Variable                                                               | Purpose                                                                          |
| ---------------------------------------------------------------------- | -------------------------------------------------------------------------------- |
| `VOXLY_PUBLIC_URL`                                                     | Public HTTPS URL used for links and secure-cookie defaults                       |
| `VOXLY_HTTP_PORT`                                                      | Host loopback port used by the reverse proxy                                     |
| `PROXY_NETWORK`                                                        | Existing proxy network (`compose.external-proxy.yaml` only)                      |
| `TRUST_PROXY`                                                          | Read client IPs from `X-Forwarded-For` (default `true`)                          |
| `DATABASE_PATH`                                                        | SQLite path when running without Docker                                          |
| `TURNSTILE_SITE_KEY` / `TURNSTILE_SECRET_KEY`                          | Optional Cloudflare Turnstile protection                                         |
| `ANALYTICS_PROVIDER` / `ANALYTICS_SCRIPT_URL` / `ANALYTICS_WEBSITE_ID` | Optional landing-page analytics; disabled by default                             |
| `ANALYTICS_TRACK_APP`                                                  | Also count signed-in app opens anonymously in Umami; off by default              |
| `VOXLY_BOT_TOKEN`                                                      | Credential shared by the application and the Music bot; blank runs without it    |
| `COMPOSE_PROFILES`                                                     | Set to `music` to run the Music bot service                                      |
| `VOXLY_YTDLP_VERSION` / `VOXLY_YTDLP_CLIENT`                           | The yt-dlp release built into the bot image, and the upstream client it presents |
| `VOXLY_BOT_MEMORY_LIMIT` / `VOXLY_BOT_MEMORY_RESERVATION`              | Music bot container memory ceiling and reservation                               |
| `TURN_REALM` / `TURN_STATIC_AUTH_SECRET`                               | Enable authenticated self-hosted TURN                                            |
| `TURN_CREDENTIAL_TTL_SECONDS`                                          | Relay credential lifetime, and so how long removal takes to reach TURN (`3600`)  |
| `VOXLY_TURN_MEMORY_LIMIT`                                              | Hard Coturn container memory ceiling                                             |
| `VOXLY_TURN_MEMORY_RESERVATION`                                        | Soft Coturn memory reservation                                                   |

The complete TURN variable reference is in [docs/turn.md](docs/turn.md).
Owner and member session recovery procedures are documented in
[the self-hosting guide](docs/self-hosting.md#7-recover-owner-and-member-access).

## Security model

- Invite, session, access, and owner-claim tokens are 256-bit random values
  stored as SHA-256 hashes.
- Security headers, including a Content Security Policy that pins the script,
  frame, and connect origins the client actually uses, are set by the
  application rather than the proxy, so Nginx, Caddy, and PaaS deployments all
  get the same policy.
- Unauthenticated endpoints and authenticated writes are rate limited per
  client IP.
- TURN credentials are short-lived and available only from an authenticated
  endpoint; the shared TURN secret is never returned to browsers.
- The application port is loopback-only in Docker Compose.
- WebRTC media is sent peer-to-peer when possible and is not stored by Voxly.
- Coturn is optional, separately deployed, quota-limited, and has no public
  administration interface.

## Documentation

- [Self-hosting guide](docs/self-hosting.md)
- [Coturn/TURN guide](docs/turn.md)
- [Optional Cloudflare notes](docs/cloudflare.md)
- [Notification sounds](docs/notification-sounds.md)
- [Nginx example](infra/nginx.example.conf)
- [Caddy example](infra/Caddyfile.example)
- [Standalone Coturn example](infra/coturn.example.conf)

## Verification

```sh
npm run typecheck
npm test
npm run build
docker compose config --quiet
```

When the Music bot is enabled:

```sh
docker compose --profile music config --quiet
```

When TURN is enabled:

```sh
docker compose -f compose.yaml -f compose.turn.yaml config --quiet
```
