#!/usr/bin/env bash
# Validate the native Antigravity plugin: the Marketplace manifest, the skill
# description agy relies on to bootstrap using-forge-anything, and the repo layout
# agy depends on. CI-safe; when `agy` is on PATH, also runs `agy plugin validate`.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

echo "test-plugin-manifest: checking Antigravity plugin"

python3 - "$REPO_ROOT" <<'PY'
import json
import re
import struct
import sys
from pathlib import Path

root = Path(sys.argv[1])

def fail(message):
    raise SystemExit(f"FAIL: {message}")

manifest_path = root / ".antigravity-plugin" / "plugin.json"
if not manifest_path.is_file():
    fail(f"manifest missing at {manifest_path}")
manifest = json.loads(manifest_path.read_text(encoding="utf-8"))

# --- Marketplace-required fields -------------------------------------------
for field in ["name", "description", "displayName", "logo",
              "suggestedPrompts", "version", "author"]:
    if not manifest.get(field):
        fail(f"manifest field {field!r} is missing or empty")

if manifest["name"] != "forge-anything":
    fail(f"name must be 'forge-anything', got {manifest['name']!r}")
if not re.fullmatch(r"[a-z0-9]+(-[a-z0-9]+)*", manifest["name"]):
    fail("name is not kebab-case")

description_length = len(manifest["description"])
# The guide recommends 120-160 characters for Marketplace cards; we use a
# shorter tagline by choice, so enforce only the upper bound.
if description_length > 160:
    fail(f"description is {description_length} characters; Marketplace cards fit at most 160")

prompts = manifest["suggestedPrompts"]
if not isinstance(prompts, list) or not 1 <= len(prompts) <= 3:
    fail("suggestedPrompts must be a list of 1-3 prompts")
if not all(isinstance(p, str) and p.strip() for p in prompts):
    fail("suggestedPrompts entries must be non-empty strings")

claude_manifest = json.loads(
    (root / ".claude-plugin" / "plugin.json").read_text(encoding="utf-8"))
if manifest["version"] != claude_manifest["version"]:
    fail(f"version {manifest['version']!r} != .claude-plugin version "
         f"{claude_manifest['version']!r}")
if manifest["author"] != claude_manifest["author"]:
    fail("author does not match .claude-plugin/plugin.json")

# --- Logo ------------------------------------------------------------------
logo = root / manifest["logo"]
if not logo.is_file():
    fail(f"logo {manifest['logo']!r} does not exist")
header = logo.read_bytes()[:26]
if header[:8] != b"\x89PNG\r\n\x1a\n":
    fail("logo is not a PNG")
width, height = struct.unpack(">II", header[16:24])
if width != height or width < 128:
    fail(f"logo must be square and at least 128x128, got {width}x{height}")

# --- Version bumps ---------------------------------------------------------
version_config = json.loads((root / ".version-bump.json").read_text(encoding="utf-8"))
if not any(entry.get("path") == ".antigravity-plugin/plugin.json"
           and entry.get("field") == "version"
           for entry in version_config.get("files", [])):
    fail(".version-bump.json does not register .antigravity-plugin/plugin.json")

# --- Bootstrap: the SessionStart hook reads using-forge-anything from
# .agents/skills/, and its description is what the model sees when the
# skill is listed. The description must keep saying the skill is the
# first thing to load in a session.
skill_md = (root / ".agents" / "skills" / "using-forge-anything" / "SKILL.md").read_text(encoding="utf-8")
frontmatter = re.match(r"---\n(.*?)\n---\n", skill_md, re.DOTALL)
description = frontmatter and re.search(r"^description:(.*)$", frontmatter.group(1), re.MULTILINE)
if not description or "Use when starting any conversation" not in description.group(1):
    fail("using-forge-anything description no longer says 'Use when starting any "
         "conversation'; Antigravity relies on it to bootstrap")

# --- Antigravity commands are skills: sync-commands.py renders each of
# the 30 commands as skills/<name>/SKILL.md, slash-invoked as /<name>.
# agy has no commands primitive (official Plugins docs list five
# components; commands are not one), and legacy .toml commands convert
# to skills. The directory holds ONLY those renders.
commands_dir = root / ".agents" / "commands"
command_names = sorted(p.stem for p in commands_dir.glob("*.md"))
skills_dir = root / "skills"
skill_names = sorted(
    p.name for p in skills_dir.iterdir() if p.is_dir()
) if skills_dir.is_dir() else []
if skill_names != command_names:
    fail(f"skills/ holds {skill_names}, expected exactly the "
         f"{len(command_names)} commands {command_names}")
for name in command_names:
    skill = (skills_dir / name / "SKILL.md").read_text(encoding="utf-8")
    skill_fm = re.match(r"^---\n(.*?)\n---\n", skill, re.DOTALL)
    if not skill_fm:
        fail(f"skills/{name}/SKILL.md: missing frontmatter")
    fm_name = re.search(r"^name:\s*(.+)$", skill_fm.group(1), re.MULTILINE)
    fm_desc = re.search(r"^description:\s*\"(.*)\"$", skill_fm.group(1), re.MULTILINE)
    if not fm_name or fm_name.group(1).strip() != name:
        fail(f"skills/{name}/SKILL.md: frontmatter name must match the folder")
    source_fm = re.match(
        r"^---\n(.*?)\n---\n",
        (commands_dir / f"{name}.md").read_text(encoding="utf-8"),
        re.DOTALL,
    )
    source_desc = re.search(
        r"^description:\s*(.+)$", source_fm.group(1), re.MULTILINE
    ).group(1).strip().strip("\"'")
    if not fm_desc or fm_desc.group(1) != source_desc:
        fail(f"skills/{name}/SKILL.md: description must match the command source")
# No .toml renders remain: no supported harness loads them.
if list(commands_dir.glob("*.toml")):
    fail(".agents/commands/ still has .toml renders; "
         "sync-commands.py no longer generates them")

# --- Plugin-level hooks: root hooks.json is the Antigravity SessionStart
# hook. Antigravity loads a plugin's hooks.json from the plugin root (the
# repo root here) and runs its SessionStart command once per session.
# Validate its shape and handler. A root plugin.json is allowed here: it is
# the intentional portable Agent Plugins 1.0 manifest, not an Antigravity
# manifest, and .antigravity-plugin/plugin.json is the Antigravity one.
hooks_path = root / "hooks.json"
if not hooks_path.is_file():
    fail("root hooks.json must exist (Antigravity SessionStart hook)")
hooks_config = json.loads(hooks_path.read_text(encoding="utf-8"))
session_hook = hooks_config.get("forge-anything-session-start")
if not session_hook:
    fail("hooks.json must define forge-anything-session-start")
session_start = session_hook.get("SessionStart")
if not isinstance(session_start, list) or len(session_start) != 1:
    fail("forge-anything-session-start must have exactly one SessionStart entry")
handler = session_start[0]
if handler.get("type") != "command" or handler.get("command") != "bash hooks/session-start antigravity":
    fail("SessionStart handler must be the command \"bash hooks/session-start antigravity\"")
if not isinstance(handler.get("timeout"), (int, float)) or handler["timeout"] <= 0:
    fail("SessionStart handler must set a positive timeout")

# No rules/ dir: Cursor loads any rules/*.md shipped in a plugin.
if (root / "rules").exists():
    fail("root rules must not exist")
PY

if command -v agy >/dev/null 2>&1; then
  output="$(agy plugin validate "$REPO_ROOT" 2>&1)" \
    || { echo "$output" >&2; echo "FAIL: agy plugin validate failed" >&2; exit 1; }
  grep -q '\[ok\]' <<<"$output" \
    || { echo "$output" >&2; echo "FAIL: agy plugin validate did not report [ok]" >&2; exit 1; }
  grep -qE 'skills 30 ·|skills +: 30 processed' <<<"$output" \
    || { echo "$output" >&2; echo "FAIL: agy found no skills (expected 30)" >&2; exit 1; }
else
  echo "SKIP: agy not on PATH; not running agy plugin validate"
fi

echo "PASS: Antigravity plugin manifest and layout valid"
