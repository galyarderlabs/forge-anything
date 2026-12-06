#!/usr/bin/env python3
"""Strict-parse every Markdown frontmatter block in the repo.

Pi rejects frontmatter that Claude Code's loader tolerates: an unquoted
`description:` value containing ": " is not a valid YAML plain scalar, and
a strict parser fails the whole file (three such files broke Pi skill
loading in Dec 2026 while Claude kept working). This script fails on any
such file so a bad frontmatter never ships again.

Scope: every *.md file under the repo root, excluding .git, target,
node_modules, and .venv. A file counts when its first line is `---` and a
closing `---` follows; the block between them must parse with
yaml.safe_load. .codex/agents/ is TOML, not Markdown, so it is outside
this check by construction. Requires PyYAML (preinstalled on the
GitHub-hosted ubuntu runners and on most dev machines).
"""

import os
import sys

try:
    import yaml
except ImportError:
    print("check-frontmatter: PyYAML is required (pip install pyyaml)", file=sys.stderr)
    sys.exit(2)

REPO_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SKIP_DIRS = {".git", "target", "node_modules", ".venv", "__pycache__"}


def frontmatter_block(lines):
    """Return the frontmatter lines of a file, or None when it has none."""
    if not lines or lines[0].strip() != "---":
        return None
    for i in range(1, len(lines)):
        if lines[i].strip() == "---":
            return lines[1:i]
    return None


def main():
    checked = 0
    failures = []
    for dirpath, dirnames, filenames in os.walk(REPO_ROOT):
        dirnames[:] = [d for d in dirnames if d not in SKIP_DIRS]
        for filename in sorted(filenames):
            if not filename.endswith(".md"):
                continue
            path = os.path.join(dirpath, filename)
            with open(path, encoding="utf-8", errors="replace") as f:
                lines = f.readlines()
            block = frontmatter_block(lines)
            if block is None:
                continue
            checked += 1
            try:
                yaml.safe_load("".join(block))
            except yaml.YAMLError as exc:
                first = str(exc).splitlines()[0] if str(exc) else "YAML error"
                failures.append((os.path.relpath(path, REPO_ROOT), first))

    for path, error in failures:
        print(f"FAIL {path}: {error}")
    print(f"check-frontmatter: {checked} frontmatter blocks, {len(failures)} invalid")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
