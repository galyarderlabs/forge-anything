# Quick Start

Get Forge Anything running in a project and in your harness, then
put the MCP on the internet and connect a chatbot to it, the whole
process step by step. Phases 1-5 run on your own machine and need
nothing else. Phases 6-7 put the MCP on the internet; all you need
is a domain on your Cloudflare account.

## Prerequisites

- A project where you want to deploy the operating structure, such as `~/projects/my-startup`
- Node.js 20+ for the skills install (`npx skills add galyarderlabs/forge-anything`)
- The CLI for your harness (Claude Code, Codex, OpenCode, or whichever you use) installed, for the plugin install in phase 4
- Git installed
- Rust 1.85+ only if you build the Forge Anything CLI (`forge-anything`) from source; the prebuilt install below needs no Rust toolchain

## Phase 1: Install the CLI

Install the prebuilt `forge-anything` CLI binary (Linux, macOS, Windows), no Rust
toolchain needed:

```bash
curl -fsSL https://raw.githubusercontent.com/galyarderlabs/forge-anything/main/install.sh | sh
```

Or install a specific version:

```bash
curl -fsSL https://raw.githubusercontent.com/galyarderlabs/forge-anything/main/install.sh | sh -s -- --version 4.20.7
```

On Windows (PowerShell):

```powershell
irm https://raw.githubusercontent.com/galyarderlabs/forge-anything/main/install.ps1 | iex
```

Or install a specific version on Windows:

```powershell
$env:FORGE_VERSION = '4.20.7'; irm https://raw.githubusercontent.com/galyarderlabs/forge-anything/main/install.ps1 | iex
```

The script downloads the binary for your platform from the latest GitHub
Release, verifies its SHA256 checksum, and installs it to `~/.local/bin`
(on Windows, `%LOCALAPPDATA%\forge-anything\bin`). Neither installer
changes your PATH; each prints the command to add the install folder
when it is not already on your PATH.
The first binary release is v3.1.0 (29 Nov 2026), verified by a pinned
install and the onboard smoke test from the release.

Or install the binary with cargo, from a checkout (requires Rust 1.85+). Clone the repo first:

```bash
git clone https://github.com/galyarderlabs/forge-anything.git
cd forge-anything
cargo install --path crates/forge
```

Just the skills, without the CLI:

```bash
npx skills add galyarderlabs/forge-anything
```

It asks which skills and agents to install. Non-interactive
(scripts, CI): `npx skills add galyarderlabs/forge-anything --all`
installs every skill to every agent without asking.

## Phase 2: Deploy the Framework into a project

Create the project operating structure, then install the framework into the tool you use. `forge-anything scaffold` creates the structure (docs, departments, and the empty `.agents/` layout for the project's own skills, agents, and commands); the skills and agents themselves live in `.agents/` and are read by the MCP server from the layers, so no clone is needed; run it from inside the project:

```bash
mkdir -p ~/projects/my-startup
cd ~/projects/my-startup

# Create department/report/planning structure
forge-anything scaffold
```

To scaffold from a different checkout than the one the binary carries (for example your own edited copy), clone the repo once and pass it as the source:

```bash
git clone https://github.com/galyarderlabs/forge-anything.git ~/forge-anything
forge-anything scaffold ~/projects/my-startup --source ~/forge-anything
```

## Phase 3: Verify it works locally

Run every piece on your own machine before trusting it. All of this runs
locally; nothing here touches the internet or your Cloudflare account.
One command runs the whole check:

```bash
forge-anything verify
```

It prints one PASS or FAIL line per step, then an overall verdict:

```text
verify: working in /tmp/forge-verify-12345 (removed when done)
Forge Anything v4.20.7
PASS version
PASS scaffold
PASS gitkeep
PASS mcp-list-skills
PASS company-package
PASS company-import
PASS company-read
VERIFY PASSED: all 7 checks passed.
```

What it checks:

1. `version`: the binary runs and reports its version.
2. `scaffold`: a throwaway project scaffolds (43 files, the same
   layout phase 2 creates).
3. `gitkeep`: the three `.agents/*/.gitkeep` files exist in it. The
   project carries no skill copies: the MCP reads them from the
   layers (this project first, then `~/.agents`, then the copy built
   into the binary), so the library is served from inside the project.
4. `mcp-list-skills`: the MCP server answers `list_skills` over
   stdio and the result names `using-forge-anything`.
5. `company-package`: the minimal Lean Dev Shop example is written
   (COMPANY.md plus one agent and one skill).
6. `company-import`: the example imports into the throwaway project
   (1 agent, 0 teams, 0 projects, 0 tasks, 1 skill).
7. `company-read`: list and read show it back with its manifests.

Everything runs in a fresh temp dir that is removed when done, pass
or fail, so nothing is left behind in your real folders and the
example company is never doubled. The check needs no bearer token:
the MCP step runs over stdio.

What a company package is, and what the COMPANY.md fields mean, is
in [docs/company-import.md](company-import.md). `forge-anything smoke`
is the structural counterpart: it checks the repo or project
structure (departments, manifest versions, symlinks), not the live
behavior.

## Phase 4: Install the harness plugin

The plugin is how your agent uses Forge Anything: it loads the
skills, the agents, the commands, and the MCP server into the
harness you already use. Install it through the harness's own
plugin manager, not through the CLI. Pick yours; the full
per-harness reference is in [docs/INTEGRATION.md](INTEGRATION.md).

### Claude Code

In Claude Code chat:

```text
/plugin marketplace add galyarderlabs/forge-anything
/plugin install forge-anything@forge-anything-marketplace
```

### OMP / Pi

Pi:

```bash
pi install git:github.com/galyarderlabs/forge-anything
```

OMP:

```bash
omp plugin marketplace add galyarderlabs/forge-anything
omp plugin install forge-anything@forge-anything-marketplace
```

### Codex

```bash
codex plugin marketplace add galyarderlabs/forge-anything
codex plugin add forge-anything@forge-anything-marketplace
```

### Cursor

In Cursor Agent chat:

```text
/add-plugin forge-anything
```

Or search for "forge-anything" in the plugin marketplace.

### Antigravity

```bash
agy plugin install https://github.com/galyarderlabs/forge-anything
```

### OpenCode

Install the plugin through the OpenCode CLI, which registers it,
then restart OpenCode:

```bash
opencode plugin add forge-anything@git+https://github.com/galyarderlabs/forge-anything.git
```

### GitHub Copilot CLI

```bash
copilot plugin marketplace add galyarderlabs/forge-anything
copilot plugin install forge-anything@forge-anything-marketplace
```

### Hermes

Hermes' install-time security scan blocks the plain plugin install
for this repository, and Forge Anything is deliberately not in the
official Hermes plugin catalog. Use the copy-paste prompt in
[INTEGRATION.md](INTEGRATION.md#hermes-agent): paste it into your own
Hermes agent and it explains the block and the config changes, asks
your confirmation, and only then installs.

Restart any active Hermes sessions after installing.

### Mistral Vibe

Vibe has no plugin install command of its own, so the Forge CLI
installs the bundled plugin for you:

```bash
forge-anything install vibe
```

Then run `/reload-plugins` in Vibe (or start a new session) and
check `/plugins` lists `forge-anything`.

### Kimi Code

In Kimi Code:

```text
/plugins install https://github.com/galyarderlabs/forge-anything
```

Then start a fresh session with `/new` and check `/plugins` lists
`forge-anything`. A bare repository URL installs the latest
release; pin a branch with
`/plugins install https://github.com/galyarderlabs/forge-anything/tree/<branch>`.

## Phase 5: Serve the MCP over HTTP and check it

The MCP is served over HTTP, always behind a bearer token. One command
checks it locally: it starts this binary's MCP server on 127.0.0.1
with an ephemeral port and a generated token, runs the checks over
HTTP, and stops the server when done. Nothing is left behind.

```bash
forge-anything verify --http
```

It prints one PASS or FAIL line per step, then an overall verdict:

```text
verify: working in /tmp/forge-verify-12345 (removed when done)
verify: http server on 127.0.0.1:38397 (stopped when done)
Forge Anything v4.20.7
PASS version
PASS scaffold
PASS gitkeep
PASS http-health
PASS http-tools-list
PASS company-package
PASS http-company-import
PASS http-company-read
VERIFY PASSED: all 8 checks passed.
```

What it checks:

1. `version`: the binary runs and reports its version.
2. `scaffold`: a throwaway project scaffolds (43 files, the same
   layout phase 2 creates).
3. `gitkeep`: the three `.agents/*/.gitkeep` files exist in it.
4. `http-health`: GET /health answers with no token (status ok, the
   binary's version).
5. `http-tools-list`: POST /mcp `tools/list` returns 71 tools.
6. `company-package`: the minimal Lean Dev Shop example is written
   (COMPANY.md plus one agent and one skill).
7. `http-company-import`: POST /mcp `company_import` imports it into
   a second project (1 agent, 0 teams, 0 projects, 0 tasks, 1 skill).
8. `http-company-read`: `list_companies` and `read_company` over HTTP
   show it back with its manifests.

The plain `forge-anything verify` (no flag) runs the same checks over
stdio instead; see phase 3.

`image-generate` / `video-generate` need their keys. Save all six
settings once (starting with
`forge-anything config set image-api-key "<your-image-key>"`) — the server reads
the saved config on every run, so no flag or variable has to be
repeated:

```bash
forge-anything config set image-api-key "<your-image-key>"
forge-anything config set image-api-base "https://api.openai.com/v1"
forge-anything config set image-model "<your-image-model>"
forge-anything config set video-api-key "<your-video-key>"
forge-anything config set video-api-base "https://api.openai.com/v1"
forge-anything config set video-model "<your-video-model>"
```

The base URLs and models above are examples — point them at the
OpenAI-compatible gateway you actually use (the defaults are
`https://api.openai.com/v1`, `dall-e-3`, and `sora-2`). Without a
key the tool reports not configured — the rest of the server works
fine. The same six settings also work as per-run flags on
`forge-anything mcp` or as `FORGE_IMAGE_*` / `FORGE_VIDEO_*`
variables; a flag beats a variable, a variable beats the saved
config. The full list is in [docs/MCP.md](MCP.md), "Image and video".
The deployed server reads the same saved config, so these six lines
are also the whole setup for image/video on a deploy — nothing is
passed at deploy time. The web endpoint settings (`web-api-key`,
`web-api-base`, `web-search-model`, `web-fetch-model`) work the same
way and are covered in [docs/MCP.md](MCP.md), "Image, video, and web
endpoints".

## Phase 6: Put it on the internet

You need one thing: a domain on your Cloudflare account. Nothing
to type in: no account id, no api token, no key made by hand. The
command opens your browser once, you log in there, and it does the
rest: tunnel, DNS record, token, services. Install `cloudflared`
first if it is not on your machine yet ([download](https://developers.cloudflare.com/cloudflare-one/connections/connect/downloads/)),
and add the domain to your Cloudflare account first if it is not
there yet.

```bash
# see the plan first, without creating anything
forge-anything deploy --domain mcp.example.com --dry-run

# run it. the first run opens your browser once for the Cloudflare login.
forge-anything deploy --domain mcp.example.com
# prints the public URL and the bearer token once. save the token:
# anyone with it can call the MCP, and the MCP can read and write
# files and run shell commands, so do not publish the URL.

# check the public URL answers over HTTPS: 71 tools
# (use the token deploy printed)
curl -s https://mcp.example.com/mcp -H "Authorization: Bearer <your-token>" -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' | grep -o '"name":"[^"]*"' | wc -l
# prints: 68
```

Image/video generation on the deployed server needs nothing extra:
it reads the same six settings you saved in phase 5. If you have
not set them yet, set them first (for example
`forge-anything config set image-api-key "<your-image-key>"`).

How to stop the services and rotate the token is in
[docs/DEPLOY.md](DEPLOY.md).

## Phase 7: Connect a chatbot

Give the chatbot the public URL from phase 6. Browser chatbots
cannot send a bearer token directly, so they open the Forge
authorize page in your browser: paste the bearer token there.
Only you, who holds the token, can approve a client.

- **Gemini app:** Settings, Connected Apps, Add a custom app, paste the URL.
- **Claude:** Customize, Connectors, Add custom connector, paste the URL.
- **ChatGPT:** Settings, Connectors, Developer mode on, Create, paste the URL, Authentication OAuth.

Then ask it, in a fresh chat:

> what Forge skills do you have?

A connected chatbot answers by calling `list_skills` and names the
skills (for example `using-forge-anything`). If it says it has none,
the connection did not finish. The full per-chatbot steps and the
failure cases are in [docs/CHATBOT.md](CHATBOT.md).

## How the pieces connect

1. **Forge Anything** provides the agents, skills, commands, and workflow.
2. **The `forge-anything` CLI** scaffolds the project structure (`forge-anything scaffold`), imports company packages ([`forge-anything company import --from ./my-company ./my-project`](company-import.md)), and serves the MCP server over HTTP (`forge-anything mcp --http`, always behind a bearer token). `forge-anything deploy --domain "<your-domain>"` puts that same server on the internet through your own Cloudflare account. The MCP server reads `.agents/` in three layers: the project it runs inside first, then the user scope (`~/.agents`), then the copy built into the binary, so it serves the full library from any working directory and a project's own skills override the global ones; `--source <dir>` (or the `FORGE_SOURCE` environment variable) only pins the repo scope to a different checkout. The full MCP reference, with all 71 tools and step-by-step install, is in [docs/MCP.md](MCP.md). The full command reference, with every subcommand and its flags, is in [docs/CLI.md](CLI.md).
3. **Your harness plugin** loads the skills, commands, and MCP server into the agent you already use.

Work follows the flow in [docs/how-it-works.md](how-it-works.md): Ideas, Goal, Ship, Earn, Give back, with plan, build, verify as the inner loop. See [WORKFLOW.md](../WORKFLOW.md) for the phases in full, and [docs/commands.md](commands.md) for what each command does, with examples.

## Optional: your desktop in the browser, and voice narration

Once deployed (phase 6), the same domain serves `/desktop`: this
machine's own desktop, live in your browser with mouse and keyboard
control, behind a separate desktop key. Create the key, then open the
page:

```bash
forge-anything desktop-key create
```

Open `https://<your-forge-domain>/desktop` and enter the key. With no
key configured the endpoint stays off. The full step-by-step,
including the GNOME approval dialog, is in
[docs/CLI.md](CLI.md).

Computer use can also speak. Narration is a voice layer on top of
computer use, not computer use itself: with it on, each meaningful
`computer-call` step ("searching for the song", "found it, pressing
play") is spoken out loud in realtime through an OpenAI-compatible
speech endpoint you point Forge at. It never reads tokens or ids
aloud, it can be muted any time, and if the endpoint is down the
run just continues silently. Setup and the test command
(`forge-anything voice test`) are in
[docs/computer-use-voice.md](computer-use-voice.md).

## Updating

New releases arrive through one command, no curl and no install script:

```bash
forge-anything upgrade
```

That replaces the installed binary with the latest release (checksum-verified) and restarts the deployed services so they pick up the new binary. Run `forge-anything upgrade --plugins` to also upgrade the installed harness plugins. `forge-anything upgrade --check` only reports whether an upgrade is available, and `forge-anything upgrade --version 4.20.7` upgrades to that specific version instead of the latest. The full reference is in [docs/CLI.md](CLI.md).

## Troubleshooting

### Commands not found

Ensure `~/.local/bin` (or `~/.cargo/bin` if you built from source) is in your PATH. Restart your shell after setup.

### No agents detected

Run `forge-anything scaffold` inside the project directory, then install your harness's native plugin (see phase 4).

### MCP reports no source checkout

`forge-anything mcp` no longer needs a checkout: it serves the library
from the user scope (`~/.agents`) and the copy built into the binary.
The startup warning now appears only when that copy cannot be
extracted (for example no writable home directory), or when an explicit
`--source` or `FORGE_SOURCE` points at a directory that is not a
checkout (the server says it is ignoring the given source and serves
the remaining layers). A checkout contains
`.agents/skills/using-forge-anything/SKILL.md` and
`.agents/agents/forge-ceo/SOUL.md`; get one with `git clone https://github.com/galyarderlabs/forge-anything.git`.
