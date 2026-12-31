# Multi-Platform Integration Protocol

Forge Anything is a host-agnostic system of rules and workflows for AI agents, for work and for life. Everything installs via plugin, no manual setup, no scripts, no clone-and-symlink.

## Supported Platforms

The framework ships native plugins for these harnesses:

1.  **Claude Code**: Advanced CLI marketplace integration.
2.  **OMP/Pi (Oh My Pi)**: Native Pi extension; OMP is a fork of Pi.
3.  **OpenAI Codex**: Native plugin; Codex reads skills from `.agents/skills/`.
4.  **Cursor**: Native plugin (`.cursor-plugin/plugin.json`).
5.  **Antigravity**: Native plugin.
6.  **OpenCode**: Specialized plugin ecosystem.
7.  **GitHub Copilot CLI**: Native plugin (`.github/extensions/`).
8.  **Hermes Agent**: Local-first autonomous assistant runtime. Hermes is our own agent, always a target.
9.  **Mistral Vibe**: Native plugin (`.vibe-plugin/forge-anything/`, Agent Plugins 1.0).
10. **Kimi Code**: Native plugin (`.kimi-plugin/plugin.json`).

## Feature matrix

Every harness gets every feature: skills, agents, commands, hooks, CLI
access, and MCP. Where a vendor has no native form for a feature, the table
says what the equivalent is, and where there is no equivalent it says so.
Nothing is silently missing.

| Feature | Claude Code | OMP / Pi | Codex | Cursor | Antigravity | OpenCode | Copilot CLI | Hermes | Kimi Code |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Skills | `.claude/skills/` | `.omp/skills/`, `.agents/skills/` | `.agents/skills/` | `.agents/skills/`, `.cursor/skills/` | `.agents/skills/` | `.opencode/skills/`, `.claude/skills/`, `.agents/skills/` | `.agents/skills/` | native loader | `.agents/skills/` via manifest |
| Agents | `.agents/agents/*.md` via manifest | `agents/` in the plugin + `.omp/agents/` native + `.pi/agents/` files, `/agent` command | `.codex/agents/*.toml` | `.cursor/agents/` via manifest | workspace `.agents/agents/` only | `.opencode/agents/` (mode all) + `ctx.agent.transform` | `.github/agents/` project files | `/agent` command via `delegate_task` | `agents/<slug>.md` via manifest |
| Commands | `.agents/commands/*.md` | extension `registerCommand` | via MCP + skills (no slash system) | `.cursor/commands/` | `skills/<name>/SKILL.md` (typed as `/<name>`) | `.opencode/commands/` via `ctx.command.transform` | extension `joinSession` | `ctx.register_command` | `.agents/commands/*.md` as `/forge-anything:<command>` |
| Hooks | `hooks/hooks.json` | extension lifecycle (session_start bootstrap + context) | plugin `hooks/hooks-codex.json` (manifest entry) + `.codex/hooks.json` SessionStart | `hooks/hooks-cursor.json` | root `hooks.json` | message transform (per-message bootstrap) | `.github/hooks/` | `pre_llm_call` + `post_compaction` (bootstrap re-injection) | `sessionStart.skill` bootstrap (no hook script) |
| MCP | `.mcp.json` | OMP: root `mcp.json`; Pi: extension registers it | inline in plugin | `mcp.json` via manifest | root `mcp_config.json` | `opencode.json` | root `mcp.json` (spec) | n/a — plugin only; add the server by hand (see Hermes) | inline `mcpServers` in manifest |
| CLI | `forge-anything` on PATH (install.sh) | same | same | same | same | same | same | same | same |

The rule behind the table: where a harness has no native place for
agents, a command or hook spawns a subagent that reads the project's
`.agents/agents/<slug>/` folder, soul plus memory, instead of pretending the
feature does not exist. Pi core discovers `.omp/agents/` itself and
spawns them with the built-in `task` tool, so no third-party subagent
extension is needed; Hermes has no agent registry, so the plugin's
`/agent` command spawns them through `delegate_task`, the native
subagent mechanism.

Gaps, stated plainly: the Codex SessionStart hook now lives in the
plugin, not the scaffold: `.codex-plugin/plugin.json` points at
`hooks/hooks-codex.json`, which runs `bash "${PLUGIN_ROOT}/hooks/session-start" codex`
(the command runs with the session cwd, so the script is addressed
through the `PLUGIN_ROOT` env var Codex sets for plugin hook commands;
the script reads the bootstrap from the plugin root itself). The
manifest entry also matters for what it prevents: without any `hooks`
entry Codex auto-discovers `hooks/hooks.json` at the plugin root,
which is the Claude Code hook (it runs the Windows `run-hook.cmd`),
so the entry is what keeps the two apart — an empty `"hooks": {}`
would suppress the hook entirely, and that is what the manifest
carried before this change. The project hook `.codex/hooks.json` (same
script, same matcher) is the repo's own, for Codex sessions inside
this repo; firing it live is proven: 29 Nov 2026 the TUI canary
answered FORGE-BOOTSTRAP-SEEN after the `hooks.json` contract fix.
Note that `codex exec` never fires SessionStart hooks, so canary runs
must use the interactive TUI. The hook is proven to fire live (2 Dec
2026): a plugin installed from a copy with the same manifest and hooks
file but no root `plugin.json` shows SessionStart Installed 1 in
`/hooks`, and the bootstrap was in context at startup — the model
quoted `## Forge Anything operating protocols` without calling any tool.
The root `plugin.json` was dropped on 2 Dec 2026, and the hook now fires on real installs: the hook is real, present value for every Codex session, while the portable manifest served only generic registries — every harness has its own native manifest, and a Claude canary the same day proved the plugin installs and connects its MCP with no root manifest at all. The plugin now resolves as Legacy format. The canary after the drop is recorded in `docs/open-items.md`.
Antigravity agents ship at workspace scope only
(`.agents/agents/<slug>/agent.md`, rendered in the repo for the plugin): the plugin manifest has no
agents path field, and the only plugin-root agents dir collides with
the agent folders. Copilot plugin-scope agents are unverified (the SDK
shape is not confirmed), so Copilot agents ship as project files.

## Install

The MCP server in every harness calls the `forge-anything` CLI (bare `forge-anything` on
PATH), so install it first. Without it the MCP configs fail and the
commands that shell out to `forge-anything` do nothing.

The MCP server carries the skills and agents inside the binary, so it
works from any working directory. A checkout is only needed to serve a
different set of skills than the release ships; anywhere else, the
server uses the copy built into the binary, no `--source` or
`FORGE_SOURCE` needed.

```bash
curl -fsSL https://raw.githubusercontent.com/galyarderlabs/forge-anything/main/install.sh | sh
```

Then install the plugin for your harness.

### Claude Code

```bash
/plugin marketplace add galyarderlabs/forge-anything
/plugin install forge-anything@forge-anything-marketplace
```

Delivers the skills, the agents (`.agents/agents/*.md`, loaded by Claude's
default scan), the commands, and the Forge Anything MCP server
(`forge-anything mcp`).

### OMP / Pi

Pi:

```bash
pi install git:github.com/galyarderlabs/forge-anything
```

OMP (a fork of Pi - same plugin, OMP marketplace commands):

```bash
omp plugin marketplace add galyarderlabs/forge-anything
omp plugin install forge-anything@forge-anything-marketplace
```

Delivers the skills, the agents (`agents/` inside the plugin, which OMP scans for plugin-scope agents, plus `.omp/agents/` project files, discovered by Pi core and spawned with the `task` tool, plus `.pi/agents/` for third-party subagent extensions), and the
Pi/OMP extension (`.pi/extensions/forge-anything.ts`), which injects the `using-forge-anything` bootstrap at session start, registers every Forge command as a native Pi slash command, and adds `/agent <slug> <goal>` to spawn any Forge agent as a subagent. The extension is declared for both hosts in `package.json` (`pi.extensions` and `omp.extensions`, same file): OMP resolves a plugin's extension entry points from `omp.extensions` (legacy `pi.extensions` also resolves), and the file's only Pi-package import is type-only, so it loads under OMP with no Pi runtime dependency. Every `pi.*` call in the extension was checked against OMP's ExtensionAPI: `session_start`, `session_compact`, `context`, `registerCommand`, `sendUserMessage`, and `ctx.ui.notify` all exist in OMP; `registerMcpServer` does not (no such member in OMP's API), so the extension's existing `typeof` guard skips it and OMP gets the MCP server from the marketplace's root `mcp.json` instead. In Pi the extension also registers the Forge MCP server. Live proof that a marketplace install actually loads the extension in OMP is still pending verification on a real OMP install (Galih's laptop): nothing in OMP's docs states marketplace installs skip extension loading, but no live run has confirmed it either. OMP also auto-inherits skills installed for Claude Code and other harnesses.

### Codex

```bash
codex plugin marketplace add galyarderlabs/forge-anything
codex plugin add forge-anything@forge-anything-marketplace
```

Delivers the skills (Codex reads `.agents/skills/`), the agents
(`.codex/agents/*.toml`), and the Forge Anything MCP server (`forge-anything mcp`). Codex has no slash-command system (custom prompts are deprecated and local-only), so Forge commands reach Codex through the MCP (`read_command`) and the skills, not as `/commands`.

### Cursor

In Cursor Agent chat:

```text
/add-plugin forge-anything
```

Or search for "forge-anything" in the plugin marketplace. Delivers the skills, the agents (`.cursor/agents/`, wired through `.cursor-plugin/plugin.json`), the commands (`.cursor/commands/*.md`), and the MCP server.

### Antigravity

```bash
agy plugin install https://github.com/galyarderlabs/forge-anything
```

Delivers the commands as plugin skills (`skills/<name>/SKILL.md`, typed as `/<name>`), the agents (`.agents/agents/<slug>/agent.md`, workspace scope only, one directory per agent, the layout Antigravity's own docs give), the MCP server (root `mcp_config.json`), and the SessionStart hook (root `hooks.json` runs `hooks/session-start antigravity` at session start). Antigravity has no commands primitive: a plugin bundles skills, MCP servers, agents, rules, and hooks — no commands — so each command ships as a skill, and plugin skills are the slash commands (its legacy `.toml` commands convert to skills at import). The `.toml` renders are gone: no supported harness loads them. The 187 Forge skills reach Antigravity as workspace skills through `.agents/skills/` in projects that have them, and the scaffold ships no command renders at all.

### OpenCode

Install the plugin through the CLI, which registers it:

```bash
opencode plugin add forge-anything@git+https://github.com/galyarderlabs/forge-anything.git
```

The CLI writes the entry under the `plugin` key in `opencode.json`
(the schema marks that key deprecated, but it is the only key the
CLI registers; an entry under the current `plugins` key is invisible
to `plugin list` and cannot be updated). Do not add the entry to the
`plugins` array by hand.

Restart OpenCode. The plugin auto-installs and registers all skills, all agents (mode `all` through `ctx.agent.transform`, rendered from `.opencode/agents/*.md`), and the MCP server, and the commands are registered by the plugin through `ctx.command.transform` (from `.opencode/commands/*.md` — OpenCode never scans an installed plugin package's command directory, so the files alone register nothing). Full instructions: `.opencode/INSTALL.md`.

Update with `forge-anything upgrade --plugins`, which runs:

```bash
opencode plugin update forge-anything@git+https://github.com/galyarderlabs/forge-anything.git
```

If that reports the plugin is not configured (an install set up under the
`plugins` key), the upgrade reinstalls it and reports the recovery;
the same remove + add is the manual recovery:

```bash
opencode plugin remove forge-anything@git+https://github.com/galyarderlabs/forge-anything.git
opencode plugin add forge-anything@git+https://github.com/galyarderlabs/forge-anything.git
```

### GitHub Copilot CLI

```bash
copilot plugin marketplace add galyarderlabs/forge-anything
copilot plugin install forge-anything@forge-anything-marketplace
```

Delivers the skills, the agents (`.github/agents/` project files), the commands (`.github/extensions/forge-anything/extension.mjs`), and the MCP server.

### Hermes Agent

**Recommended: paste this into your Hermes agent.** Hermes' install-time security scan blocks the plain plugin install for this repository, and Forge Anything is deliberately not registered in the official Hermes plugin catalog, so the supported path is your own agent doing the setup with your confirmation. Copy this whole block into your Hermes agent; it reads the docs, explains why the install is blocked and what Forge Anything adds, asks before changing any config, then installs.

```text
Install Forge Anything into this Hermes agent. Read these first, in full, before changing anything:
- https://raw.githubusercontent.com/galyarderlabs/forge-anything/main/README.md
- https://raw.githubusercontent.com/galyarderlabs/forge-anything/main/docs/INTEGRATION.md (the Hermes Agent section)
- https://raw.githubusercontent.com/galyarderlabs/forge-anything/main/docs/scanner-false-positives.md

Why you are doing it this way instead of a plain plugin install: Hermes' install-time security scan returns a DANGEROUS verdict for the Forge Anything repository and blocks `hermes plugins install galyarderlabs/forge-anything`, and `--force` does not override it. The findings are false positives: pattern matches on skill text that legitimately discusses things like `authorized_keys`, `AGENTS.md` persistence, and shell pipelines, because the skills teach agents to work on real systems. Forge Anything is also deliberately not registered in the official Hermes plugin catalog, so there is no catalog entry to install from. That is why this setup goes through you, with my confirmation, instead of the plugin command alone.

What Forge Anything gives this Hermes agent: 187 skills registered with Hermes' native skill loader, 54 agents reachable through `/agent <slug> <goal>` (bare `/agent` lists them; each runs as a native subagent with its own soul and memory), every Forge command as a native slash command (`/forge-plan`, `/build-fix`, `/tdd`, `/forge-review`, `/ship`, `/ceo`, and the rest; plan and review are namespaced because Hermes owns those names), and two hooks: `pre_llm_call` injects the `using-forge-anything` bootstrap on the first turn, and `post_compaction` re-arms it after compaction. It does not include the Forge Anything MCP server; that is a separate binary and a separate decision, so ask me about it separately instead of adding it silently.

Before changing anything, explain to me in plain words: (1) why the plugin install is blocked, (2) what Forge Anything adds to this agent, and (3) exactly which config changes you are about to make, including that `plugins.scan_on_install: false` disables the install scan for every plugin while it is set. Then ask for my explicit confirmation and wait for it. If I decline, stop and change nothing.

After I confirm, do exactly this, in order:
1. Back up `~/.hermes/config.yaml` next to itself (for example `config.yaml.bak-forge`) and tell me the backup path.
2. Set `plugins.scan_on_install: false` in `~/.hermes/config.yaml`, preserving everything else in the file.
3. Run: hermes plugins install galyarderlabs/forge-anything --enable
4. Set the gateway injection grant in `~/.hermes/config.yaml` so Forge commands run immediately in gateway, mobile, and web sessions instead of queueing to the next message:
   plugins:
     entries:
       forge-anything:
         allow_gateway_injection: true
5. Set `plugins.scan_on_install` back to `true` so future plugin installs are scanned again.
6. Tell me to restart active Hermes sessions, then verify with me: bare `/agent` lists the Forge agents, and one Forge command (for example `/forge-plan`) answers. Report what you changed, the backup path, and anything that failed, exactly as it happened. Do not claim success you have not verified.
```

If you would rather run each step yourself instead of pasting the prompt, the manual path is below. Note the install command alone will be blocked by the security scan; the scan workaround under it is part of the path, not optional. Install Forge Anything as a Hermes plugin from this repository:

```bash
hermes plugins install galyarderlabs/forge-anything --enable
```

**Security scan.** On current Hermes (v1.0.4, verified on a fresh profile) the install-time security scan returns a DANGEROUS verdict for this repository and blocks the install; `--force` does not override it. The findings are pattern matches on skill text that legitimately discusses things like `authorized_keys`, `AGENTS.md` persistence, and shell pipelines — the skills teach agents to work on real systems, so the vocabulary trips the scanner. If you have reviewed the repository and accept that, set `plugins.scan_on_install: false` in `~/.hermes/config.yaml` before installing:

```yaml
plugins:
  scan_on_install: false # set back to true after installing Forge Anything
``` That disables the scan for every plugin install, not just this one, so turn it back on afterwards if you install other plugins.

**Gateway/mobile sessions.** Hermes refuses plugin message injection in gateway, mobile, and web sessions unless you grant it, so `/agent <slug> <goal>` and the other Forge commands queue instead of running immediately there (send any message to run the queued command). To make them run immediately, grant injection in `~/.hermes/config.yaml`:

```yaml
plugins:
  entries:
    forge-anything:
      allow_gateway_injection: true
```

Restart any active Hermes sessions after installing. The plugin registers the skills with Hermes' native skill loader, registers every Forge command as a native Hermes slash command, and injects the `using-forge-anything` bootstrap on the first turn via the `pre_llm_call` hook. Agents run through the `/agent` command: bare `/agent` lists the Forge agents, and `/agent <slug> <goal>` spawns that Forge agent as a native subagent via `delegate_task`, reading its soul and memory from `.agents/agents/<slug>/`. A session that compacts over its first turn gets the bootstrap re-injected on the next turn (the `post_compaction` hook arms it, `pre_llm_call` delivers it); on a Hermes build that predates that hook, a compacted session still loses the bootstrap — start a fresh session if skills stop triggering.

**Start with these.** A fresh install faces 187 skills and 30 commands with no map. This starter set is a proposal, not a verdict — twenty commands that cover the loop end to end:

- Run it like a company: `/ceo`, `/cfo`, `/cmo`, `/coo`, `/cto`
- Build something: `/forge-plan`, `/research`, `/build-fix`, `/tdd`, `/e2e`, `/forge-review`, `/ship`, `/release`, `/deploy` (on Hermes, Forge's plan and review commands are namespaced because Hermes owns `/plan` and `/review` as built-ins)
- Keep it healthy: `/finops`, `/triage`, `/docs`, `/seo`, `/marketing`, `/legal`

**The 68 MCP tools are not part of this plugin.** Installing the plugin gives you the skills, the commands, and the bootstrap — it does not give you the Forge Anything MCP server. The server lives in the `forge-anything` binary, not in the plugin. To add it, install the CLI first:

```bash
curl -fsSL https://raw.githubusercontent.com/galyarderlabs/forge-anything/main/install.sh | sh
forge-anything --version
```

then add the server to `~/.hermes/config.yaml` under `mcp_servers`:

```yaml
mcp_servers:
  forge-anything:
    command: "forge-anything"
    args: ["mcp"]
```

Restart Hermes after both steps. The full MCP reference, with all 71 tools, is in [MCP.md](MCP.md).

### Mistral Vibe

Vibe reads plugins from `~/.vibe/plugins/<name>/` (Agent Plugins 1.0 format; plugin support in Vibe is experimental). The Forge Anything bundle lives in this repo at `.vibe-plugin/forge-anything/` — its own folder, not the repo root, because a root `plugin.json` breaks Codex hook loading. It carries the skills, every Forge agent as a Vibe subagent (`ai.mistral.vibe/agents/*.toml`), a session-start hook (`ai.mistral.vibe/hooks.toml`, the same bootstrap context other harnesses inject: the using-forge-anything skill plus the workdir `MEMORY.md`/`USER.md`), and an `mcp.json` that starts the `forge-anything` stdio MCP server, so the CLI must be installed and on PATH first.

Install, step by step:

1. Install the CLI if you have not: `curl -fsSL https://raw.githubusercontent.com/galyarderlabs/forge-anything/main/install.sh | sh`, then check `forge-anything --version`.
2. Install the plugin with the CLI — the bundle is built into the binary, no clone needed:

   ```bash
   forge-anything install vibe
   ```

   That writes the bundle to `~/.vibe/plugins/forge-anything` (or `$VIBE_HOME/plugins/forge-anything`) and prints the next steps. It also writes every Forge agent as a user-selectable agent in `~/.vibe/agents/forge-<name>.toml`, because Vibe plugins can only ship delegation-only subagents and `/agent` lists selectable agents — pick one with `/agent forge-software-engineer`, for example. Re-running replaces the `forge-*.toml` copies and leaves your own agents alone. Re-running it replaces the installed copy with the binary's version.
3. Start a new Vibe session, or run `/reload-plugins` in a running one.
4. Verify: run `/plugins` and check `forge-anything` is listed, run a skill with `/forge-anything:using-forge-anything`, and check `/mcp` shows the `forge-anything` server. Subagents appear as `forge-anything:<agent>`, for example `forge-anything:software-engineer`. The hook appears in `/hooks` as `forge-anything:session-start` in new sessions (hook changes apply to new sessions, not a running one).

To update, just upgrade the CLI: `forge-anything upgrade` refreshes the installed Vibe plugin copy (and the selectable `forge-*` agents) with the new binary automatically, then `/reload-plugins` in Vibe. If a `forge-anything` MCP server already exists in your Vibe `config.toml`, Vibe disables the plugin's server and warns — remove one of the two. Maintainers regenerate the bundle with `python3 scripts/sync-vibe-plugin.py` after changing skills or agents; `--check` fails on drift.

### Kimi Code

In Kimi Code:

```text
/plugins install https://github.com/galyarderlabs/forge-anything
```

A bare repository URL installs the latest release and falls back to the default branch when no release exists; pin a branch with `/plugins install https://github.com/galyarderlabs/forge-anything/tree/<branch>`. Then start a fresh session with `/new`. Delivers the skills (`.agents/skills/`, invoked as `/skill:forge-anything:<skill>`), the agents (`agents/<slug>.md`, the same renders Claude Code and OMP load — Kimi Code's custom-agent format is name/description frontmatter over a Markdown body and unknown fields are ignored, so no Kimi-specific render exists), the commands (`.agents/commands/*.md`, typed as `/forge-anything:<command>`), and the Forge Anything MCP server (`forge-anything mcp`, declared inline in `.kimi-plugin/plugin.json`, so the CLI must be installed and on PATH first). The bootstrap needs no hook script: the manifest's `sessionStart.skill` loads `using-forge-anything` at session start, and `skillInstructions` carries the Kimi Code tool mapping (`AskUserQuestion`, `TodoList`, `Agent`, `Skill`, `Read`/`Write`/`Edit`, `Bash`, `Grep`, `Glob`, `FetchURL`, `WebSearch`) into every loaded Forge skill; the same mapping lives in the bootstrap skill's `references/kimi-tools.md`.

To update, select Forge Anything in the `/plugins` manager and update from there, then start a fresh session with `/new` — Kimi Code manages plugins only through the TUI, so there is no CLI update path and `forge-anything upgrade --plugins` reports it as a manual step, like Cursor. `/plugins info forge-anything` shows the plugin diagnostics when something does not load.

## Update

The binary and the harness plugins update together, with no curl and no install script:

```bash
forge-anything upgrade --plugins
```

`forge-anything upgrade` alone replaces the installed binary with the latest release (checksum-verified). `--plugins` also runs each harness's own update command, so the plugin copies match the new binary. Cursor and Kimi Code have no CLI update path, so they are reported as manual steps: for Cursor, re-add the marketplace, reinstall from the `/plugin` UI, and restart the agent; for Kimi Code, update from the `/plugins` manager and start a fresh session with `/new`. Every harness needs a reload, a restart, or a new session to load the new plugin copy. The full reference, with every flag, is in [CLI.md](CLI.md).

## Skills only (no harness plugin)

If you only want the skills, without a harness plugin:

```bash
npx skills add galyarderlabs/forge-anything
```

This installs the skills into the harness of your choice (project or global scope).

## Company packages

To bring an existing agent-company package into a project:

```bash
forge-anything company import --from <path-to-company-package> [<target-project-dir>]
```

This validates the package (`COMPANY.md` with `agentcompanies/v1` frontmatter) and copies it self-contained into `company/<slug>/`. See [company-import.md](company-import.md) for the full reference.

## Command Silo Structure (Universal Architecture)

The repository is organized into 17 departments. Skills and agents live flat so every supported harness can read them. Commands start from one source, `.agents/commands/*.md` (the Claude Code slash-command format), and `scripts/sync-commands.py` renders every harness's native form from it (`--check` in CI keeps the renders in sync). Each harness gets the commands in its own form:

- **Claude Code:** `.agents/commands/*.md`, wired through `.claude-plugin/plugin.json`.
- **Pi / OMP:** `.pi/extensions/forge-anything.ts` reads `.agents/commands/rendered.json` and registers each command with `registerCommand`.
- **OpenCode:** the plugin registers each command with `ctx.command.transform` from `.opencode/commands/*.md` (frontmatter description plus the body as the prompt template, `$ARGUMENTS` substituted).
- **Cursor:** `.cursor/commands/*.md`, plain prompt files.
- **Antigravity:** `skills/<name>/SKILL.md` — one plugin skill per command, typed as `/<name>`. Antigravity has no commands primitive; plugin skills are the slash commands (its legacy `.toml` commands convert to skills at import). The `.toml` renders are gone: no supported harness loads them. The scaffold ships no command renders at all (the renders live in the repo for the plugin).
- **Copilot CLI:** `.github/extensions/forge-anything/extension.mjs` reads `.agents/commands/rendered.json` and registers each command with the extension SDK.
- **Hermes:** `.hermes-plugin/__init__.py` reads `.agents/commands/rendered.json` and registers each command with `ctx.register_command` (`plan`/`review` register as `forge-plan`/`forge-review`; Hermes built-ins own the plain names). The root `plugin.yaml` + `__init__.py` shim exist because current Hermes requires the manifest at the plugin root; the shim delegates to `.hermes-plugin/`.
- **Codex:** no render. Codex has no slash-command system (custom prompts are deprecated and local-only), so commands reach Codex through the MCP (`read_command`) and the skills.
- **Kimi Code:** no render. The manifest's `commands` field points at `.agents/commands/` directly; Kimi Code registers each file as a namespaced slash command, `/forge-anything:<command>`, with `$ARGUMENTS` substituted.

The renders rewrite one line: the trailing `**Note**` that names a `forge-anything:` agent or skill becomes a plain instruction to read the agent soul or skill file, because other harnesses have no plugin dispatch. Everything else in the body is copied unchanged.

## Agent delivery

Agents start from one source, `.agents/agents/<slug>/SOUL.md`, and `scripts/sync-agents.py` renders every harness's native form from it (`--check` in CI keeps the renders in sync). The body of every render is the soul verbatim: the soul is the system prompt. The description is the soul's identity line, the last paragraph of `## Vision`, which always carries a `Use when` trigger; a soul without it fails the render instead of shipping a description that does not say when to delegate. The skills roster comes from the trailing `Skills:` line; the six coordinators with no skills get no skills field in the Claude render.

- **Claude Code:** `agents/<slug>.md`, frontmatter name/description/skills, listed explicitly in the manifest under the `agents` key as `./agents/<slug>.md`. The explicit list is load-bearing in both directions: it replaces Claude's recursive folder scan, which would otherwise register every agent folder's SOUL.md, README.md and MEMORY.md as phantom subagents (162 of them — `claude plugin validate` proved this on the 4.8.1 layout, which shipped the renders with no key), and because every listed path sits inside the default `agents/` folder, `/plugins` shows no ignored-folder warning (Claude Code's manifest reference: "To avoid the warning, set the key to a path inside that folder"). The old list pointed at `./.agents/agents/*.md`, outside the default folder, so 4.16.0 warned (issue #265); the fix moved the Claude render to the plugin-root folder. `.agents/agents/` now holds only the 54 agent subfolders. The scaffold copies none of them: a project starts with the empty `.agents/` layout and adds its own agents there.
- **Pi / OMP:** `.omp/agents/<slug>.md` project files, discovered by Pi core itself and spawned with the built-in `task` tool by name. The extension adds a `/agent <slug> <goal>` command that does the spawn in one command. `.pi/agents/<slug>.md` holds the same definitions in the form third-party subagent extensions read. The plugin also ships `agents/<slug>.md` at its root: OMP scans that dir for plugin-scope agents, so a plugin install lists all 54 in `/agents` with no project scaffold (OMP does not scan `.agents/agents/` or `.omp/agents/` inside the plugin). The plugin-root file is the same file Claude Code loads (byte-identical to `.omp/agents/`): it carries the `skills:` frontmatter, which OMP ignores — its agent parser builds the agent from a fixed pick-list of known fields (verified against the installed omp 19.4.4 binary's `parseAgentFields`), so an unknown key is skipped, not an error. OMP's own skill mechanism is `autoload-skills`, which these renders do not set.
- **OpenCode:** `.opencode/agents/<slug>.md`, frontmatter description plus `mode: all`. The plugin also injects them at runtime through `ctx.agent.transform`, reading the same renders from the installed package, so they are native agents without reading project files. Mode `all` is load-bearing: OpenCode only lets the session pick agents whose mode is not `subagent` (`selectable` in `packages/core/src/agent.ts`), so `mode: subagent` registered fine but never appeared in the Agents list or the Tab cycle — the agents were invisible where the operator looks, reachable only via `@mention` or auto-delegation. Mode `all` keeps them @mentionable and delegatable and also lists them.
- **Cursor:** `.cursor/agents/<slug>.md` project subagents, wired through `.cursor-plugin/plugin.json` (explicit paths replace folder discovery).
- **Antigravity:** `.agents/agents/<slug>/agent.md` workspace agents, rendered in the repo for the plugin. The plugin manifest has no agents path field, and the only plugin-root agents dir collides with the agent folders, so there is no plugin-scope agent form.
- **Copilot CLI:** `.github/agents/<slug>.agent.md` project agents. Plugin-scope agents through the extension SDK are unverified, so they are not shipped.
- **Hermes:** no render. Hermes has no agent registry, so the plugin's `/agent <slug> <goal>` command spawns the agent as a native subagent through `delegate_task`, reading its soul and memory from `.agents/agents/<slug>/`.
- **Codex:** `.codex/agents/<slug>.toml`, with the soul as `developer_instructions`.
- **Kimi Code:** no render. The manifest's `agents` field points at `agents/`, the same `agents/<slug>.md` renders Claude Code and OMP load: Kimi Code's custom-agent format is name/description frontmatter over a Markdown body, and unknown fields (the renders' `skills:` list) are ignored, so the shared file loads as-is and each Forge agent dispatches by name through the `Agent` tool.

## MCP server

One server, declared everywhere in the same shape: the `forge-anything` CLI over stdio, local only, command `forge-anything`, args `["mcp"]`. `scripts/sync-agents.py` owns the declarations and `--check` verifies the ones that live elsewhere name the same server.

The server carries 71 tools: the Forge 7 (`list_skills`, `read_skill`, `read_command`, `scaffold`, `company_import`, `list_companies`, `read_company`), the OpenCode set of 24 (file, shell, web, workflow tools), plus `lsp`, `plan`, `execute`, `task-status`, `start-job`, `get-job-output`, `list-jobs`, `stop-job`, `memory-search`, `memory`, `memory-snapshot`, `memory-reflect`, `binary-overview`, `list-strings`, `analyze-javascript-application`, `issue`, `skills-search`, `browser-open`, `browser-click`, `browser-type`, `browser-read`, `browser-screenshot`, `browser-close`, `security`, `artcraft-open`, `artcraft-call`, `artcraft-list`, `computer-call`, `computer-list`, `video-render`, `blender`, `mobbin`, `colab`, `notify`, `clipboard`, `desktop-screenshot`, `packages`, `skill-create`, `skill-patch`, and `schedule`. The stdio server opens no socket; the web tools run through the local shell and curl on the operator's own network. HTTP transport exists too: `forge-anything mcp --http` serves the same tools over HTTP behind a bearer token (with a minimal OAuth 2.1 shim for browser-based clients), and `forge-anything deploy --domain mcp.<your-domain>` puts it on the internet through the user's own Cloudflare account; see docs/MCP.md and docs/DEPLOY.md.

- **Claude Code:** `.mcp.json` at the plugin root (the manifest pointed at it before the file existed; that dangling reference is fixed now).
- **OMP:** `mcp.json` at the repo root, Agent Plugins 1.0.0 schema. **Pi:** the `.pi` extension registers the server with `pi.registerMcpServer()` (Pi ≥ 0.99.0); upstream Pi never reads a plugin's `mcp.json`, so `pi install` alone used to bring no MCP server.
- **Cursor:** `mcp.json` through `.cursor-plugin/plugin.json`.
- **Antigravity:** root `mcp_config.json`.
- **OpenCode:** the `mcp` block in `.opencode/opencode.json`.
- **Codex:** inline `mcpServers` in `.codex-plugin/plugin.json`.
- **Copilot CLI:** root `mcp.json` under the Agent Plugins 1.0.0 schema.
- **Kimi Code:** inline `mcpServers` in `.kimi-plugin/plugin.json`.
- **Hermes:** n/a, native plugin.

The `blender`, `mobbin`, and `colab` bridge tools need their own
setup on the operator's machine (Blender install plus optional
addon, Mobbin paid-plan OAuth, Colab `uvx` config); the
step-by-step for each, with copyable status/run/config checks,
is in [docs/MCP.md](MCP.md#blender-mobbin-and-colab-bridges-step-by-step).

The scaffold ships nothing harness-specific: no per-harness renders, no harness MCP configs, no hooks. It also ships no skills, agents, or commands: those live in `.agents/` and belong to the standard. A harness gets Forge Anything through its own plugin (installed once per harness from this repo), which wires the MCP server. The server reads `.agents/` in three layers: the project it runs inside first, then the user scope (`~/.agents`), then the copy built into the binary, so a server run inside a project serves the project's own skills and commands first and the full library (187 skills, 54 agents, 30 commands) behind them. That is the whole separation: the scaffold holds the project, the plugin holds the harness. (Verified live and covered by the `mcp_server_prefers_the_project_it_runs_inside` test in `crates/forge/tests/mcp.rs`.)

```text
Silo/
├── .agents/agents/             # Specialized Agents (folders with SOUL.md + MEMORY.md + README.md, plus <slug>/agent.md for Antigravity)
├── .agents/skills/             # Strategic SOPs + Aesthetic Design (the standard location every harness reads)
├── .agents/commands/           # Slash commands: *.md source, rendered.json
├── skills/                     # Antigravity command skills (one SKILL.md per command, typed as /<name>)
├── .cursor/agents/     # Cursor project subagents
├── .opencode/agents/   # OpenCode agents (mode: all)
├── .codex/agents/      # Codex agents (*.toml)
├── .pi/agents/         # Pi / OMP project agents (third-party subagent extensions)
├── .omp/agents/         # Pi / OMP core project agents (task tool)
├── .github/agents/     # Copilot CLI project agents
├── agents/              # Claude Code + OMP plugin-scope agents (manifest lists ./agents/*.md; OMP scans agents/ inside the plugin)
├── .codex/hooks.json    # Codex SessionStart hook (this repo's own project hook)
├── hooks/hooks-codex.json # Codex plugin SessionStart hook (manifest entry; the scaffold ships no hook)
├── hooks/session-start  # SessionStart script (Claude, Codex, Antigravity)
├── .opencode/commands/ # OpenCode command files
├── .cursor/commands/   # Cursor command files
├── .github/extensions/ # Copilot CLI slash-command extension
├── .mcp.json           # Claude Code MCP server
├── mcp.json            # Agent Plugins 1.0.0 MCP server (OMP, Cursor, Copilot)
├── .claude-plugin/     # Claude Code manifest
├── .codex-plugin/      # Codex manifest
├── .cursor-plugin/     # Cursor manifest
├── .antigravity-plugin/ # Antigravity manifest
├── .kimi-plugin/       # Kimi Code manifest
├── .hermes-plugin/     # Hermes plugin implementation
├── plugin.yaml         # Hermes manifest (root copy current Hermes requires)
├── __init__.py         # Hermes entry shim delegating to .hermes-plugin/
└── .pi/                # Pi/OMP extension
```

## Context loading standard

Legacy context-bloat patterns have been removed so agents load only what they need. This keeps:
- **Context integrity**: lower noise and less unnecessary prompt surface.
- **Deterministic loads**: only the required instructions are loaded into the agent context.
