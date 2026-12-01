//! End-to-end tests for the OAuth 2.1 shim on `forge-anything mcp --http`.
//!
//! Drives the real binary through the whole browser-client flow with
//! curl: discovery metadata, dynamic registration, the authorize
//! screen (wrong secret fails, right secret redirects with a code),
//! the token exchange (code is single-use, refresh renews), and the
//! exchanged token calling the MCP. Also asserts the 401 carries the
//! RFC 9728 `WWW-Authenticate` header and `--public-url` is what the
//! metadata advertises.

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

/// Start the HTTP server on the first free port in 18751..18755,
/// advertising a public URL so the metadata can be checked.
fn start_server() -> (Child, u16) {
    for port in 18751..18755 {
        let mut child = Command::new(forge_bin())
            .arg("mcp")
            .arg("--http")
            .arg("--host")
            .arg("127.0.0.1")
            .arg("--port")
            .arg(port.to_string())
            .arg("--auth-token")
            .arg(TOKEN)
            .arg("--public-url")
            .arg("https://mcp.example.com")
            .current_dir(repo_root())
            .env_remove("FORGE_MCP_TOKEN")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn forge mcp --http");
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

/// Run curl with `-i` (headers included) and a form body: returns the
/// whole output (headers + body).
fn curl_form(url: &str, data: &str) -> String {
    let out = Command::new("curl")
        .arg("-s")
        .arg("-i")
        .arg("-X")
        .arg("POST")
        .arg("-H")
        .arg("Content-Type: application/x-www-form-urlencoded")
        .arg("-d")
        .arg(data)
        .arg(url)
        .output()
        .expect("run curl");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Run curl with `-i` and a JSON body: returns the whole output.
fn curl_json_i(url: &str, data: &str) -> String {
    let out = Command::new("curl")
        .arg("-s")
        .arg("-i")
        .arg("-X")
        .arg("POST")
        .arg("-H")
        .arg("Content-Type: application/json")
        .arg("-d")
        .arg(data)
        .arg(url)
        .output()
        .expect("run curl");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn header(output: &str, name: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let (k, v) = line.split_once(':')?;
        if k.trim().eq_ignore_ascii_case(name) {
            Some(v.trim().to_string())
        } else {
            None
        }
    })
}

fn stop(mut child: Child) {
    let _ = child.kill();
    let _ = child.wait();
    let mut err = String::new();
    if let Some(mut stderr) = child.stderr.take() {
        let _ = stderr.read_to_string(&mut err);
    }
    if !err.is_empty() {
        eprintln!("server stderr:\n{err}");
    }
}

#[test]
fn oauth_flow_end_to_end() {
    let (child, port) = start_server();
    let base = format!("http://127.0.0.1:{port}");

    // Discovery: both metadata documents advertise the public URL.
    let (body, code) = curl(
        &format!("{base}/.well-known/oauth-protected-resource"),
        None,
        None,
    );
    assert_eq!(code, 200, "{body}");
    assert!(body.contains("https://mcp.example.com/mcp"), "{body}");
    assert!(body.contains("authorization_servers"), "{body}");
    let (body, code) = curl(
        &format!("{base}/.well-known/oauth-authorization-server"),
        None,
        None,
    );
    assert_eq!(code, 200, "{body}");
    assert!(body.contains("https://mcp.example.com/authorize"), "{body}");
    assert!(body.contains("registration_endpoint"), "{body}");
    assert!(body.contains("S256"), "{body}");

    // The 401 on POST /mcp carries the discovery pointer.
    let init = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
    let out = curl_json_i(&format!("{base}/mcp"), init);
    assert!(out.contains("401"), "{out}");
    let www = header(&out, "WWW-Authenticate").expect("WWW-Authenticate header");
    assert!(www.contains("resource_metadata="), "{www}");
    assert!(www.contains("oauth-protected-resource/mcp"), "{www}");
    assert!(www.contains("scope=\"mcp\""), "{www}");

    // Dynamic registration: 201, fresh client id, echo of redirect_uris.
    let (body, code) = curl(
        &format!("{base}/register"),
        None,
        Some(
            r#"{"redirect_uris":["https://client.example/cb"],"scope":"mcp","client_name":"Gemini"}"#,
        ),
    );
    assert_eq!(code, 201, "{body}");
    assert!(body.contains("mcp-client-"), "{body}");
    assert!(body.contains("https://client.example/cb"), "{body}");

    // The authorize screen shows the form with the redirect_uri.
    let (body, code) = curl(
        &format!(
            "{base}/authorize?redirect_uri=https%3A%2F%2Fclient.example%2Fcb&state=s1&client_id=mcp-client-x"
        ),
        None,
        None,
    );
    assert_eq!(code, 200, "{body}");
    assert!(body.contains("<form"), "{body}");
    assert!(body.contains("https://client.example/cb"), "{body}");

    // Wrong secret: the form comes back with an error, no redirect.
    let out = curl_form(
        &format!("{base}/authorize?redirect_uri=https%3A%2F%2Fclient.example%2Fcb&state=s1"),
        "secret=wrong",
    );
    assert!(out.contains("401"), "{out}");
    assert!(out.contains("secret salah"), "{out}");
    assert!(header(&out, "Location").is_none(), "{out}");

    // Right secret (the bearer token): 302 to the redirect_uri with
    // code, state, and iss.
    let out = curl_form(
        &format!("{base}/authorize?redirect_uri=https%3A%2F%2Fclient.example%2Fcb&state=s1"),
        &format!("secret={TOKEN}"),
    );
    assert!(out.contains("302"), "{out}");
    let location = header(&out, "Location").expect("Location header");
    assert!(
        location.starts_with("https://client.example/cb?code=mcp_"),
        "{location}"
    );
    assert!(location.contains("state=s1"), "{location}");
    assert!(
        location.contains("iss=https%3A%2F%2Fmcp.example.com"),
        "{location}"
    );
    let code = location
        .split("code=")
        .nth(1)
        .and_then(|s| s.split('&').next())
        .expect("code in redirect")
        .to_string();

    // The code exchanges for the bearer token.
    let out = curl_form(
        &format!("{base}/token"),
        &format!("grant_type=authorization_code&code={code}"),
    );
    assert!(out.contains("200"), "{out}");
    assert!(
        out.contains(&format!("\"access_token\":\"{TOKEN}\"")),
        "{out}"
    );
    assert!(out.contains("\"token_type\":\"Bearer\""), "{out}");

    // The exchanged token calls the MCP.
    let (body, code) = curl(
        &format!("{base}/mcp"),
        Some(TOKEN),
        Some(r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#),
    );
    assert_eq!(code, 200, "{body}");
    assert!(body.contains("\"result\""), "{body}");

    // The code was single-use: the same exchange fails now.
    let out = curl_form(
        &format!("{base}/token"),
        &format!("grant_type=authorization_code&code={code}"),
    );
    assert!(out.contains("400"), "{out}");
    assert!(out.contains("invalid_grant"), "{out}");

    // A refresh grant renews the bearer token.
    let out = curl_form(
        &format!("{base}/token"),
        &format!("grant_type=refresh_token&refresh_token={TOKEN}"),
    );
    assert!(out.contains("200"), "{out}");
    assert!(
        out.contains(&format!("\"access_token\":\"{TOKEN}\"")),
        "{out}"
    );

    // The static token still works, and a bad code is rejected.
    let (_, code) = curl(&format!("{base}/mcp"), Some(TOKEN), Some(init));
    assert_eq!(code, 200);
    let out = curl_form(
        &format!("{base}/token"),
        "grant_type=authorization_code&code=mcp_nope",
    );
    assert!(out.contains("400"), "{out}");
    assert!(out.contains("invalid_grant"), "{out}");

    stop(child);
}
