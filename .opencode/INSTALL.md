# Installing Forge Anything for OpenCode

## Prerequisites

- [OpenCode.ai](https://opencode.ai) installed

## Installation

Install the plugin through the CLI, which registers it:

```bash
opencode plugin add forge-anything@git+https://github.com/galyarderlabs/forge-anything.git
```

The CLI writes the entry under the `plugin` key in `opencode.json`
(the schema marks that key deprecated, but it is the only key the
CLI registers). Do not add the entry to the `plugins` array by hand:
an entry there is invisible to `plugin list` and cannot be updated.

Restart OpenCode. That's it  the plugin auto-installs and registers all skills.

Verify agents by opening the Agents list (Tab cycles the primary agents) — all 54 Forge agents are listed there — or mention one directly: `@forge-ceo`. Verify skills by asking: "Tell me about your forge-anything"

## Usage

Use OpenCode's native `skill` tool:

```
use skill tool to list skills
use skill tool to load brainstorming
```

## Updating

Update with `forge-anything upgrade --plugins`, or directly:

```bash
opencode plugin update forge-anything@git+https://github.com/galyarderlabs/forge-anything.git
```

If `plugin update` reports the plugin is not configured (the
install was set up under the `plugins` key), recover by
reinstalling:

```bash
opencode plugin remove forge-anything@git+https://github.com/galyarderlabs/forge-anything.git
opencode plugin add forge-anything@git+https://github.com/galyarderlabs/forge-anything.git
```

`forge-anything upgrade --plugins` runs that same recovery
automatically and reports it.

To pin a specific version, install it with the ref:

```bash
opencode plugin add forge-anything@git+https://github.com/galyarderlabs/forge-anything.git#v5.0.3
```

## Troubleshooting

### Plugin not loading

1. Check logs: `opencode run --print-logs "hello" 2>&1 | grep -i forge-anything`
2. Verify the plugin line in your `opencode.json`
3. Make sure you're running a recent version of OpenCode

### Skills not found

1. Use `skill` tool to list what's discovered
2. Check that the plugin is loading (see above)

### Tool mapping

When skills reference Claude Code tools:
- `TodoWrite`  `todowrite`
- `Task` with subagents  `@mention` syntax
- `Skill` tool  OpenCode's native `skill` tool
- File operations  your native tools

## Getting Help

- Report issues: https://github.com/galyarderlabs/issues
- Full documentation: https://github.com/galyarderlabs/forge-anything/blob/main/docs/INTEGRATION.md
