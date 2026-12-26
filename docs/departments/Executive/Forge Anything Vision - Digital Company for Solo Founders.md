# Forge Anything Vision

## Vision
Forge Anything is one whole system for AI agents, for work and for life.

Using an AI agent should not be just generating code, and the agent should not be confused. Forge Anything gives the agent the right rules and the workflow to do the work the right way, so the work is planned, built, checked against evidence, shipped, earned from, and given back. The build loop ends at distribution; the flow closes at give back, and the next cycle starts at Ideas. That is the value: rules plus a workflow, in your company, and in your life.

## How it works
The flow is Ideas, Goal, Ship, Earn, Give back (`intention > goal > shipped > earned > hopeback`); the goal-to-ship loop inside it is:

1. **Goal**: say what you want, in plain words.
2. **Plan**: the work gets a plan, with the rules and the workflow that fit it.
3. **Build**: the agent does the work, with tests before anything ships.
4. **Verify**: every claim is checked against evidence before it counts.
5. **Ship**: the work goes out. Distribution is where the loop ends.

The full workflow is in `WORKFLOW.md`.

## What the system is made of
- **Skills**: the rules the agents follow. The scaffold ships none — it is structure only (empty `.agents/`, `docs/`, and the 17 departments); skills come via plugin/MCP. The full repo holds the wider set, which is long-term curation work to bring down to essential only.
- **Agents**: the agents that do the work, with coordinators and department leads.
- **Commands**: shortcuts for common workflows.
- **Hooks**: small checks that run at the right moment in the loop.
- **The `forge-anything` CLI**: scaffolds a project (`forge-anything scaffold <your-project-dir>`) and serves the MCP server (`forge-anything mcp`).
- **The MCP server**: the distribution. Install the MCP and a chatbot or an agent gets the tools plus the workflow. It runs over stdio by default, local only; `forge-anything mcp --http` serves it over HTTP behind a bearer token, so it can be deployed to the internet.
- **Harness plugins**: Claude Code, OMP/Pi, Codex, Cursor, Antigravity, OpenCode, Copilot CLI, and Hermes. Install the CLI first, then the plugin for your harness; no clone-and-symlink manual setup. See `docs/INTEGRATION.md`.

## The operator
You are the operator. You are the human owner, the final decision maker, and the approval gate. Agents expand what you can do; they do not replace you. Public, external, financial, irreversible, or production-sensitive actions need your approval.

## Departments
The departments are how the work is organized, so agents know where work belongs and what proof it needs:

1. **Executive**: founder context, investor relations, board updates, diligence readiness.
2. **Product**: product direction, requirements, scope, roadmap, issue breakdown.
3. **Engineering**: architecture, implementation, tests, code quality, delivery, refactoring.
4. **Creative**: design, video, writing, images, branding, and content creation.
5. **Growth**: acquisition, conversion, retention, distribution, analytics, messaging.
6. **Security**: security review, threat modeling, hardening, compliance basics.
7. **Infrastructure**: CI/CD, deployment, runtime operations, release readiness.
8. **Finance**: cost, budgeting, accounting, financial state, and runway.
9. **Legal**: legal review, contracts, privacy, compliance, and intellectual property.
10. **Knowledge**: documentation, decision history, operating reports, reusable workflows.
11. **Operations**: web data ops, sales, automation.
12. **Customer Success**: customer lifecycle, health scores, churn prevention, support.
13. **People**: talent acquisition, HR processes, recruiting.
14. **Data**: data engineering, SQL, data transformation, business intelligence.
15. **Trading**: quantitative analysis, DeFi, token research, technical analysis, trading discipline.
16. **External Relations**: PR, media production, crisis communications, fundraising, external partnerships.
17. **Life**: health, mind, relationships, learning, money, home.

The coordinators are `forge-ceo`, `forge-cfo`, `forge-coo`, `forge-cmo`, `forge-cto`, and `forge-specialist`, which handles work that does not fit one department.

## How work is reported
Useful work leaves a readable artifact: a report, a release note, a decision, a PR, an issue, a doc, or a reusable skill. Department reports go to the founder in a short, factual form: current state, what changed, risks, and decisions needed. See the report templates in `docs/templates/Forge-Department-Reports/` and `docs/templates/Forge-Anything Founder Report Templates.md`.

## Where it is going
The direction is curation to essential only. The scaffold ships structure only, no skills; the full repo is long-term curation work. The MCP grows toward the full coding-agent tool set. The website is live at https://galyarderlabs.github.io/forge-anything/ (source in `web/`), linked from the README. See `ROADMAP.md`.
