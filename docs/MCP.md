# The Forge Anything MCP server

One server that holds all the tools plus the Forge workflow. It is the
distribution: install the MCP, and a chatbot or an agent connected to it
gets the tools plus the workflow, and works to the best standard. You do
not install the skills one by one for this; the server reads them from
`.agents/` in three layers, repo scope first, then the user scope
(`~/.agents`), then the copy built into the binary, so it works from
any working directory. A project's own `.agents/` content wins over the
global library with the same name.

The server speaks MCP over standard input/output (stdio) by default.
It is local only: it opens no socket and serves no HTTP. It waits for
JSON-RPC requests on stdin, answers one JSON object per line on
stdout, and exits with code 0 when stdin closes.

With `--http` it serves the same JSON-RPC over HTTP instead
(`POST /mcp`, plus `GET /health` without a token). HTTP mode always
needs a bearer token, because the tools can read and write files and
run shell commands. `forge-anything deploy --domain "<your-domain>"`
puts it on the internet for any user through their own Cloudflare account; see
[docs/DEPLOY.md](DEPLOY.md).

## Install, step by step

1. Install the `forge-anything` CLI (Linux, macOS, Windows), no Rust
   toolchain needed:

   ```bash
   curl -fsSL https://raw.githubusercontent.com/galyarderlabs/forge-anything/main/install.sh | sh
   ```

   The script downloads the binary for your platform from the latest
   GitHub Release, verifies its SHA256 checksum, and installs it to
   `~/.local/bin`.

   On Windows (PowerShell):

   ```powershell
   irm https://raw.githubusercontent.com/galyarderlabs/forge-anything/main/install.ps1 | iex
   ```

2. Make sure `~/.local/bin` is in your PATH, then check the install:

   ```bash
   forge-anything --version
   ```

   It prints `Forge Anything v4.20.7` (or newer).

## Run it, step by step

The server works from any working directory: it reads skills, agents,
and commands from `.agents/` in three layers, in priority order:

1. **Repo scope** — the nearest directory walking up from the working
   directory (then from the `forge-anything` binary's directory) that
   carries a `.agents/skills`, `.agents/agents`, or `.agents/commands`
   directory. That is the project the server runs inside: its own
   skills, agents, and commands win over the same names anywhere else.
   A scaffolded project carries the empty layout (`.agents/skills/`,
   `.agents/agents/`, `.agents/commands/`), so it counts as a repo
   scope as soon as it has its own content. When no repo scope is
   found — the home directory itself never counts as one — the server
   moves its working directory to `~/forge-anything` (created on first
   use), so every tool that defaults to the working directory
   (company import, `glob`, `grep`, `execute`, `memory`, `plan`,
   `artcraft-call`) works under that folder instead of loose in
   `$HOME`. A found repo keeps its own directory.
2. **User scope** — `~/.agents`. Skills installed with
   `npx skills add galyarderlabs/forge-anything` land here, and every
   harness reads them from here.
   This is the global library on the machine.
3. **The copy built into the binary** — extracted once to a cache dir
   under your home directory. The last layer: the full library (188
   skills, 54 agents, 30 commands) is always there, even with no
   project and no global install.

A name in an earlier layer wins over the same name in a later one, so
a project skill overrides the global one, and a global skill overrides
the bundled one. No clone is needed to use the server.

```bash
forge-anything mcp
```

To serve a different Forge Anything checkout than the one the server
would find (for example your own edited copy), point it at one instead:

```bash
forge-anything mcp --source ~/forge-anything
```

or set the environment variable:

```bash
FORGE_SOURCE=~/forge-anything forge-anything mcp
```

An explicit `--source` / `FORGE_SOURCE` pins the repo scope: it must
be a Forge Anything checkout, a directory that contains
`.agents/skills/using-forge-anything/SKILL.md` and
`.agents/agents/forge-ceo/SOUL.md`. A checkout is only needed to hack
on Forge Anything itself, or to serve a different set of skills than
the release ships; get one with:

```bash
git clone https://github.com/galyarderlabs/forge-anything.git
```

If the built-in copy cannot be extracted (for example no writable home
directory), the server still starts and answers `initialize`, `ping`,
and `tools/list`, but the tools that need the layers report the missing
item on each call. The same shape of warning appears when an explicit
`--source` or `FORGE_SOURCE` points at a directory that is not a
checkout: the server says it is ignoring the given source and serves
the remaining layers.

## Serve it over HTTP

The same server, the same tools, over HTTP instead of stdio:

```bash
forge-anything mcp --http
```

It listens on `127.0.0.1:8931` by default (`--host 127.0.0.1` to
change the address, `--port 8931` to change the port) and answers:

- `POST /mcp` — the JSON-RPC 2.0 request body, exactly as over stdio.
  Every request must carry `Authorization: Bearer <token>` (or the
  `X-Api-Key` header with the same token); without it the server
  answers 401 and never touches the tools. A notification (a request
  with no `id`) gets 202 with an empty body. The 401 carries a
  `WWW-Authenticate` header pointing at the OAuth protected-resource
  metadata, so browser-based clients can discover the flow.
- `GET /health` — `{"status":"ok","server":"forge-anything",...}`,
  no token needed.

The token comes from `--auth-token "<your-token>"`, the `FORGE_MCP_TOKEN`
environment variable, or the saved file
`~/.config/forge-anything/mcp-token`. With none of those, the CLI
generates one, saves it to that file, prints it once, and reuses it
on later runs, so the operator never makes a token by hand. HTTP
mode always has a token: an unauthenticated endpoint would hand the
machine to anyone who reaches it.
`forge-anything deploy --domain "<your-domain>"` generates the
token for you; see [docs/DEPLOY.md](DEPLOY.md).

### Notchfolk bridge

The `notchfolk-call` tool forwards one call to an independently installed
Notchfolk streamable HTTP MCP server — one generic tool calling the existing
MCP, the same shape as `artcraft-call`/`computer-call`, not new typed tools.

Same machine needs no configuration. Notchfolk's MCP server listens on
loopback by default, so `notchfolk-call` defaults to
`http://127.0.0.1:8765/mcp` with no token: Notchfolk allows keyless
loopback reads, and keyless writes stay gated by Notchfolk's own
`NOTCHFOLK_MCP_WRITE_TOOLS`. If Notchfolk runs on a non-default port, set
`NOTCHFOLK_MCP_PORT` in the Forge service environment (the same variable
Notchfolk itself reads) and the default endpoint follows it.

For a remote or token-protected peer, override the endpoint and add a
least-privilege Notchfolk bearer token:

```sh
NOTCHFOLK_MCP_URL=https://notchfolk.example/mcp
NOTCHFOLK_MCP_TOKEN=<token>
```

Both variables are optional and independent: a token alone keeps the
loopback default endpoint and just adds the `Authorization` header; a URL
alone is called without one. The token travels to curl through a private
config file, never in argv.

The tool schema is `notchfolk-call(tool, arguments={})`: `tool` is an exact
existing Notchfolk MCP tool name (for example `list_tasks` or `add_task`) and
`arguments` is that tool's existing argument object. Any existing Notchfolk
tool forwards; there is no allowlist — the downstream server is the
authority (keyless loopback write gating, or the token's scopes when a
token is configured). The tool performs the streamable HTTP session
handshake and has a 30-second overall deadline, with request/response
bodies capped at 1 MiB. An absent or unreachable peer and peer errors are
returned as plain tool errors without affecting other Forge tools.

The bridge always refuses `forge_call` and every `forge_` tool name. This
prevents Notchfolk from proxying a call back into Forge. The shared design,
failure model, and rollout are in the
[bridge plan](forge-notchfolk-mcp-bridge.md).

### OAuth for browser-based clients

Browser-based MCP clients (Gemini web, Claude web, ChatGPT) cannot
send a bearer token directly, so the same server carries a minimal
OAuth 2.1 shim (Authorization Code + PKCE, dynamic client
registration). The endpoints, all public:

- `GET /.well-known/oauth-authorization-server` (and the same path
  with a `/mcp` suffix, and `/.well-known/openid-configuration`) —
  issuer, authorize, token, and registration endpoints.
- `GET /.well-known/oauth-protected-resource` (and with a `/mcp`
  suffix) — the resource URL and the authorization server.
- `POST /register` — dynamic client registration (RFC 7591): a fresh
  client id per registration, 201, echoing the fields the client
  sent.
- `GET /authorize` — the authorize screen (an HTML form). `POST
  /authorize` approves it: the secret is the bearer token, or
  `FORGE_OAUTH_SECRET` when set. On approval it redirects to the
  client's redirect_uri with a single-use code (5 minutes), plus
  `state` and `iss`.
- `POST /token` — authorization-code and refresh-token grants. Every
  exchange returns the bearer token itself (`access_token`,
  `expires_in` 3600, `refresh_token` the same token, scope `mcp`).

The base URL the metadata advertises comes from
`--public-url "https://mcp.example.com"` (what
`forge-anything deploy --domain "<your-domain>"` passes), or from
each request's Host header. The
OAuth layer is for client compatibility, not multi-user auth: the
bearer token is still the credential, and the authorize screen is
the only gate. The whole flow, from install to a chatbot calling
tools, is in [docs/CHATBOT.md](CHATBOT.md).

## Connect it to a harness

The harness plugins connect the server for you; install the plugin for
your harness and it runs `forge-anything mcp` itself. See
[docs/INTEGRATION.md](INTEGRATION.md) for the per-harness install
commands.

For any MCP client that takes a raw server config, this is the whole
config:

```json
{
  "command": "forge-anything",
  "args": ["mcp"]
}
```

No working directory is needed: the server reads the library from the
user scope and the copy built into the binary. Add
`"args": ["mcp", "--source", "~/forge-anything"]`
only to serve a different checkout.

## The tools

Five groups. The Forge tools read the repo itself; the OpenCode tools
are the general coding-agent set; the rest are the Forge additions
on top of that set.

### Forge (7)

| Tool | What it does |
| --- | --- |
| `list_skills` | List all Forge Anything skills (name + description). Read one with `read_skill`. |
| `read_skill` | Read a skill by name. Returns its SKILL.md content, plus the files in its `references/` directory when it has one. Needs `name`. |
| `read_command` | Read a slash command by name. Returns the command's `.md` file content. Needs `name`. |
| `scaffold` | Scaffold a new Forge Anything project into a target directory (the docs structure and department folders, plus the empty `.agents/` layout for the project's own skills, agents, and commands). Needs `target`. |
| `company_import` | Import an agent-company package into a project (copies it under `company/<slug>/`, self-contained). Same validation and copy as `forge-anything company import --from ./my-company ./my-project`. Needs `from`. |
| `list_companies` | List the agent-company packages imported in a project (one line per company: name, slug, description, manifest counts). |
| `read_company` | Read one imported agent-company package: its full COMPANY.md body, then one line per manifest in the package. Needs `slug`. |

### Files, shell, and search (OpenCode set)

| Tool | What it does |
| --- | --- |
| `read` | Read a file's text, optionally a line range (1-based offset, up to limit lines). A partial read of a large file appends an outline of the headings and declarations outside the returned range. Needs `path`. |
| `write` | Create or replace a file with the given text (parent directories are created). After a source file lands, the project checker runs and its summary is appended (see Diagnostics below). Needs `path`, `content`. |
| `edit` | Replace one exact string in a file (the old text must match exactly once). Post-write diagnostics as with `write`. Needs `path`, `old`, `new`. |
| `patch` | Apply several exact-string edits at once (validated first; nothing is written if any fails). Post-write diagnostics once per touched project. Needs `edits`. |
| `glob` | Find paths matching a glob pattern (`*`, `?`, `**`), relative to a directory. Needs `pattern`. |
| `grep` | Search files for a literal string (substring), or a regular expression with `regex: true`. `case_insensitive` and `glob` narrow it. At most 200 matches. Needs `pattern`. |
| `file-diff` | A line diff between two files (unified-style `-`/`+` lines). Files over 1000 lines are refused. Needs `a`, `b`. |
| `shell` | Run a command through the local shell (`sh -c`). Sync by default; async returns a task id. Large output is shaped: error and stack lines plus the tail, with the full log saved to a session buffer file named in the result. Needs `command`. |
| `session-interrupt` | Stop a running async shell task by id. Needs `task_id`. |

### Diagnostics

After `write`, `edit`, or `patch` touches a source file, the server
looks for the project marker near the file and runs that toolchain's
checker, appending a short summary to the tool response in the same
round trip: `diagnostics (cargo check): 0 errors`, or the first error
lines when the edit broke something.

| Marker | Files | Checker |
| --- | --- | --- |
| `Cargo.toml` | `.rs` | `cargo check` |
| `tsconfig.json` | `.ts`, `.tsx`, `.js`, `.jsx` and kin | `tsc --noEmit` (project `node_modules/.bin` first) |
| `go.mod` | `.go` | `go vet ./...` |
| `pyproject.toml` | `.py` | `ruff check` on the written file |

The checker runs only when it is installed, with a timeout (60
seconds, 30 for ruff). No marker, no checker, or a non-source file
means no extra text. Diagnostics never fail the write itself.
Pass `diagnostics: false` to `write`, `edit`, or `patch` to skip.
A checker executes project code (cargo build scripts, a project
`tsc` shim), so diagnostics only run when the policy allows
`shell`; an ask/deny shell policy skips them with a note. All
projects in one call share a 60-second budget.

### Web and media (OpenCode set)

| Tool | What it does |
| --- | --- |
| `webfetch` | Fetch one http(s) URL as text. With a web endpoint configured, posts `{base}/web/fetch` first, else a direct fetch through `curl`. Needs `url`. |
| `websearch` | Search the web. With a web endpoint configured, posts `{base}/search` first; otherwise DuckDuckGo, Brave, then Bing. Up to 10 results. Needs `query`. |
| `image-generate` | Generate an image from a prompt (OpenAI-compatible images endpoint). Needs `prompt` and `FORGE_IMAGE_API_KEY` (see Image and video below). |
| `video-generate` | Generate a video from a prompt (OpenAI-compatible videos endpoint). Needs `prompt` and `FORGE_VIDEO_API_KEY` (see Image and video below). |

### Agents, session, and workflow (OpenCode set)

| Tool | What it does |
| --- | --- |
| `skill` | Read a skill by name (name, description, and full SKILL.md text). Needs `name`. |
| `subagent` | Resolve an agent to delegate to (returns its SOUL.md + MEMORY.md + the goal). Needs `agent`, `goal`. |
| `todo` | The server's todo list (add, list, complete, clear). Needs `op`. |
| `question` | Ask the operator a clarifying question (returns the question + options for the client to present). Needs `question`. |
| `session-search` | Search this server's session history (the tool-call event log) for a query string. Needs `query`. |
| `forge` | This server's session info (name, version, working directory, the three `.agents/` layers, tool count, uptime). |
| `mcp-events` | This server's event log (one line per tool call). |
| `mcp-resource` | Read a Forge resource by URI: `forge://skills/<name>`, `forge://commands/<name>`, `forge://agents/<slug>`. Needs `uri`. |
| `artifact` | Write a durable output file (a report, a note, a generated doc) and return its path. Needs `path`, `content`. |
| `automation` | Run a script file through the local shell (same timeout as `shell`). Needs `script`. |
| `machine` | This machine's facts (OS, architecture, working directory, CPU count, `forge-anything` version). |

### Forge additions

| Tool | What it does |
| --- | --- |
| `lsp` | Text-based symbol lookup (definition, references, symbols). No language server; grep over the code. Needs `op`. |
| `plan` | Write a plan file from a goal (`docs/plans/<name>.md` under the project the server runs inside, or `path` when given; the working directory when the server runs outside any project). Needs `goal`. |
| `execute` | Run several tool calls in one request, in order (a nested `execute` is rejected). Needs `calls`. |
| `task-status` | The state of an async shell task (running, or done with its exit code, stdout, and stderr). The companion to `shell` and `session-interrupt`. Needs `task_id`. |
| `start-job` | The unified process runner: start a long-running shell command in the background and return a job id. Runs `<shell> -c <command>` (default shell `sh`), in `cwd` when given, with stdout and stderr written to a log file under `logs/jobs/` in the Forge workdir. Optional readiness wait (below). Needs `command`. |
| `get-job-output` | The status and recent output of a background job (read-only): its log tail while it runs and after it finishes. Needs `job_id`. |
| `list-jobs` | List the background jobs (recent and running): one line per job with its id, status, label, command, elapsed seconds, and log path. |
| `stop-job` | Stop a running background job by id (kills the shell process; its log stays readable with `get-job-output`). Needs `job_id`. |
| `memory-search` | Search the Forge memory corpus (project `MEMORY.md`, agent `MEMORY.md` files, department READMEs, then the user scope, then the built-in bundle) for a literal string. One matching line per result, as `path:line: text`. Needs `query`. |
| `memory-snapshot` | The frozen curated memory for this session: project `MEMORY.md`, user `USER.md`, and one agent's `MEMORY.md` with `agent`. Rendered once, then identical all session. |
| `memory-reflect` | Reflect a source (`session` or a file path) into deterministic memory proposals. Dry run by default; `apply` writes new and merge through the `memory` semantics, conflicts never apply. Needs `source`. |
| `memory` | The only write path for curated memory: add, patch, or remove one entry in the project `MEMORY.md` (target `memory`, default), an agent's `MEMORY.md` (target `memory` with `file` <slug>), or the user-scope `USER.md` (target `user`). An entry is one bullet line. Add rejects an exact duplicate and errors when the file budget is exceeded (project 32,000 chars, agent 16,000, user 8,000); patch and remove match one entry by a unique substring. Needs `target`, `action`. |
| `browser-open` | Open an http(s) URL in the browser (a system Chrome/Chromium/Brave over CDP, or Firefox over WebDriver BiDi when no Chromium-family binary exists; a visible window on a machine with a screen, headless on servers or when `headless=true`; the profile persists under the workdir so a login done once survives). One browser, one page per server process; a new call reuses the page when the headless setting matches. Needs `url`. |
| `browser-click` | Click the element matching a CSS selector, or `text=...` for the deepest element whose visible text contains it. Needs `selector`. |
| `browser-type` | Type text into the element matching a CSS selector (or `text=...`); clears the field first unless `clear` is false, presses Enter after typing when `press_enter` is true. Needs `selector`, `text`. |
| `browser-read` | Read the open page's visible text (not raw HTML), with its title and URL. `selector` defaults to `body`. |
| `browser-screenshot` | Screenshot the open page as a PNG (image content plus the saved file path in text). `full_page` captures beyond the viewport. |
| `browser-close` | Close the browser (and its page). |
| `security` | The operator control plane for the security layer: list, approve, or deny queued calls; list undo snapshots and undo one; show the effective policy. Needs `op`. See [Security](#security). |
| `binary-overview` | Identify a binary (format, architecture, headers) and report its sections, imports, and exports. ELF, PE, and Mach-O get full detail; fat Mach-O gets the same detail per slice; Unix archives list their members. Needs `path`. |
| `list-strings` | List the printable ASCII strings in a binary, one per line as `offset: string` (offset in decimal and hex). Needs `path`. |
| `analyze-javascript-application` | Structural analysis of a JavaScript app: a file gets its module kind, imports, and exports with line numbers; a directory gets a file inventory, entry points, and aggregate imports/exports. Needs `path`. |
| `issue` | File-based issues in `.agents/issues/<id>.md` (git syncs them). Ops: `create` needs `title`; `list` filters by `status`; `get` / `update` / `status` / `comment` need `id`; `update` changes title and/or body; `status` is one of `open`, `in-progress`, `blocked`, `closed`; `comment` appends a dated bullet under `## Comments`. Needs `op`. |
| `skills-search` | Search skills by a word or phrase (literal substring, not regex) over the skill name, description, and SKILL.md body. Name matches rank first, then description, then body. Returns a JSON array of `name`, `description`, `matched_in`, `excerpt`. Needs `query`. |
| `artcraft-open` | Open an ArtCraft app on the screen (FigCraft, WordCraft, and the other Crafting Apps): checks the app is installed, then spawns its GUI. Only works when the server runs on the same machine as the screen. Needs `app`. See [ArtCraft apps](#artcraft-apps). |
| `artcraft-call` | Call one tool on an ArtCraft app's own MCP server to work in the user's own design documents: create and edit frames, text, shapes, and colors. Forwards the call to `<app>-cli mcp` over stdio and returns its result. The server is spawned on first use per app and reused. `attach` connects to the running app instead of a headless server (only FigCraft, LightCraft, CADCraft, DesignCraft, and GridCraft have an attach mode). Needs `app`, `tool`; call with `tool=list_commands` first to see what the app offers. See [ArtCraft apps](#artcraft-apps). |
| `artcraft-list` | List the 17 ArtCraft apps with installed or not, one line each: which ones `artcraft-call` can reach. No arguments. Installed means the app's CLI binary was found; AppImage installs are not auto-detected. Spawns nothing. See [ArtCraft apps](#artcraft-apps). |
| `computer-call` | Drive the operator's real desktop through cua-driver, the cross-platform computer-use driver (macOS, Windows, Linux): list apps and windows, snapshot a window's accessibility tree plus screenshot, click, type, press keys, scroll, drag, launch apps. Forwards one call to `cua-driver mcp` over stdio and returns its result, image included. The driver is spawned on first use and reused. Needs `tool`; call `computer-list` first. Only works when the server runs on the machine with the screen; on Linux Wayland, native windows need the driver's Wayland path and input may need ydotool. |
| `computer-list` | Whether cua-driver is installed, and its tool list when it is (from `cua-driver list-tools`). No arguments. Read-only. |
| `video-render` | Render programmatic video to an mp4 through Remotion, HyperFrames, or bloodmotion installed on this machine (bridge, no bundled renderer): a declared `package.json` dependency wins; an HTML composition folder (`index.html` with `data-composition-id`) with no declared Node engine uses bloodmotion (native binary, no browser) when installed; Node engines resolve via the project's `node_modules/.bin`, then PATH, then `npx` when declared; bloodmotion resolves via PATH or `~/.local/bin`; no engine available errors in plain words with install guidance. Needs `project`; `composition` is the Remotion composition id or HyperFrames composition file (bloodmotion takes neither `composition` nor `entry`), `entry` the Remotion entry point, `output` defaults to `out/video.mp4`, `engine` forces `remotion`, `hyperframes`, or `bloodmotion`, `timeout` defaults to 900s. |
| `blender` | Drive installed Blender (bridge, never downloads it): op `status` reports the binary (`FORGE_BLENDER_DIR`, PATH, usual locations) and whether the community MCP-for-Blender addon socket answers (127.0.0.1:9876, no auth, localhost only); op `run` executes Python headless (`blender -b [blend] --python script` / `--python-expr code`); op `socket` calls the live session (`get_scene_info`, `execute_code`, `ping`). Missing Blender/addon errors in plain words with install guidance. |
| `mobbin` | Mobbin design-reference state/setup: official hosted MCP at `https://api.mobbin.com/mcp` (Streamable HTTP, OAuth, no API key, Pro/Team/Enterprise). Op `status` probes the endpoint; op `config` returns the exact client config. Forge holds no Mobbin token; the harness connects directly. Read-only. |
| `colab` | Google Colab GPU-offload state/setup: official `googlecolab/colab-mcp` bridges a local agent to a browser Colab session (uvx, Google sign-in; no official Colab CLI). Op `status` reports uvx readiness; op `config` returns the client config plus honest free-tier limits (T4 typical, never guaranteed, 12h max, idle reclaim, mining/torrents/multi-account prohibited). Read-only. |
| `notchfolk-call` | Call one tool on the Notchfolk MCP server: forwards to the existing Notchfolk MCP server, same generic shape as `artcraft-call`/`computer-call`. Same machine needs no configuration (loopback default `http://127.0.0.1:8765/mcp`, `NOTCHFOLK_MCP_PORT` honored, no token); `NOTCHFOLK_MCP_URL`/`NOTCHFOLK_MCP_TOKEN` optionally override for a remote or token-protected peer. Needs `tool` (the exact existing Notchfolk tool name); `arguments` is that tool's existing object. Any Notchfolk tool forwards, no allowlist; the downstream server is the authority. Refuses `forge_call`/`forge_*`. See [Notchfolk bridge](#notchfolk-bridge). |
| `notify` | Show a desktop notification on the operator's screen. Needs `title`; `body` optional. |
| `clipboard` | Read or write the operator's clipboard text. Op `read` returns it; op `write` needs `text`. |
| `desktop-screenshot` | Screenshot the whole desktop screen as PNG, saved under workdir `images/` and returned as image content. Optional `output`. |
| `packages` | Package updates: op `outdated` lists pending updates per detected manager (pacman/yay/paru, apt, dnf, brew, winget, flatpak, snap, fwupd, npm global) plus the operator's own executable `update-*` scripts in `~/.local/bin` and `~/bin`; op `update` applies them: with a stored `sudo-password` setting it serves the password through a temporary SUDO_ASKPASS helper (`sudo -A`, never returned; survives a fingerprint-first PAM stack that consumes stdin), otherwise passwordless sudo or the exact command is reported. The `manager` argument limits the work to one manager, to `scripts`, or to one script by name; the `update-scripts` config setting narrows the script list to the ones in use. |
| `skill-create` | Create a new skill: writes `.agents/skills/<name>/SKILL.md` in the project scope (or the Forge workdir when no project scope exists) with validated frontmatter. Needs `name` (lowercase slug), `description` (one line), and `body`. Refuses to overwrite an existing skill in any layer. |
| `skill-patch` | Patch an existing skill's SKILL.md by exact-text replacement (`old` must match exactly once, same safety as `edit`). The frontmatter must still carry a name and description after the patch, or nothing is written. |
| `schedule` | Local scheduled jobs in the Forge workdir (`schedules.json`), run by a background thread while the server process runs; results append to `logs/schedules.log` in the workdir. Op `create` needs `name` plus `cron` (5 fields, matched in UTC) or `interval_minutes`, and `command` (shell) or `checklist` (a HEARTBEAT.md-style file whose unchecked items are logged). Op `list` shows jobs; op `remove` needs `name`. Shell jobs follow the shell policy at run time: denied or ask-gated shell skips the run and logs it. Jobs do not run while the server is stopped: a stdio session's jobs stop when the session closes, so for schedules that must run around the clock, run the server as a service (`forge-anything deploy --domain "<your-domain>"` or `forge-anything start`). |

#### Unified process runner

`start-job` is the one background path to reach for; `shell` with
`async: true` plus `task-status` stays working for compatibility,
but jobs keep a live log and take readiness conditions. With
`wait_for_regex` (a pattern matched against the job log),
`wait_for_port` (a TCP port accepting connections on 127.0.0.1),
and `settle_ms` (a pause after the conditions hold), the call
blocks until every given condition holds, then returns
`wait: ready`. The wait is bounded by `wait_timeout` seconds
(default 30, max 300): on timeout the job keeps running and the
result says so, and a process that exits before the conditions
hold fails fast with its exit code instead of burning the timeout.
That is how a chatbot starts a dev server and knows it is actually
up, without polling.

## ArtCraft apps

ArtCraft's Crafting Apps (FigCraft, WordCraft, and fifteen more) are
open-source rebuilds of big commercial apps, and every one of them
already ships its own MCP server over stdio. Forge does not rebuild
any of that: it opens the app and forwards calls to the app's own
server. The workflow is a laptop or PC with a screen, not a server —
the agent opens the app itself and designs visibly in it.

- `artcraft-open` checks the app is installed (PATH, then the usual
  install locations) and spawns its GUI detached, returning
  `OK: <app> opened (pid <n>)`. When the app is not installed it
  errors in plain words naming what is missing and how to install
  it. AppImage installs are not auto-detected, so install the
  app's regular CLI package instead. On Linux it needs a display
  (`DISPLAY` or `WAYLAND_DISPLAY`).
  `file` opens a document in the app; `args` passes extra CLI
  arguments to the GUI binary (for example `--control 7979` so
  CADCraft's attach mode can reach it).
- `artcraft-call` forwards one upstream tool call (`app`, `tool`,
  `arguments` object) to `<app>-cli mcp` and returns its result.
  WordCraft alone exposes 422 commands, so no upstream tool is
  re-exposed as a Forge tool: the upstream tool name travels as an
  argument, and the agent discovers upstream tools through the
  upstream's own tools (`list_commands`, `commands`, ...) via
  `artcraft-call` itself. An upstream image result comes back as
  image content, the same shape as `browser-screenshot`.
- `attach` (default false) drives the running app instead of a
  headless server. FigCraft (`--attach 7979`), LightCraft
  (`--connect 127.0.0.1:7980`), and CADCraft (`--connect
  127.0.0.1:7979`, the app started with `--control 7979`) take an
  attach address; DesignCraft and GridCraft attach with bare `mcp`
  while the Launcher's AI-agents switch is on. The other twelve apps
  have no attach mode and work headless only.
- A headless call is confined to a directory (`root`, default:
  `~/forge-anything`, the Forge workdir) through the app's own flags
  (`--automation-read-root` / `--automation-write-root`,
  `--read-root` / `--write-root`, `--root`, or a positional path,
  per app). In attach mode there is no confinement: the open app
  works on whatever it has open, and the operator can see it.
- The server is spawned on first use per app and launch shape
  (headless root, or attach) and reused; a dead server is
  respawned on the next call. One call per app runs at a time.
  `timeout` defaults to 30 seconds (max 60).
- `artcraft-list` lists the 17 apps with installed or not, one line
  each (`<slug> (<Name>): installed — <path>` or `not installed`),
  plus a count line. It probes the CLI binary — the one
  `artcraft-call` needs — through the same lookup the other two
  tools use, so the answer matches exactly what a call would find.
  It spawns nothing and takes no arguments.
- Both tools follow the opt-in policy like every other tool:
  allowed by default, local or deployed, and restricted only when a
  policy file says so (see [Security](#security)). They only work
  when the server runs on the same machine as the screen and the
  app. `artcraft-list` is a read instead: it only probes for
  binaries.
- `FORGE_ARTCRAFT_CLI_DIR` is a directory searched first for the
  app binaries, for nonstandard installs (and for the mock server
  in the tests).

The app map (all seventeen apps, their MCP server commands, and
detection per OS) is `forge-artcraft-apps-map.md` in the goals
folder; the design is `forge-artcraft-bridge-spec.md` next to it.
The live drive against a real FigCraft/WordCraft install is not
verified in CI: no app is installed on the test machine, so the
tests prove forwarding against a mock MCP server and skip the live
drive with a plain message.

## Blender, Mobbin, and Colab bridges, step by step

Three tools bridge to software Forge does not bundle: `blender`
(3D scenes and renders), `mobbin` (shipped-product design
references), and `colab` (free-GPU offload for heavy renders).
Forge never downloads Blender, never holds a Mobbin token, and
never holds Google credentials. Each tool has a `status` op that
says in plain words what is present and what is missing, so setup
always starts there. In a harness you just ask the agent to call
the tool; the copyable checks below drive the server directly
over stdio, the same shape as [Verify it yourself](#verify-it-yourself),
for when you want to test without a harness.

### Blender

Headless Python works with just Blender installed. The live
session (watching the scene change while the agent works) also
needs the community MCP-for-Blender addon.

1. Install Blender 3.0 or newer from
   https://www.blender.org/download/ — or your package manager,
   for example:

   ```bash
   sudo pacman -S blender
   ```

   ```bash
   brew install --cask blender
   ```

   ```powershell
   winget install BlenderFoundation.Blender
   ```

2. Check the binary is reachable:

   ```bash
   blender --version
   ```

   It prints the version, for example `Blender 4.2.0`. If Blender
   is installed somewhere unusual, point Forge at the folder
   that holds the binary:

   ```bash
   FORGE_BLENDER_DIR="$HOME/blender" forge-anything mcp
   ```

3. Ask Forge what it sees (op `status`):

   ```bash
   printf '%s\n' \
     '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"check","version":"0"}}}' \
     '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
     '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"blender","arguments":{"op":"status"}}}' \
     | forge-anything mcp
   ```

   The reply names the binary and its version, and whether the
   addon socket answers. `not found` plus install guidance means
   step 1 or 2 is not done yet.

4. Test a headless run (op `run`). This prints the scene name
   from Blender's default scene and renders nothing:

   ```bash
   printf '%s\n' \
     '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"check","version":"0"}}}' \
     '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
     '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"blender","arguments":{"op":"run","code":"import bpy; print(bpy.context.scene.name)"}}}' \
     | forge-anything mcp
   ```

   Success reads `OK: blender headless run finished` with
   Blender's output under it. For real work, `script` takes a
   `.py` file instead of inline `code`, and `blend` opens a
   `.blend` file first; `timeout` defaults to 300 seconds.

5. Optional, for the live session: install the MCP-for-Blender
   addon, enable it, and start its server.

   ```bash
   uvx mcp-for-blender install-addon
   ```

   Then in Blender: Edit > Preferences > Add-ons, enable
   **Interface: MCP for Blender**, open the N-panel in the 3D
   viewport, and start the server there. It listens on
   127.0.0.1:9876 with no authentication, so keep it
   localhost-only and stop it when you are done.

6. Test the live session (op `socket`). With Blender open and
   the addon server started:

   ```bash
   printf '%s\n' \
     '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"check","version":"0"}}}' \
     '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
     '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"blender","arguments":{"op":"socket","command":"get_scene_info"}}}' \
     | forge-anything mcp
   ```

   The reply describes the open scene. `command` is
   `get_scene_info` (default), `ping`, or `execute_code` (needs
   `code`, Python for the live session). Save the .blend before
   `execute_code` mutations; arbitrary Python can destroy
   unsaved work. If the socket does not answer, the error says
   so and points back to step 5 or to headless op `run`.

### Mobbin

Mobbin's official MCP server is hosted; there is nothing to
install locally. It needs a Mobbin Pro, Team, or Enterprise
plan (not the free plan), signs in with OAuth in the browser on
first use, and takes no API key. Forge does not proxy it: your
harness connects directly, and the `mobbin` tool only probes
the endpoint and hands back the config.

1. Check the endpoint is reachable (op `status`):

   ```bash
   printf '%s\n' \
     '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"check","version":"0"}}}' \
     '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
     '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"mobbin","arguments":{"op":"status"}}}' \
     | forge-anything mcp
   ```

   `reachable (HTTP 401; sign-in required is expected)` is the
   healthy answer before sign-in.

2. Get the exact client config (op `config`):

   ```bash
   printf '%s\n' \
     '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"check","version":"0"}}}' \
     '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
     '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"mobbin","arguments":{"op":"config"}}}' \
     | forge-anything mcp
   ```

3. Add Mobbin to your MCP client. For a client that takes raw
   server config:

   ```json
   {
     "mcpServers": {
       "mobbin": {
         "url": "https://api.mobbin.com/mcp"
       }
     }
   }
   ```

   Clients that need the transport stated (for example Cline)
   add `"type": "streamableHttp"` beside `url`. For Claude Code:

   ```bash
   claude mcp add --transport http mobbin https://api.mobbin.com/mcp
   ```

   Per-client guides: https://docs.mobbin.com/mcp/clients/overview

4. Use it once from the harness: the first call opens the OAuth
   sign-in in your browser; sign in with the paid-plan account.
   Then `search_screens`, `search_flows`, and `search_sections`
   search shipped-product references, and `collections` lists
   saved collections. A free-plan account cannot use the server;
   the tool says so plainly instead of inventing references.

### Colab

Google's official `googlecolab/colab-mcp` bridges a local agent
to a Colab session in your browser; there is no official Colab
CLI. Your Google account provides the runtime, so Forge holds
no Google credentials. The client must run locally and support
`notifications/tools/list_changed` (for example Gemini CLI,
Claude Code, Windsurf).

1. Install `uv`, which provides the `uvx` runner:

   ```bash
   pip install uv
   ```

2. Check readiness (op `status`):

   ```bash
   printf '%s\n' \
     '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"check","version":"0"}}}' \
     '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
     '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"colab","arguments":{"op":"status"}}}' \
     | forge-anything mcp
   ```

   The reply names the `uvx` path, or says it is not found and
   points back to step 1.

3. Get the exact client config (op `config`):

   ```bash
   printf '%s\n' \
     '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"check","version":"0"}}}' \
     '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
     '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"colab","arguments":{"op":"config"}}}' \
     | forge-anything mcp
   ```

4. Add Colab to your MCP client:

   ```json
   {
     "mcpServers": {
       "colab-mcp": {
         "command": "uvx",
         "args": ["git+https://github.com/googlecolab/colab-mcp"],
         "timeout": 30000
       }
     }
   }
   ```

5. Use it once from the harness: it opens a Colab notebook in
   your browser and you sign in with your Google account. Run
   one small test job first (a single render frame, a few
   training steps) before the full job, and checkpoint outputs
   to Google Drive as they land; the VM and its disk are deleted
   with the session.

Free-tier limits, stated plainly: the GPU is typically an
NVIDIA T4 when available and is never guaranteed (quota and
availability vary; Google publishes no fixed limits). Sessions
run at most 12 hours, idle runtimes time out and are reclaimed,
and closing the browser stops free execution. Prohibited on
managed runtimes: crypto mining, torrents, multiple accounts to
dodge limits, deepfakes; on free runtimes also SSH/remote
control and bypassing the notebook UI. Route heavy work here
(Blender Cycles, long video renders) only as an opportunistic
offload when the local GPU is absent or weak, never as a
deadline promise.

## How the server behaves

- **State lives in memory:** the todo list, the async shell tasks, the
  background jobs, and the event log (capped at 500 entries) all live
  in the running server and reset when it stops. A background job's
  log file stays on disk under `logs/jobs/` in the workdir, but
  without the registry its job id no longer resolves after a
  restart, and a job whose server stopped keeps running orphaned.
- **Workdir layout is enforced, not tidied after the fact:** the
  Forge workdir (`~/forge-anything`) has one canonical layout and
  every tool call that creates files puts them in their folder,
  never scattered in the workdir root or the user's home directory.
  Log files go to `logs/` (job logs in `logs/jobs/`, the scheduler
  log at `logs/schedules.log`, full shell logs from shaped output),
  scripts to `scripts/`, render and build projects to `projects/`
  with their output inside the project (`projects/<name>/out/`),
  generated images and screenshots to `images/`, generated videos
  to `videos/`, reports to `docs/reports/`. The server creates the
  folders on start, writes the rule into the workdir `AGENTS.md`,
  and its own defaults (media output, screenshots, job and
  scheduler logs, video-render output) already land in the layout.
  The root holds only the workdir's own files: `AGENTS.md`,
  `MEMORY.md`, `USER.md`, `README.md`, `WORKFLOW.md`, `state.db`,
  `schedules.json`.
- **Web tools use your own network:** `webfetch` and `websearch` shell
  out to the local `curl` binary. Without a configured web endpoint,
  `websearch` tries DuckDuckGo, Brave, then Bing (some networks block
  one engine outright; the chain routes around it) and `webfetch`
  fetches the URL directly. With `--web-api-base` set (below), both
  post to that OpenAI-compatible gateway first and fall back to the
  built-in paths when it fails. Gateways that route by model take
  `--web-search-model` and `--web-fetch-model` separately, since the
  search and fetch providers usually differ.
- **Image and video need keys:** `image-generate` and `video-generate`
  call an OpenAI-compatible endpoint. Without the key the tool reports
  that it is not configured.
- **Browser tools need a browser:** `browser-open`, `browser-click`,
  `browser-type`, `browser-read`, `browser-screenshot`, and
  `browser-close` drive a system browser in a visible window on a
  machine with a screen (headless on servers, or with
  `headless=true`): the
  Chromium family (Chrome/Chromium/Brave) over CDP through
  chromiumoxide, or the Firefox family (Firefox/LibreWolf/Waterfox)
  over WebDriver BiDi when no Chromium-family binary exists. The
  Firefox session runs on a fresh temp profile, never your own.
  Without any of those binaries on PATH they error in plain words
  naming what is missing.
  One browser, one page per server process; the screenshot comes back
  as image content plus the saved file path in text.
- **Resources:** besides the tools, the server serves
  `forge://skills/<name>`, `forge://commands/<name>`, and
  `forge://agents/<slug>` through `mcp-resource`.

## Security

The server carries a built-in security layer: a per-tool
allow/ask/deny policy, an approval queue, undo snapshots, per-tool
rate limits, and secret redaction in tool output. No outside service,
no new dependency — the policy, the queue, and the snapshots are local
files under `~/.config/forge-anything` (or `$XDG_CONFIG_HOME/forge-anything`).

**Policy is opt-in.** Every tool is allowed by default, over stdio
or HTTP, local or deployed. Permission prompts belong to the client:
the harness or chatbot app owns its read/write settings, and the
bearer token gates who can call at all. The policy file exists for an
operator who deliberately wants a server-side restriction on top of
that. With no policy file, nothing is queued and nothing is denied.
Public mode (`--public`, `--public-url` present, or HTTP bound to a
non-loopback address) is still reported by the `security` tool, but
it no longer changes the defaults.
The newer tools follow the same rule, with no special case:
`skill-create`, `skill-patch`, `schedule`, `computer-call`, and
`video-generate` are allowed by default and only restricted when a
policy file says so. One interaction is worth naming: a `schedule`
job that runs a shell command is checked against the `shell` policy
at run time, not only when the job is created, so denying or
gating `shell` also stops scheduled shell jobs (the skip is
logged). `deny` in a policy file is the
hard boundary: it can never be approved past. `ask` queues the call
for the operator; in HTTP mode the bearer token is the only
credential, so anyone holding it can approve.

**Policy file.** `~/.config/forge-anything/policy.json` when it
exists; `--policy <file>` or `FORGE_MCP_POLICY` points at a different
one. Shape: `{"default": "ask", "tools": {"shell": "deny"}}`. A
missing file means no restriction. A present but malformed file
fails startup, so a typo never silently drops a written restriction. An unknown tool name is warned and
ignored, so rules can be pre-written for tools that do not exist yet.
The policy is read once at startup; restart the server to apply a
change. The effective verdict is per-tool override, then the file's
`default`, then allow. Manage the file with
`forge-anything policy show` (and `forge-anything policy deny shell`,
for example) instead of hand-editing it (see
[docs/CLI.md](CLI.md)).

**Approvals.** An `ask` call does not run: it is queued
(`~/.config/forge-anything/approvals.json`, mode 0600) and the call
returns an error naming the approval id. Use the `security` tool:
`op list` shows pending approvals and the last 10 decided (arguments
and results redacted); `op approve` with `id` replays the queued call
and returns its result; `op deny` refuses it. Approving re-checks the
policy — if the tool is now `deny`, the approval is refused. Pending
approvals expire after 1 hour. A nested call inside an approved
`execute` is still gated on its own, so an approved batch cannot
smuggle a denied tool.

**Undo.** Before `write`, `edit`, `patch`, `artifact`, `plan`,
`memory`, `memory-snapshot`, `memory-reflect`, and `image-generate`/`video-generate` (when their
output file already exists) write, the server snapshots the target
file's current bytes — or an "absent" marker — under
`~/.config/forge-anything/snapshots/` (directory 0700, files 0600;
the last 50 snapshots are kept). `security` op `snapshots` lists
them; op `undo` with `id` restores the bytes (or deletes the file,
when it was absent) and returns a new snapshot id, so an undo can
itself be undone. Shell commands cannot be undone — no snapshot can
undo arbitrary side effects — and `scaffold`/`company_import` (bulk
multi-file creates) are excluded.

**Rate limits.** In memory, per tool, per minute, process-wide:
60 calls by default; 10 for `shell`, `automation`, `execute`,
`image-generate`, `video-generate`, `video-render`, `webfetch`,
`browser-open`, `browser-click`, `browser-type`; 30 for
`websearch`, `browser-read`, `browser-screenshot`.
The `security` tool is exempt, so the operator can always reach
approvals and undo. A denied call does not consume quota; a queued
call counts once, at queue time. A tripped limit errors naming the
tool and its limit. There is no per-client limit: the transports
carry no client identity to key one on.

**Redaction.** Every tool result, success or error, is redacted
before it is returned: `Bearer` tokens, `sk-` / `sk-proj-` keys,
GitHub tokens (`ghp_`, `gho_`, `ghu_`, `ghs_`, `ghr_`,
`github_pat_`), AWS key ids (`AKIA...`), Slack tokens (`xox[baprs]-`),
whole private-key blocks, and the server's own bearer token by exact
value in HTTP mode. Redaction is lossy by design: reading your own
`.env` through MCP comes back with the values hidden — read secrets
outside MCP. Approval entries store arguments and results redacted.

## Image, video, and web endpoints

Both tools call an OpenAI-compatible endpoint, so any provider that
speaks that shape works — OpenAI itself, or your own gateway. Save
the key, base URL, and model once with
`forge-anything config set image-api-key "<your-image-key>"` (and the
matching settings below) and the server reads the saved config on
every run; or pass CLI flags on the server; or set environment variables. A flag beats the
matching variable, the variable beats the saved config; without any
of them, the tools fall back to the defaults below (and report not
configured when the key is missing entirely):

| Flag | Variable | What it sets | Default |
| --- | --- | --- | --- |
| `--image-api-key "<your-image-key>"` | `FORGE_IMAGE_API_KEY` | The key `image-generate` sends | — (required; without it the tool reports not configured) |
| `--image-api-base "https://api.openai.com/v1"` | `FORGE_IMAGE_API_BASE` | The base URL `image-generate` posts to | `https://api.openai.com/v1` |
| `--image-model "<your-image-model>"` | `FORGE_IMAGE_MODEL` | The model `image-generate` asks for | `dall-e-3` |
| `--video-api-key "<your-video-key>"` | `FORGE_VIDEO_API_KEY` | The key `video-generate` sends | — (required; without it the tool reports not configured) |
| `--video-api-base "https://api.openai.com/v1"` | `FORGE_VIDEO_API_BASE` | The base URL `video-generate` posts to | `https://api.openai.com/v1` |
| `--video-model "<your-video-model>"` | `FORGE_VIDEO_MODEL` | The model `video-generate` asks for | `sora-2` |
| `--web-api-key "<your-web-key>"` | `FORGE_WEB_API_KEY` | The key `websearch`/`webfetch` send to the web endpoint | — (optional; a local gateway may need none) |
| `--web-api-base "https://api.openai.com/v1"` | `FORGE_WEB_API_BASE` | The base URL of an OpenAI-compatible web endpoint | — (unset: built-in search engines and direct fetch) |
| `--web-search-model "<your-search-model>"` | `FORGE_WEB_SEARCH_MODEL` | Model/provider name sent in the search request body | — (optional; gateways that route by model need it) |
| `--web-fetch-model "<your-fetch-model>"` | `FORGE_WEB_FETCH_MODEL` | Model/provider name sent in the fetch request body | — (optional; gateways that route by model need it) |

Example, pointing both tools at your own OpenAI-compatible gateway:

```bash
forge-anything mcp --http --port 8931 \
  --image-api-key "<your-image-key>" --image-api-base "https://api.openai.com/v1" --image-model "<your-image-model>" \
  --video-api-key "<your-video-key>" --video-api-base "https://api.openai.com/v1" --video-model "<your-video-model>"
```

A base you paste as the full endpoint (`https://host/v1/images/generations`)
is accepted too: the tools strip the endpoint path they would otherwise
append, so both forms reach the same URL.

The model names above are placeholders — use whatever image/video
model your endpoint actually serves. The same ten settings also work
as environment variables, which is how a harness plugin's server gets
them (a plugin launches `forge-anything mcp` with no arguments, so it
cannot pass flags — set the variables in the shell before launching
the harness, and the server inherits them):

```bash
FORGE_IMAGE_API_KEY="<your-image-key>" forge-anything mcp
```

The base URL is the whole endpoint prefix: the image tool posts to
`{base}/images/generations`, the video tool posts to `{base}/videos`,
`websearch` posts `{base}/search` with `{"query": ..., "limit": 10}`
and `webfetch` posts `{base}/web/fetch` with `{"url": ...}` — the
shape an OpenAI-compatible gateway (such as a self-hosted router
fronting a search/scrape provider) serves. Search responses are read
tolerantly (a bare array, or `results`/`data`/`items` of
`{title, url}`); fetch responses from `markdown`, `content`, or
`text`, at the top level or under `data`. When the endpoint fails,
both tools fall back to the built-in paths instead of erroring.
For video, the tool then polls `{base}/videos/{job}` until it
completes (up to 10 minutes),
then downloads `{base}/videos/{job}/content`. A trailing slash on the
base URL is tolerated. The image is saved to `output` when given, else
a temp file; same for the video.

- **Deployed server (`forge-anything deploy --domain "<your-domain>"`):** the service reads
  the same ten settings from the saved config (for example
  `forge-anything config set image-api-key "<your-image-key>"`),
  exactly like a local run — nothing is passed at deploy time. To
  change them later, set them the same way and restart the service
  (`forge-anything restart`). See `docs/DEPLOY.md`.

## Verify it yourself

Ask the running server what it offers. From any directory:

```bash
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"check","version":"0"}}}' \
  '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' \
  | forge-anything mcp
```

The reply to id 2 carries a `tools` array. Count the `"name"` entries
in it: **68**. The end-to-end tests in `crates/forge/tests/mcp.rs`
drive the same session (initialize, tools/list, a call for every tool,
ping, an unknown method, a notification) and must pass with 0 failures:

```bash
cd ~/forge-anything && cargo test --test mcp
```

That needs a repo checkout (clone it first if you do not have one;
run it from wherever your checkout lives).

MCP protocol version: `2025-06-18`.
