# Forge Anything - Product Requirements

**Status**: Current
**Version**: 4.20.7
**Scope**: Forge Anything as a whole system for AI agents, for work and for life.

## What it is

Forge Anything is one system that gives an AI agent the rules and the workflow to do work the right way, so the work is planned, built, checked against evidence, and shipped. The loop is Goal to Ship and it ends at distribution.

The system has four parts that fit together:

- **Skills**: the rules the agents follow, kept in `.agents/skills/` and read by the MCP in layers (project, user, binary).
- **Agents**: the agents that do the work, with coordinators and department leads.
- **Commands**: shortcuts for common workflows.
- **The `forge-anything` CLI and the MCP server**: the CLI scaffolds a project and serves the MCP server, which is how a chatbot or an agent gets the tools plus the workflow.

Everything installs through the harness plugin, with no manual setup. The supported harnesses are Claude Code, OMP/Pi, Codex, Cursor, Antigravity, OpenCode, Copilot CLI, and Hermes. See `docs/INTEGRATION.md`.

## Problem

Most AI-agent setups stop at chat or code generation. An agent can help with a task, but the work around it stays loose. There is no durable scope for what was asked, no plan before the work starts, no review gate before a result is called done, and no audit trail after the fact. A person running several agents ends up as the only integration point: they re-explain context, judge quality by feel, and lose the reasoning behind decisions once the session ends.

The missing piece is not another coding agent or a prompt pack. It is the operating layer around the work: a way to receive intent, make a plan, execute through tools, verify the result, and hand control back with evidence. Forge Anything packages that layer so the same workflow applies whether the work is engineering, growth, finance, legal, security, or documentation, and whether it is work or life.

## Who it is for

- **Solo founders and small technical teams** running AI agents across more than one function, who need the work to be structured and reviewable.
- **Operators already using an agentic coding tool** (Claude Code, Cursor, Codex, OpenCode, Antigravity, Hermes, or a similar harness) who want reusable operating rules instead of one-off prompts.
- **Maintainers and contributors** who add skills, agents, and commands and need a clear contract for what a good addition looks like.

## Goals

- Give every piece of work a goal, a plan, and a verification contract instead of a direct "just do the task" instruction.
- Keep the operating logic host-agnostic, so the same agents, skills, and commands work across the supported harnesses from one canonical source.
- Make completion claims evidence-backed: tests, diffs, logs, citations, or reports, not confidence.
- Leave durable artifacts behind, so knowledge and decisions survive the session.
- Keep human command central: agents expand what the operator can do without removing judgment or approval.
- Keep the system inspectable and local: a set of files a user can read, copy, and modify.
- End every loop at distribution: shipped work, not just finished work.

## Non-goals

- Not a kanban board, project tracker, or general PM tool.
- Not another coding agent; coding is one surface among many.
- Not a hosted or managed service; the system runs locally.
- Not a model provider, training pipeline, or fine-tuning system.
- Not a way to remove human approval from public, financial, irreversible, or production-sensitive actions.

## Requirements

### Workflow

- **R1 - Goal to Ship loop.** A piece of work should follow goal, plan, build, verify, ship, ending in distribution. `[implemented]` - described in `README.md`, `AGENTS.md`, and `WORKFLOW.md`.
- **R2 - No workflow modes.** There is one flow, Ideas to Give Back; no mode overrides the planning, test, or verification gates. `[decided 28 Nov 2026]` - the Operational Modes table was removed from `WORKFLOW.md` and the `/incident` and `/experiment` commands deleted.
- **R3 - Verification ladder.** Cheaper proof (logic, interface, system) should be used before human review gates, and completion claims should cite evidence. `[implemented]` - `WORKFLOW.md`.
- **R4 - Traceability of work.** Work should map to a scoped issue, brief, plan, or decision. `[implemented]` - stated as a foundation protocol in `WORKFLOW.md`.

### Skills, agents, and commands

- **R5 - Reusable skills with a stable contract.** Skills should have a discoverable entry point and manifest entry. `[implemented]` - `.agents/skills/*/SKILL.md` and the skills manifest.
- **R6 - Skill quality review.** New or changed skills should be reviewable against a quality bar before merge. `[implemented]` - `scripts/review-new-skills.sh` was repaired 29 Nov 2026 (the old Tessl + dead `engineering/` auditor paths could never pass) and wired into `smoke-test.yml`, running `--all`: the repo structure test, a Forge Mark check per skill, and Tessl scoring only when Tessl is installed. 186 skills (count verified 26 Dec 2026).
- **R7 - Slash commands for common workflows.** Common workflows should have commands (`/tdd`, `/review`, `/release`, and others). `[implemented]` - `.agents/commands/`.
- **R8 - Specialty agents with clear roles.** Specialist agents should be documented with role and scope. `[implemented]` - `.agents/agents/`.
- **R9 - Curation to essential only.** The library is long-term curation work to bring down to essential only; the scaffold ships no curated set since 4.10.0 (it ships only the project structure, and skills, agents, and commands live in `.agents/`). `[in progress]` - see `AGENTS.md` and `ROADMAP.md`. The standard was the Essential Skill Registry (Galih's v20 research); its docs were removed once curation finished.

### Installation and distribution

- **R10 - Plugin-only install.** Users install through their harness plugin manager, with no manual setup and no scripts. `[implemented]` - `docs/INTEGRATION.md`.
- **R11 - Skills-only install.** Users who only want the skills should be able to install them without a harness plugin. `[implemented]` - `npx skills add galyarderlabs/forge-anything`.
- **R12 - Prebuilt CLI install.** Users should be able to install the prebuilt `forge-anything` CLI binary without a Rust toolchain. `[implemented]` - v3.1.0 ships prebuilt binaries for 5 targets (Linux x86_64 + aarch64, macOS x86_64 + aarch64, Windows x86_64) with SHA256SUMS; the curl path is verified by a pinned install and the onboard smoke test from the release. Source build (`cargo install --path crates/forge`) still works.
- **R13 - Per-project scaffold.** A user should be able to scaffold an operating structure into a project. `[implemented]` - `forge-anything scaffold <your-project-dir>` (Rust, `crates/forge-scaffold`).
- **R14 - MCP distribution.** The MCP server should expose the skills, commands, and scaffold over stdio, local only by default, with HTTP transport and deploy for networked use. `[implemented]` - `forge-anything mcp`, 71 tools: the Forge 7 (`list_skills`, `read_skill`, `read_command`, `scaffold`, `company_import`, `list_companies`, `read_company`), the OpenCode set of 24 (file, shell, web, workflow tools), plus `lsp`, `plan`, `execute`, `task-status`, `start-job`, `get-job-output`, `list-jobs`, `stop-job`, `memory-search`, `memory`, `memory-snapshot`, `memory-reflect`, `binary-overview`, `list-strings`, `analyze-javascript-application`, `issue`, `skills-search`, `browser-open`, `browser-click`, `browser-type`, `browser-read`, `browser-screenshot`, `browser-close`, `security`, `artcraft-open`, `artcraft-call`, `artcraft-list`, `computer-call`, `computer-list`, `video-render`, `blender`, `mobbin`, `colab`, `notify`, `clipboard`, `desktop-screenshot`, `packages`, `skill-create`, `skill-patch`, and `schedule`. The stdio server opens no socket; web tools run through the local shell and curl on the operator's own network. `forge-anything mcp --http` serves the same tools over HTTP behind a bearer token (with a minimal OAuth 2.1 shim for browser-based clients), and `forge-anything deploy --domain mcp.<your-domain>` puts it on the internet through the user's own Cloudflare account (HTTP transport and deploy in 4.2.0, the OAuth shim in 4.3.0, fully automatic deploy in 4.4.0, company import tool in 4.5.0, company list/read tools in 4.6.0). Agents are not exposed as a tool (the `read_agent` tool was removed on Galih's order, 26 Nov 2026); they reach the MCP through the scaffold output.
- **R15 - A single version authority.** The package metadata, the changelog, git tags, and GitHub releases should agree on one version. `[implemented]` - one version across `package.json`, the forge crate, and the plugin manifests (4.20.7 at this writing); `CHANGELOG.md` carries the entry for that version, and the matching git tag and GitHub release ship the binaries with notes from the changelog entry.

### Verification and release

- **R16 - Automated integrity check.** There should be a repeatable check for runtime integrity and manifest parity. `[implemented]` - `scripts/smoke.sh` and `forge-anything smoke`.
- **R17 - Continuous integration on pull requests.** The integrity check and the Rust tests should run on every PR. `[implemented]` - `.github/workflows/smoke-test.yml`, `rust.yml`, and `repo-hygiene.yml`.
- **R18 - Cross-platform paths.** Tracked filenames should be valid on Windows. `[implemented]` - `scripts/check-windows-paths.py`, enforced by the repo-hygiene workflow.

### Contribution and governance

- **R19 - Contribution guidance.** There should be a documented path for adding a skill, agent, or command and for what proof a PR needs. `[implemented]` - `CONTRIBUTING.md`.
- **R20 - A published roadmap and PRD.** The project should state where it is going and why, in the repo. `[implemented]` - this document and `ROADMAP.md`.
- **R21 - Consistent public terminology.** Metadata and manifest copy should follow the same terminology rules as the rest of the repository. `[implemented]` - the 3.0.x rebrand aligned the manifests, the changelog, and the docs on the current direction.

### Company packages

- **R22 - Company import.** A user should be able to import an agent-company package into a project, copying it self-contained into `company/<slug>/` with validation of the package format before copying. `[implemented]` - `forge-anything company import --from <path-to-company-package> [<target-project-dir>]` (Rust, `crates/forge`), see `docs/company-import.md`.

## Success signals

- A new user can install the system and scaffold a project by following the README without needing to ask how.
- A piece of work produces a reviewable artifact with evidence, not just a chat reply.
- The version shown by the package, the changelog, and the latest release agree.
- A pull request that breaks the canonical runtime or manifest parity fails CI before review.
- A contributor can add a skill by reading one guide and getting it merged.
- The same operating logic works across the supported harnesses without hand-maintaining parallel copies.
- The flow closes at give back: shipped and earned-from work, not work that only looks done, and the next cycle starts at Ideas.

## Decisions

Decided 29 Nov 2026; the four open questions are closed.

- **The audit-grade smoke test stays the required CI gate.** No lighter PR check, no full-audit-only-on-release split. `scripts/smoke.sh` runs on every push and PR through `smoke-test.yml`.
- **Bot PRs get no auto-merge.** They pass the same CI gates as any PR and need human review. Useful changes land, noise does not pile up, and no bot merges on its own.
- **The first worked end-to-end example stays in Engineering, one full cycle.** Issue #205: one mission from Ideas through Goal, Ship, Earn, and Give back, in `docs/end-to-end-example.md`. No wider scope until that one is proven.
- **The MCP stays local-only.** No port, no auth server. The server opens no socket; the network tools (`webfetch`, `websearch`, image/video generation) run through the local shell and curl on the operator's own network. Growing toward the full coding-agent tool set happens inside that boundary, never by adding a hosted endpoint.

  Superseded 1 Dec 2026 (Galih's order): HTTP transport plus deploy shipped in 4.2.0, the OAuth shim in 4.3.0, fully automatic deploy in 4.4.0. The MCP is local-only by default; the operator opts into the network by deploying it. The stdio server still opens no socket.
