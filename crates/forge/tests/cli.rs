//! Behavior tests for the Rust `forge-anything` CLI.
//!
//! The help text, version output, no-args behavior and unknown-command
//! handling are asserted directly. `scaffold` must produce a ready repo
//! through the CLI, and `smoke` must run the repo's smoke test.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .canonicalize()
        .expect("repo root resolves")
}

fn forge_bin() -> String {
    env!("CARGO_BIN_EXE_forge-anything").to_string()
}

/// The version in the source checkout's package.json.
fn package_version() -> String {
    let text = fs::read_to_string(repo_root().join("package.json")).expect("read package.json");
    let key = "\"version\"";
    let at = text.find(key).expect("package.json has a version");
    let rest = &text[at + key.len()..];
    let after_colon = rest.trim_start().strip_prefix(':').expect("version colon");
    let after_quote = after_colon
        .trim_start()
        .strip_prefix('"')
        .expect("version quote");
    let end = after_quote.find('"').expect("version closing quote");
    after_quote[..end].to_string()
}

fn run_forge(args: &[&str]) -> std::process::Output {
    Command::new(forge_bin())
        .args(args)
        .current_dir(repo_root())
        .output()
        .expect("run forge")
}

fn run_forge_in(args: &[&str], dir: &PathBuf) -> std::process::Output {
    Command::new(forge_bin())
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run forge")
}

/// A fresh temp dir per company test (cargo runs tests in parallel, so
/// the pid alone is not enough to keep them apart).
fn company_tmp(name: &str) -> PathBuf {
    let tmp = std::env::temp_dir().join(format!("forge-cli-company-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).expect("create tmp dir");
    tmp
}

fn write_file(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent dirs");
    }
    fs::write(path, content).expect("write file");
}

/// A minimal company package mirroring the example company (Lean Dev
/// Shop): 2 agents, 1 team, 1 project, 2 tasks (one under the project,
/// one top-level), 1 skill.
fn write_company_package(dir: &Path, slug: &str, name: &str) {
    write_file(
        &dir.join("COMPANY.md"),
        &format!(
            "---\nname: {name}\ndescription: Small engineering-focused AI company\nslug: {slug}\nschema: agentcompanies/v1\n---\n\n{name} builds software.\n"
        ),
    );
    write_file(
        &dir.join("agents/ceo/AGENTS.md"),
        "---\nname: CEO\ntitle: Chief Executive Officer\nreportsTo: null\nskills:\n  - forge\n---\n\nYou are the CEO.\n",
    );
    write_file(
        &dir.join("agents/cto/AGENTS.md"),
        "---\nname: CTO\ntitle: Chief Technology Officer\nreportsTo: ceo\nskills:\n  - code-review\n  - forge\n---\n\nYou are the CTO.\n",
    );
    write_file(
        &dir.join("teams/engineering/TEAM.md"),
        "---\nname: Engineering\ndescription: Product and platform engineering team\nslug: engineering\nmanager: ../../agents/cto/AGENTS.md\n---\n\nThe engineering team builds software.\n",
    );
    write_file(
        &dir.join("projects/q2-launch/PROJECT.md"),
        "---\nname: Q2 Launch\ndescription: Ship the Q2 product launch\nslug: q2-launch\nowner: cto\n---\n\nDeliver the Q2 launch.\n",
    );
    write_file(
        &dir.join("projects/q2-launch/tasks/monday-review/TASK.md"),
        "---\nname: Monday Review\nassignee: ceo\nproject: q2-launch\n---\n\nReview the Q2 launch status.\n",
    );
    write_file(
        &dir.join("tasks/weekly-review/TASK.md"),
        "---\nname: Weekly Review\nassignee: ceo\n---\n\nReview the week.\n",
    );
    write_file(
        &dir.join("skills/code-review/SKILL.md"),
        "---\nname: code-review\ndescription: Thorough code review skill\n---\n\nReview code changes.\n",
    );
}

#[test]
fn company_help_lists_the_actions() {
    let out = run_forge(&["company", "--help"]);
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("forge-anything company"));
    assert!(text.contains("import"));
    assert!(text.contains("forge-anything company import --from"));
    assert!(text.contains("forge-anything company list"));
    assert!(text.contains("forge-anything company read lean-dev-shop"));
}

#[test]
fn company_no_action_shows_help() {
    let out = run_forge(&["company"]);
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("forge-anything company"));
    assert!(text.contains("import"));
}

#[test]
fn company_import_help() {
    let out = run_forge(&["company", "import", "--help"]);
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("--from <path>"));
    assert!(text.contains("company/<slug>/"));
}

#[test]
fn company_unknown_action_exits_1() {
    let out = run_forge(&["company", "bogus"]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("[ERR] Unknown company action: bogus"));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("forge-anything company"));
}

#[test]
fn company_import_succeeds() {
    let tmp = company_tmp("import-succeeds");
    let pkg = tmp.join("lean-dev-shop");
    write_company_package(&pkg, "lean-dev-shop", "Lean Dev Shop");
    let target = tmp.join("my-project");
    let out = run_forge(&[
        "company",
        "import",
        "--from",
        pkg.to_str().unwrap(),
        target.to_str().unwrap(),
    ]);
    assert!(
        out.status.success(),
        "forge-anything company import failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let dest = target.join("company/lean-dev-shop");
    assert!(dest.join("COMPANY.md").is_file());
    assert!(dest.join("agents/ceo/AGENTS.md").is_file());
    assert!(dest.join("agents/cto/AGENTS.md").is_file());
    assert!(dest.join("teams/engineering/TEAM.md").is_file());
    assert!(dest.join("projects/q2-launch/PROJECT.md").is_file());
    assert!(
        dest.join("projects/q2-launch/tasks/monday-review/TASK.md")
            .is_file()
    );
    assert!(dest.join("tasks/weekly-review/TASK.md").is_file());
    assert!(dest.join("skills/code-review/SKILL.md").is_file());
    // The package stays self-contained; nothing lands in the project root.
    assert!(!target.join("docs").join("skills").exists());
    assert!(!target.join("docs").join("agents").exists());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("Imported Lean Dev Shop (lean-dev-shop)"));
    assert!(text.contains("2 agents, 1 teams, 1 projects, 2 tasks, 1 skills"));
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn company_import_defaults_to_current_directory() {
    let tmp = company_tmp("import-default-dir");
    let pkg = tmp.join("lean-dev-shop");
    write_company_package(&pkg, "lean-dev-shop", "Lean Dev Shop");
    let target = tmp.join("my-project");
    fs::create_dir_all(&target).expect("create target");
    let out = run_forge_in(
        &["company", "import", "--from", pkg.to_str().unwrap()],
        &target,
    );
    assert!(
        out.status.success(),
        "forge-anything company import failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(target.join("company/lean-dev-shop/COMPANY.md").is_file());
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn company_list_shows_an_imported_company() {
    let tmp = company_tmp("list-shows");
    let pkg = tmp.join("lean-dev-shop");
    write_company_package(&pkg, "lean-dev-shop", "Lean Dev Shop");
    let target = tmp.join("my-project");
    let out = run_forge(&[
        "company",
        "import",
        "--from",
        pkg.to_str().unwrap(),
        target.to_str().unwrap(),
    ]);
    assert!(out.status.success());
    let out = run_forge(&["company", "list", target.to_str().unwrap()]);
    assert!(
        out.status.success(),
        "list failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("Lean Dev Shop (lean-dev-shop)"),
        "list: {text}"
    );
    assert!(
        text.contains("2 agents, 1 teams, 1 projects, 2 tasks, 1 skills"),
        "list: {text}"
    );
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn company_list_on_an_empty_project_says_none() {
    let tmp = company_tmp("list-empty");
    let target = tmp.join("my-project");
    fs::create_dir_all(&target).expect("create target");
    let out = run_forge(&["company", "list", target.to_str().unwrap()]);
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("No companies imported"), "list: {text}");
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn company_read_shows_the_body_and_the_manifests() {
    let tmp = company_tmp("read-shows");
    let pkg = tmp.join("lean-dev-shop");
    write_company_package(&pkg, "lean-dev-shop", "Lean Dev Shop");
    let target = tmp.join("my-project");
    let out = run_forge(&[
        "company",
        "import",
        "--from",
        pkg.to_str().unwrap(),
        target.to_str().unwrap(),
    ]);
    assert!(out.status.success());
    let out = run_forge(&["company", "read", "lean-dev-shop", target.to_str().unwrap()]);
    assert!(
        out.status.success(),
        "read failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("Lean Dev Shop builds software."),
        "read: {text}"
    );
    assert!(
        text.contains("agents/ceo/AGENTS.md (agent): CEO"),
        "read: {text}"
    );
    assert!(
        text.contains(
            "teams/engineering/TEAM.md (team): Engineering - Product and platform engineering team"
        ),
        "read: {text}"
    );
    assert!(
        text.contains(
            "projects/q2-launch/PROJECT.md (project): Q2 Launch - Ship the Q2 product launch"
        ),
        "read: {text}"
    );
    assert!(
        text.contains("tasks/weekly-review/TASK.md (task): Weekly Review"),
        "read: {text}"
    );
    assert!(
        text.contains(
            "skills/code-review/SKILL.md (skill): code-review - Thorough code review skill"
        ),
        "read: {text}"
    );
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn company_read_of_an_unknown_slug_exits_1() {
    let tmp = company_tmp("read-unknown");
    let target = tmp.join("my-project");
    fs::create_dir_all(&target).expect("create target");
    let out = run_forge(&["company", "read", "no-such-shop", target.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("no company 'no-such-shop' imported"),
        "err: {err}"
    );
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn company_import_requires_from() {
    let out = run_forge(&["company", "import"]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("--from"), "err: {err}");
}

#[test]
fn company_import_from_must_be_a_directory() {
    let tmp = company_tmp("import-not-a-dir");
    let file = tmp.join("not-a-dir.txt");
    fs::write(&file, "hello").expect("write file");
    let out = run_forge(&["company", "import", "--from", file.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("is not a directory"), "err: {err}");
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn company_import_requires_company_md() {
    let tmp = company_tmp("import-no-company-md");
    let pkg = tmp.join("empty-pkg");
    fs::create_dir_all(&pkg).expect("create pkg");
    let out = run_forge(&["company", "import", "--from", pkg.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("no COMPANY.md"), "err: {err}");
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn company_import_rejects_a_wrong_schema() {
    let tmp = company_tmp("import-wrong-schema");
    let pkg = tmp.join("pkg");
    write_company_package(&pkg, "lean-dev-shop", "Lean Dev Shop");
    fs::write(
        pkg.join("COMPANY.md"),
        "---\nname: Lean Dev Shop\ndescription: Small shop\nslug: lean-dev-shop\nschema: something-else/v2\n---\n",
    )
    .expect("rewrite COMPANY.md");
    let out = run_forge(&["company", "import", "--from", pkg.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("unsupported schema 'something-else/v2'"),
        "err: {err}"
    );
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn company_import_rejects_a_missing_field() {
    let tmp = company_tmp("import-missing-field");
    let pkg = tmp.join("pkg");
    write_company_package(&pkg, "lean-dev-shop", "Lean Dev Shop");
    fs::write(
        pkg.join("COMPANY.md"),
        "---\nname: Lean Dev Shop\ndescription: Small shop\nschema: agentcompanies/v1\n---\n",
    )
    .expect("rewrite COMPANY.md");
    let out = run_forge(&["company", "import", "--from", pkg.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("missing 'slug'"), "err: {err}");
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn company_import_rejects_a_bad_slug() {
    let tmp = company_tmp("import-bad-slug");
    let pkg = tmp.join("pkg");
    write_company_package(&pkg, "bad slug", "Bad Slug Co");
    let out = run_forge(&["company", "import", "--from", pkg.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("not URL-safe"), "err: {err}");
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn company_import_twice_without_force_fails() {
    let tmp = company_tmp("import-twice-no-force");
    let pkg = tmp.join("lean-dev-shop");
    write_company_package(&pkg, "lean-dev-shop", "Lean Dev Shop");
    let target = tmp.join("my-project");
    let args = [
        "company",
        "import",
        "--from",
        pkg.to_str().unwrap(),
        target.to_str().unwrap(),
    ];
    let first = run_forge(&args);
    assert!(
        first.status.success(),
        "first import failed: {}",
        String::from_utf8_lossy(&first.stderr)
    );
    let second = run_forge(&args);
    assert_eq!(second.status.code(), Some(1));
    let err = String::from_utf8_lossy(&second.stderr);
    assert!(err.contains("already imported"), "err: {err}");
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn company_import_twice_with_force_succeeds() {
    let tmp = company_tmp("import-twice-force");
    let pkg = tmp.join("lean-dev-shop");
    write_company_package(&pkg, "lean-dev-shop", "Lean Dev Shop");
    let target = tmp.join("my-project");
    let first = run_forge(&[
        "company",
        "import",
        "--from",
        pkg.to_str().unwrap(),
        target.to_str().unwrap(),
    ]);
    assert!(first.status.success());
    // Change a file in the package, then re-import with --force: the
    // installed copy must pick up the change (overwrite, not merge).
    fs::write(
        pkg.join("COMPANY.md"),
        "---\nname: Lean Dev Shop v2\ndescription: Small shop\nslug: lean-dev-shop\nschema: agentcompanies/v1\n---\n",
    )
    .expect("rewrite COMPANY.md");
    let second = run_forge(&[
        "company",
        "import",
        "--from",
        pkg.to_str().unwrap(),
        target.to_str().unwrap(),
        "--force",
    ]);
    assert!(
        second.status.success(),
        "forced import failed: {}",
        String::from_utf8_lossy(&second.stderr)
    );
    let installed = fs::read_to_string(target.join("company/lean-dev-shop/COMPANY.md"))
        .expect("read installed COMPANY.md");
    assert!(installed.contains("Lean Dev Shop v2"));
    let text = String::from_utf8_lossy(&second.stdout);
    assert!(text.contains("Imported Lean Dev Shop v2 (lean-dev-shop)"));
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn help_lists_the_commands() {
    let out = run_forge(&["--help"]);
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.starts_with("\nForge Anything CLI v"));
    assert!(text.contains("Forge anything with AI agents."));
    assert!(text.contains("forge-anything <command> [options]"));
    for cmd in [
        "scaffold", "company", "mcp", "deploy", "smoke", "version", "help",
    ] {
        assert!(text.contains(cmd), "help lists {cmd}");
    }
    assert!(text.contains("forge-anything scaffold"));
    assert!(text.contains("forge-anything company import --from ./my-company"));
    assert!(text.contains("forge-anything smoke"));
}

#[test]
fn version_matches_package_json() {
    let out = run_forge(&["--version"]);
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        text.trim(),
        format!("Forge Anything v{}", package_version())
    );
}

#[test]
fn version_ignores_stray_package_json_in_the_environment() {
    // A released 3.1.0 binary reported v0.4.37 on a machine with an old
    // checkout around: --version read a package.json from the working
    // directory and FORGE_SOURCE instead of its own build version. The
    // version must come from the checkout the binary was built in (or its
    // built-in crate version), never from the environment.
    let tmp = company_tmp("stale-version");
    fs::write(
        tmp.join("package.json"),
        "{\"name\": \"something-else\", \"version\": \"9.9.9\"}",
    )
    .expect("write stale package.json");
    let out = Command::new(forge_bin())
        .args(["--version"])
        .current_dir(&tmp)
        .env("FORGE_SOURCE", &tmp)
        .output()
        .expect("run forge");
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        text.trim(),
        format!("Forge Anything v{}", package_version())
    );
}

#[test]
fn no_args_shows_help() {
    let out = run_forge(&[]);
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("Forge Anything CLI"));
    assert!(text.contains("forge-anything <command> [options]"));
}

#[test]
fn unknown_command_exits_1_with_error_and_help() {
    let out = run_forge(&["bogus"]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("[ERR] Unknown command: bogus"));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("Forge Anything CLI"));
}

#[test]
fn removed_commands_are_unknown() {
    // convert/sync were removed when the manual integrations went away;
    // installation is via each harness's native plugin manifest. `deploy`
    // is not removed: it is the Cloudflare Tunnel deploy (see below).
    for cmd in ["convert", "sync"] {
        let out = run_forge(&[cmd]);
        assert_eq!(out.status.code(), Some(1), "{cmd} must exit 1");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains(&format!("[ERR] Unknown command: {cmd}")));
    }
}

#[test]
fn deploy_help_and_dry_run() {
    let help = run_forge(&["deploy", "--help"]);
    assert_eq!(help.status.code(), Some(0));
    let text = String::from_utf8_lossy(&help.stdout);
    assert!(text.contains("--domain"), "{text}");
    assert!(text.contains("--dry-run"), "{text}");

    let no_domain = run_forge(&["deploy"]);
    assert_eq!(no_domain.status.code(), Some(1));
    let err = String::from_utf8_lossy(&no_domain.stderr);
    assert!(err.contains("--domain"), "{err}");

    // A dry run prints the whole plan and touches nothing: no
    // credentials, no cloudflared, no state file. The default plan is
    // the cloudflared login path (browser once, no API token).
    let dry = run_forge(&["deploy", "--dry-run", "--domain", "mcp.example.com"]);
    assert_eq!(dry.status.code(), Some(0));
    let text = String::from_utf8_lossy(&dry.stdout);
    assert!(text.contains("[dry-run]"), "{text}");
    assert!(text.contains("mcp.example.com"), "{text}");
    assert!(text.contains("tunnel login"), "{text}");
    assert!(text.contains("tunnel list -o json"), "{text}");
    assert!(text.contains("tunnel create forge-anything-mcp"), "{text}");
    assert!(text.contains("tunnel route dns"), "{text}");
    assert!(text.contains("systemctl --user enable --now"), "{text}");
    assert!(text.contains("forge-anything-mcp-tunnel"), "{text}");
    assert!(!text.contains("CLOUDFLARE_API_TOKEN"), "{text}");
    // The MCP service is told the public URL, so the OAuth metadata it
    // advertises is the deployed hostname, not the local address.
    assert!(
        text.contains("--public-url https://mcp.example.com"),
        "{text}"
    );

    // With an API token, the dry run shows the API plan instead.
    let dry_api = run_forge(&[
        "deploy",
        "--dry-run",
        "--domain",
        "mcp.example.com",
        "--api-token",
        "tok",
        "--account-id",
        "acc",
    ]);
    assert_eq!(dry_api.status.code(), Some(0));
    let text = String::from_utf8_lossy(&dry_api.stdout);
    assert!(text.contains("cfd_tunnel"), "{text}");
    assert!(text.contains("dns_records"), "{text}");
    assert!(text.contains("<redacted>"), "{text}");
    assert!(!text.contains("tunnel login"), "{text}");
}

#[test]
fn scaffold_through_cli_produces_a_ready_repo() {
    let tmp = std::env::temp_dir().join(format!("forge-cli-e2e-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let target = tmp.join("my-project");
    let out = Command::new(forge_bin())
        .arg("scaffold")
        .arg("--name")
        .arg("my-project")
        .arg(&target)
        .current_dir(repo_root())
        .output()
        .expect("run forge scaffold");
    assert!(
        out.status.success(),
        "forge-anything scaffold failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(target.join("README.md").is_file());
    assert!(target.join(".agents/skills/.gitkeep").is_file());
    assert!(target.join(".agents/agents/.gitkeep").is_file());
    assert!(target.join(".agents/commands/.gitkeep").is_file());
    // No skill, agent, or command copies and no skills.json in the
    // project: those live in .agents/ and belong to the standard.
    assert!(!target.join("docs/skills").exists());
    assert!(!target.join("docs/agents").exists());
    assert!(!target.join("docs/commands").exists());
    assert!(!target.join("skills.json").exists());
    assert!(
        target
            .join("docs/departments/Executive/README.md")
            .is_file()
    );
    let mut files = Vec::new();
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
    all_files(&target, &mut files);
    assert_eq!(files.len(), 43, "scaffold file count");
    // The scaffold is the project, nothing harness-specific: no
    // per-harness command/agent copies, no harness MCP configs, no hooks.
    // Harness integration is the harness's own plugin.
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
    assert!(!target.join(".mcp.json").exists());
    assert!(!target.join("mcp.json").exists());
    assert!(!target.join("hooks").exists());
    // No plugin manifests in the scaffolded repo; the manifests stay in
    // the Forge Anything repo.
    assert!(!target.join(".claude-plugin").exists());
    assert!(!target.join("gemini-extension.json").exists());
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn smoke_through_cli_succeeds() {
    let out = run_forge(&["smoke"]);
    assert!(
        out.status.success(),
        "forge-anything smoke failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("SMOKE TEST PASSED"));
}

#[test]
fn scaffold_without_a_source_tells_the_user_to_clone() {
    // FORGE_SOURCE to a dir with no checkout markers makes resolve() fail
    // fast, so the exe-dir walk-up is not consulted.
    let empty = std::env::temp_dir().join(format!("forge-cli-nosrc-{}", std::process::id()));
    let _ = fs::remove_dir_all(&empty);
    fs::create_dir_all(&empty).expect("make empty dir");
    let out = Command::new(forge_bin())
        .args(["scaffold"])
        .current_dir(&empty)
        .env("FORGE_SOURCE", &empty)
        .output()
        .expect("run forge scaffold");
    assert!(!out.status.success(), "scaffold without a source must fail");
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(
        text.contains("git clone https://github.com/galyarderlabs/forge-anything.git"),
        "scaffold error must tell the user to clone: {text}"
    );
    let _ = fs::remove_dir_all(&empty);
}

#[test]
fn scaffold_without_a_checkout_uses_the_embedded_bundle() {
    // scaffold must work from any working directory, not only from a
    // Forge Anything checkout: copy the test binary outside the checkout
    // and run it from an empty dir with no FORGE_SOURCE.
    let work = std::env::temp_dir().join(format!("forge-cli-embedded-{}", std::process::id()));
    let _ = fs::remove_dir_all(&work);
    let bin_dir = work.join("bin");
    let empty = work.join("project");
    fs::create_dir_all(&bin_dir).expect("make bin dir");
    fs::create_dir_all(&empty).expect("make empty dir");
    let copied = bin_dir.join("forge-anything");
    fs::copy(forge_bin(), &copied).expect("copy forge binary outside the checkout");
    let out = Command::new(&copied)
        .args(["scaffold"])
        .current_dir(&empty)
        .env_remove("FORGE_SOURCE")
        .output()
        .expect("run forge scaffold");
    assert!(
        out.status.success(),
        "scaffold without a checkout must succeed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("1 design specs"), "scaffold summary: {text}");
    assert!(text.contains("43 files total"), "scaffold summary: {text}");
    let _ = fs::remove_dir_all(&work);
}

#[test]
fn verify_passes_and_cleans_up() {
    // `forge-anything verify` runs the QUICK_START phase 3 checks end
    // to end: exit 0, one PASS line per step, the overall verdict, and
    // no temp dir left behind.
    let output = run_forge(&["verify"]);
    assert!(
        output.status.success(),
        "verify exits 0: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    for step in [
        "version",
        "scaffold",
        "gitkeep",
        "mcp-list-skills",
        "company-package",
        "company-import",
        "company-read",
    ] {
        assert!(
            stdout.contains(&format!("PASS {step}")),
            "stdout names PASS {step}:\n{stdout}"
        );
    }
    assert!(
        stdout.contains("VERIFY PASSED: all 7 checks passed."),
        "stdout: {stdout}"
    );
    let tmp_line = stdout
        .lines()
        .find(|l| l.starts_with("verify: working in "))
        .expect("verify prints its temp dir");
    let tmp = tmp_line
        .trim_start_matches("verify: working in ")
        .trim_end_matches(" (removed when done)");
    assert!(
        !Path::new(tmp).exists(),
        "temp dir {tmp} is removed after verify"
    );
}

#[test]
fn verify_help_names_the_steps_and_smoke() {
    let output = run_forge(&["verify", "--help"]);
    assert!(
        output.status.success(),
        "verify --help exits 0: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("mcp-list-skills"),
        "help names the mcp step: {stdout}"
    );
    assert!(
        stdout.contains("forge-anything smoke"),
        "help names smoke as the structural counterpart: {stdout}"
    );
}

#[test]
fn verify_http_passes_and_cleans_up() {
    // `forge-anything verify --http` runs the QUICK_START phase 4
    // checks over HTTP: exit 0, one PASS line per step, the overall
    // verdict, the temp dir removed, and the temp server stopped (its
    // port refuses connections afterwards).
    let output = run_forge(&["verify", "--http"]);
    assert!(
        output.status.success(),
        "verify --http exits 0: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    for step in [
        "version",
        "scaffold",
        "gitkeep",
        "http-health",
        "http-tools-list",
        "company-package",
        "http-company-import",
        "http-company-read",
    ] {
        assert!(
            stdout.contains(&format!("PASS {step}")),
            "stdout names PASS {step}:\n{stdout}"
        );
    }
    assert!(
        stdout.contains("VERIFY PASSED: all 8 checks passed."),
        "stdout: {stdout}"
    );
    let tmp_line = stdout
        .lines()
        .find(|l| l.starts_with("verify: working in "))
        .expect("verify --http prints its temp dir");
    let tmp = tmp_line
        .trim_start_matches("verify: working in ")
        .trim_end_matches(" (removed when done)");
    assert!(
        !Path::new(tmp).exists(),
        "temp dir {tmp} is removed after verify --http"
    );
    let port_line = stdout
        .lines()
        .find(|l| l.starts_with("verify: http server on 127.0.0.1:"))
        .expect("verify --http prints its server port");
    let port: u16 = port_line
        .trim_start_matches("verify: http server on 127.0.0.1:")
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse()
        .expect("server port parses");
    assert!(
        std::net::TcpStream::connect(("127.0.0.1", port)).is_err(),
        "the temp server on port {port} is stopped after verify --http"
    );
}

#[test]
fn verify_http_help_names_the_http_steps() {
    let output = run_forge(&["verify", "--help"]);
    assert!(
        output.status.success(),
        "verify --help exits 0: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    for step in [
        "--http",
        "http-health",
        "http-tools-list",
        "http-company-import",
    ] {
        assert!(stdout.contains(step), "help names {step}: {stdout}");
    }
}
