#!/usr/bin/env bash
# Test: OpenCode command registration
# Verifies the plugin's setup registers all 30 rendered commands as native
# OpenCode slash commands (ctx.command.transform), from .opencode/commands/*.md.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"

echo "=== Test: OpenCode command registration ==="

if ! command -v node >/dev/null 2>&1; then
    echo "  [SKIP] node not on PATH"
    exit 0
fi

if node --test "$SCRIPT_DIR/test-plugin-commands.mjs" 2>&1; then
    echo "  [PASS] All 30 commands registered as native OpenCode commands"
else
    echo "  [FAIL] Command registration test failed"
    exit 1
fi

echo ""
echo "=== Command registration tests passed ==="
