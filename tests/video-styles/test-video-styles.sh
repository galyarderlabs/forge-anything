#!/usr/bin/env bash
# The video-styles catalog, per-style direction files, and example stories
# must cover exactly the same set of style ids, and the MIT license and
# attribution must ship with the skill.
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
SKILL="$SCRIPT_DIR/../../.agents/skills/video-styles"

catalog_ids=$(grep -oE '^### `[a-z0-9-]+`' "$SKILL/references/catalog.md" | tr -d '#` ' | sort)
style_ids=$(ls "$SKILL/references/styles" | sed 's/\.md$//' | sort)
example_ids=$(ls "$SKILL/examples" | sed 's/\.story\.js$//' | sort)

[ "$catalog_ids" = "$style_ids" ] || { echo "FAIL: catalog ids != references/styles ids" >&2; diff <(echo "$catalog_ids") <(echo "$style_ids") >&2; exit 1; }
[ "$catalog_ids" = "$example_ids" ] || { echo "FAIL: catalog ids != examples ids" >&2; diff <(echo "$catalog_ids") <(echo "$example_ids") >&2; exit 1; }
count=$(echo "$catalog_ids" | wc -l | tr -d ' ')
[ "$count" -eq 66 ] || { echo "FAIL: expected 66 styles, got $count" >&2; exit 1; }
grep -q "MIT License" "$SKILL/LICENSE-reel-skills" || { echo "FAIL: MIT license missing" >&2; exit 1; }
grep -q "satyaxbt/reel-skills" "$SKILL/SKILL.md" || { echo "FAIL: attribution missing from SKILL.md" >&2; exit 1; }
echo "PASS: video-styles catalog, direction files, and examples agree on 66 styles"
