# Deploy the MCP server to the internet

`forge-anything deploy` puts the MCP server on the internet for any
user, through that user's own Cloudflare account. Nothing here is tied
to the maintainer or any one account, domain, or token. You only give
the domain; the command does the rest:

```bash
forge-anything deploy --domain mcp.example.com
```

## What you need first

- The `forge-anything` CLI installed (see [docs/MCP.md](MCP.md)).
- `cloudflared` installed
  ([download](https://developers.cloudflare.com/cloudflare-one/connections/connect/downloads/)).
- A Cloudflare account, with the domain on it. You never type any
  account detail: the first run opens your browser and you log in
  there.

No API token, no account ID, no key made by hand. The first run
opens your browser once for the Cloudflare login; after that the
login is saved on the machine.

## Run it

Preview the whole plan first (nothing is created):

```bash
forge-anything deploy --dry-run --domain mcp.example.com
```

Then deploy:

```bash
forge-anything deploy --domain mcp.example.com
```

The command:

1. Logs in to Cloudflare once (`cloudflared tunnel login` opens
   your browser; the certificate lands in
   `~/.cloudflared/cert.pem`). Skipped when you are already logged
   in.
2. Finds the tunnel named `forge-anything-mcp`, or creates it
   (change the name with `--name`).
3. Points the hostname at the tunnel (`cloudflared tunnel route
   dns`: automatic DNS CNAME). A stale login is refreshed once and
   retried.
4. Generates a bearer token for the MCP server.
5. Saves everything to
   `~/.config/forge-anything/deploy-<name>.json` (mode 0600),
   writes the cloudflared config to
   `~/.config/forge-anything/cloudflared-<name>.yml`, and the bearer
   token to `~/.config/forge-anything/deploy-<name>.env` (mode 0600).
   The env file holds only the token: image/video generation on the
   deployed server reads the same saved config as a local run, so
   set the keys once with `forge-anything config set` (see
   [docs/QUICK_START.md](QUICK_START.md), phase 5) and the deployed
   server picks them up. Nothing is passed at deploy time. The full
   image/video reference is in `docs/MCP.md`.
6. Installs and starts two services for this OS (the MCP server
   and the tunnel), so the MCP keeps running after the terminal
   closes and across reboots, plus a tunnel watchdog that revives
   a dead tunnel connection (see "Tunnel watchdog" below). See
   "Manage the services" below for which backend each OS uses.
7. Verifies the public URL answers, retrying briefly for DNS.

It prints the public URL and the bearer token once:

```text
MCP is live at https://mcp.example.com/mcp
bearer token (printed once, saved in ~/.config/forge-anything/deploy-forge-anything-mcp.json):
<64 hex characters>
```

Save the token. Anyone with it can call the MCP, and the MCP can
read and write files and run shell commands. The token can be shown
again any time with `forge-anything mcp-key show`; it never has to
be hunted out of a file by hand.

## Manage the services

Deploy installs two services plus the tunnel watchdog (default
name shown), on the backend for the OS:

| OS | Backend | What is installed |
| --- | --- | --- |
| Linux | systemd user services | Two units, `forge-anything-mcp` and `forge-anything-mcp-tunnel`, plus the watchdog oneshot and timer `forge-anything-mcp-watchdog.service` / `.timer`, in `~/.config/systemd/user/` |
| macOS | LaunchAgents | Two plists, `io.galyarderlabs.forge-anything-mcp` and `io.galyarderlabs.forge-anything-mcp-tunnel`, plus the watchdog agent `io.galyarderlabs.forge-anything-mcp-watchdog` (`StartInterval` 120s), in `~/Library/LaunchAgents/` (0600; the token lives in the MCP plist, so a redeploy rewrites it) |
| Windows | Task Scheduler | Two tasks at logon, `Forge Anything MCP` and `Forge Anything MCP Tunnel`, running `.cmd` wrappers in the config dir that read the deploy env file, plus the repeating watchdog task `Forge Anything MCP Watchdog` (every 2 minutes) |

Manage them with the lifecycle commands (same names on every OS):

```bash
forge-anything status
forge-anything stop
forge-anything start
forge-anything restart
forge-anything status --name work
```

`status` prints each service in plain words (running, stopped,
failed, not installed) plus the public URL, and probes real
connectivity: the local health endpoint
(`http://127.0.0.1:<port>/health`) and the public one
(`https://<host>/health`), each with a short timeout. Process state
alone can lie: after a wifi drop, `cloudflared` can stay alive with
a dead connection, so the tunnel process is running while the
public health endpoint answers HTTP 530. The probe results and the
plain-words `Connection:` line (connected, disconnected, or error,
with the reason and the fix) say whether the endpoint actually
answers:

```text
forge-anything-mcp (https://mcp.example.com/mcp)
  MCP server: running (local health http://127.0.0.1:8931/health: answering, HTTP 200)
  Tunnel: running (public health https://mcp.example.com/health: HTTP 530)
  Watchdog: running
  Connection: disconnected — the MCP server answers locally but the public URL does not (HTTP 530); the tunnel connection is dead. Fix: forge-anything restart
```

`status` exits 0 whenever it could answer, even when a service is
stopped or the connection is disconnected. `start` and `stop` leave
services that are already in that state alone; `start` also arms
the watchdog (installing it first on a deploy that predates it),
and `stop` disarms it, so a stopped deploy stays stopped.
`restart` restarts both services, so the running server picks up a
new binary or new unit files, and refreshes and re-arms the
watchdog; a re-deploy restarts the services itself when they were
already installed. On macOS `stop` unloads the services, so they
stay stopped until `start` loads them again. When no deploy by
that name exists, or nothing was installed as a service (for
example the deploy was made with `--no-service`), the commands say
so instead of deploying anything.

## Tunnel watchdog

The watchdog runs `forge-anything tunnel-heal` about every two
minutes (systemd timer, LaunchAgent `StartInterval`, or repeating
scheduled task). Each check probes the local and public health
endpoints. When the local MCP server answers but the public
endpoint fails on two probes about ten seconds apart, and the
tunnel process is running, it restarts only the tunnel service.
That is the wifi-drop case: the tunnel process never exits, so the
service manager's restart-on-exit never fires, and only a probe
can see the connection is dead. A stopped tunnel is left alone, a
local server that does not answer is never "fixed" by restarting
the tunnel, and one failed probe is treated as a flap, not a dead
tunnel. While the network is still down the check keeps restarting
the tunnel every two minutes, which is harmless; the first check
after the network returns brings the endpoint back.

An install from before the watchdog existed picks it up without a
redeploy: `forge-anything restart` (or `start`) installs and arms
it, a re-deploy installs it, and `forge-anything upgrade` installs
or refreshes it when a deploy exists — including an up-to-date
run, which matters for the upgrade that first brings the watchdog,
because that upgrade is still run by the old binary. So after
upgrading to the first watchdog version, run `forge-anything
upgrade` once more, or `forge-anything restart`, and the watchdog
is in place; `status` shows `Watchdog: not installed` with that
fix until then. Later upgrades refresh it on their own.

Or use the OS commands directly:

```bash
# Linux
systemctl --user status forge-anything-mcp forge-anything-mcp-tunnel
systemctl --user restart forge-anything-mcp
systemctl --user stop forge-anything-mcp forge-anything-mcp-tunnel
systemctl --user disable --now forge-anything-mcp forge-anything-mcp-tunnel
# macOS
launchctl print gui/$(id -u)/io.galyarderlabs.forge-anything-mcp
launchctl kickstart -k gui/$(id -u)/io.galyarderlabs.forge-anything-mcp
launchctl bootout gui/$(id -u)/io.galyarderlabs.forge-anything-mcp
# Windows
schtasks /query /tn "Forge Anything MCP" /fo list /v
schtasks /run /tn "Forge Anything MCP"
schtasks /end /tn "Forge Anything MCP"
schtasks /delete /tn "Forge Anything MCP" /f
```

To run in the foreground instead (both stop with Ctrl-C), pass
`--no-service`. On a machine without a service backend,
`deploy` falls back to the foreground on its own and says so.

One honest limit: the macOS and Windows backends are covered by
the fake-command tests only. No real macOS or Windows run has
proved them yet (see `docs/CLI.md`); the systemd backend is the
one with a live run behind it.

## Connect a client

Point any MCP client that speaks Streamable HTTP at the URL, with the
bearer token as the `Authorization` header:

```json
{
  "url": "https://mcp.example.com/mcp",
  "headers": {
    "Authorization": "Bearer <your-token>"
  }
}
```

`GET /health` answers without a token, so a health check or a tunnel
probe can hit `https://mcp.example.com/health` freely.

## Connect a browser client (Gemini web, Claude web, ChatGPT)

Browser-based clients cannot send a bearer token directly: they need
OAuth. The same server carries a minimal OAuth 2.1 shim (discovery,
dynamic registration, authorize, token), so point the client at the
same URL and let it walk the OAuth flow:

1. The client discovers the flow from the 401 (`WWW-Authenticate`
   points at the protected-resource metadata).
2. It registers itself (`POST /register`) and opens
   `/authorize` in your browser.
3. The authorize screen asks for a secret: paste the bearer token
   (or set `FORGE_OAUTH_SECRET` to use a separate one). Only the
   operator, who holds the token, can approve a client.
4. The client exchanges the code at `/token` and calls the MCP.

Every code exchange returns the bearer token itself, and codes are
single-use, 5 minutes. The OAuth layer is for client compatibility,
not multi-user auth: the bearer token is still the credential, and
the authorize screen is the only gate. Do not publish the URL.

The whole flow, from install to a chatbot calling tools, is in
[docs/CHATBOT.md](CHATBOT.md).

## Run it again

Running `deploy` again with the same `--name` reuses the saved tunnel
and bearer token instead of creating new ones. To start over with a
new token, pass `--force` (the tunnel is found by name and reused).
To use a different hostname under the same name, pass `--force` too;
without it the command refuses, because the saved deploy belongs to
the old hostname.

## Rotate the bearer token

```bash
forge-anything mcp-key rotate
```

This generates a new token, saves it to the deploy state and the
env file the services read, and restarts the services, so the new
token is live at once. Clients using the old token stop working.
This is the recovery when a token leaked. `forge-anything deploy
--domain mcp.example.com --force` rotates the token too, as part of
a full redeploy; `mcp-key` does it without touching the tunnel, the
DNS, or the unit files. `mcp-key show`, `create`, and `delete`
cover the rest of the key's lifecycle; see `docs/CLI.md`.

## Serve over HTTP without the tunnel

`deploy` is a wrapper around the HTTP transport. To serve the MCP on
your own network (or behind your own reverse proxy) without
Cloudflare, run the server directly:

```bash
forge-anything mcp --http --port 8931 --public-url https://mcp.example.com
```

With no token given, the CLI generates one and saves it to
`~/.config/forge-anything/mcp-token` (mode 0600), prints it once,
and reuses it on later runs. Pass `--auth-token <token>` or set
`FORGE_MCP_TOKEN` to use your own instead. It listens on `127.0.0.1`
by default; pass `--host 0.0.0.0` only behind a proxy you trust, and
never expose it without the token. When the server sits behind a
proxy or tunnel, pass `--public-url` with the public base URL, so the
OAuth metadata advertises the right address (`deploy` does this for
you). Without it, the base is derived from each request's Host
header. See [docs/MCP.md](MCP.md).

## Troubleshooting

- **`cloudflared` is not on PATH.** Install it from the link above,
  then run `deploy` again.
- **Not logged in, and no terminal.** The login needs a browser, so
  a non-interactive run cannot do it. Run
  `cloudflared tunnel login` once in a terminal first.
- **Cloudflare rejected the saved login.** `deploy` refreshes the
  login once and retries. If it still fails, run
  `cloudflared tunnel login` yourself and try again.
- **The tunnel credentials file is missing.** The tunnel exists but
  its credentials are gone (usually `~/.cloudflared` was wiped).
  Delete the tunnel (`cloudflared tunnel delete <name>`) and run
  `deploy` again.
- **The DNS CNAME already exists and points elsewhere.** The
  command refuses to overwrite it. Delete or change the record in
  the Cloudflare dashboard first.
- **The port is in use.** Another server already listens on the MCP
  port (default 8931). Pass `--port <other>` to `deploy`.
- **The API path: no Cloudflare zone holds the hostname.** The
  domain is not on your Cloudflare account, or the token cannot see
  its zone.
