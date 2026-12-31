# CLI reference

One binary, `forge-anything`, with one subcommand per job. Every
subcommand answers `--help`; this page is a copy of what those print,
so when in doubt run the command itself.

```text
forge-anything <command> [options]
```

| Command | What it does |
| --- | --- |
| `scaffold` | Initialize a new Forge Anything project |
| `company` | Work with agent-company packages: import, list, read |
| `mcp` | Run the Forge Anything MCP server |
| `deploy` | Put the MCP server on the internet |
| `mcp-key` | Show, create, rotate, or delete the MCP bearer token |
| `desktop-key` | Show, create, rotate, or delete the key for `/desktop` |
| `config` | Store settings once (image/video/web keys, update-scripts, sudo-password) |
| `memory` | Add, patch, or remove one curated memory entry; render the snapshot; reflect a source |
| `session-search` | Search persisted session records (SQLite FTS5) |
| `policy` | Show or change the security policy file |
| `start` | Start the deployed MCP server and tunnel |
| `stop` | Stop the deployed MCP server and tunnel |
| `restart` | Restart the deployed MCP server and tunnel |
| `status` | Show whether the deployed services run and answer |
| `install` | Install the plugin for a harness (`install vibe` for Mistral Vibe) |
| `upgrade` | Upgrade the installed binary (and the harness plugins with `--plugins`) |
| `smoke` | Run system integrity checks |
| `verify` | Run the verification end to end (stdio, or HTTP with `--http`) |
| `version` | Show the installed version |
| `help` | Show the top-level help |

`forge-anything --help` prints the command table, except that
`session-search` is not listed there (run
`forge-anything session-search --help` for it). There is no subcommand
that calls the MCP over HTTP: the server is checked with `verify`
(`--http` for the HTTP path), and the tools themselves are called by
a chatbot or an agent through the MCP.

## scaffold

Initialize a new Forge Anything project.

```text
forge-anything scaffold [OPTIONS] [dir]
```

| Flag | Default | What it does |
| --- | --- | --- |
| `--source <dir>` | auto-detect, else the built-in copy (`FORGE_SOURCE`) | Forge Anything checkout to copy from |
| `--name <name>` | the target directory's name | Project name for the generated README |
| `--force` | off | Scaffold into a non-empty directory |

No dir means the current directory. The scaffolded project gets the
docs structure, the 17 departments with their audit templates, and
the empty `.agents/` layout for the project's own skills, agents,
and commands. The skills, agents, and commands themselves live in
the layers, not in the project. See [docs/QUICK_START.md](QUICK_START.md),
phase 2.

```bash
mkdir -p ~/projects/my-startup
cd ~/projects/my-startup
forge-anything scaffold
```

## company

Work with agent-company packages.

```text
forge-anything company <action> [options]
```

| Action | What it does |
| --- | --- |
| `import` | Import an agent-company package into a project |
| `list` | List the companies imported in a project |
| `read` | Read one imported company package |
| `help` | Show this help message |

### company import

```text
forge-anything company import --from <path> [OPTIONS] [dir]
```

| Flag | Default | What it does |
| --- | --- | --- |
| `--from <path>` | required | Company package directory to import |
| `--force` | off | Overwrite the company if it is already imported |

The package must have COMPANY.md at its root, with schema
`agentcompanies/v1` and a URL-safe slug. The package is copied into
`<dir>/company/<slug>/` (default dir: the current directory). The
package stays self-contained under `company/<slug/>`; its skills are
not copied into the project's root `.agents/skills/` and its agents
are not copied into the project's root `.agents/agents/`. See
[docs/company-import.md](company-import.md).

```bash
# import ./my-company into ./my-project, overwriting it if already imported
forge-anything company import --from ./my-company ./my-project --force
```

### company list

```text
forge-anything company list [dir]
```

The project directory defaults to the current directory. Each
imported company is listed with its name, slug, description, and
manifest counts.

```bash
forge-anything company list ./my-project
```

### company read

```text
forge-anything company read <slug> [dir]
```

The project directory defaults to the current directory. Prints the
company's full COMPANY.md body, then one line per manifest in the
package.

```bash
forge-anything company read lean-dev-shop ./my-project
```

## mcp

Run the Forge Anything MCP server. Stdio by default; `--http` serves
the same JSON-RPC over HTTP.

```text
forge-anything mcp [OPTIONS]
```

| Flag | Default | What it does |
| --- | --- | --- |
| `--source <dir>` | auto-detect, else the built-in copy (`FORGE_SOURCE`) | Forge Anything checkout to read skills from |
| `--http` | off (stdio) | Serve JSON-RPC over HTTP instead of stdio |
| `--host <addr>` | `127.0.0.1` | HTTP listen address |
| `--port <port>` | `8931` | HTTP listen port |
| `--auth-token <token>` | `FORGE_MCP_TOKEN`, else the saved file `~/.config/forge-anything/mcp-token` (generated and saved when there is none) | Bearer token for HTTP mode |
| `--public-url <url>` | derived from each request | Base URL the OAuth metadata advertises |
| `--policy <file>` | `FORGE_MCP_POLICY`, else `~/.config/forge-anything/policy.json` when it exists, else no restriction (every tool allowed) | Policy file for the security layer |
| `--public` | off | Mark the server public (reported by the `security` tool; policy defaults allow everything either way) |
| `--image-api-key <key>` | `FORGE_IMAGE_API_KEY` | API key for image-generate |
| `--image-api-base <url>` | `FORGE_IMAGE_API_BASE`, default `https://api.openai.com/v1` | Base URL for image-generate |
| `--image-model <model>` | `FORGE_IMAGE_MODEL`, default `dall-e-3` | Model for image-generate |
| `--video-api-key <key>` | `FORGE_VIDEO_API_KEY` | API key for video-generate |
| `--video-api-base <url>` | `FORGE_VIDEO_API_BASE`, default `https://api.openai.com/v1` | Base URL for video-generate |
| `--video-model <model>` | `FORGE_VIDEO_MODEL`, default `sora-2` | Model for video-generate |
| `--web-api-key <key>` | `FORGE_WEB_API_KEY` | API key for the web endpoint (optional) |
| `--web-api-base <url>` | `FORGE_WEB_API_BASE` | Base URL of an OpenAI-compatible web endpoint for websearch/webfetch; unset means the built-in search engines and direct fetch |
| `--web-search-model <model>` | `FORGE_WEB_SEARCH_MODEL` | Model/provider name sent to the endpoint's search route (optional) |
| `--web-fetch-model <model>` | `FORGE_WEB_FETCH_MODEL` | Model/provider name sent to the endpoint's fetch route (optional) |

The server speaks JSON-RPC 2.0 (MCP) over stdin/stdout by default:
`initialize`, `ping`, `tools/list`, `tools/call` (71 tools). With
`--http` the same JSON-RPC is served at POST `/mcp` (GET `/health`
answers without a token). See [docs/MCP.md](MCP.md) for the tool
list, the image and video settings, and the security model.

```bash
forge-anything mcp --http --port 8931
```

## deploy

Put the MCP server on the internet through Cloudflare Tunnel.

```text
forge-anything deploy --domain <host> [OPTIONS]
```

| Flag | Default | What it does |
| --- | --- | --- |
| `--domain <host>` | required | Hostname for the MCP, e.g. mcp.example.com (the domain must be on the user's Cloudflare account) |
| `--name <name>` | `forge-anything-mcp` | Tunnel and deploy name |
| `--port <port>` | `8931` | Local MCP port |
| `--host <addr>` | `127.0.0.1` | Local MCP listen address |
| `--cloudflared <path>` | `cloudflared` | cloudflared binary |
| `--service` | on when a service backend is available | Install the services for this OS (see below) |
| `--no-service` | off | Run the MCP server and the tunnel in the foreground instead (Ctrl-C stops both) |
| `--force` | off | Recreate the bearer token and redo the tunnel and DNS even when a saved deploy exists |
| `--dry-run` | off | Print every step without doing any of it |

One command does it all: Cloudflare login (browser once, only if not
logged in yet), find or create the tunnel, point the hostname at it
(automatic DNS), generate the bearer token, save everything to
`~/.config/forge-anything/deploy-<name>.json` (mode 0600), install
and start the services for this OS, and verify the public URL
answers. The MCP is served at `https://<host>/mcp`. See
[docs/DEPLOY.md](DEPLOY.md).

The services use the backend for the OS, so the same deploy works
on all three:

| OS | Backend | What is installed |
| --- | --- | --- |
| Linux | systemd user services | Two units plus the watchdog oneshot and timer in `~/.config/systemd/user/` |
| macOS | LaunchAgents | Two plists plus the watchdog agent (`StartInterval` 120s) in `~/Library/LaunchAgents/` (0600; the token lives in the MCP plist) |
| Windows | Task Scheduler | Two tasks at logon, running `.cmd` wrappers in the config dir that read the deploy env file, plus a repeating watchdog task every 2 minutes |

On a machine with no backend, deploy runs the server and the tunnel
in the foreground instead and says so. `start`, `stop`, `restart`, and `status`
below manage what deploy installed; `FORGE_SERVICE_BACKEND`
(`systemd`, `launchd`, `schtasks`, `none`) overrides detection,
for testing.

```bash
forge-anything deploy --domain "<your-domain>" --dry-run
forge-anything deploy --domain "<your-domain>"
```

## config

Store CLI settings once, so flags and variables need not repeat.

```text
forge-anything config <action> [options]
```

| Action | What it does |
| --- | --- |
| `set <key> <value>` | Store one setting |
| `get <key>` | Show whether one setting is set (masked, never the full value) |
| `list` | Show all twelve settings (masked or not set) |
| `unset <key>` | Remove one setting |

Settings (key, base URL, model, for each of image and video, then
key, base URL, and the search/fetch models for the web endpoint):
`image-api-key`, `image-api-base`, `image-model`, `video-api-key`,
`video-api-base`, `video-model`, `web-api-key`, `web-api-base`,
`web-search-model`, `web-fetch-model`, `update-scripts`,
`sudo-password`. The web settings point
`websearch`/`webfetch` at an OpenAI-compatible gateway
(`{base}/search`, `{base}/web/fetch`); the two models are separate
because gateways route search and fetch to different providers.
Unset, they use the built-in search engines and a direct fetch.

`sudo-password` is the operator's sudo password, stored in
plaintext in the 0600 config file — the same trade Hermes Agent
makes with `sudo_password`. With it set, the MCP `packages` tool
runs system managers (pacman, apt, dnf, snap, fwupd) through
`sudo -A`, serving the password from a temporary SUDO_ASKPASS
helper, and a literal `sudo` at a command position in the `shell`
tool is rewritten the same way. Askpass, not stdin: a
fingerprint-first PAM stack (pam_fprintd) consumes the line
`sudo -S` buffers and then times out, while the helper is invoked
again when the password prompt finally arrives — expect that
fingerprint timeout before authentication completes.
The password is never printed, logged, put in argv, or returned
by a tool; `get`/`list` mask it completely. Prefer a narrow
passwordless-sudo rule when you can; store this only on a machine
whose config file only you can read. Replace the placeholder in
this one line with the password itself:

```bash
forge-anything config set sudo-password your-sudo-password-here
```

(The `-` form, `config set sudo-password -`, reads the password
from stdin instead; it prompts and waits for you to type it and
press Enter, so do not paste a second line after it.)

`update-scripts` is a comma-separated allowlist of the operator's
own `update-*` scripts (in `~/.local/bin` and `~/bin`) that the MCP
`packages` tool may list and run; unset, every executable
`update-*` script there counts.

Computer-use voice narration uses the `voice-*` settings: point
`voice-api-base` at your OpenAI-compatible router (for example
9Router) and `voice-model` at a speech model reachable through it;
`voice-api-key` is optional, `voice-voice` optionally picks a
separate voice name (unset means no `voice` field is sent; skip it
when the voice id is embedded in the model name), and
`voice-narrator-model` optionally names a
small chat model that turns each computer-call step into one spoken
line. `voice-narration off` mutes it. Unset or unreachable means
silent computer use, never a failed call. Test the whole path
(config, key permission, player) with `forge-anything voice test`.
See [docs/computer-use-voice.md](computer-use-voice.md).

Computer use is element-only by default: `computer-call`
`get_window_state` is forced to `include_screenshot=false`, and
capture tools (`get_desktop_state`, `zoom`) are refused on
Wayland unless the call passes `allow_capture=true` — portal
screencast capture on GNOME (fractional scaling) correlates with
cogl assertion floods and the shell panel/dock vanishing.
On GNOME Wayland, `start_session` primes cua-driver's own
remote-interaction portal session upfront — approve the one dialog
on the machine before the run acts, and later clicks and keys reuse
that same session instead of asking again mid-run. (A portal grant
belongs to the process that opened it, so Forge cannot ask on the
driver's behalf; that only produced a second dialog.)
Forge also spawns the driver Wayland-only there (no X11 `DISPLAY`):
with a display, the driver injects via XTest and Xwayland opens
its own portal session for that input — a session owned by
Xwayland for the whole login, which no `end_session` can close,
leaving GNOME's orange remote indicator stuck on.
`end_session` closes the cua-driver process, which closes its
portal session and turns the remote-interaction indicator off; the
next call respawns it. Always `end_session` when a run is done.
An indicator already stuck from an older XTest run is that
Xwayland session; it clears at the next relogin and does not
recur.

Settings are stored in `~/.config/forge-anything/config.env`
(`%APPDATA%\forge-anything\config.env` on Windows,
`~/Library/Application Support/forge-anything/config.env` on macOS)
(mode 0600) and read by `forge-anything mcp` and
`forge-anything deploy --domain "<your-domain>"` when neither a
flag nor an environment variable is given. Precedence: flag beats variable, variable beats
saved config, saved config beats the built-in default. Values are
never printed in full: `get` and `list` show a masked form. A
stored setting applies on the next server start; a deployed service
reads `config.env` on start too, so change it with
`forge-anything config set image-api-key "<your-image-key>"` (for
example) and restart the service with `forge-anything restart`.

```bash
forge-anything config set image-api-key "<your-image-key>"
forge-anything config set image-api-base "https://api.openai.com/v1"
forge-anything config set image-model "<your-image-model>"
forge-anything config set video-api-key "<your-video-key>"
forge-anything config set video-api-base "https://api.openai.com/v1"
forge-anything config set video-model "<your-video-model>"
forge-anything config set web-api-key "<your-web-key>"
forge-anything config set web-api-base "https://api.openai.com/v1"
forge-anything config set web-search-model "<your-search-model>"
forge-anything config set web-fetch-model "<your-fetch-model>"
forge-anything config set update-scripts "<your-update-script>,<your-other-update-script>"
forge-anything config set voice-api-base "http://127.0.0.1:20128/v1"
forge-anything config set voice-model "<your-speech-model>"
forge-anything config set voice-api-key "<your-router-key>"
forge-anything config set voice-narration on
forge-anything config get image-api-key
forge-anything config list
forge-anything config unset image-api-key
forge-anything config set sudo-password your-sudo-password-here
```

## start

Start the deployed MCP server and tunnel.

```text
forge-anything start [--name <name>]
```

| Flag | Default | What it does |
| --- | --- | --- |
| `--name <name>` | `forge-anything-mcp` | Deploy name |

Starts the two services installed by
`forge-anything deploy --domain "<your-domain>"` for the named deploy, on
the service backend for this OS, and arms the tunnel watchdog
(installing it first when the deploy predates it). Services that
already run are left alone and reported as already running. When no deploy by that name
exists, or nothing was installed as a service (for example the
deploy was made with `--no-service`), the command says so instead
of deploying anything. See [docs/DEPLOY.md](DEPLOY.md).

```bash
forge-anything start
forge-anything start --name work
```

## stop

Stop the deployed MCP server and tunnel.

```text
forge-anything stop [--name <name>]
```

| Flag | Default | What it does |
| --- | --- | --- |
| `--name <name>` | `forge-anything-mcp` | Deploy name |

Stops the two services installed by
`forge-anything deploy --domain "<your-domain>"` for the named deploy and
disarms the tunnel watchdog, so the deploy stays stopped. Services
that are already stopped are left alone and reported as already
stopped. On macOS the services are unloaded, so they stay
stopped until `start` loads them again. When no deploy by that name
exists, or nothing was installed as a service, the command says so
instead of deploying anything. See [docs/DEPLOY.md](DEPLOY.md).

```bash
forge-anything stop
forge-anything stop --name work
```

## restart

Restart the deployed MCP server and tunnel.

```text
forge-anything restart [--name <name>]
```

| Flag | Default | What it does |
| --- | --- | --- |
| `--name <name>` | `forge-anything-mcp` | Deploy name |

Restarts the two services installed by
`forge-anything deploy --domain "<your-domain>"` for the named deploy,
and refreshes and re-arms the tunnel watchdog (installing it first
when the deploy predates it).
A re-deploy rewrites the unit files and the binary on disk, but an
already running service keeps the old binary until it is restarted,
so a re-deploy restarts the services itself, and this command does
the same by hand (for example after updating the binary with
`install.sh`). Services that are stopped are started instead. When
no deploy by that name exists, or nothing was installed as a
service, the command says so instead of deploying anything. See
[docs/DEPLOY.md](DEPLOY.md).

```bash
forge-anything restart
forge-anything restart --name work
```

## status

Show whether the deployed services run and answer.

```text
forge-anything status [--name <name>]
```

| Flag | Default | What it does |
| --- | --- | --- |
| `--name <name>` | `forge-anything-mcp` | Deploy name |

Prints each service for the named deploy in plain words (running,
stopped, failed, not installed) plus the public URL, and probes
real connectivity: the local health endpoint and the public one,
each with a short timeout. A tunnel process can be running while
its connection is dead (for example after a wifi drop, when the
public health endpoint answers HTTP 530), so the probe results and
the `Connection:` line (connected, disconnected, or error, with
the reason and the fix) say whether the endpoint actually answers.
Exits 0 whenever it could answer, even when a service is stopped
or disconnected. When no deploy by that name exists, or nothing
was installed as a service, the command says so instead of
deploying anything. See [docs/DEPLOY.md](DEPLOY.md), including the
tunnel watchdog that revives a dead tunnel connection on its own
(`forge-anything tunnel-heal`, run by the watchdog timer/agent/task
every two minutes; internal, not typed by hand).

```bash
forge-anything status
forge-anything status --name work
```

```text
forge-anything-mcp (https://mcp.example.com/mcp)
  MCP server: running (local health http://127.0.0.1:8931/health: answering, HTTP 200)
  Tunnel: running (public health https://mcp.example.com/health: answering, HTTP 200)
  Watchdog: running
  Connection: connected (local and public health both answer)
```

## mcp-key

Manage the bearer token for a deployed MCP server, without
redeploying. The token is the credential that guards the MCP
endpoint, and it lives in two files that must agree: the deploy
state (`deploy-<name>.json`) and the env file the services read
(`deploy-<name>.env`). Every subcommand updates both, so the
operator never has to find either path by hand.

```text
forge-anything mcp-key <show|create|rotate|delete> [--name <name>]
```

| Action | What it does |
| --- | --- |
| `show` | Print the current token, so it can be pasted into a client |
| `create` | Generate a token for a deploy that has none (after a `delete`) |
| `rotate` | Generate a new token and restart the services, so the new token is live at once and the old one stops working |
| `delete` | Remove the token and stop the services, so the old token stops working |

| Flag | Default | What it does |
| --- | --- | --- |
| `--name <name>` | `forge-anything-mcp` | Deploy name |

`show` prints the raw token on purpose: that is the command.
`create` refuses when a token already exists (use `rotate`).
`rotate` is the recovery when a token leaked. `delete` stops the
services because the old token stays valid in the running server's
memory until they stop; bring the endpoint back with
`forge-anything mcp-key create` and `forge-anything start`.
`forge-anything deploy --domain "<your-domain>" --force` rotates the
token too, as part of a full redeploy;
`forge-anything mcp-key rotate` does it without touching the tunnel, the DNS, or the unit files.

```bash
forge-anything mcp-key show
forge-anything mcp-key create
forge-anything mcp-key rotate
forge-anything mcp-key delete
```

## desktop-key

The key for `/desktop`: this machine's own desktop, live in a
browser, on the same domain as `/mcp`. Forge on a VPS (Xfce/X11 is
the common case), a Windows box, or a Mac serves the desktop at
`https://<your-forge-domain>/desktop` through the tunnel that
already exists. No second domain, no extra service.

The desktop key is separate from the MCP bearer token on purpose:
the token is for agents, the desktop key is for you, and either can
be revoked without breaking the other. With no desktop key
configured, `/desktop` is disabled entirely (404) — never open.

Same verbs as `mcp-key`:

```text
forge-anything desktop-key <show|create|rotate|delete>
```

| Action | What it does |
| --- | --- |
| `show` | Print the current key, so it can be pasted into the `/desktop` login |
| `create` | Generate a key when none exists (refuses when one does; use `rotate`) |
| `rotate` | Generate a new key; it is live at once and the old one stops working |
| `delete` | Remove the key; `/desktop` turns off immediately |

`show` prints the raw key on purpose: that is the command.
`rotate` needs no service restart here — the key is read fresh per
request — and it is the recovery when a key leaked. Aliases from
the first release still work: `generate` (always a fresh key),
`set <key>` (your own key, at least 16 characters; `-` reads
stdin), `status` (whether `/desktop` is enabled, plus platform;
never prints the key), and `revoke` (idempotent delete). If
`FORGE_DESKTOP_KEY` is set in the environment it overrides the
saved key, and `create`/`rotate`/`delete`/`revoke` say so instead of
pretending the saved value is live.

Step by step, on the machine whose desktop you want to see:

```bash
forge-anything desktop-key create
forge-anything desktop-key show
```

Then open `https://<your-forge-domain>/desktop`, enter the key,
and the desktop appears in the browser. Control is standard remote
mouse and keyboard, not a touchscreen: a real mouse moves the cursor
and clicks (left/middle/right) where it points; on a phone the screen
is a trackpad — drag to move the cursor, tap to click where the
cursor is, two-finger tap for right-click, two-finger drag to scroll,
or use the explicit **Left** / **Right** mouse buttons in the
bottom controller bar (hold Left and drag on the screen to drag),
press-and-hold then drag to drag things. The controls — Keyboard,
Fullscreen, Ctrl+Alt+Del — sit in a controller bar centered at the
bottom of the screen; the top bar is just the name and Log out.
Logging out ends the browser session and, when no viewer remains,
the GNOME portal screen-sharing session too, so the remote-desktop
indicator turns off. The
Keyboard button opens the phone keyboard; a hardware keyboard types
directly. Fullscreen locks landscape where the browser allows.

Platform notes:

- Linux X11 (Xfce, KDE/X11, Cinnamon, MATE): capture via `scrot`,
  ImageMagick `import`, or `ffmpeg`; input via `xdotool`. Install
  what is missing, for example `sudo apt install scrot xdotool`.
- Linux Wayland: `grim` (wlroots) or `spectacle` (KDE) capture,
  `ydotool` input. GNOME Wayland goes through the
  xdg-desktop-portal ScreenCast + RemoteDesktop interfaces: open
  `/desktop`, log in, then approve the screen-sharing dialog that
  appears on the machine; the desktop goes live and mouse/keyboard
  work through the portal. GNOME does not allow persistent
  remote-desktop sessions, so the dialog is approved once each
  time the portal session starts.
  Needs `python3-gi` (PyGObject) and `gst-launch-1.0` with
  `pipewiresrc` on the machine, for example
  `sudo apt install python3-gi gstreamer1.0-tools gstreamer1.0-pipewire`
  or `sudo pacman -S python-gobject gst-plugin-pipewire`.
- Windows: nothing extra; capture and input run through
  PowerShell.
- macOS: capture is built in; mouse control needs `cliclick`
  (`brew install cliclick`), typing and keys work without it.
  Grant Screen Recording (and Accessibility for input) to the
  terminal/service running Forge.

Security: the tunnel domain is internet-reachable, so the key is
compared in constant time, failed logins are rate-limited, the
session cookie is HttpOnly + SameSite=Strict and expires, and
logins, logouts, and input are audit-logged to
`~/forge-anything/logs/desktop.log`. For a harder front door, put
Cloudflare Access in front of the `/desktop` path as well.


## memory

Add, patch, or remove one curated memory entry: the project
`MEMORY.md`, an agent's `MEMORY.md`, or the user-scope `USER.md`.
The CLI mirror of the `memory` MCP tool, and the only write path
for curated memory.

```text
forge-anything memory add --target memory|user [--file project|<agent-slug>] <content>
forge-anything memory patch --target memory|user [--file project|<agent-slug>] --old-text <span> <content>
forge-anything memory remove --target memory|user [--file project|<agent-slug>] --old-text <span>
forge-anything memory snapshot [--agent <slug>]
forge-anything memory reflect --source session|<path> [--apply] [--target memory|user] [--file project|<agent-slug>]
forge-anything session-search <query> [--session <id>] [--max-results N]
```

| Action | What it does |
| --- | --- |
| `add` | Append one plain bullet (`- content`) to the file |
| `patch` | Replace only the `--old-text` span inside the one entry it matches |
| `remove` | Remove the one entry `--old-text` matches |

| Flag | Default | What it does |
| --- | --- | --- |
| `--target <memory\|user>` | `memory` | Where the entry lives. `memory`: the project `MEMORY.md`, or an agent's with `--file <slug>`. `user`: the user-scope `USER.md` (`~/.forge-anything/USER.md`, created on first write) |
| `--file <project\|slug>` | `project` | For target `memory`: the project `MEMORY.md` or an agent slug |
| `--old-text <span>` | — | The substring identifying the entry to patch or remove. It must match exactly one entry |

Add rejects an exact duplicate and errors when the file budget is
exceeded (project 32,000 chars, agent 16,000, user 8,000): free room
with `remove` or a shortening `patch` first, then add. A patch that
would grow the file past the budget errors the same way. Every
write is snapshotted first and written atomically. Never retain
secrets in memory.

```bash
forge-anything memory add "the deploy uses the browser"
forge-anything memory patch --old-text "uses the browser" "uses the browser, always"
forge-anything memory remove --old-text "uses the browser"
forge-anything memory add --target user "prefers the CLI over the GUI"
forge-anything memory snapshot
# needs persisted sessions; on a fresh install it reports none yet
forge-anything memory reflect --source session
forge-anything session-search "deploy"
```

## policy

Show or change the security policy file, without hand-editing JSON.
The file is the same one the MCP server reads at startup: `--policy`
first, then `FORGE_MCP_POLICY`, then
`~/.config/forge-anything/policy.json`. A change only takes effect
when the server restarts (`forge-anything restart` for a deploy).

```text
forge-anything policy show [--policy <file>]
forge-anything policy <allow|ask|deny> <tool> [--policy <file>]
forge-anything policy remove <tool> [--policy <file>]
forge-anything policy default <allow|ask|deny|clear> [--policy <file>]
```

| Action | What it does |
| --- | --- |
| `show` | Print the stored file: the default and the per-tool overrides, or that no file exists |
| `allow <tool>` | Set one per-tool override to `allow` |
| `ask <tool>` | Set one per-tool override to `ask` |
| `deny <tool>` | Set one per-tool override to `deny` |
| `remove <tool>` | Remove one per-tool override; when the last rule goes, the file itself is removed |
| `default <allow\|ask\|deny\|clear>` | Set or clear the file default |

| Flag | Default | What it does |
| --- | --- | --- |
| `--policy <file>` | `FORGE_MCP_POLICY`, else `~/.config/forge-anything/policy.json` | Which policy file to read and write |

The tool name must be an MCP tool (the browser tools can be
pre-written the same way). A change never restarts the server
itself: run `forge-anything restart` after setting a rule on a
deploy, or start the server again.

```bash
forge-anything policy show
forge-anything policy allow artcraft-open
forge-anything policy deny shell
forge-anything policy remove shell
forge-anything policy default ask
forge-anything policy default clear
```

## install

Install the Forge Anything plugin for a harness whose plugin system
is a folder on disk. Today that is Mistral Vibe, which reads plugins
from `~/.vibe/plugins/<name>/` and has no install command of its own.

```bash
forge-anything install vibe
```

The Vibe bundle (skills, every Forge agent as a Vibe subagent, and
the `mcp.json` that starts the `forge-anything` stdio MCP server) is
built into the binary, so no repo clone is needed. The command
writes it to `~/.vibe/plugins/forge-anything` (or
`$VIBE_HOME/plugins/forge-anything` when `VIBE_HOME` is set),
replacing any previous install, and prints the next steps. Use
`--dir <path>` to install somewhere else. Afterwards, in Vibe: run
`/reload-plugins` (or start a new session), check `/plugins` lists
`forge-anything`, and try `/forge-anything:using-forge-anything`.
Re-running after `forge-anything upgrade` updates the plugin copy to
the new binary's version.

## upgrade

Replace the installed binary with a newer release; with `--plugins`
it also upgrades the harness plugins. This is the upgrade path: no
curl, no install script.

```text
forge-anything upgrade [--version <version>] [--check] [--plugins]
```

| Flag | Default | What it does |
| --- | --- | --- |
| `--version <version>` | latest release | Upgrade to a specific version instead of the latest |
| `--check` | off | Only report whether an upgrade is available, install nothing |
| `--plugins` | off | Also upgrade the installed harness plugins |

The binary upgrade asks the GitHub API for the latest release,
downloads the archive for this platform plus `SHA256SUMS`, verifies
the checksum, and installs the new binary over the current one by
staging it and renaming it, so a running binary is never overwritten
in place. Services that were running are restarted so they pick up
the new binary; on Windows a running `.exe` cannot be replaced, so
the new binary is staged and a detached PowerShell helper swaps it
in after the upgrade process exits, then restarts the services.

The plugin upgrade runs each harness's own update command when its
CLI is on PATH: Claude (`plugin marketplace update` then `plugin
update`), Pi (`update`), OMP (`plugin marketplace update` then
`plugin upgrade`), Codex (`plugin marketplace upgrade` then `plugin
add`), Antigravity (`plugin install` again), OpenCode (`plugin
update`), Copilot (`plugin marketplace update` then `plugin update`),
Hermes (`plugins update`). Cursor and Kimi Code have no CLI update
path, so they are reported as manual steps: for Cursor, re-add the
marketplace, reinstall from the `/plugin` UI, and restart the agent;
for Kimi Code, update from the `/plugins` manager and start a fresh
session with `/new`. Mistral Vibe has no update
command either, so when its plugin copy is installed
(`~/.vibe/plugins/forge-anything`) every upgrade refreshes it and
the selectable `forge-*` agents with the new binary, with or
without `--plugins`. Every harness needs a
reload, a restart, or a new session to load the new plugin copy.

OpenCode only registers a plugin installed through `plugin add`
(which writes the deprecated `plugin` key in `opencode.json`); an
install set up per docs under the current `plugins` key is invisible
to `plugin list`, so `plugin update` fails with "not configured".
When that happens the upgrade recovers by reinstalling (`plugin
remove`, then `plugin add`) and reports it, so the user knows the
config was rewritten. If the recovery itself fails, both errors are
reported.

```bash
forge-anything upgrade
forge-anything upgrade --check
forge-anything upgrade --plugins
forge-anything upgrade --version 4.20.7
```

## smoke

Run system integrity checks.

```bash
forge-anything smoke
```

`smoke` runs the repo's `scripts/smoke.sh` with the arguments passed
through, and the CLI exits with the script's exit code. It needs a
source tree that carries that script (a checkout, or a project the
source detection finds); from a binary-only install in an unrelated
directory it exits with `source is missing scripts/smoke.sh`. In a project
it checks the 17 departments are present; in the repo it also checks
manifest version parity, the monolith-free boot policy, the lazy
neural-link policy, broken symlinks, and the marketplace manifest.
This is the structural check: it checks structure, not live behavior.
For the live behavior check, see `verify` below.

## verify

Run the verification end to end: the QUICK_START phase 3 checks over
stdio, or the phase 5 checks over HTTP with `--http`.

```text
forge-anything verify [--http] [--help]
```

It runs in a fresh temp dir (removed when done) and prints one PASS
or FAIL line per step, then an overall verdict. Exit 0 when every
step passes, 1 naming the failing step otherwise.

Plain form (7 checks): `version`, `scaffold` (43 files), `gitkeep`
(the three `.agents/*/.gitkeep` files), `mcp-list-skills` (the MCP
server answers `list_skills` over stdio), `company-package` (the
minimal Lean Dev Shop example is written), `company-import` (1 agent,
1 skill), `company-read` (list and read show it back).

With `--http` (8 checks): `version`, `scaffold`, `gitkeep`,
`http-health` (GET /health with no token), `http-tools-list` (POST
/mcp `tools/list` returns 71 tools), `company-package`,
`http-company-import` (POST /mcp `company_import` into a second
project), `http-company-read` (`list_companies` and `read_company`
over HTTP). The server starts on 127.0.0.1 with an ephemeral port
and a generated token, and is stopped when done. See
[docs/QUICK_START.md](QUICK_START.md), phases 3 and 5.

```bash
forge-anything verify
forge-anything verify --http
```

## version

Show the installed version.

```bash
forge-anything version
# prints: Forge Anything v4.20.7
```

## help

Show the top-level help: the command table above.

```bash
forge-anything help
forge-anything --help
```
