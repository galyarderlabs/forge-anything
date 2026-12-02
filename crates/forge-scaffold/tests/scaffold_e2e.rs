//! End-to-end acceptance test for the scaffold (issue #212).
//!
//! Runs the built `forge-scaffold` binary into an empty temp dir, using the
//! repo checkout as `--source`, and asserts the result is a ready repo:
//! the structure, the docs, and the empty `.agents/` layout, with no
//! manual copying afterwards. The scaffold ships no skills, agents, or
//! commands and no `skills.json`: those live in `.agents/` (repo scope,
//! user scope `~/.agents`, the copy built into the binary) and the MCP
//! server reads them in that order. A harness reads them from the global
//! `.agents/skills/`; a project adds its own under `.agents/`.

use forge_scaffold::curated;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The repo checkout, derived from the crate's manifest dir.
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .canonicalize()
        .expect("repo root resolves")
}

/// A unique temp dir for this test run; removed when the guard drops.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("forge-scaffold-e2e-{}-{}", std::process::id(), tag));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn run_scaffold(source: &Path, target: &Path) -> std::process::Output {
    let bin = env!("CARGO_BIN_EXE_forge-scaffold");
    Command::new(bin)
        .arg("--source")
        .arg(source)
        .arg("--name")
        .arg("test-project")
        .arg(target)
        .output()
        .expect("run forge-scaffold")
}

fn assert_file(path: &Path) {
    assert!(path.is_file(), "expected file to exist: {}", path.display());
}

fn assert_dir(path: &Path) {
    assert!(
        path.is_dir(),
        "expected directory to exist: {}",
        path.display()
    );
}

/// Recursively collect every file under `dir`.
fn all_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("read dir") {
        let entry = entry.expect("dir entry");
        let path = entry.path();
        if path.is_dir() {
            all_files(&path, out);
        } else if path.is_file() {
            out.push(path);
        }
    }
}

#[test]
fn scaffold_produces_a_ready_repo() {
    let source = repo_root();
    assert!(
        source
            .join(".agents/skills/using-forge-anything/SKILL.md")
            .is_file(),
        "source checkout has the using-forge-anything skill"
    );
    let tmp = TempDir::new("ready");
    let target = tmp.path.join("my-project");

    let out = run_scaffold(&source, &target);
    assert!(
        out.status.success(),
        "scaffold failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("scaffolded test-project"),
        "stdout: {stdout}"
    );

    // Top-level docs. AGENTS.md and WORKFLOW.md are the generic
    // templates, not the repo's own files (which describe Forge
    // Anything itself: its 176 skills, its crates, its roadmap).
    assert_file(&target.join("README.md"));
    assert_file(&target.join("AGENTS.md"));
    assert_file(&target.join("WORKFLOW.md"));
    assert_file(&target.join(".gitignore"));
    for doc in ["AGENTS.md", "WORKFLOW.md"] {
        let contents = fs::read_to_string(target.join(doc)).expect("read doc");
        assert!(
            !contents.contains("Forge Anything"),
            "seeded {doc} must be the generic template, not the repo's own file"
        );
    }

    // No skills, agents, commands, or skills.json in the project: those
    // live in .agents/ and belong to the standard, not to the project.
    for p in ["docs/skills", "docs/agents", "docs/commands", "skills.json"] {
        assert!(!target.join(p).exists(), "scaffold must not ship {p}");
    }

    // The standard layout, empty: three directories, each with a .gitkeep
    // so git tracks them. A project adds its own skills, agents, and
    // commands here; the MCP reads this folder first.
    for kind in ["skills", "agents", "commands"] {
        assert_file(&target.join(".agents").join(kind).join(".gitkeep"));
    }
    let mut agents_files = Vec::new();
    all_files(&target.join(".agents"), &mut agents_files);
    assert_eq!(
        agents_files.len(),
        3,
        ".agents/ holds only the three .gitkeep files"
    );

    // No other harness directories in the scaffolded project.
    for d in [
        ".claude",
        ".cursor",
        ".opencode",
        ".codex",
        ".omp",
        ".pi",
        ".github",
    ] {
        assert!(
            !target.join(d).exists(),
            "scaffold must not ship harness directory {d}"
        );
    }

    // Docs structure + departments. Only folders with content in them
    // exist: no empty specs, plans, or templates folders.
    for d in ["reports", "design"] {
        assert_dir(&target.join("docs").join(d));
    }
    for d in ["specs", "plans", "templates"] {
        assert!(
            !target.join("docs").join(d).exists(),
            "docs/{d} must not exist empty"
        );
    }
    for dept in curated::DEPARTMENTS {
        let dept_dir = target.join("docs/departments").join(dept);
        assert_file(&dept_dir.join("README.md"));
        if let Some(template) = curated::audit_template_for(dept) {
            assert_file(&dept_dir.join(template));
        }
    }
    assert_file(
        &target
            .join("docs/reports")
            .join(curated::DECISION_LOG_TEMPLATE),
    );
    // At least one design spec seeded, and it is the generic template,
    // not Forge Anything's own brand guide.
    let design_specs: Vec<_> = fs::read_dir(target.join("docs/design"))
        .expect("read design")
        .collect();
    assert!(!design_specs.is_empty(), "design specs seeded");
    let design =
        fs::read_to_string(target.join("docs/design/DESIGN.md")).expect("read seeded DESIGN.md");
    assert!(
        !design.contains("Forge Anything"),
        "seeded DESIGN.md must be the generic template, not Forge's own guide"
    );

    // No plugin manifests, no harness configs, no hooks: the scaffold is
    // the project, nothing harness-specific. Harness integration is the
    // harness's own plugin (installed once per harness from the Forge
    // Anything repo), which wires the MCP server.
    assert!(
        !target.join(".claude-plugin").exists(),
        "no host manifest is scaffolded"
    );
    assert!(
        !target.join(".cursor/rules").exists(),
        "no Cursor rules are scaffolded"
    );
    assert!(
        !target.join("gemini-extension.json").exists(),
        "no host manifest is scaffolded"
    );

    // The scaffolded README names the project and points at the rules.
    let readme = fs::read_to_string(target.join("README.md")).expect("read README");
    assert!(readme.contains("# test-project"));
    assert!(readme.contains("AGENTS.md"));

    // The whole scaffold is 43 files: 4 top-level docs, 3 .gitkeep files,
    // 1 design guide, 1 decision-log template, 34 department files.
    let mut files = Vec::new();
    all_files(&target, &mut files);
    assert_eq!(files.len(), 43, "scaffold file count");

    // No "Galyarder Framework" product name anywhere in the output.
    // (The company name "Galyarder Labs" is fine and expected in footers.)
    assert!(!files.is_empty());
    for file in files {
        let contents = fs::read_to_string(&file).unwrap_or_default();
        let lower = contents.to_lowercase();
        assert!(
            !lower.contains("galyarder framework") && !lower.contains("galyarder-framework"),
            "scaffolded file {} still names the old product",
            file.display()
        );
    }
}

#[test]
fn scaffold_refuses_a_nonempty_target_without_force() {
    let source = repo_root();
    let tmp = TempDir::new("nonempty");
    let target = tmp.path.join("existing");
    fs::create_dir_all(&target).expect("create target");
    fs::write(target.join("keep.txt"), "do not clobber").expect("write keep.txt");

    let bin = env!("CARGO_BIN_EXE_forge-scaffold");
    let out = Command::new(bin)
        .arg("--source")
        .arg(&source)
        .arg(&target)
        .output()
        .expect("run forge-scaffold");
    assert!(!out.status.success(), "should refuse a non-empty target");
    assert!(target.join("keep.txt").is_file(), "existing file untouched");

    // --force scaffolds into it.
    let out = Command::new(bin)
        .arg("--source")
        .arg(&source)
        .arg("--force")
        .arg(&target)
        .output()
        .expect("run forge-scaffold --force");
    assert!(
        out.status.success(),
        "--force should succeed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(target.join("README.md").is_file());
    assert!(target.join("keep.txt").is_file(), "existing file kept");
}

#[test]
fn source_carries_the_full_library() {
    // The scaffold ships none of it, but the source checkout (and the
    // binary's embedded copy of it) is the library the MCP serves: 181
    // skills, 54 agents, 30 commands, all under .agents/.
    let source = repo_root();
    let skills = fs::read_dir(source.join(".agents/skills"))
        .expect("read .agents/skills")
        .filter(|e| {
            e.as_ref()
                .is_ok_and(|e| e.path().is_dir() && e.path().join("SKILL.md").is_file())
        })
        .count();
    assert_eq!(skills, 181, "source skills");
    let agents = fs::read_dir(source.join(".agents/agents"))
        .expect("read .agents/agents")
        .filter(|e| {
            e.as_ref()
                .is_ok_and(|e| e.path().is_dir() && e.path().join("SOUL.md").is_file())
        })
        .count();
    assert_eq!(agents, 54, "source agents");
    let commands = fs::read_dir(source.join(".agents/commands"))
        .expect("read .agents/commands")
        .filter(|e| {
            e.as_ref()
                .is_ok_and(|e| e.path().extension().is_some_and(|x| x == "md"))
        })
        .count();
    assert_eq!(commands, 30, "source commands");
    assert!(
        source
            .join(".agents/skills/using-forge-anything/SKILL.md")
            .is_file(),
        "source has the using-forge-anything marker"
    );
    assert!(
        source.join(".agents/agents/forge-ceo/SOUL.md").is_file(),
        "source has the forge-ceo marker"
    );
}
