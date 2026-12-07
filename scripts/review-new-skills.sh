#!/usr/bin/env bash
# review-new-skills.sh  Review new/changed skills against the repo's real checks
#
# Usage:
#   ./scripts/review-new-skills.sh                    # Review all changed skills (vs main)
#   ./scripts/review-new-skills.sh .agents/skills/prd-flow   # Review specific skill
#   ./scripts/review-new-skills.sh --all              # Review ALL skills
#   ./scripts/review-new-skills.sh --threshold 80     # Set minimum Tessl score (default: 70)
#
# What it checks:
#   1. Structure: the repo's structure test (tests/skill-structure/test-skill-structure.sh).
#      Frontmatter name matches the directory, description present, referenced
#      files exist, no leaked home paths. This is the gate; it must pass.
#   2. Forge Mark: every skill in scope carries "## The Forge Mark".
#   3. Tessl: scored only when `tessl` is installed. When it is not installed
#      the Tessl step is skipped, never failed. A present Tessl score below
#      the threshold fails the review.
#
# The old Tessl + engineering/skill-tester + skill-security-auditor paths are
# gone: that tooling never existed in this repo, so the script scored every
# skill 0 and could never pass. This version only runs checks that exist.

set -euo pipefail

# HARDENED PATH RESOLUTION: Trace symlinks to the real framework source
REAL_PATH=$(readlink -f "$0")
SCRIPT_DIR="$(cd "$(dirname "$REAL_PATH")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

THRESHOLD="${THRESHOLD:-70}"
SKILL_DIRS=()
MODE="changed"

# Parse args
while [[ $# -gt 0 ]]; do
  case "$1" in
    --all)
      MODE="all"
      shift
      ;;
    --threshold)
      THRESHOLD="$2"
      shift 2
      ;;
    --help|-h)
      echo "Usage: $0 [--all] [--threshold N] [skill-dir ...]"
      echo ""
      echo "Options:"
      echo "  --all          Review all skills (not just changed ones)"
      echo "  --threshold N  Minimum Tessl score to pass (default: 70)"
      echo "  skill-dir      Specific skill directory to review"
      exit 0
      ;;
    *)
      SKILL_DIRS+=("$1")
      MODE="specific"
      shift
      ;;
  esac
done

# Determine which skills to review
if [ "$MODE" = "all" ]; then
  while IFS= read -r f; do
    dir=$(dirname "$f")
    # Command renders live in skills/ too: a root skill shadowing a
    # .agents/commands/<name>.md source is a command render, not a Forge
    # skill, so the Forge Mark check does not apply to it.
    if [ -f "$REPO_ROOT/.agents/commands/$(basename "$dir").md" ]; then
      continue
    fi
    SKILL_DIRS+=("$dir")
  done < <(find "$REPO_ROOT/skills" -maxdepth 2 -name SKILL.md | sed "s|^$REPO_ROOT/||" | sort)
elif [ "$MODE" = "changed" ] && [ ${#SKILL_DIRS[@]} -eq 0 ]; then
  echo "Detecting changed skills vs origin/main (committed, staged, and working tree)..."
  CHANGED=$( { git diff --name-only origin/main...HEAD 2>/dev/null; git diff --name-only 2>/dev/null; git diff --cached --name-only 2>/dev/null; } | sort -u || echo "")
  if [ -z "$CHANGED" ]; then
    echo "No changes detected. Use --all or specify a skill directory."
    exit 0
  fi
  SEEN=()
  while IFS= read -r file; do
    case "$file" in
      .agents/skills/*) dir=$(echo "$file" | cut -d'/' -f1-3) ;;
      *) continue ;;
    esac
    if [ -f "$REPO_ROOT/$dir/SKILL.md" ] && [[ ! " ${SEEN[*]:-} " =~ " $dir " ]]; then
      SKILL_DIRS+=("$dir")
      SEEN+=("$dir")
    fi
  done <<< "$CHANGED"
fi

if [ ${#SKILL_DIRS[@]} -eq 0 ]; then
  echo "No skills to review."
  exit 0
fi

echo "================================================================"
echo "  SKILL QUALITY REVIEW"
echo "  Tessl threshold: ${THRESHOLD}/100 (skipped when tessl is absent)"
echo "  Skills: ${#SKILL_DIRS[@]}"
echo "================================================================"
echo ""

# 1. Structure gate: the repo's real structure test, run once.
echo " Structure: running tests/skill-structure/test-skill-structure.sh ..."
STRUCT_OK=1
STRUCT_LOG=$(bash "$REPO_ROOT/tests/skill-structure/test-skill-structure.sh" 2>&1) || true
if echo "$STRUCT_LOG" | grep -q "^Passed: .*  Failed: 0"; then
  STRUCT_OK=0
  echo "$STRUCT_LOG" | tail -1
else
  echo "  Structure test FAILED:"
  echo "$STRUCT_LOG" | tail -5
fi
echo ""

# 2. Tessl availability, decided once.
if command -v tessl &>/dev/null; then
  TESSL_AVAILABLE=1
else
  TESSL_AVAILABLE=0
  echo " Tessl: not installed, skipped (npm install -g tessl to enable scoring)"
  echo ""
fi

PASS_COUNT=0
FAIL_COUNT=0
RESULTS=()

for skill_dir in "${SKILL_DIRS[@]}"; do
  if [ ! -f "$REPO_ROOT/$skill_dir/SKILL.md" ]; then
    echo "  $skill_dir  no SKILL.md, skipping"
    continue
  fi

  echo " $skill_dir "
  SKILL_FAIL=0

  # 2. Forge Mark heading.
  if grep -q "^## The Forge Mark" "$REPO_ROOT/$skill_dir/SKILL.md"; then
    echo "   Forge Mark: present"
  else
    echo "   Forge Mark: MISSING"
    SKILL_FAIL=1
  fi

  # 3. Tessl score, only when installed.
  TESSL_SCORE=""
  if [ "$TESSL_AVAILABLE" -eq 1 ]; then
    TESSL_JSON=$(tessl skill review "$REPO_ROOT/$skill_dir" --json 2>/dev/null || echo '{}')
    TESSL_SCORE=$(echo "$TESSL_JSON" | python3 -c "
import sys, json
try:
    d = json.load(sys.stdin)
    print(d.get('review', {}).get('reviewScore', 0))
except Exception:
    print(0)
" 2>/dev/null || echo "0")
    if [ "$TESSL_SCORE" -ge "$THRESHOLD" ]; then
      echo "   Tessl:    ${TESSL_SCORE}/100"
    else
      echo "   Tessl:    ${TESSL_SCORE}/100  BELOW THRESHOLD"
      SKILL_FAIL=1
    fi
  fi

  if [ "$SKILL_FAIL" -eq 0 ]; then
    PASS_COUNT=$((PASS_COUNT + 1))
    RESULTS+=(" $skill_dir: pass")
  else
    FAIL_COUNT=$((FAIL_COUNT + 1))
    RESULTS+=("  $skill_dir: FAIL")
  fi

  echo ""
done

echo "================================================================"
echo "  SUMMARY"
echo "================================================================"
for r in "${RESULTS[@]}"; do
  echo "  $r"
done
echo ""
if [ "$STRUCT_OK" -eq 0 ]; then
  echo "  Structure: pass"
else
  echo "  Structure: FAIL"
fi
echo "  Pass: $PASS_COUNT | Fail: $FAIL_COUNT"
echo "================================================================"

if [ "$STRUCT_OK" -ne 0 ] || [ "$FAIL_COUNT" -gt 0 ]; then
  exit 1
fi
