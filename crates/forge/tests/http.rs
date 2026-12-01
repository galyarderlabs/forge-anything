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
fn http_without_a_token_refuses_to_start() {
    let out = Command::new(forge_bin())
        .arg("mcp")
        .arg("--http")
        .arg("--port")
        .arg("18741")
        .current_dir(repo_root())
        .env_remove("FORGE_MCP_TOKEN")
        .output()
        .expect("run forge mcp --http");
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("bearer token"), "{err}");
}
