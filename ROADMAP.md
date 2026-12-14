# Forge Anything: Roadmap

Forge anything with AI agents.

Using an AI agent should not be just generating code, and the agent should
not be confused. Forge Anything gives the agent the right rules and the
workflow to do the work the right way, and the flow closes at give back, with the next cycle starting at Ideas.
It is for solo founders and small teams who run AI agents across
engineering, product, growth, finance, security, and docs, and who need
that work to be routed, verified, and shipped instead of lost in a chat
thread.

## Where it is now

Forge Anything is at version 4.19.14. The repo is
`galyarderlabs/forge-anything`, licensed GPL-3.0-or-later.

The repo currently holds 181 individual skills (0 bundles), 54 agents, and 30 commands. That is
the inventory as it stands, not a target. The direction is to curate down
to essential only, and to keep the standard layout: skills, agents, and
commands live in `.agents/`, the MCP reads them in layers, and the scaffold
ships only the project structure. The full set is long-term curation work.

What ships today:

- **The `forge-anything` CLI** (`crates/forge`, Rust). Subcommands: `scaffold`,
  `company`, `mcp`, `deploy`, `config`, `start`, `stop`, `status`, `smoke`, `verify`, `version`, `help`. `forge-anything scaffold` drops a tidy repo
  into a folder. `forge-anything company import` copies an agent-company package into
  a project. `forge-anything mcp` runs the MCP server. `forge-anything deploy` puts the MCP server on the internet through the user's own Cloudflare account. `forge-anything config` stores the image/video settings once, so `mcp` and `deploy` read them without flags. `forge-anything start`, `stop`, and `status` manage the services `deploy` installed, on the service backend for the OS.
- **The MCP** (`forge-anything mcp`). 67 tools: the Forge 7 (`list_skills`,
  `read_skill`, `read_command`, `scaffold`, `company_import`, `list_companies`,
  `read_company`), the OpenCode set of 24
  (file, shell, web, workflow tools), plus `lsp`, `plan`, `execute`,
  `task-status`, `start-job`, `get-job-output`, `list-jobs`, `stop-job`, `memory-search`, `memory-retain`, `memory`, `binary-overview`, `list-strings`, `analyze-javascript-application`, `issue`, `skills-search`, `browser-open`,
  `browser-click`, `browser-type`, `browser-read`, `browser-screenshot`,
  `browser-close`, `security`, `artcraft-open`, `artcraft-call`, `artcraft-list`, `computer-call`, `computer-list`, `notify`, `clipboard`, `desktop-screenshot`, `packages`, `skill-create`, `skill-patch`, and `schedule`. Stdio by default, local only; `mcp --http` serves the same tools over HTTP behind a bearer token (plus a minimal OAuth shim for browser-based clients), and `deploy` puts it on the internet through the user's own Cloudflare account. The stdio server opens no socket;
  web tools run through the local shell and curl on the operator's
  own network. It is the distribution: install the MCP and a chatbot
  or an agent gets the tools plus the workflow.
- **The harness plugins.** Native plugins for Claude Code, OMP/Pi,
  Codex, Cursor, Antigravity, OpenCode, Copilot CLI, and Hermes.
  Everything installs via plugin, no manual setup. See
  `docs/INTEGRATION.md`.
- **The install script.** `install.sh` downloads the prebuilt `forge-anything`
  binary from GitHub Releases and verifies its SHA256 checksum.
- **Skills via skills.sh.** `npx skills add
  galyarderlabs/forge-anything` installs the skills from GitHub. npm is
  no longer used; the skills come from GitHub, and the CLI comes from
  GitHub Releases.
- **CI.** Smoke test, Rust (fmt, clippy, build, test), repo hygiene, and
  CodeQL run on pushes to main.

## Next: four pillars

The next work, in order:

1. **Inline post-write diagnostics.** `write`, `edit`, and `patch`
   detect the project toolchain and attach compiler or linter errors to
   the tool response, so a chatbot verifies its own edit in the same
   round trip.
2. **Regex search.** `grep` grows from literal substring to regular
   expressions with case and context options.
3. **Skill self-authoring.** Done: `skill-create` and `skill-patch`
   let the agent save a proven workflow as a SKILL.md, with structure
   validation, instead of relearning it every session.
4. **Cron and heartbeat.** Done: the `schedule` tool plus a local
   scheduler thread in the server run periodic checks in the
   background while the server process runs, so the agent works
   between chat turns without an omnichannel gateway.

Heavier candidates (tree-sitter AST editing, prompt-injection taint
tracking, isolated subagent spawner, multi-file checkpoints) wait
behind usage evidence from `session-search` and `mcp-events`.

What is not there yet:

- **No docs site.** The old docs site was removed; the old site URL is
  404. The docs live in `docs/` in the repo. A plain landing page is
  live at `landing/index.html`, linked from the README.
- **CHANGELOG.md now covers through 4.19.14.** The full `[3.0.2]`
  entry was written 29 Nov 2026 (rebrand, license change, Rust scaffold and
  CLI, plugin surface, Hermes hook, integrations removal, distribution
  plus MCP build). The `[3.1.0]` entry covers the 32-tool MCP, the
  `/cfo` split, the 37/24 curated lists, the review wiring, the
  end-to-end example, and the landing page. The `[4.4.0]` entry covers the automatic deploy and the self-generated token. The `[3.0.0]` entry is still the thin one from
  23 Nov 2026.

## Known weaknesses

An honest audit of where the system stands, and what holds it back:

- **Reactive, partly closed.** The `schedule` tool runs periodic
  jobs between turns while the server process runs. There is still
  no file watcher, and nothing runs while the server is stopped.
- **Code intelligence is text-based.** `lsp` is grep over the code,
  not a language server. `grep` is literal substring only. `edit`
  needs an exact text match, so an indentation difference fails the
  edit and burns a turn. Regex search comes first; tree-sitter AST
  editing waits behind evidence that edit failures stay high.
- **No automatic verification after a write.** `write`, `edit`, and
  `patch` do not run the project compiler or linter. A chatbot with
  no external control loop forgets to check, and errors pile up
  silently. Post-write diagnostics closes this.
- **Subagent is a static resolver.** It reads an agent's SOUL and
  memory into the main context; it does not run an isolated worker.
  An isolated spawner waits behind evidence that context runs out
  before tasks finish.
- **Skills were read-only.** Closed by `skill-create` and
  `skill-patch`: the agent can now save and fix a skill after
  solving a hard problem, with frontmatter validation.
- **Two background process systems.** `shell` with async plus
  `task-status`, and `start-job` plus `get-job-output`, overlap, and
  neither can wait for a readiness pattern or an open port. A unified
  runner with deterministic wait conditions is the fix, after the
  four pillars.
- **Output shaping is blunt.** `read` and `shell` truncate by hard
  character and line limits, which can cut the one error line that
  matters. Structure-aware truncation (symbol outline, error summary
  plus tail) is the fix.
- **No concurrency guard.** Parallel workers and background jobs can
  write the same file with no advisory lock. Locking arrives with the
  isolated spawner, not before.
- **Web-to-shell surface.** Reading an untrusted page and then running
  shell is an indirect prompt injection path. Taint tracking waits
  behind evidence of that pattern in real use; policy and approvals
  cover it for now.
- **Firefox navigation timeout.** `browser-open` on Firefox can report
  a 30 second timeout after the page already loaded. Known defect,
  fix pending.

## Later

- **Skills curation, long term.** Bring the full set down to essential
  only, after everything is tidy. The scaffold ships no curated set;
  the library is the work.
- **Open items.** The full list of everything not done yet, in one
  place: `docs/open-items.md`.

## Not planned

- **No hosted cloud service.** Forge Anything is local, inspectable
  files and a local binary. There is no plan to turn it into a managed
  SaaS.
- **No autonomous execution without approval.** Human command is a core
  principle. Public, financial, irreversible, or production-sensitive
  actions keep a human gate.
- **No model training or fine-tuning.** This layer routes and governs
  work; it does not train models.
- **No license change.** The project is GPL-3.0-or-later and stays that
  way.

## How to follow along

Read the README and the `docs/` directory in the repo. Watch the issues
and releases on GitHub for what is landing. Open an issue for a concrete
bug or a scoped proposal, and send a pull request against `main`. A clear,
well-scoped issue is the fastest way to get a change reviewed.
