//! HTTP transport for the Forge Anything MCP server (std-only).
//!
//! `forge-anything mcp --http` serves the same JSON-RPC 2.0 the stdio
//! transport speaks, at `POST /mcp`, plus `GET /health` (no token
//! needed, for tunnel and load-balancer checks). Every `POST /mcp`
//! request must carry `Authorization: Bearer <token>`; without it the
//! server answers 401 and never touches the tools. One request per
//! connection, `Connection: close`; a thread per connection, sharing the
//! one `Server` behind its mutex, exactly like the stdio loop shares it
//! with nothing else.

use crate::json::{self, Json};
use crate::mcp::Server;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::ExitCode;
use std::sync::Arc;

/// Default HTTP listen port for `forge-anything mcp --http` and `deploy`.
pub const DEFAULT_PORT: u16 = 8931;

/// Largest JSON-RPC request body the server will read (10 MB).
const MAX_BODY_BYTES: usize = 10 * 1024 * 1024;

/// Serve the MCP server over HTTP until the process is stopped.
/// Binds `--host:--port` and handles one request per connection.
pub fn serve_http(server: Arc<Server>, host: &str, port: u16, token: &str) -> ExitCode {
    let listener = match TcpListener::bind((host, port)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("forge-anything mcp: cannot listen on {host}:{port}: {e}");
            return ExitCode::from(2);
        }
    };
    eprintln!("forge-anything mcp: listening on http://{host}:{port}/mcp (bearer token required)");
    let token = token.to_string();
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let server = Arc::clone(&server);
                let token = token.clone();
                std::thread::spawn(move || {
                    handle_connection(server, stream, &token);
                });
            }
            Err(e) => {
                eprintln!("forge-anything mcp: accept error: {e}");
            }
        }
    }
    ExitCode::from(0)
}

/// Read one HTTP request off the stream, answer it, close the stream.
/// A malformed request gets a plain 400 and the connection closes.
fn handle_connection(server: Arc<Server>, mut stream: TcpStream, token: &str) {
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(120)));
    let (method, path, auth, body) = match read_request(&mut stream) {
        Ok(v) => v,
        Err(e) => {
            let _ = write_response(&mut stream, 400, &json_error(&e));
            return;
        }
    };
    let (status, body) = handle_request(&server, &method, &path, auth.as_deref(), &body, token);
    let _ = write_response(&mut stream, status, &body);
}

/// The routing decision, kept pure (no sockets) so tests can drive it:
/// (status code, response body). `body` is the raw request body bytes.
fn handle_request(
    server: &Server,
    method: &str,
    path: &str,
    auth: Option<&str>,
    body: &[u8],
    token: &str,
) -> (u16, String) {
    if method == "GET" && (path == "/health" || path == "/") {
        let health = json::obj(vec![
            ("status", Json::Str("ok".to_string())),
            ("server", Json::Str("forge-anything".to_string())),
            ("version", Json::Str(crate::version::version())),
            ("transport", Json::Str("http".to_string())),
        ]);
        return (200, health.to_string_compact());
    }
    if method != "POST" || path != "/mcp" {
        return (404, json_error("not found"));
    }
    if !authorized(auth, token) {
        return (
            401,
            json_error("unauthorized: pass Authorization: Bearer <token>"),
        );
    }
    let text = match std::str::from_utf8(body) {
        Ok(t) => t,
        Err(_) => return (400, json_error("request body is not valid UTF-8")),
    };
    match server.handle(text) {
        Some(response) => (200, response.to_string_compact()),
        // A notification has no reply: 202, empty body.
        None => (202, String::new()),
    }
}

/// The `Authorization` header must be `Bearer <token>`; anything else
/// (missing, wrong scheme, wrong token) is unauthorized.
fn authorized(auth: Option<&str>, token: &str) -> bool {
    match auth {
        Some(h) => match h.strip_prefix("Bearer ") {
            Some(given) => tokens_equal(given, token),
            None => false,
        },
        None => false,
    }
}

/// Compare two tokens without leaking the first difference through
/// timing. Equal length is required; the loop runs over every byte.
fn tokens_equal(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Read the request line, headers, and body off the stream.
/// Returns (method, path, authorization header, body bytes).
fn read_request(
    stream: &mut TcpStream,
) -> Result<(String, String, Option<String>, Vec<u8>), String> {
    let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
    let mut line = String::new();
    reader
        .read_line(&mut line)
        .map_err(|e| format!("cannot read request line: {e}"))?;
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("").to_string();
    if method.is_empty() || path.is_empty() {
        return Err("empty request line".to_string());
    }
    let mut content_length: Option<usize> = None;
    let mut auth: Option<String> = None;
    loop {
        line.clear();
        reader
            .read_line(&mut line)
            .map_err(|e| format!("cannot read headers: {e}"))?;
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, value)) = trimmed.split_once(':') {
            match name.trim().to_ascii_lowercase().as_str() {
                "content-length" => {
                    content_length = value.trim().parse::<usize>().ok();
                }
                "authorization" => auth = Some(value.trim().to_string()),
                "transfer-encoding" if value.trim().eq_ignore_ascii_case("chunked") => {
                    return Err("chunked transfer encoding is not supported".to_string());
                }
                _ => {}
            }
        }
    }
    let len = content_length.unwrap_or(0);
    if len > MAX_BODY_BYTES {
        return Err(format!("request body over {MAX_BODY_BYTES} bytes"));
    }
    let mut body = vec![0u8; len];
    reader
        .read_exact(&mut body)
        .map_err(|e| format!("cannot read request body: {e}"))?;
    Ok((method, path, auth, body))
}

fn write_response(stream: &mut TcpStream, status: u16, body: &str) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        _ => "OK",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    stream.flush()
}

fn json_error(message: &str) -> String {
    json::obj(vec![("error", Json::Str(message.to_string()))]).to_string_compact()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::Server;

    fn test_server() -> Server {
        // No source: initialize, ping, and tools/list answer without one.
        Server::new(None)
    }

    const TOKEN: &str = "test-token-123";

    #[test]
    fn health_answers_without_a_token() {
        let server = test_server();
        let (status, body) = handle_request(&server, "GET", "/health", None, &[], TOKEN);
        assert_eq!(status, 200);
        assert!(body.contains("\"status\":\"ok\""), "{body}");
        assert!(body.contains("forge-anything"), "{body}");
    }

    #[test]
    fn mcp_without_a_token_is_unauthorized() {
        let server = test_server();
        let (status, _) = handle_request(&server, "POST", "/mcp", None, b"{}", TOKEN);
        assert_eq!(status, 401);
    }

    #[test]
    fn mcp_with_the_wrong_token_is_unauthorized() {
        let server = test_server();
        let (status, _) =
            handle_request(&server, "POST", "/mcp", Some("Bearer nope"), b"{}", TOKEN);
        assert_eq!(status, 401);
    }

    #[test]
    fn mcp_with_the_right_token_dispatches_initialize() {
        let server = test_server();
        let req = br#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"0"}}}"#;
        let (status, body) = handle_request(
            &server,
            "POST",
            "/mcp",
            Some("Bearer test-token-123"),
            req,
            TOKEN,
        );
        assert_eq!(status, 200);
        assert!(body.contains("2025-06-18"), "{body}");
    }

    #[test]
    fn mcp_with_bad_json_returns_a_parse_error() {
        let server = test_server();
        let (status, body) = handle_request(
            &server,
            "POST",
            "/mcp",
            Some("Bearer test-token-123"),
            b"{not json",
            TOKEN,
        );
        assert_eq!(status, 200);
        assert!(body.contains("-32700"), "{body}");
    }

    #[test]
    fn mcp_notification_gets_202_with_no_body() {
        let server = test_server();
        let (status, body) = handle_request(
            &server,
            "POST",
            "/mcp",
            Some("Bearer test-token-123"),
            br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            TOKEN,
        );
        assert_eq!(status, 202);
        assert!(body.is_empty(), "{body}");
    }

    #[test]
    fn unknown_paths_are_404() {
        let server = test_server();
        let (status, _) = handle_request(&server, "GET", "/nope", None, &[], TOKEN);
        assert_eq!(status, 404);
        let (status, _) = handle_request(&server, "GET", "/mcp", None, &[], TOKEN);
        assert_eq!(status, 404);
    }

    #[test]
    fn token_comparison_is_exact() {
        assert!(tokens_equal("abc", "abc"));
        assert!(!tokens_equal("abc", "abd"));
        assert!(!tokens_equal("abc", "abcd"));
        assert!(!tokens_equal("", "abc"));
    }
}
