//! End-to-end tests for the `forge-anything mcp` stdio server.
//!
//! Drives the real binary over stdin/stdout with a full MCP session:
//! initialize, tools/list, tools/call for every tool, ping, an unknown
//! method, and a notification. Asserts on the JSON-RPC shapes and on the
//! actual skill content returned (read_skill `using-forge-anything` must
//! return that skill's real SKILL.md text).

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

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

/// Run one MCP session: write each request line, close stdin, collect the
/// response lines (one JSON object per line).
fn run_session(requests: &[&str]) -> Vec<String> {
    run_session_cwd(requests, &repo_root())
}

/// Run one MCP session with the server's working directory set to `cwd`.
/// The server resolves its source by walking up from the working
/// directory, so a scaffolded project wins over the checkout next to the
/// binary and over the embedded bundle.
fn run_session_cwd(requests: &[&str], cwd: &Path) -> Vec<String> {
    let mut child = Command::new(forge_bin())
        .arg("mcp")
        .current_dir(cwd)
        // The image/video error-path tests need the keys absent, whatever
        // the developer's environment holds.
        .env_remove("FORGE_IMAGE_API_KEY")
        .env_remove("FORGE_VIDEO_API_KEY")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn forge mcp");
    {
        let mut stdin = child.stdin.take().expect("child stdin");
        for req in requests {
            writeln!(stdin, "{req}").expect("write request");
        }
    }
    let stdout = child.stdout.take().expect("child stdout");
    let lines: Vec<String> = BufReader::new(stdout)
        .lines()
        .map(|l| l.expect("read response line"))
        .collect();
    let status = child.wait().expect("wait for forge mcp");
    assert!(status.success(), "forge mcp must exit 0 on stdin EOF");
    lines
}

fn tool_call(id: u32, name: &str, args: &str) -> String {
    format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"tools/call\",\"params\":{{\"name\":\"{name}\",\"arguments\":{args}}}}}"
    )
}

#[test]
fn mcp_session_answers_initialize_list_and_calls() {
    let scaffold_tmp = std::env::temp_dir().join(format!("forge-mcp-e2e-{}", std::process::id()));
    let _ = fs::remove_dir_all(&scaffold_tmp);
    let target = scaffold_tmp.join("scaffolded");
    let target_json = target.to_string_lossy().replace('\\', "\\\\");

    let requests = vec![
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-06-18\",\"capabilities\":{},\"clientInfo\":{\"name\":\"test\",\"version\":\"0\"}}}".to_string(),
        "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}".to_string(),
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\"}".to_string(),
        tool_call(3, "list_skills", "{}"),
        tool_call(4, "read_skill", "{\"name\":\"using-forge-anything\"}"),
        tool_call(5, "read_skill", "{\"name\":\"no-such-skill\"}"),
        tool_call(6, "read_command", "{\"name\":\"plan\"}"),
        tool_call(7, "scaffold", &format!("{{\"target\":\"{target_json}\",\"name\":\"mcp-probe\"}}")),
        "{\"jsonrpc\":\"2.0\",\"id\":8,\"method\":\"ping\"}".to_string(),
        "{\"jsonrpc\":\"2.0\",\"id\":9,\"method\":\"bogus/method\"}".to_string(),
    ];
    let req_refs: Vec<&str> = requests.iter().map(String::as_str).collect();
    let lines = run_session(&req_refs);

    // The notification gets no reply: 10 requests -> 9 responses.
    assert_eq!(
        lines.len(),
        9,
        "one response per request except the notification"
    );

    // initialize: serverInfo + protocol version + tools capability.
    assert!(lines[0].contains("\"id\":1"), "init id: {}", lines[0]);
    assert!(
        lines[0].contains("\"name\":\"forge-anything\""),
        "init serverInfo: {}",
        lines[0]
    );
    assert!(
        lines[0].contains("\"protocolVersion\":\"2025-06-18\""),
        "init protocol: {}",
        lines[0]
    );
    assert!(
        lines[0].contains("\"tools\":{}"),
        "init tools capability: {}",
        lines[0]
    );

    // tools/list: all 35 tools.
    for tool in [
        "list_skills",
        "read_skill",
        "read_command",
        "scaffold",
        "company_import",
        "list_companies",
        "read_company",
        "read",
        "write",
        "edit",
        "patch",
        "glob",
        "grep",
        "file-diff",
        "shell",
        "session-interrupt",
        "task-status",
        "webfetch",
        "websearch",
        "image-generate",
        "video-generate",
        "skill",
        "subagent",
        "todo",
        "question",
        "session-search",
        "opencode",
        "mcp-events",
        "mcp-resource",
        "artifact",
        "automation",
        "machine",
        "lsp",
        "plan",
        "execute",
    ] {
        assert!(
            lines[1].contains(&format!("\"name\":\"{tool}\"")),
            "tools/list has {tool}: {}",
            lines[1]
        );
    }

    // list_skills: the real skill inventory (176 skills, incl.
    // using-forge-anything). The inner JSON array is a text string, so it
    // arrives backslash-escaped.
    assert!(
        lines[2].contains("\\\"name\\\":\\\"using-forge-anything\\\""),
        "list_skills has using-forge-anything: {}",
        &lines[2][..300]
    );
    assert!(
        lines[2].contains("Use when starting any conversation"),
        "list_skills description: {}",
        lines[2]
    );

    // read_skill using-forge-anything: the skill's actual SKILL.md text, not a summary.
    let skill_md = fs::read_to_string(repo_root().join("skills/using-forge-anything/SKILL.md"))
        .expect("read using-forge-anything SKILL.md");
    let first_line = skill_md.lines().nth(4).unwrap_or("").trim();
    assert!(
        !first_line.is_empty(),
        "using-forge-anything SKILL.md has content past the frontmatter"
    );
    assert!(
        lines[3].contains(first_line),
        "read_skill returns SKILL.md: {}",
        &lines[3][..200.min(lines[3].len())]
    );
    assert!(
        lines[3].contains("\"isError\":false"),
        "read_skill succeeds: {}",
        &lines[3][..200.min(lines[3].len())]
    );

    // read_skill for a missing skill: a clear tool error, not a crash.
    assert!(
        lines[4].contains("\"isError\":true"),
        "missing skill isError: {}",
        lines[4]
    );
    assert!(
        lines[4].contains("skill 'no-such-skill' not found"),
        "missing skill message: {}",
        lines[4]
    );

    // read_command returns the real file contents.
    assert!(
        lines[5].contains("Restate requirements"),
        "read_command content: {}",
        &lines[5][..300.min(lines[5].len())]
    );

    // scaffold via the MCP tool produced a ready repo (library path, no subprocess).
    assert!(
        lines[6].contains("\"isError\":false"),
        "scaffold succeeds: {}",
        lines[6]
    );
    assert!(
        target
            .join("skills/using-forge-anything/SKILL.md")
            .is_file(),
        "scaffolded skills land"
    );
    assert!(
        target.join("agents/forge-ceo/SOUL.md").is_file(),
        "scaffolded agents land"
    );
    assert!(
        target.join("commands/plan.md").is_file(),
        "scaffolded commands land"
    );

    // ping answers with an empty result; unknown method is -32601.
    assert!(lines[7].contains("\"id\":8"), "ping id: {}", lines[7]);
    assert!(
        lines[7].contains("\"result\":{}"),
        "ping result: {}",
        lines[7]
    );
    assert!(
        lines[8].contains("\"code\":-32601"),
        "unknown method code: {}",
        lines[8]
    );
    assert!(
        lines[8].contains("method not found"),
        "unknown method message: {}",
        lines[8]
    );

    let _ = fs::remove_dir_all(&scaffold_tmp);
}

/// A minimal company package for the `company_import` tool test: 1 agent,
/// 1 skill, no teams/projects/tasks.
fn write_mcp_company_package(dir: &Path) {
    let write = |path: &Path, content: &str| {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent dirs");
        }
        fs::write(path, content).expect("write file");
    };
    write(
        &dir.join("COMPANY.md"),
        "---\nname: Lean Dev Shop\ndescription: Small engineering-focused AI company\nslug: lean-dev-shop\nschema: agentcompanies/v1\n---\n\nLean Dev Shop builds software.\n",
    );
    write(
        &dir.join("agents/ceo/AGENTS.md"),
        "---\nname: CEO\ntitle: Chief Executive Officer\nreportsTo: null\nskills:\n  - forge\n---\n\nYou are the CEO.\n",
    );
    write(
        &dir.join("skills/code-review/SKILL.md"),
        "---\nname: code-review\ndescription: Thorough code review skill\n---\n\nReview code changes.\n",
    );
}

#[test]
fn mcp_company_import_tool_works() {
    let tmp = std::env::temp_dir().join(format!("forge-mcp-company-import-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let pkg = tmp.join("lean-dev-shop");
    write_mcp_company_package(&pkg);
    let target = tmp.join("my-project");
    let pkg_json = pkg.to_string_lossy().replace('\\', "\\\\");
    let target_json = target.to_string_lossy().replace('\\', "\\\\");

    let requests = [
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-06-18\",\"capabilities\":{},\"clientInfo\":{\"name\":\"test\",\"version\":\"0\"}}}".to_string(),
        "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}".to_string(),
        tool_call(2, "company_import", &format!("{{\"from\":\"{pkg_json}\",\"dir\":\"{target_json}\"}}")),
        tool_call(3, "company_import", &format!("{{\"from\":\"{pkg_json}\",\"dir\":\"{target_json}\"}}")),
        tool_call(4, "company_import", &format!("{{\"from\":\"{pkg_json}\",\"dir\":\"{target_json}\",\"force\":true}}")),
        tool_call(5, "company_import", "{}"),
    ];
    let req_refs: Vec<&str> = requests.iter().map(String::as_str).collect();
    let lines = run_session(&req_refs);

    // The notification gets no reply: 6 requests -> 5 responses.
    assert_eq!(
        lines.len(),
        5,
        "one response per request except the notification"
    );

    // First import: ok, same summary as the CLI, files land self-contained.
    assert!(
        lines[1].contains("\"isError\":false"),
        "import succeeds: {}",
        lines[1]
    );
    assert!(
        lines[1].contains("Imported Lean Dev Shop (lean-dev-shop)"),
        "import summary: {}",
        lines[1]
    );
    assert!(
        lines[1].contains("1 agents, 0 teams, 0 projects, 0 tasks, 1 skills"),
        "import counts: {}",
        lines[1]
    );
    let dest = target.join("company/lean-dev-shop");
    assert!(dest.join("COMPANY.md").is_file(), "COMPANY.md lands");
    assert!(dest.join("agents/ceo/AGENTS.md").is_file(), "agent lands");
    assert!(
        dest.join("skills/code-review/SKILL.md").is_file(),
        "skill lands"
    );
    assert!(
        !target.join("skills").exists(),
        "nothing lands in the project root"
    );

    // Second import without force: a tool error, not a crash.
    assert!(
        lines[2].contains("\"isError\":true"),
        "re-import isError: {}",
        lines[2]
    );
    assert!(
        lines[2].contains("already imported"),
        "re-import message: {}",
        lines[2]
    );

    // With force: ok again.
    assert!(
        lines[3].contains("\"isError\":false"),
        "force import succeeds: {}",
        lines[3]
    );

    // Missing `from`: a clear tool error.
    assert!(
        lines[4].contains("\"isError\":true"),
        "missing from isError: {}",
        lines[4]
    );
    assert!(
        lines[4].contains("needs a 'from' argument"),
        "missing from message: {}",
        lines[4]
    );

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn mcp_company_list_and_read_tools_work() {
    let tmp = std::env::temp_dir().join(format!("forge-mcp-company-list-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let pkg = tmp.join("lean-dev-shop");
    write_mcp_company_package(&pkg);
    let target = tmp.join("my-project");
    let empty_target = tmp.join("empty-project");
    let pkg_json = pkg.to_string_lossy().replace('\\', "\\\\");
    let target_json = target.to_string_lossy().replace('\\', "\\\\");
    let empty_json = empty_target.to_string_lossy().replace('\\', "\\\\");

    let requests = [
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-06-18\",\"capabilities\":{},\"clientInfo\":{\"name\":\"test\",\"version\":\"0\"}}}".to_string(),
        "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}".to_string(),
        tool_call(2, "company_import", &format!("{{\"from\":\"{pkg_json}\",\"dir\":\"{target_json}\"}}")),
        tool_call(3, "list_companies", &format!("{{\"dir\":\"{target_json}\"}}")),
        tool_call(4, "read_company", &format!("{{\"slug\":\"lean-dev-shop\",\"dir\":\"{target_json}\"}}")),
        tool_call(5, "read_company", &format!("{{\"slug\":\"no-such-shop\",\"dir\":\"{target_json}\"}}")),
        tool_call(6, "list_companies", &format!("{{\"dir\":\"{empty_json}\"}}")),
    ];
    let req_refs: Vec<&str> = requests.iter().map(String::as_str).collect();
    let lines = run_session(&req_refs);

    // The notification gets no reply: 7 requests -> 6 responses.
    assert_eq!(
        lines.len(),
        6,
        "one response per request except the notification"
    );

    // list_companies: the imported company, with name, slug, and counts.
    assert!(
        lines[2].contains("\"isError\":false"),
        "list succeeds: {}",
        lines[2]
    );
    assert!(
        lines[2].contains("Lean Dev Shop (lean-dev-shop)"),
        "list shows the company: {}",
        lines[2]
    );
    assert!(
        lines[2].contains("1 agents"),
        "list counts agents: {}",
        lines[2]
    );
    assert!(
        lines[2].contains("1 skills"),
        "list counts skills: {}",
        lines[2]
    );

    // read_company: the COMPANY.md body plus one line per manifest.
    assert!(
        lines[3].contains("\"isError\":false"),
        "read succeeds: {}",
        lines[3]
    );
    assert!(
        lines[3].contains("Lean Dev Shop builds software."),
        "read shows the body: {}",
        lines[3]
    );
    assert!(
        lines[3].contains("agents/ceo/AGENTS.md (agent): CEO"),
        "read lists the agent: {}",
        lines[3]
    );
    assert!(
        lines[3].contains("skills/code-review/SKILL.md (skill): code-review"),
        "read lists the skill: {}",
        lines[3]
    );

    // Unknown slug: a tool error, not a crash.
    assert!(
        lines[4].contains("\"isError\":true"),
        "unknown slug isError: {}",
        lines[4]
    );
    assert!(
        lines[4].contains("no company 'no-such-shop' imported"),
        "unknown slug message: {}",
        lines[4]
    );

    // Empty project: a plain "none" line, not an error.
    assert!(
        lines[5].contains("\"isError\":false"),
        "empty list succeeds: {}",
        lines[5]
    );
    assert!(
        lines[5].contains("No companies imported"),
        "empty list message: {}",
        lines[5]
    );

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn mcp_without_a_source_reports_it_instead_of_crashing() {
    // A temp dir with no checkout markers, pinned via FORGE_SOURCE: the
    // server still answers initialize, and tools report the missing source
    // clearly. (FORGE_SOURCE to a non-source dir makes resolve() fail, so
    // the exe-dir walk-up is not consulted — that is the scaffold's own
    // resolution rule, reused here.)
    let empty = std::env::temp_dir().join(format!("forge-mcp-nosrc-{}", std::process::id()));
    let _ = fs::remove_dir_all(&empty);
    fs::create_dir_all(&empty).expect("make empty dir");
    let mut child = Command::new(forge_bin())
        .arg("mcp")
        .current_dir(&empty)
        .env("FORGE_SOURCE", &empty)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn forge mcp");
    {
        let mut stdin = child.stdin.take().expect("child stdin");
        writeln!(
            stdin,
            "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{{}}}}"
        )
        .expect("write init");
        writeln!(stdin, "{}", tool_call(2, "list_skills", "{}")).expect("write list_skills");
    }
    let stdout = child.stdout.take().expect("child stdout");
    let mut stderr = child.stderr.take().expect("child stderr");
    let lines: Vec<String> = BufReader::new(stdout)
        .lines()
        .map(|l| l.expect("read response line"))
        .collect();
    let status = child.wait().expect("wait for forge mcp");
    let mut stderr_text = String::new();
    stderr
        .read_to_string(&mut stderr_text)
        .expect("read stderr");
    assert!(status.success(), "server exits 0 even without a source");
    assert_eq!(lines.len(), 2, "both requests answered");
    assert!(
        lines[0].contains("\"name\":\"forge-anything\""),
        "init still works: {}",
        lines[0]
    );
    assert!(
        lines[1].contains("\"isError\":true"),
        "list_skills errors: {}",
        lines[1]
    );
    assert!(
        lines[1].contains("no Forge Anything source checkout found"),
        "missing-source message: {}",
        lines[1]
    );
    assert!(
        lines[1].contains("git clone https://github.com/galyarderlabs/forge-anything.git"),
        "tool error must tell the user to clone: {}",
        lines[1]
    );
    assert!(
        stderr_text.contains("git clone https://github.com/galyarderlabs/forge-anything.git"),
        "startup warning must tell the user to clone: {stderr_text}"
    );
    let _ = fs::remove_dir_all(&empty);
}

#[test]
fn mcp_help_lists_the_server() {
    let out = Command::new(forge_bin())
        .args(["mcp", "--help"])
        .current_dir(repo_root())
        .output()
        .expect("run forge mcp --help");
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("forge-anything mcp"));
    assert!(text.contains("list_skills"));
}

/// The response line for one request id (the session answers in order,
/// but looking by id keeps the assertions independent of position).
fn response_for(lines: &[String], id: u32) -> &str {
    let needle = format!("\"id\":{id}");
    lines
        .iter()
        .find(|l| l.contains(&needle))
        .map(String::as_str)
        .unwrap_or_else(|| panic!("no response with id {id}"))
}

#[test]
fn mcp_file_and_workflow_tools_work() {
    let tmp = std::env::temp_dir().join(format!("forge-mcp-tools-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).expect("make temp dir");
    let note = tmp.join("note.txt");
    let other = tmp.join("other.txt");
    let code = tmp.join("code.rs");
    let plan_path = tmp.join("plan.md");
    let out_path = tmp.join("out.txt");
    fs::write(&code, "fn hello() {}\nstruct Thing {}\n").expect("write code.rs");

    let requests = vec![
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-06-18\",\"capabilities\":{},\"clientInfo\":{\"name\":\"test\",\"version\":\"0\"}}}".to_string(),
        tool_call(2, "write", &format!("{{\"path\":\"{}\",\"content\":\"alpha\\nbeta\\ngamma\\n\"}}", note.display())),
        tool_call(3, "read", &format!("{{\"path\":\"{}\"}}", note.display())),
        tool_call(4, "read", &format!("{{\"path\":\"{}\",\"offset\":2,\"limit\":1}}", note.display())),
        tool_call(5, "edit", &format!("{{\"path\":\"{}\",\"old\":\"beta\",\"new\":\"BETA\"}}", note.display())),
        tool_call(6, "read", &format!("{{\"path\":\"{}\"}}", note.display())),
        tool_call(7, "edit", &format!("{{\"path\":\"{}\",\"old\":\"missing\",\"new\":\"x\"}}", note.display())),
        tool_call(8, "write", &format!("{{\"path\":\"{}\",\"content\":\"one\\ntwo\\n\"}}", other.display())),
        tool_call(9, "patch", &format!("{{\"edits\":[{{\"path\":\"{}\",\"old\":\"alpha\",\"new\":\"ALPHA\"}},{{\"path\":\"{}\",\"old\":\"one\",\"new\":\"ONE\"}}]}}", note.display(), other.display())),
        tool_call(10, "glob", &format!("{{\"pattern\":\"**/*.txt\",\"dir\":\"{}\"}}", tmp.display())),
        tool_call(11, "grep", &format!("{{\"pattern\":\"ALPHA\",\"dir\":\"{}\"}}", tmp.display())),
        tool_call(12, "file-diff", &format!("{{\"a\":\"{}\",\"b\":\"{}\"}}", note.display(), other.display())),
        tool_call(13, "shell", "{\"command\":\"echo hello-mcp\"}"),
        tool_call(14, "shell", "{\"command\":\"sleep 30\",\"async\":true}"),
        tool_call(15, "session-interrupt", "{\"task_id\":1}"),
        tool_call(16, "todo", "{\"op\":\"add\",\"text\":\"first task\"}"),
        tool_call(17, "todo", "{\"op\":\"add\",\"text\":\"second task\"}"),
        tool_call(18, "todo", "{\"op\":\"list\"}"),
        tool_call(19, "todo", "{\"op\":\"complete\",\"id\":1}"),
        tool_call(20, "todo", "{\"op\":\"list\"}"),
        tool_call(21, "question", "{\"question\":\"which one?\",\"options\":[\"a\",\"b\"]}"),
        tool_call(22, "plan", &format!("{{\"goal\":\"test plan\",\"name\":\"mcp-test-plan\",\"path\":\"{}\",\"tasks\":[\"do x\"]}}", plan_path.display())),
        tool_call(23, "artifact", &format!("{{\"path\":\"{}\",\"content\":\"artifact body\"}}", out_path.display())),
        tool_call(24, "machine", "{}"),
        tool_call(25, "lsp", &format!("{{\"op\":\"symbols\",\"path\":\"{}\"}}", code.display())),
        tool_call(26, "lsp", &format!("{{\"op\":\"references\",\"symbol\":\"hello\",\"path\":\"{}\"}}", tmp.display())),
        tool_call(27, "session-search", "{\"query\":\"todo\"}"),
        tool_call(28, "mcp-events", "{}"),
        tool_call(29, "mcp-resource", "{\"uri\":\"forge://skills/using-forge-anything\"}"),
        tool_call(30, "subagent", "{\"agent\":\"software-engineer\",\"goal\":\"test goal\"}"),
        tool_call(31, "skill", "{\"name\":\"using-forge-anything\"}"),
        tool_call(32, "execute", &format!("{{\"calls\":[{{\"tool\":\"read\",\"arguments\":{{\"path\":\"{}\"}}}},{{\"tool\":\"todo\",\"arguments\":{{\"op\":\"list\"}}}}]}}", note.display())),
        tool_call(33, "opencode", "{}"),
        tool_call(34, "image-generate", "{\"prompt\":\"x\"}"),
        tool_call(35, "video-generate", "{\"prompt\":\"x\"}"),
        tool_call(36, "webfetch", "{\"url\":\"ftp://example.com/x\"}"),
        tool_call(37, "read", &format!("{{\"path\":\"{}\"}}", tmp.join("nonexistent.txt").display())),
        tool_call(38, "no_such_tool", "{}"),
        tool_call(39, "shell", "{\"command\":\"echo async-done\",\"async\":true}"),
        tool_call(40, "shell", "{\"command\":\"sleep 1\"}"),
        tool_call(41, "task-status", "{\"task_id\":2}"),
        tool_call(42, "task-status", "{\"task_id\":999}"),
    ];
    let req_refs: Vec<&str> = requests.iter().map(String::as_str).collect();
    let lines = run_session(&req_refs);
    assert_eq!(lines.len(), 42, "one response per request");

    assert!(
        response_for(&lines, 2).contains("wrote 17 bytes"),
        "write: {}",
        response_for(&lines, 2)
    );
    assert!(
        response_for(&lines, 3).contains("alpha"),
        "read full: {}",
        response_for(&lines, 3)
    );
    assert!(
        response_for(&lines, 3).contains("gamma"),
        "read full: {}",
        response_for(&lines, 3)
    );
    assert!(
        response_for(&lines, 4).contains("beta"),
        "read range: {}",
        response_for(&lines, 4)
    );
    assert!(
        !response_for(&lines, 4).contains("alpha"),
        "read range excludes other lines: {}",
        response_for(&lines, 4)
    );
    assert!(
        response_for(&lines, 5).contains("edited"),
        "edit: {}",
        response_for(&lines, 5)
    );
    assert!(
        response_for(&lines, 6).contains("BETA"),
        "read after edit: {}",
        response_for(&lines, 6)
    );
    assert!(
        response_for(&lines, 7).contains("\"isError\":true"),
        "edit miss errors: {}",
        response_for(&lines, 7)
    );
    assert!(
        response_for(&lines, 8).contains("wrote 8 bytes"),
        "write other: {}",
        response_for(&lines, 8)
    );
    assert!(
        response_for(&lines, 9).contains("patched 2 file(s)"),
        "patch: {}",
        response_for(&lines, 9)
    );
    assert!(
        response_for(&lines, 10).contains("note.txt"),
        "glob note: {}",
        response_for(&lines, 10)
    );
    assert!(
        response_for(&lines, 10).contains("other.txt"),
        "glob other: {}",
        response_for(&lines, 10)
    );
    assert!(
        !response_for(&lines, 10).contains("code.rs"),
        "glob excludes .rs: {}",
        response_for(&lines, 10)
    );
    assert!(
        response_for(&lines, 11).contains("note.txt:1: ALPHA"),
        "grep: {}",
        response_for(&lines, 11)
    );
    assert!(
        response_for(&lines, 12).contains("- ALPHA"),
        "diff minus: {}",
        response_for(&lines, 12)
    );
    assert!(
        response_for(&lines, 12).contains("+ ONE"),
        "diff plus: {}",
        response_for(&lines, 12)
    );
    assert!(
        response_for(&lines, 13).contains("hello-mcp"),
        "shell output: {}",
        response_for(&lines, 13)
    );
    assert!(
        response_for(&lines, 13).contains("exit 0"),
        "shell exit: {}",
        response_for(&lines, 13)
    );
    assert!(
        response_for(&lines, 14).contains("shell task 1 started"),
        "async shell: {}",
        response_for(&lines, 14)
    );
    assert!(
        response_for(&lines, 15).contains("interrupted"),
        "interrupt: {}",
        response_for(&lines, 15)
    );
    assert!(
        response_for(&lines, 16).contains("todo 1 added"),
        "todo add 1: {}",
        response_for(&lines, 16)
    );
    assert!(
        response_for(&lines, 17).contains("todo 2 added"),
        "todo add 2: {}",
        response_for(&lines, 17)
    );
    assert!(
        response_for(&lines, 18).contains("1 [ ] first task"),
        "todo list: {}",
        response_for(&lines, 18)
    );
    assert!(
        response_for(&lines, 18).contains("2 [ ] second task"),
        "todo list: {}",
        response_for(&lines, 18)
    );
    assert!(
        response_for(&lines, 19).contains("todo 1 completed"),
        "todo complete: {}",
        response_for(&lines, 19)
    );
    assert!(
        response_for(&lines, 20).contains("1 [x] first task"),
        "todo list after complete: {}",
        response_for(&lines, 20)
    );
    assert!(
        response_for(&lines, 21).contains("question: which one?"),
        "question: {}",
        response_for(&lines, 21)
    );
    assert!(
        response_for(&lines, 21).contains("1. a"),
        "question options: {}",
        response_for(&lines, 21)
    );
    assert!(
        response_for(&lines, 22).contains("wrote plan to"),
        "plan: {}",
        response_for(&lines, 22)
    );
    assert!(
        response_for(&lines, 23).contains("wrote 13 bytes"),
        "artifact: {}",
        response_for(&lines, 23)
    );
    assert!(
        response_for(&lines, 24).contains("os: linux"),
        "machine: {}",
        response_for(&lines, 24)
    );
    assert!(
        response_for(&lines, 25).contains("fn hello"),
        "lsp symbols fn: {}",
        response_for(&lines, 25)
    );
    assert!(
        response_for(&lines, 25).contains("struct Thing"),
        "lsp symbols struct: {}",
        response_for(&lines, 25)
    );
    assert!(
        response_for(&lines, 26).contains("code.rs:1:"),
        "lsp references: {}",
        response_for(&lines, 26)
    );
    assert!(
        response_for(&lines, 27).contains("todo: ok"),
        "session-search: {}",
        response_for(&lines, 27)
    );
    assert!(
        response_for(&lines, 28).contains("write: ok"),
        "mcp-events: {}",
        response_for(&lines, 28)
    );
    assert!(
        response_for(&lines, 29).contains("Use when starting any conversation"),
        "mcp-resource: {}",
        response_for(&lines, 29)
    );
    assert!(
        response_for(&lines, 30).contains("delegate to agent 'software-engineer'"),
        "subagent: {}",
        response_for(&lines, 30)
    );
    assert!(
        response_for(&lines, 30).contains("test goal"),
        "subagent goal: {}",
        response_for(&lines, 30)
    );
    assert!(
        response_for(&lines, 31).contains("skill: using-forge-anything"),
        "skill: {}",
        response_for(&lines, 31)
    );
    assert!(
        response_for(&lines, 32).contains("read: ok"),
        "execute read: {}",
        response_for(&lines, 32)
    );
    assert!(
        response_for(&lines, 32).contains("todo: ok"),
        "execute todo: {}",
        response_for(&lines, 32)
    );
    assert!(
        response_for(&lines, 33).contains("server: forge-anything"),
        "opencode: {}",
        response_for(&lines, 33)
    );
    assert!(
        response_for(&lines, 33).contains("tools: 35"),
        "opencode tool count: {}",
        response_for(&lines, 33)
    );
    assert!(
        response_for(&lines, 34).contains("\"isError\":true"),
        "image-generate needs a key: {}",
        response_for(&lines, 34)
    );
    assert!(
        response_for(&lines, 34).contains("FORGE_IMAGE_API_KEY"),
        "image-generate key message: {}",
        response_for(&lines, 34)
    );
    assert!(
        response_for(&lines, 35).contains("\"isError\":true"),
        "video-generate needs a key: {}",
        response_for(&lines, 35)
    );
    assert!(
        response_for(&lines, 35).contains("FORGE_VIDEO_API_KEY"),
        "video-generate key message: {}",
        response_for(&lines, 35)
    );
    assert!(
        response_for(&lines, 36).contains("\"isError\":true"),
        "webfetch scheme error: {}",
        response_for(&lines, 36)
    );
    assert!(
        response_for(&lines, 36).contains("only fetches http(s)"),
        "webfetch scheme message: {}",
        response_for(&lines, 36)
    );
    assert!(
        response_for(&lines, 37).contains("\"isError\":true"),
        "read missing errors: {}",
        response_for(&lines, 37)
    );
    assert!(
        response_for(&lines, 38).contains("\"isError\":true"),
        "unknown tool errors: {}",
        response_for(&lines, 38)
    );
    assert!(
        response_for(&lines, 38).contains("unknown tool"),
        "unknown tool message: {}",
        response_for(&lines, 38)
    );
    assert!(
        response_for(&lines, 39).contains("shell task 2 started"),
        "async shell 2: {}",
        response_for(&lines, 39)
    );
    assert!(
        response_for(&lines, 40).contains("exit 0"),
        "sync sleep: {}",
        response_for(&lines, 40)
    );
    assert!(
        response_for(&lines, 41).contains("async-done"),
        "task-status output: {}",
        response_for(&lines, 41)
    );
    assert!(
        response_for(&lines, 41).contains("exit 0"),
        "task-status exit: {}",
        response_for(&lines, 41)
    );
    assert!(
        response_for(&lines, 42).contains("\"isError\":true"),
        "task-status missing errors: {}",
        response_for(&lines, 42)
    );
    assert!(
        response_for(&lines, 42).contains("no shell task 999"),
        "task-status missing message: {}",
        response_for(&lines, 42)
    );

    // The plan and artifact files actually landed on disk.
    let plan_text = fs::read_to_string(&plan_path).expect("read plan file");
    assert!(
        plan_text.contains("# Plan: test plan"),
        "plan file: {plan_text}"
    );
    assert!(plan_text.contains("- [ ] do x"), "plan task: {plan_text}");
    assert_eq!(
        fs::read_to_string(&out_path).expect("read artifact file"),
        "artifact body"
    );

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn mcp_without_a_checkout_uses_the_embedded_bundle() {
    // The server must serve skills from any working directory, not only
    // from a Forge Anything checkout: copy the test binary outside the
    // checkout, run it from an empty dir with no FORGE_SOURCE, and
    // list_skills must answer with the real skills instead of erroring.
    let work = std::env::temp_dir().join(format!("forge-mcp-embedded-{}", std::process::id()));
    let _ = fs::remove_dir_all(&work);
    let bin_dir = work.join("bin");
    let empty = work.join("project");
    fs::create_dir_all(&bin_dir).expect("make bin dir");
    fs::create_dir_all(&empty).expect("make empty dir");
    let copied = bin_dir.join("forge-anything");
    fs::copy(forge_bin(), &copied).expect("copy forge binary outside the checkout");
    let mut child = Command::new(&copied)
        .arg("mcp")
        .current_dir(&empty)
        .env_remove("FORGE_SOURCE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn forge mcp");
    {
        let mut stdin = child.stdin.take().expect("child stdin");
        writeln!(
            stdin,
            "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{{}}}}"
        )
        .expect("write init");
        writeln!(stdin, "{}", tool_call(2, "list_skills", "{}")).expect("write list_skills");
        writeln!(
            stdin,
            "{}",
            tool_call(3, "read_skill", "{\"name\":\"using-forge-anything\"}")
        )
        .expect("write read_skill");
    }
    let stdout = child.stdout.take().expect("child stdout");
    let lines: Vec<String> = BufReader::new(stdout)
        .lines()
        .map(|l| l.expect("read response line"))
        .collect();
    let status = child.wait().expect("wait for forge mcp");
    assert!(status.success(), "server exits 0");
    assert_eq!(lines.len(), 3, "all requests answered");
    assert!(
        !lines[1].contains("\"isError\":true"),
        "list_skills must not error without a checkout: {}",
        lines[1]
    );
    assert!(
        lines[1].contains("using-forge-anything"),
        "embedded list_skills must include using-forge-anything: {}",
        lines[1]
    );
    assert!(
        !lines[2].contains("\"isError\":true"),
        "read_skill must not error without a checkout: {}",
        lines[2]
    );
    assert!(
        lines[2].contains("using-forge-anything"),
        "embedded read_skill must return the skill text: {}",
        lines[2]
    );
    let _ = fs::remove_dir_all(&work);
}

#[test]
fn mcp_server_reads_the_project_it_runs_inside() {
    // The separation the scaffold relies on: a harness gets Forge through
    // its plugin, which wires this MCP server, and the server uses the
    // project it runs inside as its source (it walks up from its working
    // directory looking for the markers), falling back to the embedded
    // bundle only when there is no project or checkout in the path.
    // Scaffold a project, then run the server from inside it: list_skills
    // must return the project's own 37 curated skills, not the bundle's
    // 176, and a bundle-only skill (exchange-data) must be absent.
    let work = std::env::temp_dir().join(format!("forge-mcp-project-{}", std::process::id()));
    let _ = fs::remove_dir_all(&work);
    let target = work.join("mcp-project");
    let scaffold = Command::new(forge_bin())
        .args([
            "scaffold",
            "--source",
            &repo_root().to_string_lossy(),
            "--name",
            "mcp-project",
        ])
        .arg(&target)
        .output()
        .expect("run forge scaffold");
    assert!(
        scaffold.status.success(),
        "scaffold failed: {}",
        String::from_utf8_lossy(&scaffold.stderr)
    );
    let requests = [
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-06-18\",\"capabilities\":{},\"clientInfo\":{\"name\":\"test\",\"version\":\"0\"}}}".to_string(),
        "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}".to_string(),
        tool_call(2, "list_skills", "{}"),
    ];
    let req_refs: Vec<&str> = requests.iter().map(String::as_str).collect();
    let lines = run_session_cwd(&req_refs, &target);
    assert_eq!(
        lines.len(),
        2,
        "one response per request except the notification"
    );
    let list = &lines[1];
    assert!(
        !list.contains("\\\"isError\\\":true"),
        "list_skills must not error inside a project: {list}"
    );
    let count = list.matches("\\\"name\\\":\\\"").count();
    assert_eq!(
        count, 37,
        "the server inside a project must serve the project's 37 curated skills, not the bundle's 176: {list}"
    );
    assert!(
        list.contains("\\\"name\\\":\\\"using-forge-anything\\\""),
        "project list_skills must include using-forge-anything: {list}"
    );
    assert!(
        !list.contains("exchange-data"),
        "project list_skills must not include the bundle-only exchange-data skill: {list}"
    );
    let _ = fs::remove_dir_all(&work);
}
