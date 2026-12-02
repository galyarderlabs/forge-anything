# forge-scaffold

Drop a tidy Forge Anything repo into a folder, so an AI agent already knows
the rules, the workflow, and where to put its work.

```sh
forge-scaffold [OPTIONS] <target-dir>
```

## What it creates

- `README.md`, `AGENTS.md`, `WORKFLOW.md`, `.gitignore`
- `.agents/skills/.gitkeep`, `.agents/agents/.gitkeep`, `.agents/commands/.gitkeep`: the empty layout for the project's own skills, agents, and commands
- `docs/`: specs, plans, reports, templates, design, and the 17 departments
  (`docs/departments/<Dept>/`), each with a README and an audit template

No per-host copies or manifests, and no skills, agents, or commands: those
live in `.agents/` and reach the agent through the MCP server's layers
(project, user, binary).

## Source

The scaffold reads its templates from a Forge Anything checkout. It resolves the source
in order: `--source <dir>`, the `FORGE_SOURCE` environment variable, walking
up from the current directory, then next to the executable. A source checkout
contains `.agents/skills/using-forge-anything/SKILL.md` and `.agents/agents/forge-ceo/SOUL.md`.

```sh
# From inside a forge-anything checkout:
cargo run -p forge-scaffold -- my-project

# Anywhere, with an explicit source:
forge-scaffold --source ~/workspace/forge-anything my-project
```

## Options

| Flag | Meaning |
| ---- | ------- |
| `--source <dir>` | Forge Anything checkout to copy from |
| `--name <name>` | Project name for the generated README (default: target dir name) |
| `--force` | Scaffold into a non-empty directory |
| `--help`, `--version` | Help / version |

Exit codes: 0 on success, 1 on usage errors, 2 when the scaffold fails.
Refuses a non-empty target unless `--force` is given.

## Development

```sh
cargo fmt --check     # formatting
cargo clippy --all-targets -- -D warnings
cargo test            # unit tests + the e2e acceptance test (issue #212)
```

The e2e test (`tests/scaffold_e2e.rs`) runs the built binary into an empty
temp dir and asserts the result is a ready repo: structure, docs, the empty
`.agents/` layout, no skills/agents/commands copies, no per-host copies or
manifests, and no trace of the previous product name in the output.

Minimum Rust: 1.85 (edition 2024). No external dependencies; the crate is
standard-library only, so `cargo build` stays fast and offline-friendly.

## Status

This is the scaffold `forge scaffold` runs. The shell scaffold and the JS
CLI it was invoked from are gone; the `forge` CLI (crate `forge`) calls
this binary directly.
