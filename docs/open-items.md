# Open items: Forge Anything

The full list of everything not done yet, in one place. Update it when
an item closes or changes. Sources: the curation plan, ROADMAP, PRD,
GitHub issues, and Galih's calls.

## Contents / curation (blocks the release)

- [x] Curation plan decisions: Q1-Q5 and Q9 ANSWERED and executed
  25 Nov 2026 (Galih 16:16: 7 new departments, cut 28 + narrow 4,
  41 drafts applied). Q6 (trading cluster 2 agents, defi-audit stays
  with security-guardian) and Q13 (video-analyst stays separate)
  ANSWERED 25 Nov 2026 (Galih 16:47). Q14 ANSWERED in practice by
  waves 1-5 in order (closed 2 Dec 2026). Q15 ANSWERED
  28 Nov 2026 (Galih: build 5 first, /research, /trade,
  /analyze-video, /design, /automate; the other 13 wait). Q17 (A16
  split stands: agent-ops to Infrastructure, gamedev to Creative,
  scientific to Knowledge).
  Q17 agents ANSWERED 25 Nov 2026 (Galih 17:24): ai-researcher folds
  into research, team-orchestrator folds into forge-specialist
  (56 agents become 54); agent-ops, game-developer and
  scientific-researcher stay separate.
- [x] Curation execution (LAST work): agent folders DONE 26 Nov 2026
  (Galih 13:02: "lanjut, bikin folder agent"): 54 folders, each
  README.md + SOUL.md + MEMORY.md (files fully capitalized 26 Nov 2026;
  folders stay lowercase slugs); 41 old single .md files removed;
  forge-cfo-coo split, 6 agents merged into software-engineer,
  renames videomaker + qa-engineer applied, ai-researcher and
  team-orchestrator folded (no folders). Souls restructured per agent
  26 Nov 2026 (16 section patterns, Receive first dropped); READMEs +
  MEMORY.md fixed 27 Nov 2026 (fb352a39: Research source lines removed,
  "Galih" 0 occurrences in agents/, MEMORY.md 4 patterns by value);
  souls checked against the skill sources of the skills each agent holds 27 Nov 2026
  (skill research, not agent research; 46 of 54 rewritten: wrong severity scales and missing frameworks
  fixed, e.g. code-reviewer now Critical/Required/Optional/Nit with
  the five-dimension framework; 8 no-registry-row agents unchanged).
  Composition block added to all 54 souls 27 Nov 2026 (83d29725):
  Invoke directly when / Invoke via / Do not invoke from another
  agent; dispatch map read from all 29 command files. Three commands
  repointed at successor agents the same day: /clean to
  software-engineer, /video to videomaker, /cybersecurity to perseus
  (offensive job; the old defensive reviewer was a mismatch, and the
  repo's own /cto prose sends offensive simulation to perseus). Five
  commands built 28 Nov 2026 (Q15: /research, /trade, /analyze-video,
  /design, /automate), plus /log the same day (dispatches doc-updater):
  12 commands now dispatch an agent. /log closes the decision-logging
  gap: the workflow requires decision logs and the template existed,
  but no command invoked it. Agents without a command of their own
  are reached as subagents through commands, so no 1:1 command per
  agent is needed. cfo.md frontmatter
  still says forge-cfo-coo; the whole-file CFO/COO split is a
  decision, not a rename.
  Release skill prose rewrite DONE 27 Nov 2026 (release +
  release-changelog rewritten from the real flow;
  docker-onboard-smoke.sh 18 to 17 agents fixed). Skills part
  DONE 26 Nov 2026:
  115 Forge-native designs written, 115 in the repo. community-ops
  completed 26 Nov 2026 (Galih 07:38: replacement source
  coreyhaines31/community-marketing v2.0.5, dead absolutelyskilled
  URL replaced). Scaffold department
  templates DONE: 17 departments seeded. cfo.md split DONE
  29 Nov 2026: `commands/cfo.md` is CFO-only (`forge-cfo`) and
  `commands/coo.md` is new (`forge-coo`); 30 commands, renders in
  sync, no leftover combined name.
- [x] Forge value paragraph on all 176 skills: DONE 26 Nov 2026
  (Galih 07:18: the value is mandatory, add it). The 67 pre-curation
  skills got their `## The Forge Mark` (commit f433f8f1); the value is
  carried in substance on all 176. Heading fixed 29 Nov 2026: the
  9 wave-1 skills (accounting-core, contract-review, defi-audit,
  evidence-strategy, exchange-data, grc-core, marketing-core,
  prd-flow, vc-fundraising) had the value under
  `## How this skill carries the Forge value`; the heading is now
  `## The Forge Mark` on 176/176.
  The bootstrap file was trimmed to stay under the 10,000-char Hermes
  limit (9,978 assembled, measured 28 Nov 2026).
- [x] Scaffold curated lists (32 skills / 17 agents) still from issue
  #212 (closed), pre-registry. Applied 29 Nov 2026 per the 26 Nov
  proposal: 37 skills, 24 agents (5 skills and 8 agents added,
  super-architect out of the curated set). Count assertions updated
  in the scaffold tests, CLI tests, Rust workflow, and onboard smoke
  script; gates green.
- [x] Registry v20 saved as the standard (25 Nov 2026, full file
  received, 121 rows counted). Replaces v15.
- [x] Registry URLs without sources: all 6 (v14 data-scientist,
  sql-queries, dbt, meeting-notes; v15 zapier-workflows,
  biohacking-advisor) now have URLs in v20, all checked HTTP 200
  on 25 Nov 2026.
- [x] Registry URL problems recorded in the review, live-checked
  29 Nov 2026 and fixed the same day: rag-architect (correct path,
  HTTP 200), community-management 410 Gone (replaced by
  community-marketing, HTTP 200), n8n-conventions 404 (replaced by
  n8n-skills, HTTP 200), Locke & Latham Stanford PDF 404 (replaced
  by the DOI, verified through Crossref), fitness-nutrition
  (verified live, HTTP 200).
- [x] Registry rekap count discrepancy (118 claimed vs 121 counted;
  4 restores claimed vs 7 named). Closed 29 Nov 2026: the main table
  holds 121 value rows (138 data rows minus 17 department headers),
  matching the rekap claim of 114 post-audit plus 7 named restores.
- [x] `skills/social-content/references/reverse-engineering.md` leaked
  sections (Technical Integrity, Corporate Reporting). Resolved by
  deletion: the whole `social-content` skill was cut 25 Nov 2026,
  the file no longer exists.
- [x] Pi bootstrap reads `skills/forge` (818 KB) instead of
  `using-forge-anything` (8 KB). FIXED 25 Nov 2026:
  `.pi/extensions/forge-anything.ts` now loads
  `skills/using-forge-anything/SKILL.md`; Pi test 6/6 passing.
- [x] Bundle drift (6 of 10 bundles did not match sync-bundles.py
  regen): resolved by DELETION, not regen, 25 Nov 2026 — all 18 bundle
  dirs + `scripts/sync-bundles.py` removed (commit 4ad7ac51);
  `skills.json` regenerated to 176 entries, 0 bundles. Scaffold source
  marker moved to `skills/using-forge-anything/SKILL.md`.
- [x] Banned-term cleanup in skill/agent/command bodies (recounted
  29 Nov 2026, case-insensitive file count): Obsidian 32 files to 9
  (only Obsidian-specific skills and the obsidian-architect agent),
  Linear 40 to 27 (only the ordinary word remains),
  sequentialthinking/context7 to 0.
- [x] Skill quality review not wired into CI. Wired 29 Nov 2026:
  `scripts/review-new-skills.sh` repaired (the old Tessl + dead
  `engineering/` auditor paths could never pass) and runs `--all`
  in the smoke-test workflow. 176/176 skills pass.

## MCP + CLI

- [x] MCP full tool set (OpenCode 24 tools as base plus Forge
  additions). DONE 29 Nov 2026: 32 tools (`list_skills`, `read_skill`,
  `read_command`, `scaffold`, the OpenCode 24, `lsp`, `plan`,
  `execute`, `task-status`), std-only, local-only. Gates green
  (fmt, clippy, 46 forge tests), live-verified (`tools/list` returns
  all 32, `webfetch` works). Stdio-only, no HTTP transport or auth,
  no deploy subcommand.
- [x] Agent-read MCP tool — CLOSED 26 Nov 2026 (Galih's order: only
  its own test called it; a skills-only MCP is coherent). The tool is
  removed, not open. MCP now 33 tools.
- [x] MCP company import tool. DONE 2 Dec 2026: the `company_import` MCP tool (33 tools) shares the CLI's import code, so an agent connected over MCP imports exactly what the CLI imports (same validation, same copy, same summary). Gates green (99 forge tests).
- [x] Imported companies are readable (list + read). DONE 2 Dec 2026: the `list_companies` and `read_company` MCP tools (35 tools) share the CLI's `company list` / `company read` code, so an agent connected over MCP lists and reads exactly what the CLI lists and reads (same output). The import alone was a validated copy no tool read; the gap was found by reading the code, and the fix is the read path, not a new claim. Gates green (110 forge tests).
- [x] MCP HTTP transport + auth. DONE 1 Dec 2026: `forge-anything
  mcp --http` serves the same JSON-RPC at `POST /mcp` (plus
  `GET /health`), always behind a bearer token (`--auth-token` or
  `FORGE_MCP_TOKEN`). Std-only, no new dependencies. Gates green
  (fmt, clippy, 69 forge tests), live-verified (initialize, tools/list
  returns all 32, tools/call works; 401 without and with a wrong
  token).
- [x] CLI deploy (Cloudflare tunnel, domain auto settings, URL, key
  generation). DONE 1 Dec 2026: `forge-anything deploy --domain
  <host>` creates a tunnel for the user's own Cloudflare account over
  the API, sets the DNS CNAME, generates the bearer token, saves state
  to `~/.config/forge-anything/deploy-<name>.json` (mode 0600), and
  runs the MCP server plus cloudflared side by side. `--dry-run`
  prints the whole plan with the token redacted. Nothing is tied to
  the maintainer or any one account, domain, or token. Docs:
  `docs/DEPLOY.md`. Gates green, dry-run live-verified. Updated in
  4.4.0 (1 Dec 2026): fully automatic, no keys typed — `cloudflared`
  login once via browser, tunnel find-or-create, automatic DNS, the
  CLI generates the token, two systemd user services keep it running,
  and the public URL is verified; `mcp --http` with no token
  generates and saves its own.
- [x] MCP OAuth shim for browser-based clients. DONE 1 Dec 2026:
  `forge-anything mcp --http` carries a minimal OAuth 2.1 shim
  (discovery metadata, dynamic client registration, authorize screen,
  token endpoint), ported from the behavior the operator's own VPS
  MCP shim already proved against Gemini. The authorize screen asks
  for the bearer token as the secret (or `FORGE_OAUTH_SECRET`);
  every code exchange returns the bearer token itself; codes are
  single-use, 5 minutes. `deploy` passes `--public-url` so the
  metadata advertises the deployed hostname. Gates green (fmt,
  clippy, 88 forge tests), live-verified end to end (register,
  authorize, token, MCP call with the exchanged token).
- [x] Company import does not surface company skills/agents at the
  project root. CLOSED 2 Dec 2026: deliberate design — the imported
  package stays whole under company/<slug>/, per Galih; not a defect,
  no surfacing mechanism to decide.

## Release

- [x] First public release tag. DONE 29 Nov 2026: v3.1.0, tag pushed,
  release workflow success, GitHub release live with 5 archives plus
  SHA256SUMS and notes from the CHANGELOG entry. Install verified
  (pinned 3.1.0 and plain latest both print v3.1.0); the released
  binary serves all 32 MCP tools.
- [x] `--from-release` untestable until the first binary release.
  DONE 29 Nov 2026: `docker-onboard-smoke.sh --from-release 3.1.0`
  passed (install + version + smoke + scaffold, 37 skills, 24 agents,
  30 commands, 537 files).

## Hooks + issues

- [x] Codex hook fire proof. DONE 29 Nov 2026 (commit a8f7e3c5): the
  `.codex/hooks.json` contract was fixed (nested `hookSpecificOutput`)
  and the TUI canary answered FORGE-BOOTSTRAP-SEEN. Note: `codex exec`
  never fires SessionStart hooks; canary runs must use the
  interactive TUI.
- [x] Dec 6 canary-retry cron is obsolete. DELETED 29 Nov 2026.
  The hook is already proven (29 Nov 2026) and its method
  (`codex exec`) cannot fire the hook, so it would have reported a
  false NO-BOOTSTRAP.
- [x] #213 Dependabot ws (high CVE-2026-48779, medium CVE-2026-45736).
  CLOSED 25 Nov 2026: the vulnerable `ws` copy lived only in the
  vendored `tests/brainstorm-server/node_modules/` for the skipped
  brainstorm-server tests; that directory was deleted, so `ws` is gone
  from the repo entirely. The brainstorm server itself (Node built-ins
  only) was kept.
- [x] #206 personas/ — CLOSED 25 Nov 2026: the live docs no longer
  describe `personas/` as canonical runtime (only the historical
  CHANGELOG.md / RELEASE-NOTES.md mention it, and history is not
  rewritten); the only other mention was this file's own list.
- [x] #207 CI parity — CLOSED 25 Nov 2026: `sync-skills-manifest.py`
  gained a `--check` mode (exit 1 on drift, changes nothing) wired into
  the smoke-test workflow; the old docs/skills/ and integrations/
  mirrors the issue cited are already deleted, and plugin versions were
  already checked.
- [x] #205 end-to-end example, #19 awesome-codex-plugins listing.
  DONE 29 Nov 2026: `docs/end-to-end-example.md` (one Engineering
  mission, Ideas to Give back) is written and linked from the roadmap
  and how-it-works; #19 is PR #818 on
  awesome-codex-plugins, open.

## Other

- [x] Landing page. DONE: the Astro site in `web/` is live at
  https://galyarderlabs.github.io/forge-anything/ and linked from the
  README; the old plain `landing/index.html` was removed 27 Dec 2026.
- [x] Backups in `~/workspace/forge-anything-unclear-docs/`. Deleted
  29 Nov 2026 (recoverable trash, 30 days).
- [x] Three install refs accepted as-is (OMP short name, Copilot
  marketplace, Cursor listing). OMP tested by Galih himself
  (27 Dec 2026); Copilot/Cursor unused by him and accepted
  as-is.
- [x] Codex SessionStart bootstrap has no home in the scaffold anymore
  (2 Dec 2026: the scaffold is the project, nothing harness-specific, so
  `.codex/hooks.json` + `hooks/session-start` no longer ship in it). The
  wiring is written per the Codex docs and source (`.codex-plugin/plugin.json`
  points at `hooks/hooks-codex.json`, which runs
  `bash "${PLUGIN_ROOT}/hooks/session-start" codex`; the manifest entry
  also stops Codex auto-discovering `hooks/hooks.json`, which is the
  Claude Code hook). The hook is PROVEN to work, live, 2 Dec 2026: a
  plugin installed from a copy with the same manifest and hooks file
  but no root `plugin.json` shows SessionStart Installed 1 in `/hooks`,
  and the session-start bootstrap was in context at startup — the model
  quoted `## Forge Anything operating protocols` without calling any
  tool. DECIDED 2 Dec 2026: the root `plugin.json` was dropped, so the
  real plugin now resolves as Legacy and the hook fires on real
  installs. The research behind the decision: the hook is real, present
  value for every Codex session, while the portable manifest served only
  generic registries — every harness has its own native manifest, and a
  Claude canary the same day proved the plugin installs (4.7.0,
  enabled) and connects its MCP with no root manifest at all
  (`plugin:forge-anything:forge-anything: forge-anything mcp -
  ✔ Connected`, clean config, plugin from a copy with no root
  `plugin.json`). The version sync and smoke check no longer reference
  the root manifest. Post-drop canary, 2 Dec 2026: clean reinstall of
  the real plugin from committed main shows SessionStart Installed 1
  in `/hooks`, and the sharp probe quoted
  `## Forge Anything operating protocols` with no tool call — the hook
  fires on real installs. The project hook `.codex/hooks.json` stays as this
  repo's own.
