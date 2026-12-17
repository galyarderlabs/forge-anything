//! `forge-anything verify`: run the QUICK_START phase 3 verification end
//! to end, in one command. With `--http` it runs the phase 4 checks
//! instead: the same throwaway project, verified over HTTP.
//!
//! Phase 3 used to be a long block of commands the operator typed by
//! hand: check the version, scaffold a throwaway project, list the
//! `.gitkeep` files, call `list_skills` over stdio, write the minimal
//! Lean Dev Shop company package, import it, and read it back. Phase 4
//! was the same shape over HTTP, with long `curl -d` JSON blobs. This
//! command runs either flow itself, in a fresh temp dir that is removed
//! when done, and prints one PASS or FAIL line per step plus an overall
//! verdict.
//!
//! What the plain form checks, in order:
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
//! What `--http` checks, in order:
//!
//! 1. `version`: the binary runs and reports a non-empty version.
//! 2. `scaffold`: a throwaway project scaffolds from the binary's
//!    built-in source (43 files).
//! 3. `gitkeep`: the three `.agents/*/.gitkeep` files exist in it.
//! 4. `http-health`: the spawned HTTP server answers GET /health with
//!    no token (status ok, the binary's version).
//! 5. `http-tools-list`: POST /mcp `tools/list` returns 60 tools.
//! 6. `company-package`: the minimal Lean Dev Shop example is written.
//! 7. `http-company-import`: POST /mcp `company_import` imports it
//!    into a second project (1 agent, 0 teams, 0 projects, 0 tasks,
//!    1 skill).
//! 8. `http-company-read`: `list_companies` and `read_company` over
//!    HTTP show it back with its manifests.
//!
//! This is the behavior check. `forge-anything smoke` is the structural
//! counterpart: it checks the repo or project structure (departments,
//! manifest versions, symlinks), not the live behavior.
//!
//! Token-free and side-effect free outside its temp dir. The stdio
//! step never generates or reads a bearer token. The HTTP mode passes
//! the server a generated token with `--auth-token`, so the server
//! never reads or writes the saved token file in `~/.config`, and the
//! local policy allows everything, so no approval or snapshot is ever
//! written there either. The scaffold, the package, and the import all
//! write inside the temp dir only. The temp dir is removed on pass and
//! on fail alike, and the HTTP server is stopped the same way.

use crate::company;
use crate::json;
use crate::version;
use forge_scaffold::{scaffold as rs_scaffold, source as rs_source};
use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How long the spawned MCP server gets to answer before it is killed.
const MCP_TIMEOUT: Duration = Duration::from_secs(60);

/// How long the HTTP server gets to answer /health, and how long one
/// HTTP request gets, before verify gives up on it.
const HTTP_TIMEOUT: Duration = Duration::from_secs(30);

/// The file count a fresh scaffold reports. Pinned to the documented
/// contract: the scaffold e2e tests assert the same number.
const EXPECTED_SCAFFOLD_FILES: usize = 43;

/// The tool count `tools/list` returns. Pinned to the documented
/// contract: the MCP tests assert the same number.
const EXPECTED_HTTP_TOOLS: usize = 71;

/// The minimal Lean Dev Shop example, exactly as QUICK_START phase 3
/// wrote it by hand before this command existed.
const COMPANY_MD: &str = "---\nname: Lean Dev Shop\ndescription: Small engineering-focused AI company\nslug: lean-dev-shop\nschema: agentcompanies/v1\n---\n\nLean Dev Shop builds software.\n";
const CEO_AGENTS_MD: &str = "---\nname: CEO\ntitle: Chief Executive Officer\nreportsTo: null\nskills:\n  - forge\n---\n\nYou are the CEO.\n";
const CODE_REVIEW_SKILL_MD: &str = "---\nname: code-review\ndescription: Thorough code review skill\n---\n\nReview code changes.\n";

/// A verify step: its name for the PASS/FAIL line, and the check itself.
type Step<'a> = (&'static str, Box<dyn Fn() -> Result<(), String> + 'a>);

/// Dispatch `forge-anything verify [--http] [--help]`.
pub fn run(args: &[String]) -> Result<ExitCode, (u8, String)> {
    let mut http = false;
    for arg in args {
        match arg.as_str() {
            "--help" | "-h" => {
                print!("{VERIFY_HELP}");
                return Ok(ExitCode::from(0));
            }
            "--http" => http = true,
            _ => {
                return Err((1, format!("verify: unknown option '{arg}' (see --help)")));
            }
        }
    }

    let tmp = temp_dir();
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp)
        .map_err(|e| (2, format!("verify: cannot create {}: {e}", tmp.display())))?;
    let _guard = TempDirGuard(tmp.clone());
    println!("verify: working in {} (removed when done)", tmp.display());

    let project = tmp.join("my-project");
    let package = tmp.join("lean-dev-shop");
    let project_b = tmp.join("my-project-b");

    // The HTTP server, when asked for, starts before the steps and is
    // stopped when this function returns, pass or fail. Declared after
    // the temp-dir guard so it drops first: the server is stopped
    // before the temp dir is removed.
    let server = if http {
        Some(HttpServer::start(&tmp)?)
    } else {
        None
    };
    let _server_guard = ServerGuard(server);

    let steps: Vec<Step<'_>> = if http {
        let server = _server_guard.0.as_ref().expect("HTTP server started above");
        vec![
            ("version", Box::new(check_version)),
            ("scaffold", Box::new(|| check_scaffold(&project))),
            ("gitkeep", Box::new(|| check_gitkeep(&project))),
            ("http-health", Box::new(|| server.wait_ready())),
            (
                "http-tools-list",
                Box::new(|| check_http_tools_list(server)),
            ),
            (
                "company-package",
                Box::new(|| check_company_package(&package)),
            ),
            (
                "http-company-import",
                Box::new(|| check_http_company_import(server, &project_b)),
            ),
            (
                "http-company-read",
                Box::new(|| check_http_company_read(server)),
            ),
        ]
    } else {
        vec![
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
        ]
    };

    let total = steps.len();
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
    println!("VERIFY PASSED: all {total} checks passed.");
    Ok(ExitCode::from(0))
}

/// A fresh temp dir per verify run. The pid alone is not enough: two
/// verifies in one test process share a pid, so the clock is mixed in.
fn temp_dir() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    env::temp_dir().join(format!("forge-verify-{}-{nanos}", std::process::id()))
}

/// Removes the verify temp dir when it goes out of scope, on pass and
/// on fail alike, so no throwaway project is ever left behind.
struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Holds the HTTP server, if one was started, and stops it on drop.
struct ServerGuard(Option<HttpServer>);

impl Drop for ServerGuard {
    fn drop(&mut self) {
        if let Some(server) = self.0.take() {
            server.stop();
        }
    }
}

/// This binary's MCP server, spawned over HTTP on 127.0.0.1 with an
/// ephemeral port and a generated bearer token. The token is passed
/// with `--auth-token`, so the server never reads or writes the saved
/// token file. Stopped with `stop` (called from the guard's Drop).
struct HttpServer {
    child: Mutex<Option<Child>>,
    stderr: Mutex<Option<std::thread::JoinHandle<Vec<u8>>>>,
    port: u16,
    token: String,
}

impl HttpServer {
    /// Pick a free loopback port, generate a token, and spawn
    /// `forge-anything mcp --http` with the temp dir as its working
    /// directory, so relative paths resolve there (as in QUICK_START
    /// phase 4).
    fn start(tmp: &Path) -> Result<HttpServer, (u8, String)> {
        let port = free_port().map_err(|e| (2, e))?;
        let token = random_token();
        let exe = env::current_exe().map_err(|e| (2, format!("cannot find own binary: {e}")))?;
        let mut child = Command::new(exe)
            .arg("mcp")
            .arg("--http")
            .arg("--host")
            .arg("127.0.0.1")
            .arg("--port")
            .arg(port.to_string())
            .arg("--auth-token")
            .arg(&token)
            .current_dir(tmp)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| (2, format!("cannot start mcp --http: {e}")))?;
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        // Drain both pipes so the server can never block on a full
        // one. The stderr text is kept for the failure message.
        if let Some(mut out) = stdout {
            std::thread::spawn(move || {
                let mut buf = Vec::new();
                let _ = out.read_to_end(&mut buf);
            });
        }
        let stderr_handle = stderr.map(|mut err| {
            std::thread::spawn(move || {
                let mut buf = Vec::new();
                let _ = err.read_to_end(&mut buf);
                buf
            })
        });
        println!("verify: http server on 127.0.0.1:{port} (stopped when done)");
        Ok(HttpServer {
            child: Mutex::new(Some(child)),
            stderr: Mutex::new(stderr_handle),
            port,
            token,
        })
    }

    /// Stop the server: kill it, wait for it to exit, and drop the
    /// pipes. Safe to call twice.
    fn stop(&self) {
        if let Ok(mut slot) = self.child.lock() {
            if let Some(mut child) = slot.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    /// The server's stderr so far, for the failure message. Joins the
    /// drain thread, which returns once the server has exited.
    fn stderr_text(&self) -> String {
        let handle = self
            .stderr
            .lock()
            .map(|mut slot| slot.take())
            .unwrap_or(None);
        match handle {
            Some(h) => String::from_utf8_lossy(&h.join().unwrap_or_default())
                .trim()
                .to_string(),
            None => String::new(),
        }
    }

    /// Wait until GET /health answers 200, or give up. A server that
    /// exits early fails with its stderr; a server that never answers
    /// fails on the timeout, after being stopped.
    fn wait_ready(&self) -> Result<(), String> {
        let deadline = std::time::Instant::now() + HTTP_TIMEOUT;
        loop {
            match self.health() {
                Ok(()) => return Ok(()),
                Err(reason) => {
                    let exited = self
                        .child
                        .lock()
                        .map(|mut slot| match slot.as_mut() {
                            Some(child) => matches!(child.try_wait(), Ok(Some(_))),
                            None => true,
                        })
                        .unwrap_or(false);
                    if exited {
                        self.stop();
                        let detail = self.stderr_text();
                        return Err(if detail.is_empty() {
                            format!("http server exited before answering /health: {reason}")
                        } else {
                            format!("http server exited before answering /health: {detail}")
                        });
                    }
                    if std::time::Instant::now() > deadline {
                        self.stop();
                        return Err(format!(
                            "http server did not answer /health within {}s: {reason}",
                            HTTP_TIMEOUT.as_secs()
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
    }

    /// GET /health with no token. Expects 200, status ok, and the
    /// binary's version.
    fn health(&self) -> Result<(), String> {
        let (status, body) = http_request(self.port, "GET", "/health", None, None)?;
        if status != 200 {
            return Err(format!("GET /health returned HTTP {status}: {body}"));
        }
        let health = json::parse(&body).map_err(|e| format!("invalid JSON from /health: {e}"))?;
        if health.get("status").and_then(|v| v.as_str()) != Some("ok") {
            return Err(format!("GET /health has unexpected status: {body}"));
        }
        let want = version::version();
        if health.get("version").and_then(|v| v.as_str()) != Some(want.as_str()) {
            return Err(format!("GET /health has unexpected version: {body}"));
        }
        Ok(())
    }

    /// POST one JSON-RPC call to /mcp and return its result, or the
    /// error the server reported.
    fn mcp_call(&self, id: u64, method: &str, params: &str) -> Result<json::Json, String> {
        let body = format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"{method}\",\"params\":{params}}}"
        );
        let (status, text) =
            http_request(self.port, "POST", "/mcp", Some(&self.token), Some(&body))?;
        if status != 200 {
            return Err(format!("POST /mcp returned HTTP {status}: {text}"));
        }
        let envelope = json::parse(&text).map_err(|e| format!("invalid JSON from /mcp: {e}"))?;
        if let Some(err) = envelope.get("error") {
            let msg = err
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("unknown error");
            return Err(format!("MCP error: {msg}"));
        }
        envelope
            .get("result")
            .cloned()
            .ok_or_else(|| "MCP response has no result".to_string())
    }

    /// The text of a tool result: the first content item's text.
    fn tool_text(&self, id: u64, method: &str, params: &str) -> Result<String, String> {
        let result = self.mcp_call(id, method, params)?;
        let content = result
            .get("content")
            .ok_or_else(|| "tool result has no content".to_string())?;
        let first = match content {
            json::Json::Arr(items) => items
                .first()
                .ok_or_else(|| "tool result content is empty".to_string())?,
            _ => return Err("tool result content is not an array".to_string()),
        };
        first
            .get("text")
            .and_then(|t| t.as_str())
            .map(|t| t.to_string())
            .ok_or_else(|| "tool result has no text".to_string())
    }
}

/// A free loopback port: bind port 0, read what the OS picked, drop
/// the listener. The server may still lose the race for it; then its
/// startup fails and the health step reports it.
fn free_port() -> Result<u16, String> {
    let listener =
        TcpListener::bind(("127.0.0.1", 0)).map_err(|e| format!("cannot pick a free port: {e}"))?;
    listener
        .local_addr()
        .map(|a| a.port())
        .map_err(|e| format!("cannot read the picked port: {e}"))
}

/// A bearer token for the temp server: 24 bytes from /dev/urandom,
/// hex-encoded, falling back to pid plus clock. Never printed.
fn random_token() -> String {
    use std::fmt::Write as _;
    if let Ok(mut f) = fs::File::open("/dev/urandom") {
        let mut bytes = [0u8; 24];
        if f.read_exact(&mut bytes).is_ok() {
            let mut token = String::with_capacity(48);
            for b in bytes {
                let _ = write!(token, "{b:02x}");
            }
            return token;
        }
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("forge-verify-{}-{nanos}", std::process::id())
}

/// One HTTP request, read to EOF (the server closes the connection).
/// Returns the status code and the body.
fn http_request(
    port: u16,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Option<&str>,
) -> Result<(u16, String), String> {
    let mut stream = TcpStream::connect(("127.0.0.1", port))
        .map_err(|e| format!("cannot connect to 127.0.0.1:{port}: {e}"))?;
    let _ = stream.set_read_timeout(Some(HTTP_TIMEOUT));
    let _ = stream.set_write_timeout(Some(HTTP_TIMEOUT));
    let mut request =
        format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n");
    if let Some(t) = token {
        request.push_str(&format!("Authorization: Bearer {t}\r\n"));
    }
    if let Some(b) = body {
        request.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            b.len()
        ));
    }
    request.push_str("\r\n");
    stream
        .write_all(request.as_bytes())
        .map_err(|e| format!("cannot write the request: {e}"))?;
    if let Some(b) = body {
        stream
            .write_all(b.as_bytes())
            .map_err(|e| format!("cannot write the request body: {e}"))?;
    }
    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .map_err(|e| format!("cannot read the response: {e}"))?;
    let text = String::from_utf8_lossy(&raw).into_owned();
    let (head, body) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| "malformed HTTP response".to_string())?;
    let status = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| "malformed HTTP status line".to_string())?;
    Ok((status, body.to_string()))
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

/// Step 4 (stdio): the MCP server, spawned as this binary's `mcp`
/// subcommand, answers `list_skills` over stdio and the result names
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

/// Step 5 (--http): POST /mcp `tools/list` returns 60 tools.
fn check_http_tools_list(server: &HttpServer) -> Result<(), String> {
    let result = server.mcp_call(2, "tools/list", "{}")?;
    let tools = result
        .get("tools")
        .ok_or_else(|| "tools/list result has no tools".to_string())?;
    let count = match tools {
        json::Json::Arr(items) => items.len(),
        _ => return Err("tools/list result tools is not an array".to_string()),
    };
    if count != EXPECTED_HTTP_TOOLS {
        return Err(format!(
            "tools/list returned {count} tools, expected {EXPECTED_HTTP_TOOLS}"
        ));
    }
    Ok(())
}

/// Step 5 (stdio numbering): write the minimal Lean Dev Shop example package.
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

/// Step 7 (--http): import the example through the MCP, into a second
/// project, exactly as QUICK_START phase 4 did by hand. The package
/// path and the target dir are relative: the server resolves them
/// against its working directory, the temp dir.
fn check_http_company_import(server: &HttpServer, project_b: &Path) -> Result<(), String> {
    fs::create_dir_all(project_b)
        .map_err(|e| format!("cannot create {}: {e}", project_b.display()))?;
    let text = server.tool_text(
        3,
        "tools/call",
        r#"{"name":"company_import","arguments":{"from":"lean-dev-shop","dir":"my-project-b"}}"#,
    )?;
    let expected = "1 agents, 0 teams, 0 projects, 0 tasks, 1 skills";
    if !text.contains(expected) {
        return Err(format!("import summary has unexpected counts: {text}"));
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
    let text = company::read_company(project, "lean-dev-shop")
        .map_err(|(_, message)| message)?
        .replace('\\', "/");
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

/// Step 8 (--http): list and read the imported company back over HTTP
/// and check the manifest lines.
fn check_http_company_read(server: &HttpServer) -> Result<(), String> {
    let listing = server.tool_text(
        4,
        "tools/call",
        r#"{"name":"list_companies","arguments":{"dir":"my-project-b"}}"#,
    )?;
    if !listing.contains("Lean Dev Shop (lean-dev-shop)") {
        return Err(format!(
            "company list does not name Lean Dev Shop: {listing}"
        ));
    }
    let text = server
        .tool_text(
            5,
            "tools/call",
            r#"{"name":"read_company","arguments":{"slug":"lean-dev-shop","dir":"my-project-b"}}"#,
        )?
        .replace('\\', "/");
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
     Usage: forge-anything verify [--http] [--help]\n\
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
     With --http it runs the QUICK_START phase 4 checks over HTTP\n\
     instead, with the same temp dir: this binary's MCP server starts\n\
     on 127.0.0.1 with an ephemeral port and a generated token, and is\n\
     stopped when done:\n\
     \x20 1. version             the binary runs and reports its version\n\
     \x20 2. scaffold            a throwaway project scaffolds (43 files)\n\
     \x20 3. gitkeep             the three .agents/*/.gitkeep files exist\n\
     \x20 4. http-health         GET /health answers with no token (status\n\
     \x20                        ok, the binary's version)\n\
     \x20 5. http-tools-list     POST /mcp tools/list returns 60 tools\n\
     \x20 6. company-package     the minimal Lean Dev Shop example is\n\
     \x20                        written\n\
     \x20 7. http-company-import POST /mcp company_import imports the\n\
     \x20                        example into a second project (1 agent,\n\
     \x20                        1 skill)\n\
     \x20 8. http-company-read   list_companies and read_company over HTTP\n\
     \x20                        show it back with its manifests\n\
     \n\
     Prints PASS or FAIL per step and an overall verdict. Exit 0 when\n\
     every step passes, 1 naming the failing step otherwise.\n\
     \n\
     This is the behavior check. forge-anything smoke is the structural\n\
     counterpart: it checks the repo or project structure (departments,\n\
     manifest versions, symlinks), not the live behavior.\n";
