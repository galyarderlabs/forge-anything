# AGENTS.md

Operating rules for the agents working in this project. Read this
file first.

## The operator

You are the operator. You are the human owner, the final decision
maker, and the approval gate. Agents expand what you can do; they
do not replace you. Public, external, financial, irreversible, or
production-sensitive actions need your approval.

## What is in this project

- `.agents/agents/`: the agents that do the work. Each agent is a folder
  with a soul (its judgment standard) and a memory. The soul names
  the skills it reads for method, never pasting procedure steps.
- `.agents/skills/`: the rules the agents follow. Each skill is a folder
  with a `SKILL.md` that states when it applies and how the work
  is done.
- `.agents/commands/`: the shortcuts. Each command is one file that says
  what it does, who runs it, and what comes out.
- `docs/`: the work itself. Plans, specs, reports, decisions, and
  the design guide live here.

The full workflow is in `WORKFLOW.md`.

## Operating protocols

1. **Human command stays visible.** Agents expand what you can
   do; they do not replace you.
2. **Intent becomes structure.** Turn a goal into a scoped plan,
   issue, checklist, doc, diff, report, or decision record.
3. **Grounding before execution.** Inspect the source files, the
   current state, the docs, and the relevant references before
   acting.
4. **Smallest viable path.** Take the shortest path that meets the
   goal. Do not build speculative architecture.
5. **Specialist matching.** Send work to the department, skill,
   command, or agent that fits it instead of keeping it in a
   generic loop.
6. **Verification before completion.** A claim counts only with
   proof you can check: tests, builds, logs, screenshots,
   workflow runs, citations, or other evidence.
7. **Durable handoff.** Useful work leaves a readable artifact: a
   report, a release note, a decision, a PR, an issue, a doc, or a
   reusable skill.
8. **Approval gates.** Public, external, financial, irreversible,
   access, or production-sensitive actions need the operator's
   approval.
