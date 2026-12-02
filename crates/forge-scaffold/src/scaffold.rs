//! The scaffold itself: drop a tidy Forge Anything repo into a folder.
//!
//! The scaffold is the PROJECT, nothing else. It ships the project's own
//! content and nothing harness-specific: no per-harness renders, no
//! harness MCP configs, no hooks. It also ships no skills, agents, or
//! commands: those live in `.agents/` and belong to the standard, not to
//! the project. A harness reads them from the global `.agents/skills/`
//! (installed once with `npx skills add`), a project adds its own under
//! `.agents/skills/`, `.agents/agents/`, and `.agents/commands/`, and the
//! MCP server reads all three layers in that order (repo scope, user
//! scope, the copy built into the binary). The scaffold only creates the
//! empty `.agents/` directories, so a new project has the standard
//! layout to grow into. Harness integration is the harness's own
//! business, through its plugin (installed once per harness from the
//! Forge Anything repo, see docs/INTEGRATION.md): the plugin wires the
//! `forge-anything` MCP server.
//!
//! What lands in the target directory:
//! - `README.md`, `AGENTS.md`, `WORKFLOW.md`, `.gitignore`
//!   (`AGENTS.md` and `WORKFLOW.md` come from the generic templates in
//!   `docs/templates/`, not from the repo's own files, which describe
//!   Forge Anything itself)
//! - `.agents/skills/`, `.agents/agents/`, `.agents/commands/` - empty,
//!   each with a `.gitkeep` so git tracks them
//! - `docs/` - reports, design, and the 17 departments with a README and
//!   an audit template each. Only folders with content in them are created:
//!   no empty specs, plans, or templates folders.

use crate::curated;
use std::fs;
use std::path::{Path, PathBuf};

/// How many things the scaffold wrote, for the final report.
#[derive(Debug, Default)]
pub struct Summary {
    pub design_specs: usize,
    pub files: usize,
}

impl Summary {
    fn note_file(&mut self) {
        self.files += 1;
    }
}

/// Scaffold `source` into `target`.
///
/// `target` must not exist, or must be empty, unless `force` is set.
/// `project_name` is used in the generated README; it defaults to the
/// target directory's file name when empty.
pub fn scaffold(
    source: &Path,
    target: &Path,
    project_name: &str,
    force: bool,
) -> Result<Summary, String> {
    // Refuse to clobber a non-empty directory unless forced.
    if target.exists() {
        if !target.is_dir() {
            return Err(format!(
                "target '{}' exists and is not a directory",
                target.display()
            ));
        }
        let non_empty = fs::read_dir(target)
            .map_err(|e| format!("cannot read target '{}': {e}", target.display()))?
            .next()
            .is_some();
        if non_empty && !force {
            return Err(format!(
                "target '{}' is not empty; pass --force to scaffold into it anyway",
                target.display()
            ));
        }
    } else {
        fs::create_dir_all(target)
            .map_err(|e| format!("cannot create target '{}': {e}", target.display()))?;
    }

    let mut s = Summary::default();
    let name = if project_name.is_empty() {
        target
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "my-project".to_string())
    } else {
        project_name.to_string()
    };

    // --- Top-level docs -------------------------------------------------
    // AGENTS.md and WORKFLOW.md come from the generic templates, not
    // from the repo's own files: the repo's versions describe Forge
    // Anything itself (its 176 skills, its crates, its roadmap), which
    // a new project does not have.
    let agents_template = source.join("docs/templates").join("AGENTS.md Template.md");
    if agents_template.is_file() {
        copy_file(agents_template, target.join("AGENTS.md"), &mut s)?;
    }
    let workflow_template = source
        .join("docs/templates")
        .join("WORKFLOW.md Template.md");
    if workflow_template.is_file() {
        copy_file(workflow_template, target.join("WORKFLOW.md"), &mut s)?;
    }
    write_file(target.join("README.md"), &readme(&name), &mut s)?;
    write_file(target.join(".gitignore"), GITIGNORE, &mut s)?;

    // --- The standard .agents/ layout --------------------------------
    // Empty on purpose: skills, agents, and commands are not project
    // content. A harness reads them from the global ~/.agents/skills/
    // (and the MCP's bundle fallback); a project adds its own here, and
    // the MCP reads the project's own first. The .gitkeep files keep the
    // empty directories in git, so the layout survives a fresh clone.
    for kind in ["skills", "agents", "commands"] {
        write_file(
            target.join(".agents").join(kind).join(".gitkeep"),
            "",
            &mut s,
        )?;
    }

    // --- Docs structure --------------------------------------------------
    // Only folders with content in them are created. No empty specs,
    // plans, or templates folders.
    for d in ["reports", "design"] {
        fs::create_dir_all(target.join("docs").join(d))
            .map_err(|e| format!("cannot create docs/{d}: {e}"))?;
    }
    // Decision log template -> docs/reports/.
    let decision_log = source
        .join("docs/templates")
        .join(curated::DECISION_LOG_TEMPLATE);
    if decision_log.is_file() {
        copy_file(
            decision_log,
            target
                .join("docs/reports")
                .join(curated::DECISION_LOG_TEMPLATE),
            &mut s,
        )?;
    }
    // The design guide is the generic template, not Forge Anything's own
    // brand guide: a new project gets a design guide of its own to fill
    // in (reference, palette, type, layout, quality gate).
    let design_guide = source
        .join("docs/templates")
        .join("Design Guide Template.md");
    if design_guide.is_file() {
        copy_file(
            design_guide,
            target.join("docs/design").join("DESIGN.md"),
            &mut s,
        )?;
        s.design_specs += 1;
    }
    // Departments: README + audit template each.
    for dept in curated::DEPARTMENTS {
        let dept_dir = target.join("docs/departments").join(dept);
        fs::create_dir_all(&dept_dir)
            .map_err(|e| format!("cannot create docs/departments/{dept}: {e}"))?;
        write_file(dept_dir.join("README.md"), &department_readme(dept), &mut s)?;
        if let Some(template) = curated::audit_template_for(dept) {
            let src = source.join("docs/templates").join(template);
            if src.is_file() {
                copy_file(src, dept_dir.join(template), &mut s)?;
            }
        }
    }

    Ok(s)
}

/// The generated README for a scaffolded repo.
fn readme(project_name: &str) -> String {
    format!(
        "# {project_name}\n\
         \n\
         A Forge Anything project: an AI agent already knows the rules, the\n\
         workflow, and where to put its work.\n\
         \n\
         ## Structure\n\
         \n\
         - `.agents/skills/` - the project's own skills (reusable AI-agent\n\
         rules). Empty to start: the global library lives in\n\
         `~/.agents/skills/` (installed once with `npx skills add`), and\n\
         the MCP server reads this folder first when it runs inside the\n\
         project, so a skill here overrides the global one with the same\n\
         name.\n\
         - `.agents/agents/` - the project's own agents. Each agent is a\n\
         folder with its soul, its memory, and its readme.\n\
         - `.agents/commands/` - the project's own slash commands\n\
         (`/plan`, `/docs`, `/release`, ...).\n\
         - `docs/` - reports, design, and\n\
         `docs/departments/` (one folder per department, with its audit\n\
         template). Only folders with content in them exist.\n\
         - `AGENTS.md` - the operating rules. `WORKFLOW.md` - the workflow.\n\
         \n\
         This folder is the project, nothing harness-specific: no\n\
         per-harness renders, no harness MCP configs, no hooks, and no\n\
         copies of the Forge Anything skills, agents, or commands. A\n\
         harness gets Forge Anything through its own plugin (installed\n\
         once per harness from the Forge Anything repo), which wires the\n\
         `forge-anything` MCP server; the server reads `.agents/` in\n\
         layers (this project first, then `~/.agents`, then the copy\n\
         built into the binary). The renders for every harness live in\n\
         the Forge Anything repo (`scripts/sync-commands.py` and\n\
         `scripts/sync-agents.py`), not in this project.\n\
         \n\
         ## Working here\n\
         \n\
         Read `AGENTS.md` first. Turn intent into a plan, then into work in\n\
         `docs/`. Verify before claiming anything is done.\n\
         \n\
         Copyright 2026 Galyarder Labs. Forge Anything.\n"
    )
}

/// The generated README for one department folder.
fn department_readme(department: &str) -> String {
    format!(
        "# Department: {department}\n\
         This directory contains persistent reports and strategic memory for the {department} department.\n\
         ---\n\
         Copyright 2026 Galyarder Labs. Forge Anything.\n"
    )
}

/// Sensible default `.gitignore` for a scaffolded project.
const GITIGNORE: &str = "node_modules/\ntarget/\n.DS_Store\n*.log\n.env\n";

/// Copy one file, creating parent directories. Counts it in the summary.
fn copy_file(src: PathBuf, dst: PathBuf, s: &mut Summary) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create '{}': {e}", parent.display()))?;
    }
    fs::copy(&src, &dst).map_err(|e| {
        format!(
            "cannot copy '{}' -> '{}': {e}",
            src.display(),
            dst.display()
        )
    })?;
    s.note_file();
    Ok(())
}

/// Write one generated file, creating parent directories.
fn write_file(dst: PathBuf, contents: &str, s: &mut Summary) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create '{}': {e}", parent.display()))?;
    }
    fs::write(&dst, contents).map_err(|e| format!("cannot write '{}': {e}", dst.display()))?;
    s.note_file();
    Ok(())
}
