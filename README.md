<div align="center">

![Forge Anything](docs/assets/social-preview.png)

Forge anything with AI agents.

[![HOL Guard](https://hol.org/api/registry/badges/plugin?slug=galyarder-labs%2Fforge-anything&metric=release&format=svg)](https://hol.org/registry/plugins/galyarder-labs%2Fforge-anything?utm_source=hol_marketplace&utm_medium=plugins_badge&utm_campaign=plugins&utm_content=galyarder-labs%2Fforge-anything&ref=plugin-author-7a0c9089)

[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg)](LICENSE)
[![GitHub stars](https://img.shields.io/github/stars/galyarderlabs/forge-anything.svg)](https://github.com/galyarderlabs/forge-anything)
[![Smoke test](https://github.com/galyarderlabs/forge-anything/actions/workflows/smoke-test.yml/badge.svg)](https://github.com/galyarderlabs/forge-anything/actions/workflows/smoke-test.yml)
[![Rust](https://github.com/galyarderlabs/forge-anything/actions/workflows/rust.yml/badge.svg)](https://github.com/galyarderlabs/forge-anything/actions/workflows/rust.yml)
[![Repo hygiene](https://github.com/galyarderlabs/forge-anything/actions/workflows/repo-hygiene.yml/badge.svg)](https://github.com/galyarderlabs/forge-anything/actions/workflows/repo-hygiene.yml)
[![Latest release](https://img.shields.io/github/v/release/galyarderlabs/forge-anything.svg)](https://github.com/galyarderlabs/forge-anything/releases/latest)
![Node.js 20+](https://img.shields.io/badge/Node.js-20%2B-green.svg)
![Python 3.11+](https://img.shields.io/badge/Python-3.11%2B-blue.svg)
![Rust 1.85+](https://img.shields.io/badge/Rust-1.85%2B-orange.svg)
[![MCP](https://img.shields.io/badge/MCP-2025--06--18-blue.svg)](docs/INTEGRATION.md)
[![Sponsor](https://img.shields.io/badge/sponsor-support-ff69b4?logo=githubsponsors)](https://github.com/sponsors/galyarderlabs)

Using an AI agent shouldn't be just generating code, and the agent shouldn't be confused. Forge Anything is the whole system around the agent: skills that say how each job is done, agents that do the work with judgment, commands that start it, a scaffold to start clean, a CLI that builds and checks, and an MCP server with the essential tools for an agentic company, or a personal assistant, that carries all of it to any harness, or even a regular chatbot. It is not a kanban board, a prompt pack, or another AI agent. This is the right way to work: rules and a workflow, simple as that, in your company, and in your life.

</div>

## Why Forge Anything

Left to itself, an AI agent takes the shortest path and stops at a draft. It has no rules for what comes after the first output, no clean place to start, no way to reach the tools and people it needs, and no way to turn work into income. It gets confused about what to do next, and the work ends at a draft, not at something shipped, sold, and given back.

Forge Anything is the whole system, not one piece: skills that say how each job is done, agents that do the work with judgment, and commands that start it. The rules and the workflow hold them together. The scaffold starts clean, the CLI builds, serves, and checks, the MCP carries it to any agent or chatbot, and the plugins put it in the harness the agent already uses. One system, from ideas to shipped work, earned from and given back, in the company and in life. It is the standard underneath the rest: the same foundation serves a company operation, a personal setup, or a plain chatbot that becomes agentic the moment it connects.

It covers the whole company and life, not just code: product, growth, security, infrastructure, legal and finance, and knowledge, alongside engineering. The pieces fit together and give back closes the cycle, so the work ships instead of sitting as a draft.

## How it works

> intention > goal > shipped > earned > hopeback

One flow, five stages, executing that chain:

1. **Ideas**: an intention worth keeping enters, with the story of why it matters. It becomes something worth doing: a product, a service, a piece of content, a system for your own life.
2. **Goal**: the ambition made checkable. Say what you want, in plain words, and what done looks like; the work gets a plan, with the rules and the workflow that fit it. A goal that serves no dream is just a task.
3. **Ship**: the cold middle. The agent plans it, builds it, checks every claim against evidence, and puts it in front of people, with proof of what was intended, done, and verified. Distribution is where the build loop ends, not a draft in a folder.
4. **Earn**: price it, sell it, collect it, reconcile it. Work that cannot earn is a hobby; income is a stage with real numbers, not a metaphor.
5. **Give back**: return what you earned, in whatever form fits (skills, content, tools, time, money), so the next person has hope to start and the next cycle starts at Ideas. Hope is the output, not a slogan.

The same flow runs a company operation and a personal life. Engineering is one department of seventeen, not the whole point.

Three pieces do the work:

- **Skills**: how each job is done. One skill per job, a workflow with steps and exit criteria, grouped by department, from engineering and product to finance, legal, and life.
- **Agents**: who does it. One agent per recurring job, a role with a judgment standard, a memory of what was decided, and the skills it reads to do the work.
- **Commands**: when it starts. One line that dispatches agents or a skill, like `/ship` for a release, so the operator starts the work instead of explaining it.

Three pieces deliver it to the agent:

- **Scaffold**: `forge-anything scaffold ~/projects/my-startup` drops a tidy repo into that folder (no argument means the current directory), with the docs structure, the departments, and the empty `.agents/` layout for the project's own skills, agents, and commands. Start clean, not from a blank page.
- **CLI**: `forge-anything` is the command line tool. It scaffolds a project, imports company packages ([docs/company-import.md](docs/company-import.md)), serves the MCP, smoke-tests the repo, and upgrades itself (`forge-anything upgrade`, plus the harness plugins with `forge-anything upgrade --plugins`).
- **MCP**: `forge-anything mcp` is the MCP server. It gives any agent, or even a regular chatbot, the tools to do the work plus the workflow. Install the MCP, not the skills.

The tools it carries, the ones that matter most:

- **Forge**: `list_skills`, `read_skill`, `read_command`, `scaffold`, `company_import` — read the repo's own skills and commands, start a clean project, import a company package.
- **Files and shell**: `read`, `write`, `edit`, `patch`, `glob`, `grep`, `file-diff`, `shell` — read, change, find, and run things in the project. `patch` applies several exact edits at once, and nothing is written if any of them fails.
- **Work and agents**: `plan`, `execute`, `todo`, `subagent`, `question` — plan the work, run tool calls in order, track it, hand work to an agent, ask the operator when stuck.
- **Browser and desktop**: `browser-open` opens a visible window on a machine with a screen (headless only on servers), with a persistent profile so a login done once survives. `computer-call` drives the real desktop through cua-driver on macOS, Windows, and Linux. `desktop-screenshot`, `clipboard`, `notify`, and `packages` cover the rest of the machine.
- **Memory and safety**: `memory`, `memory-snapshot`, `session-search` keep curated memory and a searchable record of every tool call. `security` carries policy, approvals, and byte-exact undo.

The full tool list is in [docs/MCP.md](docs/MCP.md). To serve it on the internet, see [docs/DEPLOY.md](docs/DEPLOY.md).

The full workflow, with the goal-to-ship phases in detail, is in [WORKFLOW.md](WORKFLOW.md). The harness plugins are in [docs/INTEGRATION.md](docs/INTEGRATION.md).

## How it compares

Wondering how this stacks up against [Superpowers](https://github.com/obra/superpowers), [Agent Skills](https://github.com/addyosmani/agent-skills) by Addy Osmani, or [Matt Pocock's skills](https://github.com/mattpocock/skills)? See [docs/comparison.md](docs/comparison.md) for an honest, side-by-side look at how the four are shaped differently and when to reach for each.

## Rules

- Human-directed: public, financial, and production actions need a human's approval.
- Evidence before completion: no claim counts without proof you can check.
- Tests before fixes: nothing ships unverified.
- Ship it: distribution is where the build loop ends, not at a draft.

## Install

Get the `forge-anything` CLI as a prebuilt binary (Linux, macOS, Windows), no Rust
toolchain needed:

```sh
curl -fsSL https://raw.githubusercontent.com/galyarderlabs/forge-anything/main/install.sh | sh
```

On Windows (PowerShell):

```powershell
irm https://raw.githubusercontent.com/galyarderlabs/forge-anything/main/install.ps1 | iex
```

No clone is needed to use it: the binary carries the skills and agents
inside it, so `forge-anything scaffold` (into the current
directory) and `forge-anything mcp` work from any directory.

Or get just the skills, without the CLI:

```sh
npx skills add galyarderlabs/forge-anything
```

Native plugins cover Claude Code, OMP/Pi, Codex, Cursor, Antigravity, OpenCode, Copilot CLI, and Hermes; see [docs/INTEGRATION.md](docs/INTEGRATION.md).

### Hermes: paste this into your Hermes agent

Hermes' install-time security scan blocks the plain plugin install for this repository (false positives on skill text; see [docs/INTEGRATION.md](docs/INTEGRATION.md#hermes-agent)), and Forge Anything is deliberately not in the official Hermes plugin catalog. So copy this whole block and paste it into your own Hermes agent: it reads the docs, explains the block and the config changes, asks your confirmation, and only then installs. With the CLI installed, `forge-anything hermes-setup-prompt` prints the same text.

```text
Install Forge Anything into this Hermes agent. Read these first, in full, before changing anything:
- https://raw.githubusercontent.com/galyarderlabs/forge-anything/main/README.md
- https://raw.githubusercontent.com/galyarderlabs/forge-anything/main/docs/INTEGRATION.md (the Hermes Agent section)
- https://raw.githubusercontent.com/galyarderlabs/forge-anything/main/docs/scanner-false-positives.md

Why you are doing it this way instead of a plain plugin install: Hermes' install-time security scan returns a DANGEROUS verdict for the Forge Anything repository and blocks `hermes plugins install galyarderlabs/forge-anything`, and `--force` does not override it. The findings are false positives: pattern matches on skill text that legitimately discusses things like `authorized_keys`, `AGENTS.md` persistence, and shell pipelines, because the skills teach agents to work on real systems. Forge Anything is also deliberately not registered in the official Hermes plugin catalog, so there is no catalog entry to install from. That is why this setup goes through you, with my confirmation, instead of the plugin command alone.

What Forge Anything gives this Hermes agent: 185 skills registered with Hermes' native skill loader, 54 agents reachable through `/agent <slug> <goal>` (bare `/agent` lists them; each runs as a native subagent with its own soul and memory), every Forge command as a native slash command (`/forge-plan`, `/build-fix`, `/tdd`, `/forge-review`, `/ship`, `/ceo`, and the rest; plan and review are namespaced because Hermes owns those names), and two hooks: `pre_llm_call` injects the `using-forge-anything` bootstrap on the first turn, and `post_compaction` re-arms it after compaction. It does not include the Forge Anything MCP server; that is a separate binary and a separate decision, so ask me about it separately instead of adding it silently.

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

Step by step, including local install and other tools, is in [docs/QUICK_START.md](docs/QUICK_START.md).

## Documentation

- [Quick start](docs/QUICK_START.md): install and first run
- [CLI](docs/CLI.md): every subcommand, its flags, and what it does
- [MCP server](docs/MCP.md): the tools, install, and how to run it
- [Chatbot](docs/CHATBOT.md): connect any chatbot to the MCP, step by step
- [Deploy](docs/DEPLOY.md): put the MCP server on the internet through Cloudflare Tunnel
- [How it works](docs/how-it-works.md): the pieces and the flow, start to finish
- [Workflow](WORKFLOW.md): the five phases, in full
- [End-to-end example](docs/end-to-end-example.md): one mission run start to finish, goal to release
- [Comparison](docs/comparison.md): how it compares with Superpowers, Agent Skills, and Matt Pocock's skills
- [Integration](docs/INTEGRATION.md): the tools it plugs into
- [Departments](docs/departments/): the departments and what each owns
- [Agents](.agents/agents/): the personas that do the work
- [Skills](.agents/skills/): the full skill list
- [Commands](docs/commands.md): every command, when to use it, and what it returns
- [Roadmap](ROADMAP.md): what we are building next
- [Changelog](CHANGELOG.md): what changed
- [Landing page](landing/index.html): a plain page with what Forge Anything is and how to install it

## Contributing

Bug reports, ideas and pull requests are welcome. See
[CONTRIBUTING.md](CONTRIBUTING.md) for how to build, test and send changes,
and [CHANGELOG.md](CHANGELOG.md) for what changed. Everyone taking part
follows the [Code of Conduct](CODE_OF_CONDUCT.md); please report security
problems privately as described in [SECURITY.md](SECURITY.md).

## Support

Forge Anything is free and always will be. If it makes your agents work the right way, you can [sponsor Galyarder Labs on GitHub](https://github.com/sponsors/galyarderlabs). A star, a bug report or telling a friend helps just as much.

## Star History

[![Star History Chart](https://api.star-history.com/svg?repos=galyarderlabs/forge-anything&type=Date)](https://star-history.com/#galyarderlabs/forge-anything&Date)

## License

Forge Anything is free software: you can redistribute it and/or modify it under the terms of the [GNU General Public License](LICENSE) as published by the Free Software Foundation, either version 3 of the License, or (at your option) any later version. It is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the [GNU General Public License](LICENSE) for more details.
