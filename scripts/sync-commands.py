#!/usr/bin/env python3
"""Render Forge Anything commands for every harness from .agents/commands/*.md.

Usage:
  python3 scripts/sync-commands.py          # rewrite the rendered outputs
  python3 scripts/sync-commands.py --check  # exit 1 on drift, change nothing

The source is .agents/commands/*.md, the Claude Code slash-command format. Every
other harness gets its own native render from that one source:

  .agents/commands/rendered.json        Pi, Hermes, Copilot CLI (read at runtime)
  .opencode/commands/<name>.md  OpenCode (.md, name + description frontmatter)
  .cursor/commands/<name>.md    Cursor (.md, plain prompt)
  skills/<name>/SKILL.md        Antigravity plugin (a skill per command,
                                 slash-invoked as /<name>)

Antigravity has no commands primitive: a plugin bundles skills, MCP
servers, agents, rules, and hooks — no commands. Plugin skills are
slash-invocable as /<skill-name> (official Plugins docs), and the
migration guide converts legacy .toml commands to skills, so the
command render for Antigravity is a skill. The old .toml render
(`.agents/commands/<name>.toml`) is gone: it was the Gemini CLI
format, and no supported harness loads it — Gemini CLI itself is not
a supported harness, and agy never reads .toml from a plugin.

Claude Code reads .agents/commands/*.md directly through .claude-plugin/plugin.json,
so it needs no render. Codex has no slash-command system (custom prompts are
deprecated and local-only), so it reaches commands through the MCP
(read_command) and the skills; nothing is rendered for it.

The render rewrites one line: the trailing **Note** that names a
`forge-anything:` agent or skill. Other harnesses have no plugin dispatch, so
the note becomes a plain instruction to read the agent soul or skill file.
Anything else in the body is copied byte for byte. A Note shape the renderer
does not recognise fails loudly instead of shipping a wrong render.
"""

import json
import re
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
COMMANDS_DIR = REPO_ROOT / ".agents" / "commands"
OPENCODE_DIR = REPO_ROOT / ".opencode" / "commands"
CURSOR_DIR = REPO_ROOT / ".cursor" / "commands"
SKILLS_DIR = REPO_ROOT / "skills"
# Antigravity plugin skills: the plugin root is the repo root, so the
# command-skills render at skills/<name>/SKILL.md. The directory holds
# ONLY these renders — the 181 Forge skills live in .agents/skills/ and
# reach agy as workspace skills in projects that have them.

# (pattern, replacement) pairs for the trailing **Note** line. \1 / \2 are the
# agent or skill slugs. Checked in order; the first match wins.
NOTE_RULES = [
    (
        re.compile(
            r"^This command dispatches the `forge-anything:([a-z0-9-]+)` agent "
            r"for the signal and the `forge-anything:([a-z0-9-]+)` agent for the "
            r"gate and execution\. No order goes out without the operator's "
            r"explicit approval for that exact order\.$"
        ),
        lambda m: (
            f"Act as the `{m.group(1)}` agent (read `.agents/agents/{m.group(1)}/SOUL.md`) "
            f"for the signal and the `{m.group(2)}` agent "
            f"(read `.agents/agents/{m.group(2)}/SOUL.md`) for the gate and execution. "
            f"No order goes out without the operator's explicit approval for "
            f"that exact order."
        ),
    ),
    (
        re.compile(
            r"^This command dispatches the `forge-anything:([a-z0-9-]+)` agent "
            r"to run the release through `scripts/release\.sh`\.$"
        ),
        lambda m: (
            f"Act as the `{m.group(1)}` agent (read `.agents/agents/{m.group(1)}/SOUL.md`) "
            f"and run the release through `scripts/release.sh`."
        ),
    ),
    (
        re.compile(
            r"^This command dispatches the `forge-anything:([a-z0-9-]+)` agent "
            r"with the security skills\.$"
        ),
        lambda m: (
            f"Act as the `{m.group(1)}` agent (read `.agents/agents/{m.group(1)}/SOUL.md`) "
            f"with the security skills."
        ),
    ),
    (
        re.compile(
            r"^This command dispatches the `forge-anything:([a-z0-9-]+)` agent\. "
            r"This analyzes an existing video; /video produces one\.$"
        ),
        lambda m: (
            f"Act as the `{m.group(1)}` agent (read `.agents/agents/{m.group(1)}/SOUL.md`). "
            f"This analyzes an existing video; /video produces one."
        ),
    ),
    (
        re.compile(
            r"^This command dispatches the `forge-anything:([a-z0-9-]+)` agent\. "
            r"The entry follows the Decision Log Template and lands in the owning "
            r"department's docs, with the agent's memory updated too\.$"
        ),
        lambda m: (
            f"Act as the `{m.group(1)}` agent (read `.agents/agents/{m.group(1)}/SOUL.md`). "
            f"The entry follows the Decision Log Template and lands in the owning "
            f"department's docs, with the agent's memory updated too."
        ),
    ),
    (
        re.compile(
            r"^This command dispatches the `forge-anything:([a-z0-9-]+)` agent\.$"
        ),
        lambda m: (
            f"Act as the `{m.group(1)}` agent: "
            f"read `.agents/agents/{m.group(1)}/SOUL.md` and follow it."
        ),
    ),
    (
        re.compile(
            r"^This command is powered by the `forge-anything:([a-z0-9-]+)` "
            r"and `(?:forge-anything:)?([a-z0-9-]+)` skills\.$"
        ),
        lambda m: (
            f"Use the `{m.group(1)}` skill (read `.agents/skills/{m.group(1)}/SKILL.md`) "
            f"and the `{m.group(2)}` skill (read `.agents/skills/{m.group(2)}/SKILL.md`)."
        ),
    ),
    (
        re.compile(
            r"^This command is powered by the `forge-anything:([a-z0-9-]+)` skill\.$"
        ),
        lambda m: (
            f"Use the `{m.group(1)}` skill: "
            f"read `.agents/skills/{m.group(1)}/SKILL.md` and follow it."
        ),
    ),
    (
        re.compile(
            r"^This command is powered by the `forge-anything:([a-z0-9-]+)` agent\.$"
        ),
        lambda m: (
            f"Act as the `{m.group(1)}` agent: "
            f"read `.agents/agents/{m.group(1)}/SOUL.md` and follow it."
        ),
    ),
]


def parse_command(path: Path) -> tuple[str, str, str]:
    """Return (name, description, body) for a .agents/commands/*.md source file."""
    text = path.read_text(encoding="utf-8")
    match = re.match(r"^---\n(.*?)\n---\n([\s\S]*)$", text, re.DOTALL)
    if not match:
        raise ValueError(f"{path}: missing YAML frontmatter")
    frontmatter, body = match.group(1), match.group(2)
    description = None
    for line in frontmatter.splitlines():
        key, sep, value = line.partition(":")
        if sep and key.strip() == "description":
            description = value.strip().strip("\"'")
    if not description:
        raise ValueError(f"{path}: missing frontmatter description")
    if '"' in description:
        raise ValueError(f"{path}: description contains a double quote")
    return path.stem, description, body.strip()


def rewrite_note(name: str, body: str) -> str:
    """Rewrite the trailing **Note** line for non-Claude harnesses."""
    lines = body.split("\n")
    note_idx = None
    for i in range(len(lines) - 1, -1, -1):
        if lines[i].strip():
            note_idx = i
            break
    if note_idx is None:
        raise ValueError(f"commands/{name}.md: empty body")
    last = lines[note_idx]
    if not last.startswith("**Note**: "):
        return body
    note = last[len("**Note**: "):]
    for pattern, build in NOTE_RULES:
        match = pattern.match(note)
        if match:
            lines[note_idx] = "**Note**: " + build(match)
            rewritten = "\n".join(lines)
            break
    else:
        raise ValueError(
            f"commands/{name}.md: unrecognised Note shape, add a rule: {note!r}"
        )
    if "forge-anything:" in rewritten:
        raise ValueError(f"commands/{name}.md: rewrite left a forge-anything: ref")
    return rewritten


def check_refs(name: str, body: str) -> None:
    """Every agent/skill the rewritten body names must exist in the repo."""
    for slug in re.findall(r"`.agents/agents/([a-z0-9-]+)/SOUL\.md`", body):
        if not (REPO_ROOT / ".agents" / "agents" / slug / "SOUL.md").is_file():
            raise ValueError(f"commands/{name}.md: no such agent: {slug}")
    for slug in re.findall(r"`.agents/skills/([a-z0-9-]+)/SKILL\.md`", body):
        if not (REPO_ROOT / ".agents" / "skills" / slug / "SKILL.md").is_file():
            raise ValueError(f"commands/{name}.md: no such skill: {slug}")


def load_commands() -> list[dict]:
    commands = []
    for path in sorted(COMMANDS_DIR.glob("*.md")):
        name, description, body = parse_command(path)
        rewritten = rewrite_note(name, body)
        if "forge-anything:" in rewritten:
            raise ValueError(f"commands/{name}.md: body still has forge-anything:")
        check_refs(name, rewritten)
        commands.append(
            {"name": name, "description": description, "body": rewritten}
        )
    return commands


def render_skill(command: dict) -> str:
    # Antigravity has no commands primitive, so a command ships as a
    # skill: frontmatter name (must match the folder, per the Build
    # plugins docs) + description, body is the rendered prompt. No
    # $ARGUMENTS line: the user's typed text arrives as the message,
    # and the model reads it from the session — same as the old .toml
    # render, which carried no placeholder either. The description is
    # double-quoted, same as render_opencode: parse_command already
    # forbids double quotes in the description, so no escaping needed.
    return (
        f"---\n"
        f"name: {command['name']}\n"
        f"description: \"{command['description']}\"\n"
        f"---\n"
        f"\n"
        f"{command['body']}\n"
    )


def render_opencode(command: dict) -> str:
    # OpenCode wants a `name` frontmatter field (the plugin scanner flags
    # a command file without one), plus the description. The description
    # is double-quoted: an unquoted value containing ": " is not a valid
    # YAML plain scalar, and Pi's strict parser rejects the whole file.
    # parse_command already forbids double quotes in the description, so
    # no escaping is needed.
    return (
        f"---\n"
        f"name: {command['name']}\n"
        f"description: \"{command['description']}\"\n"
        f"---\n"
        f"\n"
        f"{command['body']}\n"
        f"\n"
        f"Operator input:\n"
        f"\n"
        f"$ARGUMENTS\n"
    )


def render_cursor(command: dict) -> str:
    return command["body"] + "\n"


def render_json(commands: list[dict]) -> str:
    payload = {
        "commands": [
            {
                "name": c["name"],
                "description": c["description"],
                "body": c["body"],
            }
            for c in commands
        ]
    }
    return json.dumps(payload, indent=2) + "\n"


def build_outputs(commands: list[dict]) -> dict[Path, str]:
    outputs = {COMMANDS_DIR / "rendered.json": render_json(commands)}
    for command in commands:
        outputs[SKILLS_DIR / command["name"] / "SKILL.md"] = render_skill(
            command
        )
        outputs[OPENCODE_DIR / f"{command['name']}.md"] = render_opencode(command)
        outputs[CURSOR_DIR / f"{command['name']}.md"] = render_cursor(command)
    return outputs


def stale_files(wanted: set[Path]) -> list[Path]:
    stale = []
    for path in list(SKILLS_DIR.glob("*/SKILL.md")) + list(
        OPENCODE_DIR.glob("*.md")
    ) + list(CURSOR_DIR.glob("*.md")):
        if path not in wanted:
            stale.append(path)
    # The .toml render is gone (no supported harness loads it): a
    # leftover .toml file is stale too, so the next render deletes it.
    stale.extend(COMMANDS_DIR.glob("*.toml"))
    return sorted(stale)


def main() -> None:
    check = "--check" in sys.argv[1:]
    commands = load_commands()
    outputs = build_outputs(commands)

    if check:
        problems = []
        for path, rendered in sorted(outputs.items()):
            current = path.read_text(encoding="utf-8") if path.exists() else ""
            if current != rendered:
                problems.append(str(path.relative_to(REPO_ROOT)))
        for path in stale_files(set(outputs)):
            problems.append(f"stale: {path.relative_to(REPO_ROOT)}")
        if problems:
            print("commands: rendered outputs out of sync with .agents/commands/*.md")
            for problem in problems:
                print(f"  {problem}")
            print("Run `python3 scripts/sync-commands.py`.")
            sys.exit(1)
        print(f"commands: {len(commands)} commands in sync across all harnesses")
        return

    for path, rendered in sorted(outputs.items()):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(rendered, encoding="utf-8")
    for path in stale_files(set(outputs)):
        path.unlink()
    print(
        f"commands: rendered {len(commands)} commands to "
        f"{len(outputs)} files "
        f"(skills/*/SKILL.md, .agents/commands/rendered.json, "
        f".opencode/commands/*.md, .cursor/commands/*.md)"
    )


if __name__ == "__main__":
    main()
