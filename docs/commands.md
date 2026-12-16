# Commands

A command is the operator's one-line entry point. You type it, the work starts. A command dispatches one or more agents as subagents, and each agent reads the skills named in its soul to do the work. Some commands run a skill directly instead of dispatching an agent. Role commands speak to a lead agent. There is no one-to-one map between commands and agents: one command fans out to several agents, and an agent without a command of its own is reached as a subagent through a command, or invoked directly by naming it. The full agent list is in [`.agents/agents/`](../.agents/agents/), the full skill list in [`.agents/skills/`](../.agents/skills/).

The commands below follow the workflow: Ideas, Goal, Ship, Earn, Give back, with plan, build, verify as the inner loop of Ship. One command, `/log`, serves every stage, so it has its own section at the end.

## Commands on every harness

The source is `.agents/commands/*.md` (the Claude Code format). `scripts/sync-commands.py` renders every harness's native form from it, and `--check` in CI keeps the renders in sync. The same 30 commands work everywhere:

- **Claude Code:** `.agents/commands/*.md` via `.claude-plugin/plugin.json`.
- **Pi / OMP:** the extension registers each command with `registerCommand`.
- **OpenCode:** the plugin registers each command with `ctx.command.transform` from `.opencode/commands/*.md`.
- **Cursor:** `.cursor/commands/*.md`.
- **Antigravity:** `skills/<name>/SKILL.md` — one plugin skill per command, typed as `/<name>`. Antigravity has no commands primitive; plugin skills are the slash commands (its legacy `.toml` commands convert to skills at import). The `.toml` renders are gone: no supported harness loads them.
- **Copilot CLI:** `.github/extensions/forge-anything/extension.mjs`.
- **Hermes:** the plugin registers each command with `ctx.register_command`.
- **Codex:** no slash commands exist there (custom prompts are deprecated and local-only). Commands reach Codex through the MCP (`read_command`) and the skills.

The renders rewrite one line: the trailing `**Note**` that names a `forge-anything:` agent or skill becomes a plain instruction to read the agent soul or skill file. Everything else is copied unchanged. The scaffold ships no commands: a project starts with the empty `.agents/commands/` layout; the harness forms live in the repo for the plugins, and the commands reach a harness through the plugin's MCP server.

## Ideas

A spark becomes something worth building. Most of Ideas is a conversation, not a typed job. The one command here grounds the idea in evidence before anything is planned.

### [/research](../.agents/commands/research.md)

- **When:** a topic needs grounding from the live web before a decision.
- **Agent:** [`research`](../.agents/agents/research/SOUL.md)
- **Example:** `/research compare RAG vs fine-tuning for Niyatna, sources from the last 30 days`
- **Most valuable:** every claim carries a citation you can open, so the research is checkable, not asserted.
- **Expected output:** a grounded summary with citations, or a structured dataset from search.

## Goal

Say what you want in plain words, then plan it. The Goal agent, [`product-manager`](../.agents/agents/product-manager/SOUL.md), has no command of its own; it is reached by naming it directly, and `/plan` carries the planning skill.

### [/plan](../.agents/commands/plan.md)

- **When:** requirements are clear enough to turn into a plan.
- **Skill:** [`writing-plans`](../.agents/skills/writing-plans/SKILL.md)
- **Example:** `/plan build an image-generation endpoint from scratch`
- **Most valuable:** the plan is vertical slices with risks assessed, so work starts on something that runs.
- **Expected output:** a step-by-step implementation plan with vertical slices and a risk assessment.

### [/linear](../.agents/commands/linear.md)

- **When:** a PRD is done and needs breaking into trackable work.
- **Agent:** none named in the file.
- **Example:** `/linear split this PRD into epics and issues`
- **Most valuable:** the PRD becomes work you can track instead of a document you reread.
- **Expected output:** Linear epics and issues.

### [/ceo](../.agents/commands/ceo.md)

- **When:** a direction call is needed.
- **Agent:** [`forge-ceo`](../.agents/agents/forge-ceo/SOUL.md) (role persona; no dispatch statement in the file)
- **Example:** `/ceo what should Forge focus on this month`
- **Most valuable:** one accountable voice for direction.
- **Expected output:** the CEO's decision and reasoning.

### [/cfo](../.agents/commands/cfo.md)

- **When:** financial state, runway, or ROI needs judging.
- **Agent:** [`forge-cfo`](../.agents/agents/forge-cfo/SOUL.md) (role persona; CFO-only since the 29 Nov 2026 split, `/coo` is the new COO command)
- **Example:** `/cfo how long is our runway`
- **Most valuable:** finance state with runway and ROI, not vibes.
- **Expected output:** a financial state assessment.

### [/coo](../.agents/commands/coo.md)

- **When:** delivery, uptime, or the compliance gate needs judging.
- **Agent:** [`forge-coo`](../.agents/agents/forge-coo/SOUL.md) (role persona; new command from the 29 Nov 2026 split)
- **Example:** `/coo is delivery on track and is the compliance gate clear`
- **Most valuable:** delivery, uptime, and cadence current and checkable, with the compliance gate enforced before any feature handling user data runs.
- **Expected output:** an operational state assessment with a Clear or Block verdict.

### [/cmo](../.agents/commands/cmo.md)

- **When:** marketing and growth direction needs judging.
- **Agent:** [`forge-cmo`](../.agents/agents/forge-cmo/SOUL.md) (role persona; no dispatch statement in the file)
- **Example:** `/cmo how do we position the launch`
- **Most valuable:** positioning tied to the audience, not generic marketing.
- **Expected output:** marketing direction and reasoning.

### [/cto](../.agents/commands/cto.md)

- **When:** a technical direction or architecture call is needed.
- **Agent:** [`forge-cto`](../.agents/agents/forge-cto/SOUL.md) (role persona; no dispatch statement in the file)
- **Example:** `/cto should we adopt <technology> for the gateway`
- **Most valuable:** technical calls with the tradeoff stated.
- **Expected output:** a technical decision and reasoning.

## Ship

Plan it, build it, check it against evidence, ship it. This is the inner loop, and it holds most of the commands, because it holds most of the typed work.

### [/triage](../.agents/commands/triage.md)

- **When:** a bug or issue has an unknown root cause.
- **Skill:** [`systematic-debugging`](../.agents/skills/systematic-debugging/SKILL.md)
- **Example:** `/triage login fails on the laptop`
- **Most valuable:** root cause first, fix plan second, so the fix lands on the real cause.
- **Expected output:** the root cause and a fix plan.

### [/build-fix](../.agents/commands/build-fix.md)

- **When:** a build error, a TypeScript error, or a test failure.
- **Skill:** [`systematic-debugging`](../.agents/skills/systematic-debugging/SKILL.md)
- **Example:** `/build-fix cargo test fails in cli.rs`
- **Most valuable:** minimal diffs, test first.
- **Expected output:** a diagnosis and a fix with a minimal diff.

### [/tdd](../.agents/commands/tdd.md)

- **When:** building a feature test first.
- **Skill:** [`test-driven-development`](../.agents/skills/test-driven-development/SKILL.md)
- **Example:** `/tdd build function <function-name>`
- **Most valuable:** a failing test exists before the fix, so the test proves something.
- **Expected output:** a failing test, then minimal implementation that passes, at 80 percent coverage or more.

### [/e2e](../.agents/commands/e2e.md)

- **When:** a feature is done and needs end-to-end proof before it counts as complete.
- **Skills:** [`verification-before-completion`](../.agents/skills/verification-before-completion/SKILL.md) and [`systematic-debugging`](../.agents/skills/systematic-debugging/SKILL.md)
- **Example:** `/e2e the checkout flow`
- **Most valuable:** the user journey is proven in a real run, not asserted from unit tests.
- **Expected output:** Playwright user-journey tests run, with a verification report.

### [/review](../.agents/commands/review.md)

- **When:** changes are ready for review.
- **Agent:** [`code-reviewer`](../.agents/agents/code-reviewer/SOUL.md)
- **Example:** `/review this PR against the PRD and the design system`
- **Most valuable:** a principal-level verdict with severity (Critical, Required, Optional, Nit) and APPROVE or REQUEST CHANGES, judged against the PRD and the design system.
- **Expected output:** a review with severities and a verdict.

### [/clean](../.agents/commands/clean.md)

- **When:** dead code and duplicates pile up.
- **Agent:** [`software-engineer`](../.agents/agents/software-engineer/SOUL.md)
- **Example:** `/clean remove the dead code in this repo`
- **Most valuable:** the codebase stays maintainable, and deletions are the deliverable.
- **Expected output:** unused code removed and duplicates consolidated.

### [/docs](../.agents/commands/docs.md)

- **When:** docs drifted from the code.
- **Skill:** [`doc-maintenance`](../.agents/skills/doc-maintenance/SKILL.md)
- **Example:** `/docs sync the README with the code`
- **Most valuable:** docs stay true to what shipped.
- **Expected output:** READMEs and codemaps updated and in sync with the source.

### [/deploy](../.agents/commands/deploy.md)

- **When:** shipping to Vercel, Docker, or AWS.
- **Agent:** [`devops-engineer`](../.agents/agents/devops-engineer/SOUL.md)
- **Example:** `/deploy to Vercel`
- **Most valuable:** the deployment is automated end to end, not a manual checklist.
- **Expected output:** the deployment done.

### [/release](../.agents/commands/release.md)

- **When:** launching, bumping a version, writing a changelog.
- **Skills:** [`finishing-a-development-branch`](../.agents/skills/finishing-a-development-branch/SKILL.md) and [`writing-skills`](../.agents/skills/writing-skills/SKILL.md)
- **Example:** `/release prepare the <next-version> launch`
- **Most valuable:** version, changelog, and launch notes come from one orchestrated pass.
- **Expected output:** the version bumped and the changelog generated.

### [/ship](../.agents/commands/ship.md)

- **When:** shipping the version end to end.
- **Agent:** [`release-manager`](../.agents/agents/release-manager/SOUL.md), running `scripts/release.sh`
- **Example:** `/ship` (no argument ships the current version)
- **Most valuable:** gates verified, tag pushed, release confirmed out. The release is proven out, not assumed.
- **Expected output:** gates verified, release run, tag pushed, release confirmed.

### [/design](../.agents/commands/design.md)

- **When:** animations, diagrams, or themes are needed as code.
- **Agent:** [`design-engineer`](../.agents/agents/design-engineer/SOUL.md)
- **Example:** `/design build the architecture diagram for Forge`
- **Most valuable:** design that renders and can be tested, not a mock.
- **Expected output:** animations, diagrams, or themes rendered and tested.

### [/video](../.agents/commands/video.md)

- **When:** producing a video from code.
- **Agent:** [`videomaker`](../.agents/agents/videomaker/SOUL.md)
- **Example:** `/video make the launch video`
- **Most valuable:** video generated programmatically, reproducible from code.
- **Expected output:** the video.

### [/analyze-video](../.agents/commands/analyze-video.md)

- **When:** an existing video needs breaking down for a remake.
- **Agent:** [`video-analyst`](../.agents/agents/video-analyst/SOUL.md)
- **Example:** `/analyze-video break down <path-or-url-to-video> shot by shot`
- **Most valuable:** per-shot classification with evidence, so the remake plan is grounded in the actual video.
- **Expected output:** a breakdown report and a remake plan.

### [/automate](../.agents/commands/automate.md)

- **When:** a repeatable task should become a workflow.
- **Agent:** [`automation`](../.agents/agents/automation/SOUL.md)
- **Example:** `/automate send new issues to Discord`
- **Most valuable:** the workflow is tested end to end, not just built in the editor.
- **Expected output:** an n8n or Zapier workflow that runs, tested end to end.

### [/cybersecurity](../.agents/commands/cybersecurity.md)

- **When:** an offensive security audit is needed.
- **Agent:** [`perseus`](../.agents/agents/perseus/SOUL.md)
- **Example:** `/cybersecurity audit the login feature`
- **Most valuable:** attack simulation against the real features, not a checklist scan.
- **Expected output:** an offensive audit and attack simulation results.

## Earn

The shipped work is priced, sold, and collected.

### [/trade](../.agents/commands/trade.md)

- **When:** a trading signal, token research, or execution is needed.
- **Agents:** [`trading-quant`](../.agents/agents/trading-quant/SOUL.md) for the signal and [`trading-discipline`](../.agents/agents/trading-discipline/SOUL.md) for the gate and execution.
- **Example:** `/trade analyze token <token-symbol>, give me the signal and the risk`
- **Most valuable:** the signal carries explicit risk parameters and a backtest, and no order goes out without the operator's explicit approval for that exact order.
- **Expected output:** a trading signal or token memo with risk parameters. Execution only on approval.

### [/finops](../.agents/commands/finops.md)

- **When:** cloud costs or API token usage need auditing, or a pricing model needs evaluating.
- **Skills:** [`saas-finops-optimization`](../.agents/skills/saas-finops-optimization/SKILL.md) and [`finance-based-pricing-advisor`](../.agents/skills/finance-based-pricing-advisor/SKILL.md)
- **Example:** `/finops audit our cloud spend`
- **Most valuable:** cost and pricing decisions from the actual numbers.
- **Expected output:** a cost audit, token-usage optimization, and a pricing evaluation.

### [/seo](../.agents/commands/seo.md)

- **When:** SEO issues need diagnosing.
- **Skill:** [`seo-audit`](../.agents/skills/seo-audit/SKILL.md)
- **Example:** `/seo audit the landing page`
- **Most valuable:** diagnosis plus Schema.org markup and answer-engine optimization, not just a score.
- **Expected output:** an SEO audit with markup and answer-engine optimization.

### [/marketing](../.agents/commands/marketing.md)

- **When:** growth, SEO, or copy is needed for revenue.
- **Skill:** [`seo-audit`](../.agents/skills/seo-audit/SKILL.md)
- **Example:** `/marketing grow signups for the launch`
- **Most valuable:** growth work aimed at revenue, not traffic.
- **Expected output:** growth, SEO, and copy optimization.

### [/cro](../.agents/commands/cro.md)

- **When:** onboarding, paywalls, or signup flows need optimizing.
- **Agent:** none named in the file.
- **Example:** `/cro improve the paywall conversion`
- **Most valuable:** conversion measured on the flows that earn, not on vanity metrics.
- **Expected output:** conversion recommendations and changes for onboarding, paywall, and signup.

### [/legal](../.agents/commands/legal.md)

- **When:** terms of service, privacy, GDPR compliance, or licenses need work.
- **Skills:** [`legal-tos-privacy`](../.agents/skills/legal-tos-privacy/SKILL.md) and [`gdpr-compliance`](../.agents/skills/gdpr-compliance/SKILL.md)
- **Example:** `/legal review our privacy policy for GDPR`
- **Most valuable:** the policy and the compliance audit come from the same pass.
- **Expected output:** terms and privacy policies, a GDPR audit, and a license review.

## Give back

No command serves Give back, because it is not a typed job. Give back is journaling, reflecting, and sharing skills, content, tools, time, and money. The skills are held by [`mind`](../.agents/agents/mind/SOUL.md) (`journal-framework`, `reflective-listening`, `faith-practice`) and [`money`](../.agents/agents/money/SOUL.md) (`personal-finance`), invoked directly. Decisions made along the way are recorded with `/log` below.

## Across the whole flow

### [/log](../.agents/commands/log.md)

- **When:** a decision lands, at any stage.
- **Agent:** [`doc-updater`](../.agents/agents/doc-updater/SOUL.md)
- **Example:** `/log we decided to <decision> because <reason>`
- **Most valuable:** the rationale and the tradeoffs are preserved, so the debate does not repeat.
- **Expected output:** a decision-log entry in the owning department's docs, with the agent's memory updated too.

## Commands not built yet

These were proposed with the first five and wait for the operator's word. Each names the agent it would dispatch: `/audit-defi` (security-guardian), `/pr` (pr-comms), `/cs` (cs-manager), `/hire` (people-ops), `/account` (accounting-ops), `/image` (image-producer), `/speak` (forge-cmo), `/podcast` (videomaker), `/browse` (agent-ops), `/gamedev` (game-developer), `/science` (scientific-researcher), `/ai-research` (research), `/team` (forge-specialist). `/ai-research` would dispatch the same agent as `/research`.
