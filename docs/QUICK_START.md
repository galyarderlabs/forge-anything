# Quick Start

Get Forge Anything running in a project, then put the MCP on the
internet and connect a chatbot to it — the whole process, step by
step. Phases 1-4 run on your own machine and need nothing else.
Phases 5-6 put the MCP on the internet and need a Cloudflare
account and a domain.

## Prerequisites

- A project where you want to deploy the operating structure, such as `~/projects/my-startup`
- Node.js 20+ for the skills install (`npx skills add`)
- Git installed
- Rust 1.85+ only if you build the Forge Anything CLI ( `forge-anything` ) from source; the prebuilt install below needs no Rust toolchain
- For phases 5-6 only: `cloudflared` installed ([download](https://developers.cloudflare.com/cloudflare-one/connections/connect/downloads/)), a Cloudflare account, and the domain on it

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
things inside: `my-project`, `my-project-b`, `lean-dev-shop`.

```bash
# 1. the installed version
forge-anything --version
# prints: Forge Anything v4.6.0

# 2. scaffold a throwaway project
mkdir -p ~/forge-local-test/my-project
cd ~/forge-local-test/my-project
forge-anything scaffold
ls skills/using-forge-anything/SKILL.md agents/forge-ceo/SOUL.md commands/plan.md

# 3. a minimal company package (this is the spec's example name, not a real company)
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

# 4. import it with the CLI
forge-anything company import --from ~/forge-local-test/lean-dev-shop ~/forge-local-test/my-project
# prints: Imported Lean Dev Shop (lean-dev-shop) into /home/you/forge-local-test/my-project/company/lean-dev-shop: 1 agents, 0 teams, 0 projects, 0 tasks, 1 skills.

# 5. read it back with the CLI
forge-anything company list ~/forge-local-test/my-project
forge-anything company read lean-dev-shop ~/forge-local-test/my-project
# lists the company, then prints its COMPANY.md body and manifest lines.
```

## Phase 4: Serve the MCP over HTTP and check it

The MCP is served over HTTP, always behind a bearer token. Check it
locally first, in two terminals. Paths in the calls below are
relative to the folder the server runs from.

```bash
# terminal 1: start the server from the test folder, and keep this terminal open
cd ~/forge-local-test
forge-anything mcp --http --port 8931
# prints the bearer token once (saved in ~/.config/forge-anything/mcp-token),
# then: listening on http://127.0.0.1:8931/mcp (bearer token required)
```

```bash
# terminal 2: read the token the server saved
TOKEN=$(cat ~/.config/forge-anything/mcp-token)

# the server is up (no token needed for this one)
curl -s http://127.0.0.1:8931/health
# prints: {"status":"ok","server":"forge-anything","version":"4.6.0","transport":"http"}

# the server answers over HTTP: 35 tools
curl -s http://127.0.0.1:8931/mcp -H "Authorization: Bearer $TOKEN" -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' | grep -o '"name":"[^"]*"' | wc -l
# prints: 35

# import the company through the MCP, into a second project
mkdir -p ~/forge-local-test/my-project-b
curl -s http://127.0.0.1:8931/mcp -H "Authorization: Bearer $TOKEN" -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"company_import","arguments":{"from":"lean-dev-shop","dir":"my-project-b"}}}'
# prints the same one-line summary as the CLI import.

# read it back through the MCP
curl -s http://127.0.0.1:8931/mcp -H "Authorization: Bearer $TOKEN" -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"list_companies","arguments":{"dir":"my-project-b"}}}'
curl -s http://127.0.0.1:8931/mcp -H "Authorization: Bearer $TOKEN" -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"read_company","arguments":{"slug":"lean-dev-shop","dir":"my-project-b"}}}'
# the list names the company; the read carries its COMPANY.md body and manifest lines.

# back in terminal 1, Ctrl-C stops the server.
```

## Phase 5: Put it on the internet

`forge-anything deploy` puts the MCP on the internet through your
own Cloudflare account: it logs in once (your browser opens),
creates the tunnel, sets the DNS record for your domain, generates
the bearer token, and installs the MCP server and the tunnel as
services that keep running after the terminal closes.

```bash
# see the plan first, without creating anything
forge-anything deploy --domain mcp.example.com --dry-run
# prints the whole plan: login, tunnel, DNS, token, services, verify

# run it (the first run opens your browser once for the Cloudflare login)
forge-anything deploy --domain mcp.example.com
# prints:
# MCP is live at https://mcp.example.com/mcp
# bearer token (printed once, saved in ~/.config/forge-anything/deploy-forge-anything-mcp.json):
# <64 hex characters>
# save the token. anyone with it can call the MCP, and the MCP can
# read and write files and run shell commands, so do not publish the URL.

# check the public URL answers over HTTPS: 35 tools
# (use the token deploy printed, not the local mcp-token from phase 4)
curl -s https://mcp.example.com/mcp -H "Authorization: Bearer <your-token>" -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' | grep -o '"name":"[^"]*"' | wc -l
# prints: 35
```

Full details, including how to stop the services and rotate the
bearer token, are in [docs/DEPLOY.md](DEPLOY.md).

## Phase 6: Connect a chatbot

Point the chatbot at the public URL from phase 5. Browser-based
chatbots (Gemini, Claude, ChatGPT) cannot send a bearer token
directly: they need OAuth, and the same server carries a minimal
OAuth 2.1 shim, so the chatbot walks the flow itself and opens the
Forge authorize page. The page asks for a secret: paste the bearer
token from phase 5. Only the operator, who holds the token, can
approve a client.

- **Gemini app (gemini.google.com):** Settings, then Connected
  Apps, then under Custom apps select Add a custom app and enter
  the MCP server URL. If it asks for a client ID and secret, leave
  them blank. Select Next, then approve it on the authorize page.
  In a chat, type `@` and select the custom app.
- **Claude (claude.ai):** Customize, then Connectors, click Add
  custom connector, enter a name and the MCP server URL, then
  Continue. Under Authentication choose Sign in now; under OAuth
  client choose Register automatically. Click Add, then Connect,
  then approve it on the authorize page. In a chat, click `+`,
  then Connectors, and turn the connector on for that conversation.
- **ChatGPT (chatgpt.com):** Settings, then Connectors, then
  Advanced, and turn on Developer mode. Back in Settings, then
  Connectors, click Create, enter a name and the MCP server URL,
  set Authentication to OAuth, tick the box that says you trust the
  connector, and click Create. Approve it on the authorize page.
  In a chat, type `@` and select the connector.

Terminal chatbots (Gemini CLI, Claude Code, Codex) run on your
machine, so they can use the deployed URL with the bearer token as
a header:

```bash
# Gemini CLI
gemini mcp add --transport http forge https://mcp.example.com/mcp \
  --header "Authorization: Bearer <your-token>"

# Claude Code (first use opens the OAuth sign-in in your browser;
# --header skips it and uses the token directly)
claude mcp add --transport http forge https://mcp.example.com/mcp \
  --header "Authorization: Bearer <your-token>"

# Codex
codex mcp add forge --url https://mcp.example.com/mcp
codex mcp login forge
```

Check it works. In a fresh chat, ask the chatbot:

> what Forge skills do you have?

A connected chatbot answers by calling `list_skills` and names the
skills (for example `using-forge-anything`). If it says it has none,
or that it cannot reach any tools, the connection did not finish.
Full per-chatbot steps and the failure cases are in
[docs/CHATBOT.md](CHATBOT.md). The same checks run automated in the
repo: from a checkout, `cargo test --test mcp` must pass with
0 failures.

## How the pieces connect

1. **Forge Anything** provides the agents, skills, commands, and workflow.
2. **The `forge-anything` CLI** scaffolds the project structure (`forge-anything scaffold`), imports company packages ([`forge-anything company import`](company-import.md)), and serves the MCP server over HTTP (`forge-anything mcp --http`, always behind a bearer token). `forge-anything deploy` puts that same server on the internet through your own Cloudflare account. The MCP server reads the skills and agents from a Forge Anything source checkout when one is found, otherwise from the copy built into the binary, so it works from any working directory; `--source <dir>` (or the `FORGE_SOURCE` environment variable) only points it at a different checkout. The full MCP reference, with all 35 tools and step-by-step install, is in [docs/MCP.md](MCP.md).
3. **Your harness plugin** loads the skills, commands, and MCP server into the agent you already use.

Work follows the flow in [docs/how-it-works.md](how-it-works.md): Ideas, Goal, Ship, Earn, Give back, with plan, build, verify as the inner loop. See [WORKFLOW.md](../WORKFLOW.md) for the phases in full, and [docs/commands.md](commands.md) for what each command does, with examples.

## Troubleshooting

### Commands not found

Ensure `~/.local/bin` (or `~/.cargo/bin` if you built from source) is in your PATH. Restart your shell after setup.

### No agents detected

Run `forge-anything scaffold` inside the project directory, then install your harness's native plugin (see [docs/INTEGRATION.md](INTEGRATION.md)).

### MCP reports no source checkout

`forge-anything mcp` no longer needs a checkout: it uses the copy built into the binary. The `no Forge Anything source found` warning now appears only when that copy cannot be extracted (for example no writable home directory), or when an explicit `--source` or `FORGE_SOURCE` points at a directory that is not a checkout. A checkout contains `skills/using-forge-anything/SKILL.md` and `agents/forge-ceo/SOUL.md`; get one with `git clone https://github.com/galyarderlabs/forge-anything.git`.
