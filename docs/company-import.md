# Import a company package

`forge-anything company import --from <path-to-company-package> [<target-project-dir>]` copies an agent-company package into a project, under `company/<company-slug>/`. The package lands there self-contained, as one unit the operator can read, update, or remove. The imported package is read back with `forge-anything company list` and `forge-anything company read <slug>` (and the `list_companies` / `read_company` MCP tools). No tool activates its agents or skills.

## What a company package is

A company package is a directory that follows the Agent Companies specification (agentcompanies/v1). It holds a company structure: the company itself, its teams, its agents, its projects, its tasks, and its skills. The company-creator skill (`.agents/skills/company-creator/`) builds these packages, either from scratch (it interviews you first) or from an existing git repo or skills collection. The skill creates the package; this command imports it into a project.

The normative spec is at https://agentcompanies.io/specification. The local reference is `.agents/skills/company-creator/references/companies-spec.md`.

## Package format

```
company-package/
  COMPANY.md
  .agents/agents/
    <slug>/AGENTS.md
  teams/
    <slug>/TEAM.md
  projects/
    <slug>/
      PROJECT.md
      tasks/
        <slug>/TASK.md
  tasks/
    <slug>/TASK.md
  .agents/skills/
    <slug>/SKILL.md
  assets/
  scripts/
  references/
  .forge.yaml          (optional vendor extension)
```

`COMPANY.md` is the root entrypoint. Its frontmatter must have:

```yaml
name: <your-company-name>
description: <what-this-company-does>
slug: <company-slug>
schema: agentcompanies/v1
```

Optional fields: `version`, `license`, `authors`, `goals`, `includes`, `requirements.secrets`. The slug must be URL-safe: lowercase letters, digits, and hyphens only.

Each agent (`.agents/agents/<slug>/AGENTS.md`) has a name, a title, who it reports to, and the skills it uses (by shortname, resolved to `.agents/skills/<shortname>/SKILL.md`). The body of the file is the agent's default instructions. Each team (`teams/<slug>/TEAM.md`) groups agents and skills. Each project (`projects/<slug>/PROJECT.md`) groups planned work, with tasks under `tasks/`. A task (`tasks/<slug>/TASK.md`) is a portable starter task with an assignee and a project.

## The command

```
forge-anything company import --from <path-to-company-package> [<target-project-dir>] [--force]
```

- `--from <path-to-company-package>` (required): the company package directory to import. `--from=<path-to-company-package>` works too.
- `[<target-project-dir>]` (optional): the target project directory. No dir means the current directory.
- `--force` / `-f`: overwrite the company if it is already imported.

The package lands in `<target-project-dir>/company/<company-slug>/`, self-contained. Its skills are not copied into the project's root `.agents/skills/` and its agents are not copied into the project's root `.agents/agents/`. That is deliberate: the package stays whole under `company/<company-slug>/`, so the company is one unit you can read, update, or remove.

`forge-anything company` with no action, `forge-anything company help`, and `forge-anything company import --help` print help. An unknown action prints an error and the help, and exits 1.

## List and read

An imported company is read back, not activated. List what a project holds:

```
forge-anything company list [<target-project-dir>]
```

One line per company, with its name, slug, description, and manifest counts; a project with no imported company prints `No companies imported in <target-project-dir>.` No dir means the current directory.

Read one company:

```
forge-anything company read <company-slug> [<target-project-dir>]
```

It prints the company's full COMPANY.md body, then one line per manifest in the package (agents, teams, projects, tasks, skills, with their names and descriptions where the frontmatter has them). An unknown slug is an error: `company read: no company '<company-slug>' imported in <target-project-dir>`.

## Via MCP

The same import is a tool on the MCP server, `company_import`, so an
agent connected over MCP imports a package itself instead of a human
typing the command. Same validation, same copy, same summary line.

| Argument | Required | What it is |
| --- | --- | --- |
| `from` | yes | The company package directory to import. |
| `dir` | no | The target project directory (default: the server's working directory). |
| `force` | no | Overwrite the company if it is already imported (default false). |

Call it over stdio like any other tool:

```json
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"company_import","arguments":{"from":"./lean-dev-shop","dir":"<target-project-dir>"}}}
```

The reply is the same one-line summary the CLI prints:

```
Imported Lean Dev Shop (lean-dev-shop) into <target-project-dir>/company/lean-dev-shop: 3 agents, 1 teams, 1 projects, 1 tasks, 1 skills.
```

A failed check is a tool error (`isError: true`) with the same message
the CLI prints, and nothing is copied. The tool needs no source
checkout: it works from any working directory.

The list and the read are tools too: `list_companies` (no required
arguments; `dir` optional, default the server's working directory) and
`read_company` (`slug` required, `dir` optional). Same output as the
CLI: one line per company for the list, the COMPANY.md body plus one
line per manifest for the read.

## Validation

Before copying anything, the command checks the package:

- `--from` must be a directory.
- `COMPANY.md` must exist at the package root.
- `COMPANY.md` must have a frontmatter block with `schema: agentcompanies/v1` and non-empty `name`, `description`, and `slug`.
- The slug must be URL-safe (lowercase letters, digits, and hyphens only).
- The destination must not be the package itself or inside it (the command never imports a package into itself).

Any failed check stops the import with an error that names the problem, and exits 1. Nothing is copied on a failed check.

## Re-import

If the company is already imported at `<target-project-dir>/company/<company-slug>/`, a second import without `--force` fails:

```
forge-anything: company import: company 'lean-dev-shop' is already imported at <target-project-dir>/company/lean-dev-shop (use --force to overwrite)
```

With `--force`, the previous import is removed first, then the package is copied again.

## Worked example

Import the Lean Dev Shop example (slug `lean-dev-shop`: 3 agents, 1 team, 1 project, 1 task, 1 skill). The example package is in `.agents/skills/company-creator/references/example-company.md`.

```bash
forge-anything company import --from ./lean-dev-shop <target-project-dir>
```

Output:

```
Imported Lean Dev Shop (lean-dev-shop) into <target-project-dir>/company/lean-dev-shop: 3 agents, 1 teams, 1 projects, 1 tasks, 1 skills.
```

Resulting layout:

```
<target-project-dir>/
  company/
    lean-dev-shop/
      COMPANY.md
      .agents/agents/
        ceo/AGENTS.md
        cto/AGENTS.md
        engineer/AGENTS.md
      teams/
        engineering/TEAM.md
      projects/
        q2-launch/
          PROJECT.md
          tasks/
            monday-review/TASK.md
      .agents/skills/
        code-review/SKILL.md
```

## How it relates to the company-creator skill

The company-creator skill creates the package. `forge-anything company import --from <path-to-company-package> [<target-project-dir>]` brings it into a project. The skill does not import, and the CLI does not create: the skill writes the package, the CLI copies it into `company/<company-slug>/`. If you have a package already (made by the skill or by hand, following the spec), import it with this command. To make a new company, use the skill first.
