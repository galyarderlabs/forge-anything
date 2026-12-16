# Workflow

The workflow follows the flow `intention > goal > shipped > earned >
hopeback`. Inside it, the goal-to-ship loop — Goal, Plan, Build,
Verify, Ship — turns a goal into reviewed, shipped work and ends at
distribution. The full operating rules are in `AGENTS.md`.

## Foundation protocols

Every workflow keeps these operating constraints visible:

1. **Traceability**: work maps to a scoped issue, brief, plan,
   decision, report, or PR.
2. **Grounding**: agents inspect the repo, source docs, user
   context, and relevant APIs before acting.
3. **Routing**: work moves to the correct department, agent,
   skill, command, or tool path.
4. **Planning**: non-trivial work gets a blueprint with
   constraints, risks, success criteria, and proof gates.
5. **Verification**: completion claims require tests, builds,
   reviews, citations, screenshots, logs, workflow runs, or other
   evidence.
6. **Persistence**: useful results become durable artifacts:
   docs, reports, release notes, decisions, or reusable skills.
7. **Human approval**: public, external, financial, irreversible,
   access, or production-sensitive actions require the operator's
   approval.

## Verification ladder

Use the cheapest proof that actually verifies the claim.

1. **Logic-level checks**: unit tests, schema validation, lint,
   typecheck, calculations, or static scans.
2. **Interface checks**: API contracts, CLI output, generated
   files, markdown/docs rendering, or tool-response shape.
3. **System checks**: smoke tests, browser tests, workflow runs,
   deploy checks, or live artifact verification.
4. **Human review gates**: approval for public posts, external
   sends, security changes, production deploys, account access,
   and irreversible actions.

## Phase 1: Goal

1. Clarify the operator's goal and the real outcome.
2. Identify the buyer, user, stakeholder, system, or workflow
   affected.
3. Define success criteria, constraints, assumptions, risks, and
   kill conditions.
4. Create a PRD, issue, planning note, or short execution brief
   when needed.

## Phase 2: Plan

1. Inspect the current codebase, docs, data, or workflow surface.
2. Pull current official references for APIs and platform
   behavior.
3. Choose the smallest viable implementation path.
4. Break work into vertical slices or domain-specific
   deliverables.
5. Write decisions as ADRs, plans, or reviewable notes when the
   tradeoff matters.

## Phase 3: Build

1. Move the active issue, brief, or task into progress.
2. Execute through the correct specialist, command, tool, or
   subagent.
3. Keep changes scoped to the outcome.
4. Preserve useful technical content instead of replacing it with
   generic messaging.
5. Leave enough context for another maintainer to inspect the
   result.

## Phase 4: Verify

1. Run the relevant test, build, lint, render, security, or
   source-verification checks.
2. Review for overreach, unsafe automation, secrets, fragile
   assumptions, and unverified claims.
3. Confirm external/public actions are approved before sending,
   posting, inviting, deploying, or changing access.
4. Record evidence and blockers instead of hiding uncertainty.

## Phase 5: Ship

1. Prepare release notes, documentation, launch copy, or a
   distribution plan when the work is meant to ship.
2. Save reusable knowledge into docs, skills, decisions, or
   reports.
3. Update the issue/task state and name the evidence used.
4. Hand the final decision back to the operator when public,
   external, financial, or irreversible action is involved.

**Core rule:** do not call work complete until the relevant
artifact exists and the verification path has been exercised.
