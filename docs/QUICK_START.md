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
curl -fsSL https://raw.githubusercontent.com/galyarderlabs/forge-anything/main/install.sh | sh -s -- --version 3.0.2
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

## How the pieces connect

1. **Forge Anything** provides the agents, skills, commands, and workflow.
2. **The `forge-anything` CLI** scaffolds the project structure (`forge-anything scaffold`), imports company packages ([`forge-anything company import`](company-import.md)), and serves the MCP server (`forge-anything mcp`). The MCP server reads the skills and agents from a Forge Anything source checkout when one is found, otherwise from the copy built into the binary, so it works from any working directory; `--source <dir>` (or the `FORGE_SOURCE` environment variable) only points it at a different checkout. The full MCP reference, with all 32 tools and step-by-step install, is in [docs/MCP.md](MCP.md).
3. **Your harness plugin** loads the skills, commands, and MCP server into the agent you already use.

Work follows the flow in [docs/how-it-works.md](how-it-works.md): Ideas, Goal, Ship, Earn, Give back, with plan, build, verify as the inner loop. See [WORKFLOW.md](../WORKFLOW.md) for the phases in full, and [docs/commands.md](commands.md) for what each command does, with examples.

## Troubleshooting

### Commands not found

Ensure `~/.local/bin` (or `~/.cargo/bin` if you built from source) is in your PATH. Restart your shell after setup.

### No agents detected

Run `forge-anything scaffold` inside the project directory, then install your harness's native plugin (see [docs/INTEGRATION.md](INTEGRATION.md)).

### MCP reports no source checkout

`forge-anything mcp` no longer needs a checkout: it uses the copy built into the binary. The `no Forge Anything source found` warning now appears only when that copy cannot be extracted (for example no writable home directory), or when an explicit `--source` or `FORGE_SOURCE` points at a directory that is not a checkout. A checkout contains `skills/using-forge-anything/SKILL.md` and `agents/forge-ceo/SOUL.md`; get one with `git clone https://github.com/galyarderlabs/forge-anything.git`.
