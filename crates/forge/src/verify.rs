//! `forge-anything verify`: run the QUICK_START phase 3 verification end
//! to end, in one command.
//!
//! Phase 3 used to be a long block of commands the operator typed by
//! hand: check the version, scaffold a throwaway project, list the
//! `.gitkeep` files, call `list_skills` over stdio, write the minimal
//! Lean Dev Shop company package, import it, and read it back. This
//! command runs that whole flow itself, in a fresh temp dir that is
//! removed when done, and prints one PASS or FAIL line per step plus an
//! overall verdict.
//!
//! What it checks, in order:
//!
//! 1. `version`: the binary runs and reports a non-empty version.
//! 2. `scaffold`: a throwaway project scaffolds from the binary's
//!    built-in source (43 files, same as `forge-anything scaffold`).
//! 3. `gitkeep`: the three `.agents/*/.gitkeep` files exist in it.
//! 4. `mcp-list-skills`: the MCP server, spawned as this binary's
//!    `mcp` subcommand, answers `list_skills` over stdio and the
//!    result names `using-forge-anything`.
//! 5. `company-package`: the minimal Lean Dev Shop example (COMPANY.md
//!    plus one agent and one skill) is written.
//! 6. `company-import`: the example imports into the throwaway project
//!    (1 agent, 0 teams, 0 projects, 0 tasks, 1 skill).
//! 7. `company-read`: list and read show it back with its manifests.
//!
//! This is the behavior check. `forge-anything smoke` is the structural
//! counterpart: it checks the repo or project structure (departments,
//! manifest versions, symlinks), not the live behavior.
//!
//! Token-free and side-effect free outside its temp dir: the MCP step
//! runs over stdio, which never generates or reads a bearer token, and
//! the scaffold, the package, and the import all write inside the temp
//! dir only. The temp dir is removed on pass and on fail alike.

use crate::company;
use crate::version;
use forge_scaffold::{scaffold as rs_scaffold, source as rs_source};
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::Duration;

/// How long the spawned MCP server gets to answer before it is killed.
const MCP_TIMEOUT: Duration = Duration::from_secs(60);

/// The file count a fresh scaffold reports. Pinned to the documented
/// contract: the scaffold e2e tests assert the same number.
const EXPECTED_SCAFFOLD_FILES: usize = 43;

/// The minimal Lean Dev Shop example, exactly as QUICK_START phase 3
/// wrote it by hand before this command existed.
const COMPANY_MD: &str = "---\nname: Lean Dev Shop\ndescription: Small engineering-focused AI company\nslug: lean-dev-shop\nschema: agentcompanies/v1\n---\n\nLean Dev Shop builds software.\n";
const CEO_AGENTS_MD: &str = "---\nname: CEO\ntitle: Chief Executive Officer\nreportsTo: null\nskills:\n  - forge\n---\n\nYou are the CEO.\n";
const CODE_REVIEW_SKILL_MD: &str = "---\nname: code-review\ndescription: Thorough code review skill\n---\n\nReview code changes.\n";

/// A verify step: its name for the PASS/FAIL line, and the check itself.
type Step<'a> = (&'static str, Box<dyn Fn() -> Result<(), String> + 'a>);

/// Dispatch `forge-anything verify [--help]`.
pub fn run(args: &[String]) -> Result<ExitCode, (u8, String)> {
    if let Some(arg) = args.first() {
        match arg.as_str() {
            "--help" | "-h" => {
                print!("{VERIFY_HELP}");
                return Ok(ExitCode::from(0));
            }
            _ => {
                return Err((1, format!("verify: unknown option '{arg}' (see --help)")));
            }
        }
    }

    let tmp = env::temp_dir().join(format!("forge-verify-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp)
        .map_err(|e| (2, format!("verify: cannot create {}: {e}", tmp.display())))?;
    let _guard = TempDirGuard(tmp.clone());
    println!("verify: working in {} (removed when done)", tmp.display());

    let project = tmp.join("my-project");
    let package = tmp.join("lean-dev-shop");

    let steps: [Step<'_>; 7] = [
        ("version", Box::new(check_version)),
        ("scaffold", Box::new(|| check_scaffold(&project))),
        ("gitkeep", Box::new(|| check_gitkeep(&project))),
        (
            "mcp-list-skills",
            Box::new(|| check_mcp_list_skills(&project)),
        ),
        (
            "company-package",
            Box::new(|| check_company_package(&package)),
        ),
        (
            "company-import",
            Box::new(|| check_company_import(&package, &project)),
        ),
        ("company-read", Box::new(|| check_company_read(&project))),
    ];

    for (name, check) in steps {
        match check() {
            Ok(()) => println!("PASS {name}"),
            Err(reason) => {
                println!("FAIL {name}: {reason}");
                println!("VERIFY FAILED: {name} failed.");
                return Ok(ExitCode::from(1));
            }
        }
    }
    println!("VERIFY PASSED: all 7 checks passed.");
    Ok(ExitCode::from(0))
}

/// Removes the verify temp dir when it goes out of scope, on pass and
/// on fail alike, so no throwaway project is ever left behind.
struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Step 1: the binary runs and reports a non-empty version.
fn check_version() -> Result<(), String> {
    let v = version::version();
    println!("Forge Anything v{v}");
    if v.trim().is_empty() {
        return Err("empty version".to_string());
    }
    Ok(())
}

/// Step 2: a throwaway project scaffolds from the binary's built-in
/// source, exactly like `forge-anything scaffold`.
fn check_scaffold(project: &Path) -> Result<(), String> {
    let src = rs_source::resolve(None)?;
    let summary = rs_scaffold::scaffold(&src, project, "my-project", false)?;
    if summary.files != EXPECTED_SCAFFOLD_FILES {
        return Err(format!(
            "scaffolded {} files, expected {EXPECTED_SCAFFOLD_FILES}",
            summary.files
        ));
    }
    Ok(())
}

/// Step 3: the three `.agents/*/.gitkeep` files exist in the project.
fn check_gitkeep(project: &Path) -> Result<(), String> {
    let mut missing: Vec<&str> = Vec::new();
    for kind in ["skills", "agents", "commands"] {
        let path = project.join(".agents").join(kind).join(".gitkeep");
        if !path.is_file() {
            missing.push(kind);
        }
    }
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!("missing .gitkeep for: {}", missing.join(", ")))
    }
}

/// Step 4: the MCP server, spawned as this binary's `mcp` subcommand,
/// answers `list_skills` over stdio and the result names
/// `using-forge-anything`. The server runs with the throwaway project
/// as its working directory, so its repo scope is that project.
fn check_mcp_list_skills(project: &Path) -> Result<(), String> {
    let exe = env::current_exe().map_err(|e| format!("cannot find own binary: {e}"))?;
    let mut child = Command::new(exe)
        .arg("mcp")
        .current_dir(project)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot start mcp: {e}"))?;
    let mut stdin = child.stdin.take().ok_or("mcp has no stdin")?;
    let mut stdout = child.stdout.take().ok_or("mcp has no stdout")?;
    let mut stderr = child.stderr.take().ok_or("mcp has no stderr")?;
    let stdout_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = std::io::Read::read_to_end(&mut stdout, &mut buf);
        buf
    });
    let stderr_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = std::io::Read::read_to_end(&mut stderr, &mut buf);
        buf
    });
    let request = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"list_skills\",\"arguments\":{}}}\n";
    if let Err(e) = stdin.write_all(request).and_then(|_| stdin.flush()) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(format!("cannot write to mcp stdin: {e}"));
    }
    drop(stdin); // EOF: the server exits.
    let deadline = std::time::Instant::now() + MCP_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if std::time::Instant::now() > deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("mcp did not exit within 60s".to_string());
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(format!("cannot wait for mcp: {e}")),
        }
    };
    let stdout = stdout_thread.join().unwrap_or_default();
    let stderr = stderr_thread.join().unwrap_or_default();
    if !status.success() {
        let detail = String::from_utf8_lossy(&stderr).trim().to_string();
        return Err(if detail.is_empty() {
            format!("mcp exited with {status}")
        } else {
            format!("mcp exited with {status}: {detail}")
        });
    }
    let text = String::from_utf8_lossy(&stdout);
    if !text.contains("using-forge-anything") {
        return Err("list_skills result does not contain using-forge-anything".to_string());
    }
    Ok(())
}

/// Step 5: write the minimal Lean Dev Shop example package.
fn check_company_package(package: &Path) -> Result<(), String> {
    write_file(&package.join("COMPANY.md"), COMPANY_MD)?;
    write_file(&package.join("agents/ceo/AGENTS.md"), CEO_AGENTS_MD)?;
    write_file(
        &package.join("skills/code-review/SKILL.md"),
        CODE_REVIEW_SKILL_MD,
    )?;
    Ok(())
}

/// Step 6: import the example into the throwaway project and check the
/// summary counts.
fn check_company_import(package: &Path, project: &Path) -> Result<(), String> {
    let summary =
        company::import_company(package, project, false).map_err(|(_, message)| message)?;
    let expected = "1 agents, 0 teams, 0 projects, 0 tasks, 1 skills";
    if !summary.contains(expected) {
        return Err(format!("import summary has unexpected counts: {summary}"));
    }
    Ok(())
}

/// Step 7: list and read the imported company back and check the
/// manifest lines.
fn check_company_read(project: &Path) -> Result<(), String> {
    let listing = company::list_companies(project).map_err(|(_, message)| message)?;
    if !listing.contains("Lean Dev Shop (lean-dev-shop)") {
        return Err(format!(
            "company list does not name Lean Dev Shop: {listing}"
        ));
    }
    let text = company::read_company(project, "lean-dev-shop").map_err(|(_, message)| message)?;
    for expected in [
        "Lean Dev Shop builds software.",
        "agents/ceo/AGENTS.md (agent): CEO",
        "skills/code-review/SKILL.md (skill): code-review - Thorough code review skill",
    ] {
        if !text.contains(expected) {
            return Err(format!("company read is missing '{expected}'"));
        }
    }
    Ok(())
}

/// Write a file, creating its parent directories as needed.
fn write_file(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    fs::write(path, content).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

const VERIFY_HELP: &str = "forge-anything verify: run the QUICK_START phase 3 verification end to end.\n\
     \n\
     Usage: forge-anything verify [--help]\n\
     \n\
     Runs in a fresh temp dir (removed when done):\n\
     \x20 1. version          the binary runs and reports its version\n\
     \x20 2. scaffold         a throwaway project scaffolds (43 files)\n\
     \x20 3. gitkeep          the three .agents/*/.gitkeep files exist\n\
     \x20 4. mcp-list-skills  the MCP server answers list_skills over stdio\n\
     \x20                     and the result names using-forge-anything\n\
     \x20 5. company-package  the minimal Lean Dev Shop example is written\n\
     \x20 6. company-import   the example imports (1 agent, 1 skill)\n\
     \x20 7. company-read     list and read show it back with its manifests\n\
     \n\
     Prints PASS or FAIL per step and an overall verdict. Exit 0 when\n\
     every step passes, 1 naming the failing step otherwise.\n\
     \n\
     This is the behavior check. forge-anything smoke is the structural\n\
     counterpart: it checks the repo or project structure (departments,\n\
     manifest versions, symlinks), not the live behavior.\n";
