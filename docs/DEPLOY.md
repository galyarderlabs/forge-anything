# Deploy the MCP server to the internet

`forge-anything deploy` puts the MCP server on the internet for any
user, through that user's own Cloudflare account. Nothing here is tied
to the maintainer or any one account, domain, or token: you bring your
own Cloudflare credentials, and the command creates a Cloudflare
Tunnel, sets the DNS record, generates a bearer token, and runs the
server plus the tunnel.

## What you need first

- The `forge-anything` CLI installed (see [docs/MCP.md](MCP.md)).
- `cloudflared` installed
  ([download](https://developers.cloudflare.com/cloudflare-one/connections/connect/downloads/)).
- A Cloudflare account, with the domain on it.
- A Cloudflare API token with two permissions:
  - Account: **Cloudflare Tunnel: Edit**
  - Zone: **DNS: Edit** (on the zone holding the hostname)

  Create it at
  <https://dash.cloudflare.com/profile/api-tokens> (Custom token,
  those two permissions, no other scope needed).
- Your Cloudflare account ID. It is on the Cloudflare dashboard, on
  the right of any zone's overview page.

## Run it

Preview the whole plan first (no credentials needed, nothing is
created):

```bash
forge-anything deploy --dry-run --domain mcp.example.com
```

Then deploy, with the token and account ID as flags or environment
variables:

```bash
export CLOUDFLARE_API_TOKEN=<your-token>
export CLOUDFLARE_ACCOUNT_ID=<your-account-id>
forge-anything deploy --domain mcp.example.com
```

The command:

1. Generates a bearer token for the MCP server.
2. Creates a Cloudflare Tunnel named `forge-anything-mcp` for your
   account (change it with `--name`).
3. Sets the DNS `CNAME` for the hostname to
   `<tunnel-id>.cfargotunnel.com` (DNS-only, not proxied).
4. Saves everything to
   `~/.config/forge-anything/deploy-<name>.json` (mode 0600).
5. Writes the cloudflared config to
   `~/.config/forge-anything/cloudflared-<name>.yml`.
6. Runs `forge-anything mcp --http` and `cloudflared tunnel run`
   side by side in the foreground. Stop both with Ctrl-C.

It prints the public URL and the bearer token once:

```text
MCP is live at https://mcp.example.com/mcp
bearer token (printed once, saved in ~/.config/forge-anything/deploy-forge-anything-mcp.json):
<64 hex characters>
```

Save the token. Anyone with it can call the MCP, and the MCP can
read and write files and run shell commands.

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
new tunnel and a new token, pass `--force`. To use a different
hostname under the same name, pass `--force` too; without it the
command refuses, because the saved deploy belongs to the old hostname.

## Rotate the bearer token

```bash
forge-anything deploy --domain mcp.example.com --force
```

This creates a new tunnel and a new token, updates the DNS record,
and overwrites the state file. Clients using the old token stop
working at once.

## Serve over HTTP without the tunnel

`deploy` is a wrapper around the HTTP transport. To serve the MCP on
your own network (or behind your own reverse proxy) without
Cloudflare, run the server directly:

```bash
forge-anything mcp --http --port 8931 --auth-token <token> --public-url https://mcp.example.com
```

HTTP mode refuses to start without a bearer token (`--auth-token` or
`FORGE_MCP_TOKEN`). It listens on `127.0.0.1` by default; pass
`--host 0.0.0.0` only behind a proxy you trust, and never expose it
without the token. When the server sits behind a proxy or tunnel,
pass `--public-url` with the public base URL, so the OAuth metadata
advertises the right address (`deploy` does this for you). Without
it, the base is derived from each request's Host header. See
[docs/MCP.md](MCP.md).

## Troubleshooting

- **`cloudflared` is not on PATH.** Install it from the link above,
  then run `deploy` again.
- **No Cloudflare API token / account ID.** The error names the flag
  or variable; see "What you need first".
- **Cloudflare API error (403).** The token lacks one of the two
  permissions, or the zone is on a different account. Check the token
  at the link above.
- **No Cloudflare zone holds the hostname.** The domain is not on
  your Cloudflare account, or the token cannot see its zone.
- **The DNS CNAME already exists and points elsewhere.** The command
  refuses to overwrite it. Delete or change the record in the
  Cloudflare dashboard first.
- **The port is in use.** Another server already listens on the MCP
  port (default 8931). Pass `--port <other>` to `deploy`.
