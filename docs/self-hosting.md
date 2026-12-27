# Self-hosting Voxly

This guide deploys Voxly on a Linux server using Docker Compose and an existing
Nginx or Caddy reverse proxy. Commands assume the repository is installed at
`/opt/voxly`; use a different absolute path if preferred.

## 1. Prerequisites

- A Linux server with a public IPv4 address
- Docker Engine with the Compose plugin
- Git
- A DNS hostname such as `chat.example.com`
- Nginx, Caddy, or another HTTPS reverse proxy
- Inbound TCP ports 80 and 443 open for the web application

The server should have at least 1 GB of memory. The defaults in `.env.example`
are conservative enough for a small private deployment.

Coturn has separate `VOXLY_TURN_MEMORY_LIMIT` and
`VOXLY_TURN_MEMORY_RESERVATION` controls. The TURN guide explains sizing and
the safe certificate export required when ACME keys are root-only.

## 2. DNS

Create an `A` record for the application hostname:

```text
chat.example.com → 203.0.113.10
```

Create an `AAAA` record only when IPv6 is configured on the server and in its
firewall. Wait for DNS to resolve before requesting a TLS certificate.

## 3. Install and configure Voxly

```sh
sudo git clone https://github.com/REDLANTERNDEV/Voxly.git /opt/voxly
sudo chown -R "$USER":"$USER" /opt/voxly
cd /opt/voxly
cp .env.example .env
```

Edit `.env` and set at least:

```dotenv
VOXLY_PUBLIC_URL=https://chat.example.com
VOXLY_HTTP_PORT=3000
ENABLE_HTTP_OWNER_BOOTSTRAP=false
```

Keep `.env` readable only by trusted operators. Do not configure
`OWNER_BOOTSTRAP_TOKEN` in production; create owner access from the CLI.

### The Music bot account

Every server carries a Music bot account, created with the server and added to
existing servers the next time the application starts. It appears in the member
list marked as a Bot, and it is offline until a Music bot process is running.

The bot process cannot log in the way a person does, so it authenticates with a
credential you generate and give to both processes:

```sh
openssl rand -base64 36
```

```dotenv
VOXLY_BOT_TOKEN=<the generated value>
```

Leave `VOXLY_BOT_TOKEN` blank to run without the bot. The accounts still appear
in the member list, offline, and the application registers no credential
endpoint at all.

Treat this value like the TURN secret: whoever holds it can act as every Music
bot on the deployment. It grants no owner powers and no access to any server the
bot is not already a member of. Rotate it by changing it in both places and
restarting them; sessions the bot already holds expire within the hour.

### Running the Music bot

The bot plays audio from YouTube. It fetches with **yt-dlp** and encodes with
**ffmpeg** — ordinary programs rather than npm packages, so `npm install` does
not bring them. The bot image installs both at fixed versions, so there is
nothing to install for the Compose deployment below; a bot you run some other
way needs both on its `PATH`. yt-dlp has to be 2025.11.12 or newer and installed
with its challenge solver, as `pip install "yt-dlp[default]"` does, because an
older one refuses the option the bot starts it with. The ffmpeg build needs
`libopus`, because one without it cannot encode anything. No API key is required
or used, by the bot or by you.

The bot is its own Compose service, built from its own image, and it is off
until you ask for it. Set the token above, then turn it on in `.env`:

```dotenv
COMPOSE_PROFILES=music
```

```sh
docker compose up -d --build
docker compose logs --tail=50 bot
```

That is all of it. The image carries yt-dlp and ffmpeg at fixed versions, the
bot reads the token you already set, and it reaches the application over the
internal Docker network — no extra hostname, port, or certificate. The Music
account goes online in every server's member list within a few seconds.

`COMPOSE_PROFILES=music` makes every later `docker compose` command include the
bot. To leave `.env` alone and enable it one command at a time, use
`--profile music` instead:

```sh
docker compose --profile music up -d --build
```

Because it is a separate service, music restarts on its own and chat and voice
keep running while it does:

```sh
docker compose restart bot
docker compose logs -f bot
```

When you update Voxly, look at two lines your `.env` may still carry from an
earlier release, because a value there wins over the new default. Set
`VOXLY_BOT_MEMORY_LIMIT` to at least `512m`: older examples shipped `320m`, which
leaves little room for the JavaScript solver yt-dlp now runs. And delete
`VOXLY_YTDLP_VERSION`, or raise it, so that the image is not built with the older
yt-dlp it names.

To stop running the bot, remove `COMPOSE_PROFILES=music` and run
`docker compose up -d --remove-orphans`. The accounts go back to appearing
offline; nothing else changes.

Running it outside Compose still works and is the right thing for a bot on
another host. Give it the same token and an address that reaches the
application from wherever it runs, and install yt-dlp and ffmpeg there
yourself:

```sh
VOXLY_SERVER_URL=https://chat.example.com \
VOXLY_BOT_TOKEN=<the same value> \
  npm run start -w @voxly/bot
```

Three further values are optional, in `.env` for the Compose service or in the
environment of a bot you start yourself:

| Variable             | Default             | What it is for                                  |
| -------------------- | ------------------- | ----------------------------------------------- |
| `VOXLY_YTDLP_PATH`   | `yt-dlp`            | Where yt-dlp is, if it is not on `PATH`         |
| `VOXLY_FFMPEG_PATH`  | `ffmpeg`            | Where ffmpeg is, if it is not on `PATH`         |
| `VOXLY_YTDLP_CLIENT` | yt-dlp's own choice | Which upstream client yt-dlp presents itself as |

Once it is running, anyone in a voice channel gets a Music button among the call
controls, which opens the Music window. Paste a YouTube link and the bot joins
that channel and plays it for everyone in it; its row lights while it plays, the
same as anyone speaking. Only someone already in
the channel can ask for music, and the bot will not play in the AFK channel. A
link it cannot play — a playlist, a live stream, a video that is private,
deleted or blocked where your server is — says so rather than doing nothing.
Videos longer than two hours are refused too: the bot keeps the whole Track it
is playing in memory, and one process serves every server, so length is what
keeps it inside its default 512 MB limit. If you raise `VOXLY_BOT_MEMORY_LIMIT`,
the two-hour bound still applies; it is set in `musicTrackMaxSeconds`.

The bot leaves a channel by itself five minutes after the last person leaves it,
and the queue goes with it. The wait is deliberate: reloading a page takes you
out of the voice channel for a second or two, and coming straight back finds the
music still playing rather than gone. To send it away sooner, use the panel's
own control — or mute it from the member list exactly as you would mute anyone,
which stops the music itself and not only the bot's row.

You cannot move the bot between channels the way you can move a person. It goes
where somebody in the channel summons it, so the way to have it play somewhere
else is to paste a link there; moving it would either put it in a channel nobody
there asked for it or throw away the queue it was playing from.

**Expect this to break occasionally.** YouTube changes how it serves video
several times a year, and yt-dlp stops working until it catches up. Fixes
usually arrive in its nightly releases within days, so the repair is to update
yt-dlp and restart the bot. The bot's log carries yt-dlp's own reason for each
refusal; a line about confirming you are not a bot means YouTube distrusts your
server's address, which a newer version may not cure. `VOXLY_YTDLP_CLIENT` sometimes works around it
sooner — yt-dlp's own documentation lists the client names it accepts. Nothing
else in Voxly is affected while music is broken: chat, voice and screen sharing
carry on.

The image pins the version, so updating yt-dlp means rebuilding the bot. A Voxly
release raises the pin for you; when you would rather not wait for one, name the
version yourself in `.env` and rebuild that one service:

```dotenv
VOXLY_YTDLP_VERSION=2026.12.12
```

```sh
docker compose up -d --build bot
```

Releases are listed at <https://github.com/yt-dlp/yt-dlp/releases>. Nothing
updates itself: the bot's filesystem is read-only, so a version arrives only
when you build one. Chat and voice are untouched by that rebuild — it is the
only service that stops.

There is no account to ban, because the bot never signs in anywhere. The
realistic failure is your server's address being rate-limited, which is
temporary and clears on its own.

The bot connects to each Listener directly, exactly as members connect to each
other, so it needs whatever the rest of your voice does — reachable peers, or
Coturn when they are behind NAT. It reads its TURN credentials from the same
endpoint the browser does. Its bandwidth grows with the number of people
listening, so a channel it plays into costs roughly what one more talkative
member would.

### What to check yourself, once

Voxly can tell you the bot is running and authenticated. It cannot tell you that
the music sounds right, and neither can any healthcheck — the fetch path lives
in two external programs and ends in somebody's headphones. Check these once,
after enabling the bot, with a browser and a voice channel:

- **A pasted link plays**, and the bot's row lights while it does. This is the
  whole path — yt-dlp, ffmpeg, and the peer connection — in one press.
- **A typed name finds the right song.** Each result should carry a length and a
  channel, and choosing one should play that Track and not another.
- **An owner's mute silences it.** Mute the Music account from the member list
  while a Track is playing; the room should go quiet, and unmuting should carry
  on from where it stopped rather than restart the Track.
- **It is clear** — no stutter, no metallic edge. If Listeners are behind NAT,
  this is also the check that TURN is carrying the bot's media as well as
  everyone else's; see [the TURN guide](turn.md).

If the first one fails, `docker compose logs bot` names which program could not
run or what the extractor said. A Track that resolves and then plays nothing is
the one failure worth reporting as a bug rather than as YouTube changing again.

### Optional landing-page analytics

Analytics are off unless you turn them on: a default deployment loads no
third-party script and contacts no analytics host. When configured, the
provider script is loaded only on the public landing page (`/`), unless you also
[count app opens](#counting-signed-in-members). Authenticated
routes — which contain server and room IDs — are never reported, and automatic
SPA route tracking is disabled on purpose.

For a self-hosted Umami (or another instance using the same script tag):

```dotenv
ANALYTICS_PROVIDER=umami
ANALYTICS_SCRIPT_URL=https://analytics.example.com/script.js
ANALYTICS_WEBSITE_ID=00000000-0000-0000-0000-000000000000
```

For Umami Cloud, use the script URL from its tracking-code panel:

```dotenv
ANALYTICS_PROVIDER=umami
ANALYTICS_SCRIPT_URL=https://cloud.umami.is/script.js
ANALYTICS_WEBSITE_ID=00000000-0000-0000-0000-000000000000
```

For Google Analytics 4, only the measurement ID is needed:

```dotenv
ANALYTICS_PROVIDER=google
ANALYTICS_WEBSITE_ID=G-XXXXXXXXXX
```

The application adds the provider's origins to its own Content-Security-Policy,
so no proxy-side header change is required. An incomplete configuration fails at
startup rather than silently disabling tracking.

### Sending events somewhere other than the provider's endpoint

Whichever provider you pick, it fetches a script from one host and posts events
to a second one. The two are the same host only for an ordinary self-hosted
Umami; the defaults for everything above are already known, so most deployments
need nothing here.

Set `ANALYTICS_HOST_URL` when your deployment moved that second host:

```dotenv
# Self-hosted Umami whose COLLECT_API_HOST points elsewhere
ANALYTICS_HOST_URL=https://analytics.example.com

# GA4 through a server-side tagging container (gtag transport_url)
ANALYTICS_HOST_URL=https://gtm.example.com
```

Getting this one wrong is quiet rather than loud: the script loads normally and
the browser refuses each event it tries to send. If a configured provider
records nothing, open the landing page and look for a `Content-Security-Policy`
violation in the browser console naming a host that is not in `connect-src` —
that host is the value to put here.

Note what is deliberately _not_ counted. By default only the public landing page
(`/`) is reported, and only for visitors who are not signed in. Authenticated
routes carry server and room IDs, so they are never sent, and no `/invite` or
in-app navigation appears in your dashboard. A working setup still shows far
fewer page views than total traffic, and none at all from members who stay
signed in.

### Counting signed-in members

To see how many people use your Voxly each day, also set:

```dotenv
ANALYTICS_TRACK_APP=true
```

Voxly then reports one view of `/app` when a signed-in member opens it, and
another if they come back on a later day to a page they left open. In Umami,
visitors to `/app` are devices your members used, and visitors to `/` are people
who were not signed in.

- The address is always `/app`. No account, server, room, message, page title or
  in-app address is sent. Umami still derives its usual visitor details, such as
  browser, screen size, language and approximate country.
- Numbers are approximate. Umami counts devices rather than accounts, so a phone
  and a computer are two visitors, and anyone blocking analytics is missing.
- It works with Umami only. Voxly refuses to start with it on for Google
  Analytics, which can record in-app addresses by itself.
- To turn all analytics off again, blank the provider values. The switch does
  nothing without them, and Voxly notes in its log that it was ignored.
- Tell your members before turning it on.

## 4. Start the application

```sh
docker compose config --quiet
docker compose up -d --build app
docker compose ps
docker compose logs --tail=100 app
```

With `COMPOSE_PROFILES=music` set, drop the `app` from the `up` line to start
the bot alongside it, and check the rendered configuration with the profile
enabled:

```sh
docker compose --profile music config --quiet
docker compose up -d --build
```

The host listener is `127.0.0.1:3000` by default. It is intentionally not
reachable directly from the internet.

Confirm the container is serving before putting a proxy in front of it:

```sh
curl -fsS http://127.0.0.1:3000/api/health
```

`GET /api/health` is unauthenticated and verifies that the process can still
reach SQLite. It is what the container healthcheck probes, and it is the right
target for an external uptime monitor or a load balancer.

## 5. Configure a reverse proxy

### Nginx

Copy [`infra/nginx.example.conf`](../infra/nginx.example.conf), replace
`chat.example.com`, enable the site, and request a certificate:

```sh
sudo nginx -t
sudo systemctl reload nginx
sudo certbot --nginx -d chat.example.com
```

The example forwards normal HTTP requests and WebSocket upgrades used by
Socket.IO. If Nginx already hosts other applications, add Voxly as a separate
`server` block rather than replacing the global configuration.

Keep the `X-Forwarded-For` header in place. Voxly rate limits by client IP, and
without that header every request appears to come from the proxy, so one
abusive client would consume the limit for everyone. Set it to `$remote_addr`
as the example does, not `$proxy_add_x_forwarded_for`: Voxly reads the leftmost
address, and appending would keep whatever the client sent there. Behind
Cloudflare, restore the visitor address with nginx's realip module
(`set_real_ip_from` for Cloudflare's ranges and `real_ip_header
CF-Connecting-IP`) so `$remote_addr` is the visitor rather than the edge. Caddy 2.5
and later replaces the header by default and needs no change. If you ever expose the
application port directly to the internet instead, set `TRUST_PROXY=false` so a
forged header cannot be used to evade those limits. Both Compose files pass
`TRUST_PROXY` from `.env` into the container; leaving it unset keeps the default
of `true`.

Do not add security headers in the proxy. Voxly sets its own CSP, HSTS,
`X-Frame-Options`, `X-Content-Type-Options`, and `Referrer-Policy` so that every
hosting method has an identical policy; proxy-level overrides silently diverge
from the tested one.

### Caddy

Copy [`infra/Caddyfile.example`](../infra/Caddyfile.example), replace the
hostname, and reload Caddy. Caddy obtains and renews the web certificate
automatically when DNS and ports 80/443 are reachable.

### Container-managed proxy

The Nginx and Caddy instructions above assume the proxy is installed on the host
itself, which is why `compose.yaml` publishes the application on
`127.0.0.1:3000`.

Some deployments instead run the HTTPS proxy as a container managed outside this
project — a PaaS such as Dokploy, Coolify, or CapRover, or a hand-run Traefik.
A containerized proxy cannot reach a loopback-published host port, so the
application has to join the proxy's own Docker network. Use
[`compose.external-proxy.yaml`](../compose.external-proxy.yaml) for that case.
It is identical to `compose.yaml` except that it drops the published host port
and attaches to an existing external network:

```sh
PROXY_NETWORK=dokploy-network \
VOXLY_PUBLIC_URL=https://chat.example.com \
  docker compose -f compose.external-proxy.yaml up -d --build
```

`PROXY_NETWORK` defaults to `dokploy-network`; set it to `coolify` or whatever
your platform calls its shared network. The network must already exist —
Compose will not create it.

With a PaaS, point the service at this repository, set the compose path to
`compose.external-proxy.yaml`, and let the platform assign the domain. The
platform terminates TLS and issues certificates, so no Certbot step is needed
for the web application. `VOXLY_PUBLIC_URL` is mandatory in this file — it is
what makes session cookies `Secure`, and there is no `.env` file to fall back
on.

Everything else — the security hardening, memory limits, healthcheck, and data
volume — is the same as `compose.yaml`.

## 6. Create the first owner

```sh
cd /opt/voxly
docker compose exec app npm run owner:create -w @voxly/server -- --nickname "Owner"
```

Open the one-use HTTPS link printed by the command. Voxly stores only the token
hash, and the link cannot be displayed again. Generate another claim from the
CLI if it expires or is lost.

## 7. Recover owner and member access

Voxly does not store recoverable passwords or raw session tokens. Browser
Sessions last 180 days and slide forward on the 15-minute activity touch, with
a seven-day renewal floor. Clearing browser storage, explicitly signing out, or
losing a device removes that device's local access; it does not delete the
global user account, server memberships, roles, or message history.

Members can usually resolve both cases themselves and do not need the operator:

- **Adding a device** — on a device that is already signed in, open the sidebar
  and choose **Link a device**. The code it shows is worth 90 seconds and one
  use, and the new device is not signed in until the first one approves it.
  Nothing is signed out; both devices keep working.
- **Lost every device** — go to `/recover` and enter the recovery code saved
  when the account was created. This signs the account out **everywhere** and
  issues a replacement code, which is deliberate: it means a stolen recovery
  code cannot be used without the member noticing.

Accounts created before this existed have no recovery code until the member
creates one from **Recovery code** in the sidebar. It is worth asking members to
do that before they need it.

The operator paths below remain the backstop for an owner who has lost
everything, and for a member who lost their devices _and_ their recovery code.

### Owner lost browser access

Do not run `owner:create` again. Create a short-lived, one-use login claim for
the existing owner:

```sh
cd /opt/voxly
docker compose exec app npm run owner:claim -w @voxly/server -- --nickname "Owner"
```

Open the printed URL on the browser that should receive the new owner session.
The claim expires after 10 minutes by default and cannot be reused. A different
lifetime can be requested when necessary:

```sh
docker compose exec app npm run owner:claim -w @voxly/server -- \
  --nickname "Owner" --expires-in-minutes 30
```

Anyone holding this URL can become the existing owner, so transfer it through a
trusted channel and do not paste it into logs, tickets, or public chat.

### Member lost browser access

The owner should open **Owner controls → Users**, find the existing member, and
select **Access link**. Send the generated URL to that member through a trusted
channel. It expires after 15 minutes, works once, and creates a new browser
session for the same global account. It does not create a duplicate user and it
preserves every existing server membership.

The 15-minute lifetime applies only to this account-recovery access link. It
does not change server invite expiry. Server invites are used to add or re-add a
member to one selected server. The owner independently chooses an expiry of 30
minutes, 1/6/12 hours, 1/7/30 days, or no expiry, and a capacity of
1/5/10/25/50/100 uses or no usage limit. Each account consumes a link at most
once, and capacity is claimed atomically.

An access link is not an invitation:

- An active member who only lost their cookie should receive an access link.
- A kicked member must rejoin the intended server with a new server invite.
- A banned member cannot use an access link or invite until an owner unbans them.
- If a link expires or is consumed on the wrong browser, generate a new link;
  the old raw token cannot be recovered from the database.

Verify the person's identity before issuing a recovery link. A recovery link
restores the whole global account, including its memberships in other servers.

### Investigate unexpected sign-outs

Before issuing recovery access where practical, record the deployed version,
Account id and approximate incident time. Inspect existing Session and audit
records with the read-only command (use the configured database path):

```sh
docker compose exec app npm run sessions:diagnose -w @voxly/server -- \
  --database /data/voxly.sqlite --account-id ACCOUNT_ID
```

For a local build, use the same workspace command with a local database path.
The command opens an existing file read-only, runs no migrations, and reports
Session creation, activity, expiry, revocation and correlated audit events.
It excludes credentials and token hashes. Reports still identify Accounts and
Devices; share them privately. Older events may lack a Session id; the report
also correlates legacy owner revocations by their target Session id.

Match each available incident to explicit logout, Device/owner revocation,
Account bans/deletion, recovery or expiry. A live Session with no corresponding
revocation is insufficient to prove a browser lost its cookie. Check the member's
Chrome profile, exact hostname, Incognito use and site-data deletion settings
as evidence checks, without assuming they caused the incident.

New `session.stale_rejected` events identify confirmed old credentials rejected
after grace, once per credential. This still blocks the old credential but
deliberately leaves its valid successor signed in. A replacement only counts
as delivered once it is five minutes old, so a browser or desktop app killed
before writing its newest cookie to disk recovers instead of being signed out
(ADR-0033). Structured authentication
logs include safe reason codes (`missing_cookie`, `unknown_token`, `revoked`,
`expired`, `account_unavailable`, `stale_token`), request identifiers and Session
ids where known; delivery recovery logs use `session.recovered`. No credentials
or hashes appear in these diagnostic records. These additions cannot explain
older incidents for which evidence was never recorded.

Browser cookie names now include a token-specific suffix. Both legacy fixed
names remain readable and upgrade on successful HTTP authentication. Deploy
the compatible reader and writer together. Any rollback must retain support
for the new names; an older fixed-name-only reader will sign upgraded browsers
out. Existing revoked Sessions remain revoked and need an Access link or another
recovery method. See [ADR-0031](adr/0031-stale-session-rejection-preserves-successors.md).

After building, run `npm run test:session:browser` with Playwright Chromium
installed to check real cookie storage, response reordering, multiple tabs,
profile reopening and reconnect authentication locally.

## 8. Add reliable TURN connectivity

Voice can connect peer-to-peer without Coturn, but some mobile, corporate, and
carrier networks block direct WebRTC paths. Production operators should follow
[the TURN guide](turn.md) and deploy `compose.turn.yaml`.

Nginx or Caddy does not HTTP-proxy TURN traffic. Browsers connect directly to
Coturn on its dedicated hostname and ports.

## Updates

Read release notes before updating, then back up SQLite and rebuild:

```sh
cd /opt/voxly
docker compose exec app sh -c 'cp /data/voxly.sqlite /data/voxly.sqlite.pre-update'
git pull --ff-only
docker compose up -d --build app
docker compose ps
docker compose logs --tail=100 app
```

When Coturn is enabled, use both Compose files for update and status commands:

```sh
docker compose -f compose.yaml -f compose.turn.yaml up -d --build
```

The Music bot is updated by the same `git pull` and rebuilt separately, which is
also how a music problem is repaired without interrupting anyone:

```sh
docker compose up -d --build bot
```

### Automatic browser-app updates

Voxly checks the deployed client version every five minutes and whenever a
backgrounded browser tab or installed app becomes visible again. When a new
version is available, it reloads itself automatically. If the member is in a
voice room, the existing reload-resume path briefly reconnects that room.

The first deployment containing this update cannot reach browser windows that
are already running an older client without the checker. Those windows need one
final manual reload; later deployments update automatically.

The microphone worklet is emitted with a content hash in its asset filename,
so a freshly loaded client requests the matching processor version. Keep HTML
entry pages revalidated rather than applying a long browser cache lifetime to
them; long-lived caching belongs on hashed assets. Voxly emits these cache
headers itself. With Cloudflare, keep Browser Cache TTL set to respect origin
headers and ensure Cache Rules do not override this distinction.

## Backups and restore

The `voxly_data` Docker volume contains the SQLite database. Create a consistent
backup with SQLite's online backup command when available:

```sh
mkdir -p backups
docker compose exec -T app node -e \
  "const { DatabaseSync } = require('node:sqlite'); const db = new DatabaseSync('/data/voxly.sqlite'); db.exec(\"vacuum into '/data/voxly-backup.sqlite'\"); db.close()"
docker compose cp app:/data/voxly-backup.sqlite ./backups/voxly-$(date +%F).sqlite
```

Store backups outside the VPS. To restore, stop the application, replace
`/data/voxly.sqlite` inside the volume with a verified backup, and start the
application again. Keep the original database until the restored deployment
has been tested.

## Firewall checklist

For the core application, expose only the reverse proxy and SSH:

- TCP 22, or the server's configured SSH port
- TCP 80 for ACME HTTP validation and redirects
- TCP 443 for HTTPS and secure WebSocket traffic

Do not expose TCP 3000. TURN requires additional ports listed in
[docs/turn.md](turn.md). If the hosting provider has a network firewall, its
rules must match the host firewall.

The Music bot needs no inbound port at all. It makes outbound HTTPS connections
to YouTube and outbound UDP for the media it sends to Listeners, so a deployment
that restricts _egress_ has to allow both or the music will resolve and then
never play.

## Troubleshooting

### The application returns 502

```sh
docker compose ps
docker compose logs --tail=200 app
curl -i http://127.0.0.1:3000/api/health
sudo nginx -t
```

`GET /api/health` returns `200` with `{"status":"ok"}` when the app is reachable
and can read its database. A connection refusal means the container or
configured host port is unavailable.

### Presence or voice state does not update

Confirm the reverse proxy forwards WebSocket upgrade headers and that no CDN
rule disables WebSockets for `/socket.io/`.

### Cookies do not persist

Set `VOXLY_PUBLIC_URL` to the exact public HTTPS origin and do not mix HTTP and
HTTPS URLs. Check the reverse proxy's forwarded protocol headers.

### Pages load but nothing can be posted, or realtime never connects

Voxly refuses writes and realtime connections from any browser origin other
than `VOXLY_PUBLIC_URL` (ADR-0032), so a sibling subdomain cannot act as a
signed-in member. Open the installation at exactly that address — not a LAN IP,
a second hostname, or `http://` when it is set to `https://`.

### Voice works only on the same network

Deploy Coturn and perform the relay checks in [docs/turn.md](turn.md). This is
normally a NAT/firewall issue rather than an Nginx issue.

### Voice breaks up during a call

Confirm both members are running the updated client in Settings → About. After
deploying an update, reload an older browser or PWA outside the active call.
Packet loss and timing correction remain visible in the voice quality signal;
the client preserves progressing audio and lets the browser adapt. Automatic
media repair requires sustained stalled audio while speech is expected.
Disconnected or failed media connections still have their own recovery path.

During an interruption, the affected listener can download the voice diagnostics
report beside the voice quality signal. A report from the speaker at the same
time helps distinguish capture, transport, and playback failures. These reports
contain bounded diagnostic measurements, not recorded conversation audio, and
are downloaded locally rather than uploaded automatically.

### The Music account stays offline

```sh
docker compose ps bot
docker compose logs --tail=100 bot
```

No `bot` container at all means the profile is not enabled — set
`COMPOSE_PROFILES=music` in `.env` and run `docker compose up -d --build`. A
container that keeps restarting says why on its first line: a blank or rejected
`VOXLY_BOT_TOKEN` is the usual answer, and the value has to be identical to the
application's. Nothing else in Voxly is affected while the bot is down.
