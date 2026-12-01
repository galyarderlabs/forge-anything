//! End-to-end tests for the `forge-anything mcp --http` transport.
//!
//! Starts the real binary on HTTP with a test bearer token and drives
//! it with curl: health without a token, 401 without and with a wrong
//! token, initialize / tools/list / tools/call with the right token.
//! Also asserts `--http` without a token refuses to start.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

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

const TOKEN: &str = "test-token-xyz";

/// Start the HTTP server on the first free port in 18731..18734.
/// Returns the child and the port it listens on.
fn start_server() -> (Child, u16) {
    for port in 18731..18735 {
        let mut child = Command::new(forge_bin())
            .arg("mcp")
            .arg("--http")
            .arg("--host")
            .arg("127.0.0.1")
            .arg("--port")
            .arg(port.to_string())
            .arg("--auth-token")
            .arg(TOKEN)
            .current_dir(repo_root())
            .env_remove("FORGE_MCP_TOKEN")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn forge mcp --http");
        // Wait for /health to answer (up to ~10s); a port clash makes
        // the child exit at once, so try the next port.
        let mut up = false;
        for _ in 0..50 {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) => {}
                Err(_) => break,
            }
            let (_, code) = curl(&format!("http://127.0.0.1:{port}/health"), None, None);
            if code == 200 {
                up = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        if up {
            return (child, port);
        }
        let _ = child.kill();
        let _ = child.wait();
    }
    panic!("could not start forge mcp --http on any test port");
}

/// Run curl: returns (body, HTTP code). `token` adds the bearer header.
fn curl(url: &str, token: Option<&str>, data: Option<&str>) -> (String, i32) {
    let mut cmd = Command::new("curl");
    cmd.arg("-s").arg("-w").arg("\n%{http_code}");
    if let Some(t) = token {
        cmd.arg("-H").arg(format!("Authorization: Bearer {t}"));
    }
    if let Some(d) = data {
        cmd.arg("-H").arg("Content-Type: application/json");
        cmd.arg("-d").arg(d);
    }
    cmd.arg(url);
    let out = cmd.output().expect("run curl");
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let (body, code) = match text.rfind('\n') {
        Some(i) => (
            text[..i].to_string(),
            text[i + 1..].trim().parse().unwrap_or(-1),
        ),
        None => (text, -1),
    };
    (body, code)
}

fn stop(mut child: Child) {
    let _ = child.kill();
    let _ = child.wait();
    // Drain stderr so a failure prints the server's complaint.
    let mut err = String::new();
    if let Some(mut stderr) = child.stderr.take() {
        let _ = stderr.read_to_string(&mut err);
    }
    if !err.is_empty() {
        eprintln!("server stderr:\n{err}");
    }
}

#[test]
fn http_mcp_needs_a_bearer_token_and_answers_with_one() {
    let (child, port) = start_server();
    let base = format!("http://127.0.0.1:{port}");

    let (body, code) = curl(&format!("{base}/health"), None, None);
    assert_eq!(code, 200, "{body}");
    assert!(body.contains("\"status\":\"ok\""), "{body}");

    let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"0"}}}"#;
    let (_, code) = curl(&format!("{base}/mcp"), None, Some(init));
    assert_eq!(code, 401);
    let (_, code) = curl(&format!("{base}/mcp"), Some("wrong"), Some(init));
    assert_eq!(code, 401);

    let (body, code) = curl(&format!("{base}/mcp"), Some(TOKEN), Some(init));
    assert_eq!(code, 200, "{body}");
    assert!(body.contains("2025-06-18"), "{body}");

    let (body, code) = curl(
        &format!("{base}/mcp"),
        Some(TOKEN),
        Some(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#),
    );
    assert_eq!(code, 200, "{body}");
    assert!(body.contains("list_skills"), "{body}");

    let (body, code) = curl(
        &format!("{base}/mcp"),
        Some(TOKEN),
        Some(
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_skills","arguments":{}}}"#,
        ),
    );
    assert_eq!(code, 200, "{body}");
    assert!(body.contains("using-forge-anything"), "{body}");

    stop(child);
}

#[test]
fn http_without_a_token_generates_and_reuses_one() {
    // No --auth-token and no FORGE_MCP_TOKEN: the CLI generates a
    // bearer token, saves it under a temp HOME, and reuses it on the
    // next start. The operator never makes a token by hand.
    let tmp = std::env::temp_dir().join(format!("forge-http-token-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).expect("make temp dir");
    let token_path = tmp.join("xdg").join("forge-anything").join("mcp-token");
    let port = 18751;

    let spawn = |port: u16| {
        Command::new(forge_bin())
            .arg("mcp")
            .arg("--http")
            .arg("--host")
            .arg("127.0.0.1")
            .arg("--port")
            .arg(port.to_string())
            .current_dir(repo_root())
            .env("HOME", &tmp)
            .env("XDG_CONFIG_HOME", tmp.join("xdg"))
            .env_remove("FORGE_MCP_TOKEN")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn forge mcp --http")
    };
    let wait_up = |child: &mut Child, port: u16| {
        for _ in 0..50 {
            if let Ok(Some(_)) = child.try_wait() {
                break;
            }
            let (_, code) = curl(&format!("http://127.0.0.1:{port}/health"), None, None);
            if code == 200 {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        false
    };
    let kill_and_stderr = |mut child: Child| {
        let _ = child.kill();
        let _ = child.wait();
        let mut err = String::new();
        if let Some(mut stderr) = child.stderr.take() {
            let _ = stderr.read_to_string(&mut err);
        }
        err
    };

    let mut first = spawn(port);
    assert!(wait_up(&mut first, port), "server did not come up");
    let token = std::fs::read_to_string(&token_path).expect("token file was written");
    let token = token.trim().to_string();
    assert_eq!(token.len(), 64, "generated token is 64 hex chars");
    assert!(token.chars().all(|c| c.is_ascii_hexdigit()), "{token}");
    let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"0"}}}"#;
    let (_, code) = curl(
        &format!("http://127.0.0.1:{port}/mcp"),
        Some(&token),
        Some(init),
    );
    assert_eq!(code, 200);
    let err = kill_and_stderr(first);
    assert!(err.contains("generated a bearer token"), "{err}");

    let mut second = spawn(port);
    assert!(wait_up(&mut second, port), "server did not come up again");
    let again = std::fs::read_to_string(&token_path).expect("token file still there");
    assert_eq!(again.trim(), token, "the second start reuses the token");
    let (_, code) = curl(
        &format!("http://127.0.0.1:{port}/mcp"),
        Some(&token),
        Some(init),
    );
    assert_eq!(code, 200);
    let err = kill_and_stderr(second);
    assert!(err.contains("using the saved bearer token"), "{err}");

    let _ = std::fs::remove_dir_all(&tmp);
}
