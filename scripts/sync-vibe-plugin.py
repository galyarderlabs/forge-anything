#!/usr/bin/env python3
"""Generate the Mistral Vibe plugin bundle at .vibe-plugin/forge-anything/.

Vibe reads Agent Plugins 1.0 bundles from ~/.vibe/plugins/<name>/ and
rejects any path or symlink resolving outside the plugin directory, so
the bundle carries real copies: skills from .agents/skills/, subagents
converted from agents/*.md to ai.mistral.vibe/agents/*.toml, the
session-start hook (ai.mistral.vibe/hooks.toml + hooks/session-start,
same bootstrap other harnesses inject), plus plugin.json (with the
ai.mistral.vibe extension) and mcp.json pointing at the forge-anything
stdio MCP server.

The bundle deliberately lives in its own folder, not the repo root: a
root plugin.json made Codex resolve this repo as AgentPlugin format and
skip hook loading (removed 2 Dec 2026).

Usage:
  python3 scripts/sync-vibe-plugin.py          # regenerate the bundle
  python3 scripts/sync-vibe-plugin.py --check  # exit 1 if bundle drifted
"""

from __future__ import annotations

import json
import re
import shutil
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
BUNDLE = REPO / ".vibe-plugin" / "forge-anything"
SKILLS_SRC = REPO / ".agents" / "skills"
AGENTS_SRC = REPO / "agents"


def package_version() -> str:
    return json.loads((REPO / "package.json").read_text())["version"]


def plugin_manifest(version: str) -> dict:
    return {
        "$schema": "https://agent-plugins.org/schemas/1.0.0/plugin.schema.json",
        "name": "forge-anything",
        "version": version,
        "description": (
            "Forge anything with AI agents: skills, subagents, and the "
            "Forge Anything MCP server for Mistral Vibe."
        ),
        "author": {"name": "Galyarder Labs", "url": "https://galyarderlabs.com"},
        "homepage": "https://github.com/galyarderlabs/forge-anything",
        "repository": "https://github.com/galyarderlabs/forge-anything",
        "license": "GPL-3.0-or-later",
        "keywords": ["agents", "skills", "mcp"],
        "extensions": {
            "ai.mistral.vibe": {
                "schemaVersion": 1,
                "displayName": "Forge Anything",
                "toolNamespace": "forge",
            }
        },
    }


def mcp_manifest() -> dict:
    return {
        "$schema": "https://agent-plugins.org/schemas/1.0.0/mcp.schema.json",
        "mcpServers": {
            "forge-anything": {
                "type": "stdio",
                "command": "forge-anything",
                "args": ["mcp"],
            }
        },
    }


def parse_agent(path: Path) -> tuple[str, str, str]:
    """Return (name, description, body) from an agents/*.md file."""
    text = path.read_text()
    name = path.stem
    description = ""
    body = text
    if text.startswith("---\n"):
        end = text.find("\n---\n", 4)
        if end != -1:
            front = text[4:end]
            body = text[end + 5 :].lstrip("\n")
            m = re.search(r"^name:\s*(.+)$", front, re.MULTILINE)
            if m:
                name = m.group(1).strip().strip('"')
            m = re.search(r"^description:\s*(.+)$", front, re.MULTILINE)
            if m:
                description = m.group(1).strip().strip('"')
    if not description:
        description = f"Forge Anything agent: {name}."
    # Vibe caps subagent descriptions at 300 characters. Keep the
    # "Use when ..." trigger sentence (agent selection reads it) and
    # truncate the lead at a word boundary instead of mid-word.
    if len(description) > 300:
        trigger = ""
        m = re.search(r"\bUse (?:when|for|to)\b.*$", description)
        if m and len(m.group(0)) < 280:
            trigger = " " + m.group(0).strip()
        lead = description[: 300 - len(trigger)]
        lead = lead[: lead.rfind(" ")].rstrip(" ,;:")
        if not lead.endswith("."):
            lead += "."
        description = lead + trigger
    return name, description, body


def toml_string(value: str) -> str:
    return json.dumps(value, ensure_ascii=False)


def agent_toml(path: Path) -> tuple[str, str]:
    name, description, body = parse_agent(path)
    display = name.replace("-", " ").title()
    # Vibe caps each subagent file at 64 KB; trim instructions to fit.
    instructions = body
    while len(instructions.encode()) > 55_000:
        instructions = instructions[: len(instructions) // 2]
    content = (
        f"schema_version = 1\n"
        f'agent_type = "subagent"\n'
        f"display_name = {toml_string(display[:100])}\n"
        f"description = {toml_string(description)}\n"
        f'safety = "neutral"\n'
        f"instructions = {toml_string(instructions)}\n"
    )
    return name, content


def expected_files() -> dict[Path, bytes]:
    """Map of bundle-relative path -> content for generated text files.

    Skill files are compared by bytes too, so --check catches drift.
    """
    files: dict[Path, bytes] = {}
    files[Path("plugin.json")] = (
        json.dumps(plugin_manifest(package_version()), indent=2) + "\n"
    ).encode()
    files[Path("mcp.json")] = (json.dumps(mcp_manifest(), indent=2) + "\n").encode()
    for skill_dir in sorted(SKILLS_SRC.iterdir()):
        if not skill_dir.is_dir():
            continue
        for src in sorted(skill_dir.rglob("*")):
            if src.is_file() and not src.is_symlink():
                rel = Path("skills") / src.relative_to(SKILLS_SRC)
                files[rel] = src.read_bytes()
    files[Path("ai.mistral.vibe/hooks.toml")] = (
        "# Forge Anything lifecycle hooks for Mistral Vibe.\n"
        "# Same session-start bootstrap the other harnesses inject: the\n"
        "# using-forge-anything skill plus the workdir MEMORY.md/USER.md.\n\n"
        "[[hooks]]\n"
        'name = "session-start"\n'
        'type = "session_start"\n'
        'match = "re:startup|resume|clear|fork"\n'
        'command = "bash \\"$PLUGIN_ROOT/ai.mistral.vibe/hooks/session-start\\" vibe"\n'
        "timeout = 30.0\n"
        'description = "Load Forge Anything bootstrap context at session start."\n'
    ).encode()
    files[Path("ai.mistral.vibe/hooks/session-start")] = (
        REPO / "hooks" / "session-start"
    ).read_bytes()
    for agent in sorted(AGENTS_SRC.glob("*.md")):
        name, content = agent_toml(agent)
        files[Path("ai.mistral.vibe/agents") / f"{name}.toml"] = content.encode()
    return files


def main(argv: list[str]) -> int:
    check = "--check" in argv
    expected = expected_files()
    drift = []
    for rel, content in expected.items():
        dest = BUNDLE / rel
        if not dest.exists() or dest.read_bytes() != content:
            drift.append(str(rel))
    if BUNDLE.exists():
        for existing in BUNDLE.rglob("*"):
            if existing.is_file() and existing.relative_to(BUNDLE) not in expected:
                drift.append(f"stale: {existing.relative_to(BUNDLE)}")
    if check:
        if drift:
            print(f"Vibe plugin bundle drifted ({len(drift)} files). "
                  "Run `python3 scripts/sync-vibe-plugin.py`.")
            for line in drift[:20]:
                print(f"  {line}")
            return 1
        print(f"Vibe plugin bundle in sync ({len(expected)} files).")
        return 0
    if BUNDLE.exists():
        shutil.rmtree(BUNDLE)
    for rel, content in expected.items():
        dest = BUNDLE / rel
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(content)
    skills = len({p.parts[1] for p in expected if p.parts[0] == "skills"})
    agents = len([p for p in expected if p.suffix == ".toml"])
    print(f"Wrote {BUNDLE.relative_to(REPO)}: {skills} skills, {agents} subagents, "
          f"{len(expected)} files, version {package_version()}.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
