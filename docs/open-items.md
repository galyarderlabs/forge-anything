# Open items: Forge Anything

The full list of everything not done yet, in one place. Update it when
an item closes or changes. Sources: the curation plan, ROADMAP, PRD,
GitHub issues, and Galih's calls.

## Contents / curation (blocks the release)

- [ ] Curation plan decisions: Q1-Q5 and Q9 ANSWERED and executed
  25 Nov 2026 (Galih 16:16: 7 new departments, cut 28 + narrow 4,
  41 drafts applied). Q6 (trading cluster 2 agents, defi-audit stays
  with security-guardian) and Q13 (video-analyst stays separate)
  ANSWERED 25 Nov 2026 (Galih 16:47). Still open: Q14 (first design
  slice; answered in practice by waves 1-5 in order). Q15 ANSWERED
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
  templates DONE: 17 departments seeded.
- [x] Forge value paragraph on all 176 skills: DONE 26 Nov 2026
  (Galih 07:18: the value is mandatory, add it). The 67 pre-curation
  skills got their `## The Forge Mark` (commit f433f8f1); the value is
  carried in substance on all 176. Verified 29 Nov 2026: the
  `## The Forge Mark` heading is on 167/176; the 9 wave-1 skills
  (accounting-core, contract-review, defi-audit, evidence-strategy,
  exchange-data, grc-core, marketing-core, prd-flow, vc-fundraising)
  carry it under `## How this skill carries the Forge value` instead.
  The bootstrap file was trimmed to stay under the 10,000-char Hermes
  limit (9,978 assembled, measured 28 Nov 2026).
- [ ] Scaffold curated lists (32 skills / 17 agents) still from issue
  #212 (closed), pre-registry. A re-derivation proposal exists
  (24 agents / 37 skills, 26 Nov 2026). Changes when the plan is
  approved.
- [x] Registry v20 saved as the standard (25 Nov 2026, full file
  received, 121 rows counted). Replaces v15.
- [x] Registry URLs without sources: all 6 (v14 data-scientist,
  sql-queries, dbt, meeting-notes; v15 zapier-workflows,
  biohacking-advisor) now have URLs in v20, all checked HTTP 200
  on 25 Nov 2026.
- [ ] Registry URL problems recorded in the review, live-checked
  29 Nov 2026 (rag-architect 404, community-management 410 Gone,
  n8n-conventions 404, Locke & Latham Stanford PDF 404,
  fitness-nutrition connection failed from this VM, last clean reading
  HTTP 500 on 25 Nov 2026). The registry text is verbatim, so the URLs
  are not edited in place; the correct paths live in the review and
  the plan.
- [ ] Registry rekap count discrepancy (118 claimed vs 121 counted;
  4 restores claimed vs 7 named). Recorded in the review; needs a
  closure sweep before the NOL GAP claim is trusted.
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
- [ ] Banned-term cleanup in skill/agent/command bodies (recounted
  29 Nov 2026, case-insensitive file count): Obsidian (32 files),
  Linear (40), sequentialthinking/context7 (1). Down from 37/47/3 on
  25 Nov 2026; still non-zero, so the cleanup is still open.
- [ ] Skill quality review not wired into CI. `scripts/review-new-skills.sh`
  exists but no workflow or smoke check calls it (verified 29 Nov 2026).

## MCP + CLI

- [ ] MCP full tool set (OpenCode 24 tools as base plus Forge
  additions). Now 4 tools (`list_skills`, `read_skill`, `read_command`,
  `scaffold`), live-tested 29 Nov 2026. Stdio-only, no HTTP transport
  or auth, no deploy subcommand. Needs a design go.
- [x] Agent-read MCP tool — CLOSED 26 Nov 2026 (Galih's order: only
  its own test called it; a skills-only MCP is coherent). The tool is
  removed, not open. MCP now 4 tools: `list_skills`, `read_skill`,
  `read_command`, `scaffold`.
- [ ] MCP company import tool. Now CLI-only.
- [ ] MCP HTTP transport + auth (now stdio-only). Needed for deploy.
- [ ] CLI deploy (Cloudflare tunnel, domain auto settings, URL, key
  generation). Needs HTTP transport first.
- [ ] Company import does not surface company skills/agents at the
  project root.

## Release

- [ ] First public release tag. Contents verified against code
  29 Nov 2026 (176 skills, 54 agents, 29 commands, CI 4/4,
  `release.sh --check` pass); the tag itself still waits on Galih's
  word (Galih, 25 Nov 2026: no release while the contents are not
  yet right). Open against the release: the Forge Mark heading is on
  167/176 skills (the other 9 carry the value under a different
  heading), banned terms remain (Obsidian 32, Linear 40,
  sequentialthinking/context7 1), curated lists are pre-registry
  (32/17), the MCP is 4 tools against the full-scope direction, and
  the version is undecided (3.0.2 as-is or 3.1.0). CHANGELOG [3.0.2]
  now carries the full entry (29 Nov 2026); release notes must come
  from it, because 0 merge commits since v3.0.0 leave
  `--generate-notes` empty.
- [ ] `--from-release` untestable until the first binary release.

## Hooks + issues

- [x] Codex hook fire proof. DONE 29 Nov 2026 (commit a8f7e3c5): the
  `.codex/hooks.json` contract was fixed (nested `hookSpecificOutput`)
  and the TUI canary answered FORGE-BOOTSTRAP-SEEN. Note: `codex exec`
  never fires SessionStart hooks; canary runs must use the
  interactive TUI.
- [ ] Dec 6 canary-retry cron is obsolete. The hook is already proven
  (29 Nov 2026) and its method (`codex exec`) cannot fire the hook.
  If it runs it reports a false NO-BOOTSTRAP. Cancel or fix it,
  Galih's call.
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
- [ ] #205 end-to-end example, #19 awesome-codex-plugins listing.

## Other

- [ ] Plain landing page. Not started.
- [ ] Backups in `~/workspace/forge-anything-unclear-docs/`. Keep or
  delete, Galih's call.
- [ ] Three install refs accepted as-is (OMP short name, Copilot
  marketplace, Cursor listing). Galih tests OMP himself.
