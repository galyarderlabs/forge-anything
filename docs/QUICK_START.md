# Quick Start

Get Forge Anything running in a project.

## Prerequisites

- A project where you want to deploy the operating structure, such as `~/projects/my-startup`
- Node.js 20+ for the skills install (`npx skills add`)
- Git installed
- Rust 1.85+ only if you build the Forge Anything CLI ( `forge-anything` ) from source; the prebuilt install below needs no Rust toolchain

## Phase 1: Install the CLI

Install the prebuilt `forge-anything` CLI binary (Linux, macOS, Windows), no Rust
toolchain needed:

```bash
curl -fsSL https://raw.githubusercontent.com/galyarderlabs/forge-anything/main/install.sh | sh
```

Or install a specific version:

```bash
curl -fsSL https://raw.githubusercontent.com/galyarderlabs/forge-anything/main/install.sh | sh -s -- --version 4.6.0
```

The script downloads the binary for your platform from the latest GitHub
Release, verifies its SHA256 checksum, and installs it to `~/.local/bin`.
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

## Phase 2: Deploy the Framework into a project

Create the project operating structure, then install the framework into the tool you use. `forge-anything scaffold` carries the skills and agents inside the binary, so no clone is needed; run it from inside the project:

```bash
cd ~/projects/my-startup

# Create department/report/planning structure
forge-anything scaffold
```

To scaffold from a different checkout than the one the binary carries (for example your own edited copy), clone the repo once and pass `--source ~/forge-anything`.

Install Forge Anything into your harness through its own plugin manager, not through the CLI. See [docs/INTEGRATION.md](INTEGRATION.md) for the per-harness install commands.

## Phase 3: Verify it works locally

Run every piece on your own machine before trusting it. All of this runs
locally; nothing here touches the internet or your Cloudflare account.
Everything below lives under `~/forge-local-test` — one folder, three
things inside it (`my-project`, `my-project-b`, `lean-dev-shop`). Delete
that one folder when you are done.

```bash
# 1. the CLI answers
forge-anything --version
# prints: Forge Anything v4.6.0 (or newer)

# 2. scaffold a throwaway project and check the structure lands
mkdir -p ~/forge-local-test/my-project && cd ~/forge-local-test/my-project
forge-anything scaffold
ls skills/using-forge-anything/SKILL.md agents/forge-ceo/SOUL.md commands/plan.md

# 3. the MCP server answers over stdio: tools/list shows 35 tools
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"check","version":"0"}}}' \
  '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' \
  | forge-anything mcp | grep '"id":2' | grep -o '"name":"[^"]*"' | wc -l
# prints: 35
```

Make a minimal company package to import (1 agent, 1 skill), then import
it both ways: once with the CLI, once with the MCP tool. Both run the
same validation and copy, and both print the same summary line.

```bash
# 4. the test package
mkdir -p ~/forge-local-test/lean-dev-shop/agents/ceo ~/forge-local-test/lean-dev-shop/skills/code-review
cat > ~/forge-local-test/lean-dev-shop/COMPANY.md <<'EOF'
---
name: Lean Dev Shop
description: Small engineering-focused AI company
slug: lean-dev-shop
schema: agentcompanies/v1
---

Lean Dev Shop builds software.
EOF
cat > ~/forge-local-test/lean-dev-shop/agents/ceo/AGENTS.md <<'EOF'
---
name: CEO
title: Chief Executive Officer
reportsTo: null
skills:
  - forge
---

You are the CEO.
EOF
cat > ~/forge-local-test/lean-dev-shop/skills/code-review/SKILL.md <<'EOF'
---
name: code-review
description: Thorough code review skill
---

Review code changes.
EOF

# 5. import it with the CLI
forge-anything company import --from ~/forge-local-test/lean-dev-shop ~/forge-local-test/my-project
# prints: Imported Lean Dev Shop (lean-dev-shop) into .../my-project/company/lean-dev-shop: 1 agents, 0 teams, 0 projects, 0 tasks, 1 skills.
ls ~/forge-local-test/my-project/company/lean-dev-shop/COMPANY.md ~/forge-local-test/my-project/company/lean-dev-shop/agents/ceo/AGENTS.md

# 6. import it with the MCP tool, into a second project
mkdir -p ~/forge-local-test/my-project-b && cd ~/forge-local-test/my-project-b
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"check","version":"0"}}}' \
  '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"company_import","arguments":{"from":"../lean-dev-shop","dir":"."}}}' \
  | forge-anything mcp
# the id 2 reply carries: Imported Lean Dev Shop (lean-dev-shop) into .../my-project-b/company/lean-dev-shop: 1 agents, 0 teams, 0 projects, 0 tasks, 1 skills.
ls company/lean-dev-shop/COMPANY.md

# 7. list and read the imported company, both ways
cd ~/forge-local-test/my-project
forge-anything company list ~/forge-local-test/my-project
# prints: Companies imported in .../my-project:
#          Lean Dev Shop (lean-dev-shop): Small engineering-focused AI company. 1 agents, 0 teams, 0 projects, 0 tasks, 1 skills.
forge-anything company read lean-dev-shop ~/forge-local-test/my-project
# prints the full COMPANY.md body, then:
# Manifests:
# agents/ceo/AGENTS.md (agent): CEO
# skills/code-review/SKILL.md (skill): code-review - Thorough code review skill
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"check","version":"0"}}}' \
  '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"list_companies","arguments":{"dir":"."}}}' \
  '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"read_company","arguments":{"slug":"lean-dev-shop","dir":"."}}}' \
  | forge-anything mcp
# the id 2 reply lists the company; the id 3 reply carries its COMPANY.md body and manifest lines.

# 8. the deploy plan, without touching anything (no Cloudflare account needed)
forge-anything deploy --domain mcp.example.com --dry-run
# prints the whole plan: login, tunnel, DNS, token, services, verify
```

For the live deploy and the chatbot connection, see
[docs/DEPLOY.md](DEPLOY.md) and [docs/CHATBOT.md](CHATBOT.md). The same
checks run automated in the repo: from a checkout, `cargo test --test mcp`
must pass with 0 failures.

## How the pieces connect

1. **Forge Anything** provides the agents, skills, commands, and workflow.
2. **The `forge-anything` CLI** scaffolds the project structure (`forge-anything scaffold`), imports company packages ([`forge-anything company import`](company-import.md)), and serves the MCP server (`forge-anything mcp`). The MCP server reads the skills and agents from a Forge Anything source checkout when one is found, otherwise from the copy built into the binary, so it works from any working directory; `--source <dir>` (or the `FORGE_SOURCE` environment variable) only points it at a different checkout. The full MCP reference, with all 35 tools and step-by-step install, is in [docs/MCP.md](MCP.md).
3. **Your harness plugin** loads the skills, commands, and MCP server into the agent you already use.

Work follows the flow in [docs/how-it-works.md](how-it-works.md): Ideas, Goal, Ship, Earn, Give back, with plan, build, verify as the inner loop. See [WORKFLOW.md](../WORKFLOW.md) for the phases in full, and [docs/commands.md](commands.md) for what each command does, with examples.

## Troubleshooting

### Commands not found

Ensure `~/.local/bin` (or `~/.cargo/bin` if you built from source) is in your PATH. Restart your shell after setup.

### No agents detected

Run `forge-anything scaffold` inside the project directory, then install your harness's native plugin (see [docs/INTEGRATION.md](INTEGRATION.md)).

### MCP reports no source checkout

`forge-anything mcp` no longer needs a checkout: it uses the copy built into the binary. The `no Forge Anything source found` warning now appears only when that copy cannot be extracted (for example no writable home directory), or when an explicit `--source` or `FORGE_SOURCE` points at a directory that is not a checkout. A checkout contains `skills/using-forge-anything/SKILL.md` and `agents/forge-ceo/SOUL.md`; get one with `git clone https://github.com/galyarderlabs/forge-anything.git`.
