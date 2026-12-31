#!/usr/bin/env bash
# Validate the native Kimi Code plugin manifest (.kimi-plugin/plugin.json)
# against the current Kimi Code plugin docs: skills/agents/commands paths,
# sessionStart bootstrap, skillInstructions tool mapping, MCP declaration,
# and version-bump registration. CI-safe, no kimi binary needed.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

echo "test-plugin-manifest: checking Kimi Code plugin"

python3 - "$REPO_ROOT" <<'PY'
import json
import sys
from pathlib import Path

root = Path(sys.argv[1])

def fail(message):
    raise SystemExit(f"FAIL: {message}")

manifest_path = root / ".kimi-plugin" / "plugin.json"
if not manifest_path.is_file():
    fail(f"manifest missing at {manifest_path}")
manifest = json.loads(manifest_path.read_text(encoding="utf-8"))

def assert_equal(actual, expected, label):
    if actual != expected:
        fail(f"{label}: expected {expected!r}, got {actual!r}")

assert_equal(manifest.get("name"), "forge-anything", "plugin name")
assert_equal(manifest.get("skills"), "./.agents/skills/", "skills path")
assert_equal(manifest.get("agents"), "./agents/", "agents path")
assert_equal(manifest.get("commands"), "./.agents/commands/", "commands path")
assert_equal(
    manifest.get("sessionStart", {}).get("skill"),
    "using-forge-anything",
    "sessionStart.skill",
)

# Every path the manifest declares must exist in the repo.
for field in ["skills", "agents", "commands"]:
    declared = root / manifest[field].removeprefix("./")
    if not declared.is_dir():
        fail(f"{field} path {manifest[field]!r} is not a directory in the repo")
bootstrap = root / ".agents" / "skills" / "using-forge-anything" / "SKILL.md"
if not bootstrap.is_file():
    fail("sessionStart skill using-forge-anything has no SKILL.md")
kimi_tools = bootstrap.parent / "references" / "kimi-tools.md"
if not kimi_tools.is_file():
    fail("references/kimi-tools.md missing from the bootstrap skill")

# Agents: Kimi Code custom agents are name/description frontmatter over a
# Markdown body; the renders in agents/ must carry both.
agent_files = sorted((root / "agents").glob("*.md"))
if not agent_files:
    fail("agents/ holds no agent renders for the Kimi plugin")
for agent_file in agent_files:
    head = agent_file.read_text(encoding="utf-8")[:2000]
    if "name:" not in head or "description:" not in head:
        fail(f"{agent_file.name}: missing name/description frontmatter Kimi Code requires")

# Commands: every command file needs a description for the command list.
command_files = sorted((root / ".agents" / "commands").glob("*.md"))
if not command_files:
    fail(".agents/commands/ holds no commands for the Kimi plugin")
for command_file in command_files:
    head = command_file.read_text(encoding="utf-8")[:2000]
    if "description:" not in head:
        fail(f"{command_file.name}: missing description frontmatter")

instructions = manifest.get("skillInstructions")
if not isinstance(instructions, str) or not instructions.strip():
    fail("skillInstructions must be a non-empty string")
for token in [
    "AskUserQuestion",
    "TodoList",
    "Agent",
    "Skill",
    "Read",
    "Write",
    "Edit",
    "Bash",
    "Grep",
    "Glob",
    "FetchURL",
    "WebSearch",
    "/skill:forge-anything:",
    "/forge-anything:",
]:
    if token not in instructions:
        fail(f"skillInstructions: missing {token!r}")
for forbidden in ["TodoWrite` tool, not", "Task tool (general-purpose)"]:
    if forbidden in instructions:
        fail(f"skillInstructions: unexpectedly contains {forbidden!r}")

# MCP: the same forge-anything stdio server every harness declares.
server = manifest.get("mcpServers", {}).get("forge-anything", {})
assert_equal(server.get("command"), "forge-anything", "mcpServers command")
assert_equal(server.get("args"), ["mcp"], "mcpServers args")

interface = manifest.get("interface", {})
for field in ["displayName", "shortDescription", "longDescription",
              "developerName", "websiteURL"]:
    if not interface.get(field):
        fail(f"interface.{field} is missing or empty")

# Version: synced from package.json and registered for bumps.
package_version = json.loads((root / "package.json").read_text(encoding="utf-8"))["version"]
assert_equal(manifest.get("version"), package_version, "manifest version vs package.json")
version_config = json.loads((root / ".version-bump.json").read_text(encoding="utf-8"))
if not any(
    entry.get("path") == ".kimi-plugin/plugin.json" and entry.get("field") == "version"
    for entry in version_config.get("files", [])
    if isinstance(entry, dict)
):
    fail(".version-bump.json must update .kimi-plugin/plugin.json version")

# Fields the current Kimi Code plugin docs do not support; they surface as
# diagnostics and are ignored, so they must never ship in the manifest.
unsupported_fields = ["tools", "apps", "inject", "configFile", "config_file", "bootstrap"]
present = sorted(field for field in unsupported_fields if field in manifest)
if present:
    fail("unsupported Kimi runtime fields present: " + ", ".join(present))

print("Kimi Code plugin manifest looks good")
PY
