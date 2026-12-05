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
   `~/.config/forge-anything/cloudflared-<name>.yml`, and the tokens
   to `~/.config/forge-anything/deploy-<name>.env` (mode 0600).
   The env file also carries the image/video keys, from the
   `--image-api-key` / `--video-api-key` (and `--image-api-base`,
   `--image-model`, `--video-api-base`, `--video-model`) flags, or
   from the variables set in the shell you deploy from
   (`FORGE_IMAGE_API_KEY`, `FORGE_IMAGE_API_BASE`,
   `FORGE_IMAGE_MODEL`, `FORGE_VIDEO_API_KEY`,
   `FORGE_VIDEO_API_BASE`, `FORGE_VIDEO_MODEL`; a flag beats the
   matching variable). A service does not inherit your
   shell, so without this the deployed server's `image-generate` /
   `video-generate` would report not configured. `deploy --dry-run`
   says which ones it found (names only, never values). To change
   them later, edit the env file and restart the MCP service
   (`forge-anything stop && forge-anything start`), or set them
   (flags or shell) and redeploy. The full image/video reference is
   in `docs/MCP.md`.
6. Installs and starts two services for this OS (the MCP server
   and the tunnel), so the MCP keeps running after the terminal
   closes and across reboots. See "Manage the services" below for
   which backend each OS uses.
7. Verifies the public URL answers, retrying briefly for DNS.

It prints the public URL and the bearer token once:

```text
MCP is live at https://mcp.example.com/mcp
bearer token (printed once, saved in ~/.config/forge-anything/deploy-forge-anything-mcp.json):
<64 hex characters>
```

Save the token. Anyone with it can call the MCP, and the MCP can
read and write files and run shell commands.

## Manage the services

Deploy installs two services (default name shown), on the backend
for the OS:

| OS | Backend | What is installed |
| --- | --- | --- |
| Linux | systemd user services | Two units, `forge-anything-mcp` and `forge-anything-mcp-tunnel`, in `~/.config/systemd/user/` |
| macOS | LaunchAgents | Two plists, `io.galyarderlabs.forge-anything-mcp` and `io.galyarderlabs.forge-anything-mcp-tunnel`, in `~/Library/LaunchAgents/` (0600; the token lives in the plist, so a redeploy rewrites it) |
| Windows | Task Scheduler | Two tasks at logon, `Forge Anything MCP` and `Forge Anything MCP Tunnel`, running `.cmd` wrappers in the config dir that read the deploy env file |

Manage them with the lifecycle commands (same names on every OS):

```bash
forge-anything status
forge-anything stop
forge-anything start
forge-anything status --name work
```

`status` prints each service in plain words (running, stopped,
failed, not installed) plus the public URL, and exits 0 whenever it
could answer. `start` and `stop` leave services that are already in
that state alone. On macOS `stop` unloads the services, so they stay
stopped until `start` loads them again. When no deploy by that name
exists, or nothing was installed as a service (for example the
deploy was made with `--no-service`), the commands say so instead
of deploying anything.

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
forge-anything deploy --domain mcp.example.com --force
```

This generates a new token and overwrites the state file. Clients
using the old token stop working at once.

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

## The API path (only when you already have a token)

When a Cloudflare API token and account ID are given (flags or
`CLOUDFLARE_API_TOKEN` / `CLOUDFLARE_ACCOUNT_ID`), `deploy` uses
the API instead of the `cloudflared` login: it creates the tunnel,
its token, and the DNS record over the API, and runs the tunnel with
the token from the env file. The token needs Account: **Cloudflare
Tunnel: Edit** and Zone: **DNS: Edit** on the zone holding the
hostname (create it at
<https://dash.cloudflare.com/profile/api-tokens>). This path exists
for scripts and machines that already have a token; the login path
above is the default.

## Troubleshooting

- **`cloudflared` is not on PATH.** Install it from the link above,
  then run `deploy` again.
- **Not logged in, and no terminal.** The login needs a browser, so
  a non-interactive run cannot do it. Run
  `cloudflared tunnel login` once in a terminal first, or pass
  `--api-token` and `--account-id` (see "The API path").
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
- **The API path: Cloudflare API error (403).** The token lacks one
  of the two permissions, or the zone is on a different account.
  Check the token at the link above.
- **The API path: no Cloudflare zone holds the hostname.** The
  domain is not on your Cloudflare account, or the token cannot see
  its zone.
