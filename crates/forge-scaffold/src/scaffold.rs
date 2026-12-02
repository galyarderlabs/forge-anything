//! The scaffold itself: drop a tidy Forge Anything repo into a folder.
//!
//! The scaffold is the PROJECT, nothing else. It ships the project's own
//! content and nothing harness-specific: no per-harness renders, no
//! harness MCP configs, no hooks. Harness integration is the harness's
//! own business, through its plugin (installed once per harness from the
//! Forge Anything repo, see docs/INTEGRATION.md): the plugin wires the
//! `forge-anything` MCP server, and the MCP server reads the project's
//! own `docs/skills/`, `docs/agents/`, and `docs/commands/` when it runs inside the
//! project (the source resolution walks up from the working directory and
//! a scaffolded project carries the markers), falling back to the copy
//! built into the binary. That is the whole separation: the scaffold
//! holds the project, the plugin holds the harness.
//!
//! What lands in the target directory:
//! - `README.md`, `AGENTS.md`, `WORKFLOW.md`, `.gitignore`, `skills.json`
//!   (`AGENTS.md` and `WORKFLOW.md` come from the generic templates in
//!   `docs/templates/`, not from the repo's own files, which describe
//!   Forge Anything itself)
//! - `docs/skills/<curated>/` - the curated skills, copied whole from the source
//! - `docs/agents/<curated>/` - the curated agents (SOUL.md + MEMORY.md + README.md)
//! - `docs/commands/` - all slash commands (`.md` source only)
//! - `docs/` - reports, design, and the 17 departments with a README and
//!   an audit template each. Only folders with content in them are created:
//!   no empty specs, plans, or templates folders.

use crate::curated;
use std::fs;
use std::path::{Path, PathBuf};

/// How many things the scaffold wrote, for the final report.
#[derive(Debug, Default)]
pub struct Summary {
    pub skills: usize,
    pub agents: usize,
    pub commands: usize,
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
    write_file(target.join("skills.json"), &skills_manifest(), &mut s)?;

    // --- Curated skills -------------------------------------------------
    // docs/skills/ is the project's own copy. No harness reads it
    // directly (Codex reads .agents/skills/, Claude Code reads
    // .claude/skills/); the project's skills reach a harness through the
    // plugin's MCP server, which reads this folder when it runs inside
    // the project. skills.json maps it.
    for skill in curated::CURATED_SKILLS {
        let src = source.join("docs").join("skills").join(skill);
        let dst = target.join("docs").join("skills").join(skill);
        if !src.join("SKILL.md").is_file() {
            return Err(format!("source is missing docs/skills/{skill}/SKILL.md"));
        }
        copy_dir(&src, &dst, &mut s)?;
        s.skills += 1;
    }

    // --- Curated agents -------------------------------------------------
    for agent in curated::CURATED_AGENTS {
        let src = source.join("docs").join("agents").join(agent);
        let dst = target.join("docs").join("agents").join(agent);
        if !src.join("SOUL.md").is_file() {
            return Err(format!("source is missing docs/agents/{agent}/SOUL.md"));
        }
        copy_dir(&src, &dst, &mut s)?;
        s.agents += 1;
    }

    // --- All slash commands ---------------------------------------------
    // The .md files are the project's own commands (the Claude Code
    // slash-command format is the source). No per-harness copies: the
    // commands reach a harness through the plugin's MCP server, which
    // reads this folder when it runs inside the project. rendered.json
    // is not copied either; it is consumed only by harness extensions,
    // which live in the plugin, not in the project.
    let commands_src = source.join("docs").join("commands");
    let commands_dst = target.join("docs").join("commands");
    for entry in read_dir_sorted(&commands_src)? {
        let path = entry.path();
        let is_md = path.extension().is_some_and(|e| e == "md");
        if is_md {
            let name = entry.file_name().to_string_lossy().into_owned();
            copy_file(path, commands_dst.join(name), &mut s)?;
            s.commands += 1;
        }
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
         - `docs/skills/` - the curated Forge Anything skills (reusable AI-agent\n\
         rules). `using-forge-anything` is the entry point; the rest cover\n\
         the core loop (plan, build, verify, ship) and the seventeen\n\
         departments.\n\
         - `docs/agents/` - the Forge agents plus the lead role agent per\n\
         department. Each agent is a folder with its soul, its memory, and\n\
         its readme; Hermes' `/agent` command reads the soul and memory\n\
         straight from here.\n\
         - `docs/commands/` - slash commands (`/plan`, `/docs`, `/release`, ...),\n\
         the project's own shortcuts.\n\
         - `docs/` - reports, design, and\n\
         `docs/departments/` (one folder per department, with its audit\n\
         template). Only folders with content in them exist.\n\
         - `AGENTS.md` - the operating rules. `WORKFLOW.md` - the workflow.\n\
         - `skills.json` - the manifest of the skills in this repo.\n\
         \n\
         This folder is the project, nothing harness-specific: no\n\
         per-harness renders, no harness MCP configs, no hooks. A harness\n\
         gets Forge Anything through its own plugin (installed once per\n\
         harness from the Forge Anything repo), which wires the\n\
         `forge-anything` MCP server; the server uses this project as its\n\
         source when it runs inside it, so its skill and command tools read\n\
         the project's own files, and falls back to the copy built into the\n\
         binary when it does not. The renders for every harness live in the\n\
         Forge Anything repo (`scripts/sync-commands.py` and\n\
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

/// The generated `skills.json`: skill name -> `docs/skills/<name>/SKILL.md`.
fn skills_manifest() -> String {
    let mut out = String::from("{\n");
    let mut first = true;
    for skill in curated::CURATED_SKILLS {
        if !first {
            out.push_str(",\n");
        }
        first = false;
        out.push_str(&format!("  \"{skill}\": \"docs/skills/{skill}/SKILL.md\""));
    }
    out.push_str("\n}\n");
    out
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

/// Copy a directory tree (files only, following symlinks), with a depth cap
/// so a symlink loop cannot recurse forever.
fn copy_dir(src: &Path, dst: &Path, s: &mut Summary) -> Result<(), String> {
    copy_dir_depth(src, dst, s, 0)
}

fn copy_dir_depth(src: &Path, dst: &Path, s: &mut Summary, depth: usize) -> Result<(), String> {
    if depth > 12 {
        return Err(format!("directory tree too deep at '{}'", src.display()));
    }
    fs::create_dir_all(dst).map_err(|e| format!("cannot create '{}': {e}", dst.display()))?;
    for entry in read_dir_sorted(src)? {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let target = dst.join(&name);
        if path.is_dir() {
            copy_dir_depth(&path, &target, s, depth + 1)?;
        } else if path.is_file() {
            copy_file(path, target, s)?;
        }
        // Anything else (sockets, devices) is skipped deliberately.
    }
    Ok(())
}

/// Directory entries in sorted order, so the scaffold is deterministic.
fn read_dir_sorted(dir: &Path) -> Result<Vec<fs::DirEntry>, String> {
    let mut entries: Vec<fs::DirEntry> = fs::read_dir(dir)
        .map_err(|e| format!("cannot read '{}': {e}", dir.display()))?
        .collect::<Result<_, _>>()
        .map_err(|e| format!("cannot read '{}': {e}", dir.display()))?;
    entries.sort_by_key(|e| e.file_name());
    Ok(entries)
}
