# End-to-end mission example

One mission, run start to finish, in the Engineering department. This page
answers [issue #205](https://github.com/galyarderlabs/forge-anything/issues/205):
a reader should see a plain-language goal go through routing, a scoped plan,
implementation, a test and an audit, and a release artifact, and be able to
reproduce the path in their own project.

The mission: add a `/status` endpoint to the operator's small API service, so
a team can see in one call whether the service is up, which version is
running, and whether its dependencies are healthy. It ships in the paid plan.

Two things to know before reading:

- Every command, agent, and skill named here exists in this repo. The table
  at the end lists each one with the path where it lives, so you can check.
  Nothing is invented.
- The project paths (`src/status.ts`, `tests/status.test.ts`) are the
  reader's own project, not this repo. The commands, agents, and skills are
  Forge's; the code they work on is yours.

The flow is the five-stage lifecycle from [how-it-works.md](how-it-works.md):
Ideas, Goal, Ship, Earn, Give back. Inside Ship, the inner loop runs plan,
build, verify, ship. The seven phases in full are in
[WORKFLOW.md](../WORKFLOW.md); every command below is in
[commands.md](commands.md).

## 1. Ideas: the spark gets grounded

The operator hands over the goal in plain words:

> Add a status endpoint to the API, so a team can see in one call whether
> the service is up, which version is running, and whether its dependencies
> are healthy. It ships in the paid plan.

`forge-ceo` routes the goal. The Ideas-stage skills from the bootstrap
(`.agents/skills/using-forge-anything/SKILL.md`) are `brainstorming`,
`evidence-strategy`, and `market-research`: the spark is shaped before
anything is planned, and the claim that teams want this is checked, not
assumed.

The operator grounds it first:

```
/research status endpoints in paid API plans, what teams check first
```

`/research` dispatches the [`research`](../.agents/agents/research/SOUL.md) agent,
which reads `grounded-research` and `ai-research` from its soul. The output
is a grounded summary with citations: teams check version and dependency
health first, uptime second, and they want one call, not a dashboard.

Decision: the endpoint returns version, uptime, and dependency health, and
nothing else. No secrets, no internal topology. The operator records it:

```
/log the status endpoint returns version, uptime, and dependency health only, no secrets and no internal topology
```

`/log` dispatches [`doc-updater`](../.agents/agents/doc-updater/SOUL.md). The entry
follows the Decision Log Template
(`docs/templates/Forge-Anything Decision Log Template.md`) and lands in the
owning department's docs, `docs/departments/Engineering/`, with the agent's
memory updated too.

## 2. Goal: the goal gets a plan

`forge-ceo` routes the work to
[`product-manager`](../.agents/agents/product-manager/SOUL.md). The Goal agent has
no command of its own; it is reached by naming it directly. It reads
`prd-flow` and `writing-plans` from its soul, plus `evidence-strategy` and
`ubiquitous-language`, so the plan keeps its terms matching the codebase.

The operator turns the grounded goal into a plan:

```
/plan add a status endpoint to the API, version plus uptime plus dependency health, in the paid plan
```

`/plan` is powered by the [`writing-plans`](../.agents/skills/writing-plans/SKILL.md)
skill. The output is a step-by-step plan in vertical slices, each slice
something that runs on its own:

1. Endpoint skeleton plus a failing test.
2. Version and uptime fields.
3. Dependency health checks.
4. Docs, release, and the paid-plan price.

Then the plan becomes trackable work:

```
/linear split this plan into epics and issues
```

`/linear` splits the plan into issues. The file names no agent; the split
is the work. Each issue now maps to one slice, so the work is traceable
from the goal to the issue to the change.

## 3. Ship: the inner loop

### Plan

The plan from stage 2 is the plan step of the inner loop.
[`product-manager`](../.agents/agents/product-manager/SOUL.md) runs it through
`executing-plans`: the slices run in order, and a slice that fails stops
the next one instead of piling work on top of a broken base.

### Build

```
/tdd build the status endpoint, test first
```

`/tdd` is powered by the
[`test-driven-development`](../.agents/skills/test-driven-development/SKILL.md)
skill. [`software-engineer`](../.agents/agents/software-engineer/SOUL.md) writes
the failing test first (`tests/status.test.ts`), then the smallest
implementation that passes (`src/status.ts`). It reads
`coding-discipline` for the shape of the change and
`subagent-driven-development` for the split: the dependency-check slice
runs as a subagent task, so the endpoint and its checks land separately
and each is reviewable on its own.

The first run fails: the dependency check times out instead of reporting
unhealthy. The fix path is a command, not a guess:

```
/build-fix the dependency check times out instead of reporting unhealthy
```

`/build-fix` is powered by
[`systematic-debugging`](../.agents/skills/systematic-debugging/SKILL.md). Root
cause first, fix plan second: the check had no timeout of its own, so it
inherited the caller's. Minimal diff, test green.

### Verify

```
/e2e the status endpoint journey
```

`/e2e` is powered by
[`verification-before-completion`](../.agents/skills/verification-before-completion/SKILL.md)
and [`systematic-debugging`](../.agents/skills/systematic-debugging/SKILL.md).
[`qa-engineer`](../.agents/agents/qa-engineer/SOUL.md) owns the journey test
(`qa-core`, `playwright-pro`): the endpoint answers in a real run, with
the version, the uptime, and each dependency reported healthy or not. A
unit test passing is not the proof; the journey in a real run is.

```
/review this change against the plan and the codebase
```

`/review` dispatches [`code-reviewer`](../.agents/agents/code-reviewer/SOUL.md),
which reads `adversarial-review`. The verdict comes with severity
(Critical, Required, Optional, Nit) and APPROVE or REQUEST CHANGES. Here
it returns REQUEST CHANGES with one Required item: the endpoint echoed a
dependency error string that carried an internal file path. That is the
kind of leak the Ideas decision ruled out. `/build-fix` removes the echo,
`/e2e` runs again, the journey passes.

```
/cybersecurity audit the status endpoint
```

`/cybersecurity` dispatches [`perseus`](../.agents/agents/perseus/SOUL.md) for an
offensive audit. Perseus attacks the endpoint and reports what it exposes:
no secrets, no internal paths, no topology, and the error cases return the
same shape as the healthy ones. The audit is the second proof, after the
tests: the endpoint was checked by someone whose job is to break it.

```
/docs sync the API docs with the status endpoint
```

`/docs` is powered by [`doc-maintenance`](../.agents/skills/doc-maintenance/SKILL.md).
[`doc-updater`](../.agents/agents/doc-updater/SOUL.md) updates the API docs so
they describe the endpoint as shipped, not as planned.

### Ship

```
/deploy the API with the status endpoint
```

`/deploy` dispatches
[`devops-engineer`](../.agents/agents/devops-engineer/SOUL.md). The deployment is
automated end to end; the endpoint goes live.

```
/release prepare the version with the status endpoint
```

`/release` is powered by
[`finishing-a-development-branch`](../.agents/skills/finishing-a-development-branch/SKILL.md)
and [`writing-skills`](../.agents/skills/writing-skills/SKILL.md). The version is
bumped and the changelog entry is generated from the work, not written
from memory.

```
/ship
```

`/ship` dispatches
[`release-manager`](../.agents/agents/release-manager/SOUL.md), which runs
`scripts/release.sh`. The release-manager reads `release` and
`release-changelog` from its soul. Gates verified, tag pushed, release
confirmed out. The release artifact is the tag, the changelog entry, and
the live endpoint. Nothing ships unverified, and the ship is proven out,
not assumed.

## 4. Earn: the work is priced, sold, collected

```
/finops price the paid plan with the status endpoint in it
```

`/finops` is powered by
[`saas-finops-optimization`](../.agents/skills/saas-finops-optimization/SKILL.md)
and
[`finance-based-pricing-advisor`](../.agents/skills/finance-based-pricing-advisor/SKILL.md).
[`finops-manager`](../.agents/agents/finops-manager/SOUL.md) prices the plan from
the actual numbers: what the endpoint costs to run, what the plan is
worth to a team that checks status in one call, and what the market
bears. No price from vibes.

```
/cfo how long is our runway with this plan live
```

`/cfo` speaks to [`forge-cfo`](../.agents/agents/forge-cfo/SOUL.md). The CFO holds
no skills; coordination is the job, and execution lives with the
specialists. The output is a financial state assessment: runway and ROI
with the plan live, not a feeling about it.

[`accounting-ops`](../.agents/agents/accounting-ops/SOUL.md) closes the loop. It
reads `invoice-lifecycle` and `payments-core` from its soul: the first
team that upgrades gets an invoice, the payment is collected through the
real payment path, and the money in is reconciled against the invoice.
Every gap is named; a gap that is hidden is a gap that repeats.

## 5. Give back: the return, then the next cycle

[`mind`](../.agents/agents/mind/SOUL.md) reads `journal-framework` and
`reflective-listening` from its soul (it also holds `faith-practice`, named
for Give back in the bootstrap). The build is journaled: what the endpoint
taught, where the timeout bug came from, and why the review caught the
leak that the tests missed. [`money`](../.agents/agents/money/SOUL.md) reads
`personal-finance` and records the return.

The return itself is the pattern, written up so the next person does not
start from zero: the endpoint shape, the timeout rule, and the review
finding, shared as a note. And the decisions are preserved:

```
/log we shipped the status endpoint in the paid plan, and the review caught an internal path leak before release
```

`/log` dispatches [`doc-updater`](../.agents/agents/doc-updater/SOUL.md) again.
The entry lands in `docs/departments/Engineering/`, with the agent's
memory updated. The next cycle starts at Ideas, and the next mission
starts from what this one proved.

## Reproduce it

The whole mission, as typed, in order:

```
/research status endpoints in paid API plans, what teams check first
/log the status endpoint returns version, uptime, and dependency health only, no secrets and no internal topology
/plan add a status endpoint to the API, version plus uptime plus dependency health, in the paid plan
/linear split this plan into epics and issues
/tdd build the status endpoint, test first
/build-fix the dependency check times out instead of reporting unhealthy
/e2e the status endpoint journey
/review this change against the plan and the codebase
/cybersecurity audit the status endpoint
/docs sync the API docs with the status endpoint
/deploy the API with the status endpoint
/release prepare the version with the status endpoint
/ship
/finops price the paid plan with the status endpoint in it
/cfo how long is our runway with this plan live
/log we shipped the status endpoint in the paid plan, and the review caught an internal path leak before release
```

Two things in that list are not typed commands: `product-manager` is
named directly (it has no command of its own), and `accounting-ops` is
reached as a subagent through the Earn work. That is how the system works:
one command fans out to several agents, and an agent without a command is
reached as a subagent or by naming it.

## Verification: every name in this page

Checked against the repo on 11 Dec 2026. Commands live in `.agents/commands/`,
agents in `.agents/agents/<name>/` (each with `SOUL.md`, `MEMORY.md`, `README.md`),
skills in `.agents/skills/<name>/SKILL.md`.

### Commands used

| Command | Lives at | Dispatches or powers |
| --- | --- | --- |
| `/research` | `.agents/commands/research.md` | `research` agent |
| `/log` | `.agents/commands/log.md` | `doc-updater` agent |
| `/plan` | `.agents/commands/plan.md` | `writing-plans` skill |
| `/linear` | `.agents/commands/linear.md` | no agent named in the file |
| `/tdd` | `.agents/commands/tdd.md` | `test-driven-development` skill |
| `/build-fix` | `.agents/commands/build-fix.md` | `systematic-debugging` skill |
| `/e2e` | `.agents/commands/e2e.md` | `verification-before-completion`, `systematic-debugging` skills |
| `/review` | `.agents/commands/review.md` | `code-reviewer` agent |
| `/cybersecurity` | `.agents/commands/cybersecurity.md` | `perseus` agent |
| `/docs` | `.agents/commands/docs.md` | `doc-maintenance` skill |
| `/deploy` | `.agents/commands/deploy.md` | `devops-engineer` agent |
| `/release` | `.agents/commands/release.md` | `finishing-a-development-branch`, `writing-skills` skills |
| `/ship` | `.agents/commands/ship.md` | `release-manager` agent, runs `scripts/release.sh` |
| `/finops` | `.agents/commands/finops.md` | `saas-finops-optimization`, `finance-based-pricing-advisor` skills |
| `/cfo` | `.agents/commands/cfo.md` | `forge-cfo` role persona |
| `/ceo` | `.agents/commands/ceo.md` | `forge-ceo` role persona |

### Agents used

| Agent | Lives at | Skills read (from its soul) |
| --- | --- | --- |
| `forge-ceo` | `.agents/agents/forge-ceo/` | `using-forge-anything`, `company-creator` |
| `research` | `.agents/agents/research/` | `grounded-research`, `ai-research` |
| `product-manager` | `.agents/agents/product-manager/` | `evidence-strategy`, `prd-flow`, `delivery-scrum`, `task-planning`, `writing-plans`, `executing-plans`, `ubiquitous-language` |
| `software-engineer` | `.agents/agents/software-engineer/` | `bug-hunt`, `prompt-eval`, `rag-design`, `coding-discipline`, `mcp-builder`, `systematic-debugging`, `test-driven-development`, `subagent-driven-development`, `brainstorming`, `verification-before-completion`, `finishing-a-development-branch`, `create-agent-adapter`, `blood` |
| `qa-engineer` | `.agents/agents/qa-engineer/` | `qa-core`, `playwright-pro` |
| `code-reviewer` | `.agents/agents/code-reviewer/` | `adversarial-review`, `adversarial-thinking`, `pr-report` |
| `perseus` | `.agents/agents/perseus/` | `bug-bounty-ops` plus the red-team simulation skills |
| `doc-updater` | `.agents/agents/doc-updater/` | `document-suite`, `meeting-notes`, `internal-comms`, `doc-maintenance` |
| `devops-engineer` | `.agents/agents/devops-engineer/` | `iac-core`, `data-infra`, `devops-generator`, `frontend-deploy`, `cms`, `ops-monitoring`, `secure-sandbox`, `messaging-infra` |
| `release-manager` | `.agents/agents/release-manager/` | `release`, `release-changelog` |
| `finops-manager` | `.agents/agents/finops-manager/` | `finance-based-pricing-advisor`, `saas-finops-optimization` |
| `forge-cfo` | `.agents/agents/forge-cfo/` | none; coordination is the job |
| `accounting-ops` | `.agents/agents/accounting-ops/` | `accounting-core`, `payments-core`, `cash-reporting`, `startup-books`, `invoice-lifecycle` |
| `mind` | `.agents/agents/mind/` | `journal-framework`, `reflective-listening`, `faith-practice` |
| `money` | `.agents/agents/money/` | `personal-finance` |

### Skills used, by stage

| Skill | Lives at | Read in stage |
| --- | --- | --- |
| `brainstorming` | `.agents/skills/brainstorming/` | Ideas |
| `evidence-strategy` | `.agents/skills/evidence-strategy/` | Ideas |
| `market-research` | `.agents/skills/market-research/` | Ideas |
| `grounded-research` | `.agents/skills/grounded-research/` | Ideas |
| `ai-research` | `.agents/skills/ai-research/` | Ideas |
| `prd-flow` | `.agents/skills/prd-flow/` | Goal |
| `writing-plans` | `.agents/skills/writing-plans/` | Goal |
| `executing-plans` | `.agents/skills/executing-plans/` | Ship, plan step |
| `ubiquitous-language` | `.agents/skills/ubiquitous-language/` | Goal |
| `test-driven-development` | `.agents/skills/test-driven-development/` | Ship, build |
| `systematic-debugging` | `.agents/skills/systematic-debugging/` | Ship, build and fix |
| `subagent-driven-development` | `.agents/skills/subagent-driven-development/` | Ship, build |
| `coding-discipline` | `.agents/skills/coding-discipline/` | Ship, build |
| `verification-before-completion` | `.agents/skills/verification-before-completion/` | Ship, verify |
| `qa-core` | `.agents/skills/qa-core/` | Ship, verify |
| `playwright-pro` | `.agents/skills/playwright-pro/` | Ship, verify |
| `adversarial-review` | `.agents/skills/adversarial-review/` | Ship, verify |
| `doc-maintenance` | `.agents/skills/doc-maintenance/` | Ship, verify |
| `finishing-a-development-branch` | `.agents/skills/finishing-a-development-branch/` | Ship |
| `writing-skills` | `.agents/skills/writing-skills/` | Ship |
| `release` | `.agents/skills/release/` | Ship |
| `release-changelog` | `.agents/skills/release-changelog/` | Ship |
| `finance-based-pricing-advisor` | `.agents/skills/finance-based-pricing-advisor/` | Earn |
| `saas-finops-optimization` | `.agents/skills/saas-finops-optimization/` | Earn |
| `invoice-lifecycle` | `.agents/skills/invoice-lifecycle/` | Earn |
| `payments-core` | `.agents/skills/payments-core/` | Earn |
| `journal-framework` | `.agents/skills/journal-framework/` | Give back |
| `reflective-listening` | `.agents/skills/reflective-listening/` | Give back |
| `personal-finance` | `.agents/skills/personal-finance/` | Give back |
| `faith-practice` | `.agents/skills/faith-practice/` | Give back |

## Learn more

- [WORKFLOW.md](../WORKFLOW.md): the seven phases in full
- [commands.md](commands.md): every command, when to use it, and what it returns
- [how-it-works.md](how-it-works.md): the pieces and the flow
- [PRD.md](PRD.md): the requirements, including the open question this example answers in part (how far beyond coding the first worked example goes, and in which department)
