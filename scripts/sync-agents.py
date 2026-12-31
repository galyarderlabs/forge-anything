#!/usr/bin/env python3
"""Render Forge Anything agents for every harness from .agents/agents/*/SOUL.md.

Usage:
  python3 scripts/sync-agents.py          # rewrite the rendered outputs
  python3 scripts/sync-agents.py --check  # exit 1 on drift, change nothing

The source is .agents/agents/<slug>/SOUL.md, the agent's judgment standard, plus
.agents/agents/<slug>/README.md for the short Purpose line. Every harness gets its
own native agent form from that one source:

  agents/<slug>.md              Claude Code AND OMP plugin scope, one file
                                 serving both: frontmatter name/description/
                                 skills (the Claude render). The manifest
                                 lists all 54 explicitly under "agents" as
                                 ./agents/<slug>.md: the explicit list
                                 replaces the folder scan, so the agent
                                 folders' SOUL.md / README.md / MEMORY.md
                                 files are never registered as subagents,
                                 and because every listed path sits inside
                                 the default agents/ folder, /plugins shows
                                 no ignored-folder warning (Claude Code
                                 manifest reference: "To avoid the warning,
                                 set the key to a path inside that folder";
                                 issue #265: the old ./.agents/agents/*.md
                                 list sat outside the default folder, so
                                 4.16.0 warned). OMP scans agents/<slug>.md
                                 inside the plugin, so a plugin install
                                 lists all 54 in /agents with no project
                                 scaffold (OMP does not scan
                                 .agents/agents/ or .omp/agents/ inside the
                                 plugin). OMP ignores the `skills` key: its
                                 agent parser builds the agent from a fixed
                                 pick-list of known fields (verified against
                                 the installed omp 19.4.4 binary's
                                 parseAgentFields), so an unknown key is
                                 skipped, not an error. The flat
                                 .agents/agents/<slug>.md renders are gone
                                 (deleted with the #265 fix); .agents/agents/
                                 now holds only the 54 agent subfolders.
  .cursor/agents/<slug>.md      Cursor (project subagents)
  .opencode/agents/<slug>.md    OpenCode (mode: all; a subagent never
                                 appears in the Agents list or the Tab
                                 cycle — OpenCode only lets the session
                                 pick agents whose mode is not subagent
                                 (packages/core/src/agent.ts: selectable)
                                 — so the Forge agents are mode all:
                                 still @mentionable and delegatable as
                                 subagents, and also listed and
                                 Tab-switchable. The plugin injects them
                                 at runtime through ctx.agent.transform)
  .codex/agents/<slug>.toml     Codex (name/description/developer_instructions)
  .pi/agents/<slug>.md          Pi / OMP (third-party subagent-extension
                                 path; the model reads the soul from here)
  .omp/agents/<slug>.md         Pi / OMP core (native project agents: Pi
                                 discovers them itself and spawns them with
                                 the built-in `task` tool by name; same
                                 file as agents/<slug>.md, byte-identical)
  .github/agents/<slug>.agent.md Copilot CLI (project agents)
  .agents/agents/<slug>/agent.md Antigravity (workspace agents, one
                                 directory per agent, the layout
                                 Antigravity's own docs give; the plugin
                                 manifest has no agents path field, and the
                                 renders share .agents/agents/ with the
                                 agent folders, so workspace scope is the form)

The body of every render is the SOUL.md verbatim: the soul IS the system
prompt. The description is the soul's identity line, the last paragraph of
## Vision, which always carries a "Use when" trigger; a soul without it fails
loudly instead of shipping a description that does not say when to delegate.
The skills roster comes from the trailing Skills: line; an agent with no
skills (six coordinators) gets no skills field in the Claude render.

This script also owns the MCP server declarations, so every harness points
at the same server (the `forge-anything` CLI, stdio, local only):

  .mcp.json                      Claude Code (.mcp.json at the plugin root)
  mcp.json                       Agent Plugins 1.0.0 schema (OMP, Cursor)
  .cursor/mcp.json               Cursor project MCP config
  .codex/config.toml             Codex project MCP config
  .claude-plugin/plugin.json     lists all 54 renders explicitly under
                                 "agents" (./agents/<slug>.md, inside the
                                 default agents/ folder, so /plugins shows
                                 no ignored-folder warning — issue #265).
                                 The explicit list replaces Claude's folder
                                 scan: without it the recursive scan
                                 registers every agent folder's SOUL.md,
                                 README.md and MEMORY.md as phantom
                                 subagents (162 of them, proven by
                                 `claude plugin validate` on 4.8.1,
                                 which shipped the renders with no key).
  .cursor-plugin/plugin.json     the Cursor plugin manifest (generated)

--check also verifies the MCP entries already declared elsewhere
(.codex-plugin/plugin.json, .kimi-plugin/plugin.json, mcp_config.json,
.opencode/opencode.json) name the same server. Kimi Code needs no
agent render of its own: its custom-agent format is name/description
frontmatter over a Markdown body and unknown fields are ignored, so
the plugin manifest points `agents` at the same agents/<slug>.md
renders Claude Code and OMP load. Hermes has no agent
registration API, so Hermes agents are not rendered as files: the
Forge plugin's /agent command spawns them as native subagents through
`delegate_task`, reading the soul + memory from .agents/agents/<slug>/.
That is documented in docs/INTEGRATION.md, not hidden.
"""

import json
import re
import sys
import tomllib
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
AGENTS_DIR = REPO_ROOT / ".agents" / "agents"

CLAUDE_DIR = REPO_ROOT / ".agents" / "agents"
CURSOR_DIR = REPO_ROOT / ".cursor" / "agents"
OPENCODE_DIR = REPO_ROOT / ".opencode" / "agents"
CODEX_DIR = REPO_ROOT / ".codex" / "agents"
PI_DIR = REPO_ROOT / ".pi" / "agents"
OMP_DIR = REPO_ROOT / ".omp" / "agents"
OMP_PLUGIN_DIR = REPO_ROOT / "agents"
COPILOT_DIR = REPO_ROOT / ".github" / "agents"
ANTIGRAVITY_WS_DIR = REPO_ROOT / ".agents" / "agents"

CLAUDE_MANIFEST = REPO_ROOT / ".claude-plugin" / "plugin.json"
CURSOR_MANIFEST = REPO_ROOT / ".cursor-plugin" / "plugin.json"

MCP_DESCRIPTION = (
    "Forge Anything MCP server: read the skills, agents, and commands, "
    "and scaffold a new Forge Anything project. Local-only, no network."
)
MCP_SCHEMA = "https://agent-plugins.org/schemas/1.0.0/mcp.schema.json"

# MCP declarations that live elsewhere and must name the same server.
EXTERNAL_MCP = [
    REPO_ROOT / ".codex-plugin" / "plugin.json",
    REPO_ROOT / ".kimi-plugin" / "plugin.json",
    REPO_ROOT / "mcp_config.json",
    REPO_ROOT / ".opencode" / "opencode.json",
]


def parse_agent(path: Path) -> dict:
    """Return (slug, description, skills, soul) for a .agents/agents/*/SOUL.md."""
    slug = path.parent.name
    soul = (path.parent / "SOUL.md").read_text(encoding="utf-8")
    match = re.search(r"^## Vision\n(.*?)(?=^## )", soul, re.M | re.S)
    if not match:
        raise ValueError(f".agents/agents/{slug}/SOUL.md: no ## Vision section")
    paras = [p.strip() for p in match.group(1).strip().split("\n\n") if p.strip()]
    if not paras:
        raise ValueError(f".agents/agents/{slug}/SOUL.md: empty ## Vision section")
    identity = paras[-1]
    if "Use when" not in identity:
        raise ValueError(
            f".agents/agents/{slug}/SOUL.md: last Vision paragraph has no 'Use when'"
        )
    description = " ".join(identity.split())
    if '"' in description or "\\" in description:
        raise ValueError(
            f".agents/agents/{slug}/SOUL.md: description has a quote or backslash"
        )
    skills_match = re.search(r"^Skills: (.+)$", soul, re.M)
    if not skills_match:
        raise ValueError(f".agents/agents/{slug}/SOUL.md: no trailing Skills: line")
    skills = re.findall(r"`([a-z0-9-]+)`", skills_match.group(1))
    if '"""' in soul or "'''" in soul:
        raise ValueError(f".agents/agents/{slug}/SOUL.md: soul has triple quotes")
    return {
        "slug": slug,
        "description": description,
        "skills": skills,
        "soul": soul,
    }


def load_agents() -> list[dict]:
    agents = []
    for path in sorted(AGENTS_DIR.glob("*/SOUL.md")):
        agents.append(parse_agent(path))
    if len(agents) != 54:
        raise ValueError(f"expected 54 agents, found {len(agents)}")
    return agents


def yaml_double_quoted(text: str) -> str:
    return '"' + text.replace("\\", "\\\\").replace('"', '\\"') + '"'


def render_md(agent: dict, frontmatter: str) -> str:
    return f"---\n{frontmatter}---\n\n{agent['soul']}"


def render_claude(agent: dict) -> str:
    lines = [
        f"name: {agent['slug']}",
        f"description: {yaml_double_quoted(agent['description'])}",
    ]
    if agent["skills"]:
        lines.append("skills:")
        lines.extend(f"  - {skill}" for skill in agent["skills"])
    return render_md(agent, "\n".join(lines) + "\n")


def render_cursor(agent: dict) -> str:
    return render_md(
        agent,
        f"name: {agent['slug']}\n"
        f"description: {yaml_double_quoted(agent['description'])}\n",
    )


def render_opencode(agent: dict) -> str:
    return render_md(
        agent,
        f"description: {yaml_double_quoted(agent['description'])}\n"
        f"mode: all\n",
    )


def render_pi(agent: dict) -> str:
    return render_cursor(agent)


def render_omp(agent: dict) -> str:
    # Same file as the Claude render: name/description/skills. OMP's agent
    # parser builds the agent from a fixed pick-list of known fields
    # (verified against the installed omp 19.4.4 binary's parseAgentFields),
    # so the `skills` key is ignored by OMP, not an error. Sharing the
    # render lets the Claude manifest list ./agents/<slug>.md — paths
    # inside the default agents/ folder — so /plugins shows no
    # ignored-folder warning (issue #265).
    return render_claude(agent)


def render_copilot(agent: dict) -> str:
    return render_cursor(agent)


def render_antigravity_ws(agent: dict) -> str:
    return render_cursor(agent)


def render_codex(agent: dict) -> str:
    return (
        f"name = \"{agent['slug']}\"\n"
        f"description = \"{agent['description']}\"\n"
        f"developer_instructions = '''\n"
        f"{agent['soul']}'''\n"
    )


def mcp_server_entry() -> dict:
    return {
        "args": ["mcp"],
        "command": "forge-anything",
        "description": MCP_DESCRIPTION,
        "type": "stdio",
    }


def render_mcp_claude() -> str:
    return json.dumps({"mcpServers": {"forge-anything": mcp_server_entry()}},
                      indent=4, sort_keys=True) + "\n"


def render_mcp_plugins() -> str:
    return json.dumps(
        {
            "$schema": MCP_SCHEMA,
            "mcpServers": {"forge-anything": mcp_server_entry()},
        },
        indent=4,
        sort_keys=True,
    ) + "\n"


def render_mcp_cursor() -> str:
    return render_mcp_claude()


def render_mcp_codex() -> str:
    return (
        "[mcp_servers.forge-anything]\n"
        "command = \"forge-anything\"\n"
        "args = [\"mcp\"]\n"
        f"description = \"{MCP_DESCRIPTION}\"\n"
    )


def render_cursor_manifest(version: str) -> str:
    manifest = {
        "agents": "./.cursor/agents",
        "author": {
            "name": "Galyarder Labs",
            "url": "https://galyarderlabs.com",
        },
        "commands": "./.cursor/commands",
        "description": "Forge anything with AI agents.",
        "homepage": "https://github.com/galyarderlabs/forge-anything",
        "hooks": "hooks/hooks-cursor.json",
        "license": "GPL-3.0-or-later",
        "mcpServers": "./mcp.json",
        "name": "forge-anything",
        "repository": "https://github.com/galyarderlabs/forge-anything",
        "skills": "./.agents/skills",
        "version": version,
    }
    return json.dumps(manifest, indent=4, sort_keys=True) + "\n"


def build_outputs(agents: list[dict]) -> dict[Path, str]:
    outputs: dict[Path, str] = {}
    for agent in agents:
        slug = agent["slug"]
        outputs[CURSOR_DIR / f"{slug}.md"] = render_cursor(agent)
        outputs[OPENCODE_DIR / f"{slug}.md"] = render_opencode(agent)
        outputs[CODEX_DIR / f"{slug}.toml"] = render_codex(agent)
        outputs[PI_DIR / f"{slug}.md"] = render_pi(agent)
        outputs[OMP_DIR / f"{slug}.md"] = render_omp(agent)
        outputs[OMP_PLUGIN_DIR / f"{slug}.md"] = render_omp(agent)
        outputs[COPILOT_DIR / f"{slug}.agent.md"] = render_copilot(agent)
        outputs[ANTIGRAVITY_WS_DIR / slug / "agent.md"] = render_antigravity_ws(agent)
    outputs[REPO_ROOT / ".mcp.json"] = render_mcp_claude()
    outputs[REPO_ROOT / "mcp.json"] = render_mcp_plugins()
    outputs[REPO_ROOT / ".cursor" / "mcp.json"] = render_mcp_cursor()
    outputs[REPO_ROOT / ".codex" / "config.toml"] = render_mcp_codex()
    version = json.loads((REPO_ROOT / "package.json").read_text())["version"]
    outputs[CURSOR_MANIFEST] = render_cursor_manifest(version)
    return outputs


def claude_manifest_agents(agents: list[dict]) -> list[str]:
    """The expected manifest "agents" list: ./agents/<slug>.md, one per agent.

    The explicit list replaces Claude's recursive folder scan. Without it
    the scan registers every agent folder's SOUL.md, README.md and
    MEMORY.md as phantom subagents (162 of them: `claude plugin validate`
    on 4.8.1 proved it). The list points inside the default `agents/`
    folder, so /plugins shows no ignored-folder warning (issue #265: the
    old ./.agents/agents/*.md list sat outside the default folder, and
    4.16.0 warned; Claude Code's manifest reference gives this exact
    escape: "To avoid the warning, set the key to a path inside that
    folder").
    """
    return [f"./agents/{agent['slug']}.md" for agent in agents]


def check_claude_manifest(agents: list[dict]) -> list[str]:
    """The Claude manifest must list exactly the expected "agents" entries."""
    manifest = json.loads(CLAUDE_MANIFEST.read_text(encoding="utf-8"))
    wanted = claude_manifest_agents(agents)
    if manifest.get("agents") != wanted:
        return [
            ".claude-plugin/plugin.json: agents list does not match "
            "agents/*.md (run `python3 scripts/sync-agents.py`)"
        ]
    return []


def check_external_mcp() -> list[str]:
    """Every MCP declaration elsewhere must name the same forge-anything server."""
    problems = []
    for path in EXTERNAL_MCP:
        data = json.loads(path.read_text(encoding="utf-8"))
        if path.name == "opencode.json":
            server = data["mcp"]["forge-anything"]
            command, args = server["command"][0], server["command"][1:]
        else:
            server = data["mcpServers"]["forge-anything"]
            command, args = server["command"], server["args"]
        if command != "forge-anything" or args != ["mcp"]:
            problems.append(
                f"{path.relative_to(REPO_ROOT)}: MCP server is not "
                f"`forge-anything mcp` ({command} {args})"
            )
    return problems


def check_renders(outputs: dict[Path, str]) -> list[str]:
    problems = []
    for path, rendered in sorted(outputs.items()):
        current = path.read_text(encoding="utf-8") if path.exists() else ""
        if current != rendered:
            problems.append(str(path.relative_to(REPO_ROOT)))
    return problems


def check_stale(wanted: set[Path]) -> list[str]:
    stale = []
    for directory, pattern in [
        (CLAUDE_DIR, "*.md"),
        (CURSOR_DIR, "*.md"),
        (OPENCODE_DIR, "*.md"),
        (CODEX_DIR, "*.toml"),
        (PI_DIR, "*.md"),
        (OMP_DIR, "*.md"),
        (OMP_PLUGIN_DIR, "*.md"),
        (COPILOT_DIR, "*.agent.md"),
        (ANTIGRAVITY_WS_DIR, "*/agent.md"),
    ]:
        if not directory.is_dir():
            continue
        for path in sorted(directory.glob(pattern)):
            if path not in wanted:
                stale.append(f"stale: {path.relative_to(REPO_ROOT)}")
    return stale


def check_toml_parses(agents: list[dict]) -> list[str]:
    problems = []
    for agent in agents:
        path = CODEX_DIR / f"{agent['slug']}.toml"
        if not path.exists():
            continue
        try:
            data = tomllib.loads(path.read_text(encoding="utf-8"))
        except tomllib.TOMLDecodeError as exc:
            problems.append(f".codex/agents/{agent['slug']}.toml: {exc}")
            continue
        if data.get("name") != agent["slug"]:
            problems.append(f".codex/agents/{agent['slug']}.toml: wrong name")
        if data.get("description") != agent["description"]:
            problems.append(
                f".codex/agents/{agent['slug']}.toml: wrong description"
            )
        if data.get("developer_instructions", "").strip() != agent["soul"].strip():
            problems.append(
                f".codex/agents/{agent['slug']}.toml: instructions are not the soul"
            )
    return problems


def main() -> None:
    check = "--check" in sys.argv[1:]
    agents = load_agents()
    outputs = build_outputs(agents)

    if check:
        problems = check_renders(outputs)
        problems += check_stale(set(outputs))
        problems += check_toml_parses(agents)
        problems += check_external_mcp()
        problems += check_claude_manifest(agents)
        if problems:
            print("agents: rendered outputs out of sync with .agents/agents/*/SOUL.md")
            for problem in problems:
                print(f"  {problem}")
            print("Run `python3 scripts/sync-agents.py`.")
            sys.exit(1)
        print(f"agents: {len(agents)} agents in sync across all harnesses")
        return

    for path, rendered in sorted(outputs.items()):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(rendered, encoding="utf-8")
    for problem in check_stale(set(outputs)):
        Path(REPO_ROOT / problem.removeprefix("stale: ").strip()).unlink()
    manifest = json.loads(CLAUDE_MANIFEST.read_text(encoding="utf-8"))
    wanted = claude_manifest_agents(agents)
    if manifest.get("agents") != wanted:
        manifest["agents"] = wanted
        CLAUDE_MANIFEST.write_text(
            json.dumps(manifest, indent=4, sort_keys=True) + "\n", encoding="utf-8"
        )
    print(
        f"agents: rendered {len(agents)} agents to {len(outputs)} files "
        f"(agents/ (Claude Code + OMP plugin scope), .cursor/agents, "
        f".opencode/agents, .codex/agents, "
        f".pi/agents, .omp/agents, .github/agents, "
        f".agents/agents, plus MCP configs and the Cursor manifest)"
    )


if __name__ == "__main__":
    main()
