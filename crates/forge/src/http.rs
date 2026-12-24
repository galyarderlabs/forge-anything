//! HTTP transport for the Forge Anything MCP server (std-only).
//!
//! `forge-anything mcp --http` serves the same JSON-RPC 2.0 the stdio
//! transport speaks, at `POST /mcp`, plus `GET /health` (no token
//! needed, for tunnel and load-balancer checks). Every `POST /mcp`
//! request must carry `Authorization: Bearer <token>` (or the
//! `X-Api-Key` header with the same token); without it the server
//! answers 401 and never touches the tools. One request per
//! connection, `Connection: close`; a thread per connection, sharing
//! the one `Server` behind its mutex, exactly like the stdio loop
//! shares it with nothing else.
//!
//! Browser-based MCP clients (Gemini web, Claude web, ChatGPT) need
//! OAuth discovery, so the same server also carries the minimal OAuth
//! 2.1 shim in `oauth.rs`: discovery metadata, dynamic client
//! registration, an authorize screen gated by the bearer token, and a
//! token endpoint. Every code exchange returns the bearer token
//! itself.

use crate::desktop::{self, DesktopState};
use crate::json::{self, Json};
use crate::mcp::Server;
use crate::oauth::{self, OAuthState};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::ExitCode;
use std::sync::Arc;

/// Default HTTP listen port for `forge-anything mcp --http` and `deploy`.
pub const DEFAULT_PORT: u16 = 8931;

/// Largest JSON-RPC request body the server will read (10 MB).
const MAX_BODY_BYTES: usize = 10 * 1024 * 1024;

/// Most connections handled at once. One thread serves each
/// connection, so without a cap a flood of idle or slow connections
/// spawns unbounded threads and pins every core; past the cap new
/// connections get a plain 503 and close.
const MAX_CONNECTIONS: usize = 64;

/// Largest request line plus headers the server will read (64 KB).
/// Real MCP clients send a few hundred bytes; an unbounded header
/// line is a memory/CPU sink.
const MAX_HEADER_BYTES: u64 = 64 * 1024;

/// CORS headers for the OAuth discovery responses and the 401s, so a
/// browser-based client can read them.
const CORS_EXPOSE: &str = "WWW-Authenticate, Mcp-Protocol-Version, Mcp-Session-Id";

/// One parsed HTTP request.
pub struct Request {
    pub method: String,
    pub path: String,
    pub query: String,
    pub auth: Option<String>,
    pub api_key: Option<String>,
    pub host: Option<String>,
    pub forwarded_proto: Option<String>,
    pub content_type: Option<String>,
    pub cookie: Option<String>,
    pub if_none_match: Option<String>,
    pub ws_key: Option<String>,
    pub keep_alive: bool,
    pub peer: String,
    pub body: Vec<u8>,
}

/// One HTTP response: status, content type, body, an optional
/// `Location`, and extra headers (CORS, `WWW-Authenticate`).
pub struct Response {
    pub status: u16,
    pub content_type: String,
    pub body: String,
    pub location: Option<String>,
    pub extra_headers: Vec<(String, String)>,
}

impl Response {
    fn json(status: u16, body: String) -> Self {
        Response {
            status,
            content_type: "application/json".to_string(),
            body,
            location: None,
            extra_headers: Vec::new(),
        }
    }

    fn from_oauth(res: oauth::Response) -> Self {
        Response {
            status: res.status,
            content_type: res.content_type.to_string(),
            body: res.body,
            location: res.location,
            extra_headers: Vec::new(),
        }
    }

    fn with_cors(mut self) -> Self {
        self.extra_headers
            .push(("Access-Control-Allow-Origin".to_string(), "*".to_string()));
        self.extra_headers.push((
            "Access-Control-Expose-Headers".to_string(),
            CORS_EXPOSE.to_string(),
        ));
        self
    }
}

/// Serve the MCP server over HTTP until the process is stopped.
/// Binds `--host:--port` and handles one request per connection.
/// `public_url` is the base URL the OAuth metadata advertises (what
/// `deploy` passes: `https://<domain>`); without it the base is
/// derived from each request's Host header.
pub fn serve_http(
    server: Arc<Server>,
    host: &str,
    port: u16,
    token: &str,
    public_url: Option<&str>,
) -> ExitCode {
    let listener = match TcpListener::bind((host, port)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("forge-anything mcp: cannot listen on {host}:{port}: {e}");
            return ExitCode::from(2);
        }
    };
    eprintln!("forge-anything mcp: listening on http://{host}:{port}/mcp (bearer token required)");
    let token = token.to_string();
    let public_url = public_url.map(|u| u.to_string());
    let oauth = Arc::new(OAuthState::new());
    let desktop = Arc::new(DesktopState::new());
    let active = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    // Accept errors (EMFILE when the process runs out of file
    // descriptors, ECONNABORTED under a connection flood) return
    // instantly; retrying without a pause spins a core at 100% and
    // floods the log. Back off, doubling to a one-second ceiling,
    // and reset on the next successful accept.
    let mut accept_backoff = std::time::Duration::from_millis(10);
    loop {
        match listener.accept() {
            Ok((mut stream, addr)) => {
                accept_backoff = std::time::Duration::from_millis(10);
                // Claim the slot atomically first; a load-then-add
                // check would let a burst overshoot the cap.
                if active.fetch_add(1, std::sync::atomic::Ordering::SeqCst) >= MAX_CONNECTIONS {
                    active.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                    let _ = write_response(
                        &mut stream,
                        &Response::json(503, json_error("too many connections")),
                        false,
                    );
                    continue;
                }
                let server = Arc::clone(&server);
                let oauth = Arc::clone(&oauth);
                let desktop = Arc::clone(&desktop);
                let token = token.clone();
                let public_url = public_url.clone();
                let active = Arc::clone(&active);
                std::thread::spawn(move || {
                    handle_connection(
                        server,
                        oauth,
                        desktop,
                        stream,
                        addr,
                        &token,
                        public_url.as_deref(),
                    );
                    active.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                });
            }
            Err(e) => {
                eprintln!(
                    "forge-anything mcp: accept error: {e} (retrying after {accept_backoff:?})"
                );
                std::thread::sleep(accept_backoff);
                accept_backoff = (accept_backoff * 2).min(std::time::Duration::from_secs(1));
            }
        }
    }
}

/// Read one HTTP request off the stream, answer it, close the stream.
/// A malformed request gets a plain 400 and the connection closes.
fn handle_connection(
    server: Arc<Server>,
    oauth: Arc<OAuthState>,
    desktop: Arc<DesktopState>,
    mut stream: TcpStream,
    addr: std::net::SocketAddr,
    token: &str,
    public_url: Option<&str>,
) {
    // Keep-alive: the /desktop viewer polls frames and posts input
    // several times a second through a tunnel; a fresh TCP+TLS+
    // tunnel connection per request was most of its lag. One
    // BufReader lives across requests so buffered bytes are never
    // dropped between them. Idle connections time out and close.
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(30)));
    let _ = stream.set_nodelay(true);
    let mut reader = match stream.try_clone() {
        Ok(clone) => BufReader::new(clone),
        Err(_) => return,
    };
    loop {
        let mut req = match read_request(&mut reader, &mut stream) {
            Ok(v) => v,
            Err(e) if e == "eof" => return,
            Err(e) => {
                let _ = write_response(&mut stream, &Response::json(400, json_error(&e)), false);
                return;
            }
        };
        req.peer = addr.ip().to_string();
        let keep = req.keep_alive;
        if req.path == "/desktop/ws" {
            match (
                req.ws_key.as_deref(),
                desktop::ws_session(&desktop, req.cookie.as_deref()),
            ) {
                (Some(key), Some(session_id)) => {
                    let peer = req.peer.clone();
                    desktop::serve_ws(&desktop, &session_id, &peer, key, reader, stream);
                }
                _ => {
                    let _ = write_response(
                        &mut stream,
                        &Response::json(
                            401,
                            json_error("desktop websocket needs a logged-in session"),
                        ),
                        false,
                    );
                }
            }
            return;
        }
        if req.path == "/desktop" || req.path.starts_with("/desktop/") {
            let res = desktop::handle(
                &desktop,
                &req.method,
                &req.path,
                req.cookie.as_deref(),
                &req.peer,
                &req.body,
                req.if_none_match.as_deref(),
            );
            if write_desktop_response(&mut stream, &res, keep).is_err() || !keep {
                return;
            }
            continue;
        }
        let res = handle_request(&server, &oauth, &req, token, public_url);
        if write_response(&mut stream, &res, keep).is_err() || !keep {
            return;
        }
    }
}

/// The routing decision, kept pure (no sockets) so tests can drive it.
/// `public_url` overrides the per-request base URL (see `serve_http`).
fn handle_request(
    server: &Server,
    oauth: &OAuthState,
    req: &Request,
    token: &str,
    public_url: Option<&str>,
) -> Response {
    let base = oauth::base_url(
        public_url,
        req.host.as_deref(),
        req.forwarded_proto.as_deref(),
    );

    // CORS preflight: browsers send this before the real request.
    if req.method == "OPTIONS" {
        return Response {
            status: 200,
            content_type: "text/plain".to_string(),
            body: String::new(),
            location: None,
            extra_headers: vec![
                ("Access-Control-Allow-Origin".to_string(), "*".to_string()),
                (
                    "Access-Control-Allow-Methods".to_string(),
                    "GET, POST, OPTIONS, HEAD".to_string(),
                ),
                (
                    "Access-Control-Allow-Headers".to_string(),
                    "Authorization, Content-Type, X-Api-Key, MCP-Protocol-Version".to_string(),
                ),
                ("Access-Control-Max-Age".to_string(), "86400".to_string()),
            ],
        };
    }

    if req.method == "GET" && (req.path == "/health" || req.path == "/") {
        let health = json::obj(vec![
            ("status", Json::Str("ok".to_string())),
            ("server", Json::Str("forge-anything".to_string())),
            ("version", Json::Str(crate::version::version())),
            ("transport", Json::Str("http".to_string())),
        ]);
        return Response::json(200, health.to_string_compact());
    }

    // OAuth discovery (RFC 8414 / RFC 9728). Some clients append the
    // MCP path to the well-known URL; both spellings answer.
    if req.method == "GET"
        && (req.path == "/.well-known/oauth-authorization-server"
            || req.path == "/.well-known/oauth-authorization-server/mcp"
            || req.path == "/.well-known/openid-configuration")
    {
        return Response::json(
            200,
            oauth::authorization_server_metadata(&base).to_string_compact(),
        )
        .with_cors();
    }
    if req.method == "GET"
        && (req.path == "/.well-known/oauth-protected-resource"
            || req.path == "/.well-known/oauth-protected-resource/mcp")
    {
        return Response::json(
            200,
            oauth::protected_resource_metadata(&base).to_string_compact(),
        )
        .with_cors();
    }

    // Dynamic client registration (RFC 7591).
    if (req.method == "POST" || req.method == "PUT" || req.method == "GET")
        && req.path == "/register"
    {
        let body = request_json(req).unwrap_or_else(|| json::obj(vec![]));
        return Response::from_oauth(oauth::register(&body));
    }

    // The authorize screen: GET shows the form, POST approves it.
    if req.method == "GET" && req.path == "/authorize" {
        let params = oauth::parse_form(&req.query);
        return Response::from_oauth(oauth::authorize_get(&params, &base));
    }
    if req.method == "POST" && req.path == "/authorize" {
        let mut params = oauth::parse_form(&req.query);
        merge_params(&mut params, &body_params(req));
        return Response::from_oauth(oauth::authorize_post(&params, oauth, token, &base));
    }

    // The token endpoint: form, JSON, or query params.
    if (req.method == "POST" || req.method == "GET") && req.path == "/token" {
        let mut params = oauth::parse_form(&req.query);
        merge_params(&mut params, &body_params(req));
        return Response::from_oauth(oauth::token(&params, oauth, token));
    }

    if req.method != "POST" || req.path != "/mcp" {
        return Response::json(404, json_error("not found"));
    }
    if !authorized(req.auth.as_deref(), req.api_key.as_deref(), token) {
        let mut res = Response::json(
            401,
            json_error("unauthorized: pass Authorization: Bearer <token>"),
        );
        res.extra_headers.push((
            "WWW-Authenticate".to_string(),
            oauth::www_authenticate(&base),
        ));
        return res.with_cors();
    }
    let text = match std::str::from_utf8(&req.body) {
        Ok(t) => t,
        Err(_) => return Response::json(400, json_error("request body is not valid UTF-8")),
    };
    match server.handle(text) {
        Some(response) => Response::json(200, response.to_string_compact()),
        // A notification has no reply: 202, empty body.
        None => Response::json(202, String::new()),
    }
}

/// Merge `extra` into `params`; later values win on a repeated key.
fn merge_params(params: &mut Vec<(String, String)>, extra: &[(String, String)]) {
    for (k, v) in extra {
        if let Some(slot) = params.iter_mut().find(|(key, _)| key == k) {
            slot.1 = v.clone();
        } else {
            params.push((k.clone(), v.clone()));
        }
    }
}

/// The request body's params: JSON bodies become their object fields,
/// form bodies are parsed as form params, anything else is empty.
fn body_params(req: &Request) -> Vec<(String, String)> {
    let text = match std::str::from_utf8(&req.body) {
        Ok(t) => t,
        Err(_) => return Vec::new(),
    };
    if text.trim().is_empty() {
        return Vec::new();
    }
    if req
        .content_type
        .as_deref()
        .unwrap_or("")
        .contains("application/json")
    {
        return match json::parse(text) {
            Ok(Json::Obj(pairs)) => pairs
                .into_iter()
                .filter_map(|(k, v)| match v {
                    Json::Str(s) => Some((k, s)),
                    Json::Num(n) => Some((k, n.to_string())),
                    Json::Bool(b) => Some((k, b.to_string())),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
    }
    oauth::parse_form(text)
}

/// A request body that is a JSON object, or None when it is not one.
fn request_json(req: &Request) -> Option<Json> {
    let text = std::str::from_utf8(&req.body).ok()?;
    if text.trim().is_empty() {
        return None;
    }
    match json::parse(text) {
        Ok(Json::Obj(_)) => json::parse(text).ok(),
        _ => None,
    }
}

/// The `Authorization` header must be `Bearer <token>`, or the
/// `X-Api-Key` header must hold the token itself; anything else
/// (missing, wrong scheme, wrong token) is unauthorized.
fn authorized(auth: Option<&str>, api_key: Option<&str>, token: &str) -> bool {
    let bearer_ok = match auth {
        Some(h) => match h.strip_prefix("Bearer ") {
            Some(given) => tokens_equal(given, token),
            None => false,
        },
        None => false,
    };
    let key_ok = api_key.map(|k| tokens_equal(k, token)).unwrap_or(false);
    bearer_ok || key_ok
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
/// Chunked request bodies are decoded: cloudflared forwards an
/// empty-body POST (the /desktop logout form) as chunked, and
/// rejecting it left the user still logged in with a JSON error
/// page. `Err("eof")` means the peer closed a keep-alive
/// connection between requests; that is not an error response.
fn read_request(
    reader: &mut BufReader<TcpStream>,
    stream: &mut TcpStream,
) -> Result<Request, String> {
    read_request_from(reader, Some(stream))
}

fn read_request_from<R: BufRead>(
    reader: &mut R,
    continue_writer: Option<&mut dyn Write>,
) -> Result<Request, String> {
    let mut header_budget = MAX_HEADER_BYTES;
    let mut line = String::new();
    let mut read_line = |reader: &mut R, line: &mut String| -> Result<usize, String> {
        line.clear();
        let n = reader
            .by_ref()
            .take(header_budget + 1)
            .read_line(line)
            .map_err(|e| format!("cannot read headers: {e}"))?;
        if n as u64 > header_budget {
            return Err(format!("request headers over {MAX_HEADER_BYTES} bytes"));
        }
        header_budget -= n as u64;
        Ok(n)
    };
    match read_line(reader, &mut line) {
        Ok(0) => return Err("eof".to_string()),
        Ok(_) => {}
        // Idle keep-alive timeout between requests is a silent
        // close, not a malformed request worth a 400.
        Err(e)
            if e.contains("timed out")
                || e.contains("WouldBlock")
                || e.contains("os error 11")
                || e.contains("os error 110") =>
        {
            return Err("eof".to_string());
        }
        Err(e) => return Err(e),
    }
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("").to_string();
    let version = parts.next().unwrap_or("HTTP/1.1").to_string();
    if method.is_empty() || target.is_empty() {
        return Err("empty request line".to_string());
    }
    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p.to_string(), q.to_string()),
        None => (target, String::new()),
    };
    let mut content_length: Option<usize> = None;
    let mut chunked = false;
    let mut expect_continue = false;
    let mut connection_close = version.eq_ignore_ascii_case("HTTP/1.0");
    let mut auth: Option<String> = None;
    let mut api_key: Option<String> = None;
    let mut host: Option<String> = None;
    let mut forwarded_proto: Option<String> = None;
    let mut content_type: Option<String> = None;
    let mut cookie: Option<String> = None;
    let mut if_none_match: Option<String> = None;
    let mut ws_key: Option<String> = None;
    loop {
        read_line(reader, &mut line)?;
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, value)) = trimmed.split_once(':') {
            let value = value.trim();
            match name.trim().to_ascii_lowercase().as_str() {
                "content-length" => content_length = value.parse::<usize>().ok(),
                "authorization" => auth = Some(value.to_string()),
                "x-api-key" => api_key = Some(value.to_string()),
                "host" => host = Some(value.to_string()),
                "x-forwarded-proto" => forwarded_proto = Some(value.to_string()),
                "content-type" => content_type = Some(value.to_string()),
                "cookie" => cookie = Some(value.to_string()),
                "if-none-match" => if_none_match = Some(value.to_string()),
                "sec-websocket-key" => ws_key = Some(value.to_string()),
                "transfer-encoding" => {
                    chunked = value
                        .split(',')
                        .any(|t| t.trim().eq_ignore_ascii_case("chunked"));
                }
                "expect" => {
                    expect_continue = value.eq_ignore_ascii_case("100-continue");
                }
                "connection" => {
                    if value
                        .split(',')
                        .any(|t| t.trim().eq_ignore_ascii_case("close"))
                    {
                        connection_close = true;
                    } else if value
                        .split(',')
                        .any(|t| t.trim().eq_ignore_ascii_case("keep-alive"))
                    {
                        connection_close = false;
                    }
                }
                _ => {}
            }
        }
    }
    if expect_continue {
        if let Some(w) = continue_writer {
            let _ = w.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
            let _ = w.flush();
        }
    }
    let body = if chunked {
        read_chunked_body(reader)?
    } else {
        let len = content_length.unwrap_or(0);
        if len > MAX_BODY_BYTES {
            return Err(format!("request body over {MAX_BODY_BYTES} bytes"));
        }
        let mut body = vec![0u8; len];
        reader
            .read_exact(&mut body)
            .map_err(|e| format!("cannot read request body: {e}"))?;
        body
    };
    Ok(Request {
        method,
        path,
        query,
        auth,
        api_key,
        host,
        forwarded_proto,
        content_type,
        cookie,
        if_none_match,
        ws_key,
        keep_alive: !connection_close,
        peer: String::new(),
        body,
    })
}

/// Decode a `Transfer-Encoding: chunked` body, bounded by the same
/// cap as Content-Length bodies. Chunk extensions and trailers are
/// skipped; a malformed size line is a 400, never a hang.
fn read_chunked_body<R: BufRead>(reader: &mut R) -> Result<Vec<u8>, String> {
    let mut body = Vec::new();
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader
            .by_ref()
            .take(8192)
            .read_line(&mut line)
            .map_err(|e| format!("cannot read chunk size: {e}"))?;
        if n == 0 {
            return Err("chunked body ended early".to_string());
        }
        let size_str = line.trim().split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_str, 16)
            .map_err(|_| format!("bad chunk size '{size_str}'"))?;
        if size == 0 {
            // Trailers until the empty line.
            loop {
                line.clear();
                let n = reader
                    .by_ref()
                    .take(8192)
                    .read_line(&mut line)
                    .map_err(|e| format!("cannot read chunk trailer: {e}"))?;
                if n == 0 || line.trim().is_empty() {
                    break;
                }
            }
            return Ok(body);
        }
        match body.len().checked_add(size) {
            Some(total) if total <= MAX_BODY_BYTES => {}
            _ => return Err(format!("request body over {MAX_BODY_BYTES} bytes")),
        }
        let start = body.len();
        body.resize(start + size, 0);
        reader
            .read_exact(&mut body[start..])
            .map_err(|e| format!("cannot read chunk: {e}"))?;
        // The CRLF after each chunk.
        let mut crlf = [0u8; 2];
        reader
            .read_exact(&mut crlf)
            .map_err(|e| format!("cannot read chunk terminator: {e}"))?;
        if &crlf != b"\r\n" {
            return Err("chunk not followed by CRLF".to_string());
        }
    }
}

fn write_response(stream: &mut TcpStream, res: &Response, keep_alive: bool) -> std::io::Result<()> {
    let reason = match res.status {
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        302 => "Found",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        503 => "Service Unavailable",
        _ => "OK",
    };
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: {}\r\n",
        res.status,
        reason,
        res.content_type,
        res.body.len(),
        if keep_alive { "keep-alive" } else { "close" }
    );
    if let Some(location) = &res.location {
        head.push_str(&format!("Location: {location}\r\n"));
    }
    for (name, value) in &res.extra_headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(res.body.as_bytes())?;
    stream.flush()
}

fn write_desktop_response(
    stream: &mut TcpStream,
    res: &desktop::DesktopResponse,
    keep_alive: bool,
) -> std::io::Result<()> {
    let reason = match res.status {
        200 => "OK",
        401 => "Unauthorized",
        404 => "Not Found",
        400 => "Bad Request",
        304 => "Not Modified",
        429 => "Too Many Requests",
        503 => "Service Unavailable",
        _ => "OK",
    };
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: {}\r\n",
        res.status,
        reason,
        res.content_type,
        res.body.len(),
        if keep_alive { "keep-alive" } else { "close" }
    );
    for (name, value) in &res.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(&res.body)?;
    stream.flush()
}

fn json_error(message: &str) -> String {
    json::obj(vec![("error", Json::Str(message.to_string()))]).to_string_compact()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::Server;
    use forge_scaffold::source as rs_source;

    fn test_server() -> Server {
        // The layers resolve from the test's working directory; the
        // tests below only need initialize, ping, and tools/list, which
        // answer whatever the layers hold.
        Server::new(
            rs_source::resolve_layers(None),
            crate::mcp::MediaConfig::default(),
        )
    }

    fn test_oauth() -> OAuthState {
        OAuthState::new()
    }

    fn req(method: &str, path: &str) -> Request {
        let (path, query) = match path.split_once('?') {
            Some((p, q)) => (p.to_string(), q.to_string()),
            None => (path.to_string(), String::new()),
        };
        Request {
            method: method.to_string(),
            path,
            query,
            auth: None,
            api_key: None,
            host: Some("127.0.0.1:8931".to_string()),
            forwarded_proto: None,
            content_type: None,
            cookie: None,
            if_none_match: None,
            ws_key: None,
            keep_alive: true,
            peer: "127.0.0.1".to_string(),
            body: Vec::new(),
        }
    }

    fn authed(mut r: Request, token: &str) -> Request {
        r.auth = Some(format!("Bearer {token}"));
        r
    }

    const TOKEN: &str = "test-token-123";

    #[test]
    fn health_answers_without_a_token() {
        let server = test_server();
        let res = handle_request(&server, &test_oauth(), &req("GET", "/health"), TOKEN, None);
        assert_eq!(res.status, 200);
        assert!(res.body.contains("\"status\":\"ok\""), "{}", res.body);
        assert!(res.body.contains("forge-anything"), "{}", res.body);
    }

    #[test]
    fn mcp_without_a_token_is_unauthorized_with_www_authenticate() {
        let server = test_server();
        let res = handle_request(&server, &test_oauth(), &req("POST", "/mcp"), TOKEN, None);
        assert_eq!(res.status, 401);
        let header = res
            .extra_headers
            .iter()
            .find(|(k, _)| k == "WWW-Authenticate")
            .map(|(_, v)| v.clone())
            .unwrap_or_default();
        assert!(header.contains("resource_metadata="), "{header}");
        assert!(header.contains("oauth-protected-resource"), "{header}");
        assert!(header.contains("scope=\"mcp\""), "{header}");
    }

    #[test]
    fn mcp_with_the_wrong_token_is_unauthorized() {
        let server = test_server();
        let mut r = req("POST", "/mcp");
        r.auth = Some("Bearer nope".to_string());
        let res = handle_request(&server, &test_oauth(), &r, TOKEN, None);
        assert_eq!(res.status, 401);
    }

    #[test]
    fn mcp_with_an_api_key_header_is_authorized() {
        let server = test_server();
        let mut r = req("POST", "/mcp");
        r.api_key = Some(TOKEN.to_string());
        r.body = br#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#.to_vec();
        let res = handle_request(&server, &test_oauth(), &r, TOKEN, None);
        assert_eq!(res.status, 200);
    }

    #[test]
    fn mcp_with_the_right_token_dispatches_initialize() {
        let server = test_server();
        let mut r = authed(req("POST", "/mcp"), TOKEN);
        r.body = br#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"0"}}}"#.to_vec();
        let res = handle_request(&server, &test_oauth(), &r, TOKEN, None);
        assert_eq!(res.status, 200);
        assert!(res.body.contains("2025-06-18"), "{}", res.body);
    }

    #[test]
    fn mcp_with_bad_json_returns_a_parse_error() {
        let server = test_server();
        let mut r = authed(req("POST", "/mcp"), TOKEN);
        r.body = b"{not json".to_vec();
        let res = handle_request(&server, &test_oauth(), &r, TOKEN, None);
        assert_eq!(res.status, 200);
        assert!(res.body.contains("-32700"), "{}", res.body);
    }

    #[test]
    fn mcp_notification_gets_202_with_no_body() {
        let server = test_server();
        let mut r = authed(req("POST", "/mcp"), TOKEN);
        r.body = br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#.to_vec();
        let res = handle_request(&server, &test_oauth(), &r, TOKEN, None);
        assert_eq!(res.status, 202);
        assert!(res.body.is_empty(), "{}", res.body);
    }

    #[test]
    fn unknown_paths_are_404() {
        let server = test_server();
        let res = handle_request(&server, &test_oauth(), &req("GET", "/nope"), TOKEN, None);
        assert_eq!(res.status, 404);
        let res = handle_request(&server, &test_oauth(), &req("GET", "/mcp"), TOKEN, None);
        assert_eq!(res.status, 404);
    }

    #[test]
    fn token_comparison_is_exact() {
        assert!(tokens_equal("abc", "abc"));
        assert!(!tokens_equal("abc", "abd"));
        assert!(!tokens_equal("abc", "abcd"));
        assert!(!tokens_equal("", "abc"));
    }

    #[test]
    fn cors_preflight_answers_200() {
        let server = test_server();
        let res = handle_request(&server, &test_oauth(), &req("OPTIONS", "/mcp"), TOKEN, None);
        assert_eq!(res.status, 200);
        assert!(
            res.extra_headers
                .iter()
                .any(|(k, v)| k == "Access-Control-Allow-Origin" && v == "*"),
            "{:?}",
            res.extra_headers
        );
    }

    #[test]
    fn metadata_endpoints_advertise_the_server() {
        let server = test_server();
        let oauth = test_oauth();
        for path in [
            "/.well-known/oauth-authorization-server",
            "/.well-known/oauth-authorization-server/mcp",
            "/.well-known/openid-configuration",
        ] {
            let res = handle_request(&server, &oauth, &req("GET", path), TOKEN, None);
            assert_eq!(res.status, 200, "{path}");
            assert!(res.body.contains("authorization_endpoint"), "{}", res.body);
        }
        for path in [
            "/.well-known/oauth-protected-resource",
            "/.well-known/oauth-protected-resource/mcp",
        ] {
            let res = handle_request(&server, &oauth, &req("GET", path), TOKEN, None);
            assert_eq!(res.status, 200, "{path}");
            assert!(res.body.contains("\"resource\""), "{}", res.body);
        }
    }

    #[test]
    fn public_url_overrides_the_derived_base() {
        let server = test_server();
        let res = handle_request(
            &server,
            &test_oauth(),
            &req("GET", "/.well-known/oauth-authorization-server"),
            TOKEN,
            Some("https://mcp.example.com"),
        );
        assert_eq!(res.status, 200);
        assert!(
            res.body.contains("https://mcp.example.com/authorize"),
            "{}",
            res.body
        );
    }

    #[test]
    fn register_and_authorize_and_token_flow_through_the_router() {
        let server = test_server();
        let oauth = test_oauth();
        // Register.
        let mut reg = req("POST", "/register");
        reg.content_type = Some("application/json".to_string());
        reg.body =
            br#"{"redirect_uris":["https://client.example/cb"],"client_name":"Gemini"}"#.to_vec();
        let res = handle_request(&server, &oauth, &reg, TOKEN, None);
        assert_eq!(res.status, 201);
        // Authorize (approve with the bearer token as the secret).
        let mut authz = req(
            "POST",
            "/authorize?redirect_uri=https%3A%2F%2Fclient.example%2Fcb&state=s1",
        );
        authz.content_type = Some("application/x-www-form-urlencoded".to_string());
        authz.body = format!("secret={TOKEN}").into_bytes();
        let res = handle_request(&server, &oauth, &authz, TOKEN, None);
        assert_eq!(res.status, 302);
        let location = res.location.expect("redirect");
        let code = location
            .split("code=")
            .nth(1)
            .and_then(|s| s.split('&').next())
            .expect("code in redirect");
        // Token: the code exchanges for the bearer token.
        let mut tok = req("POST", "/token");
        tok.content_type = Some("application/x-www-form-urlencoded".to_string());
        tok.body = format!("grant_type=authorization_code&code={code}").into_bytes();
        let res = handle_request(&server, &oauth, &tok, TOKEN, None);
        assert_eq!(res.status, 200);
        assert!(
            res.body.contains(&format!("\"access_token\":\"{TOKEN}\"")),
            "{}",
            res.body
        );
        // The returned token calls the MCP.
        let mut mcp = req("POST", "/mcp");
        mcp.auth = Some(format!("Bearer {TOKEN}"));
        mcp.body = br#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#.to_vec();
        let res = handle_request(&server, &oauth, &mcp, TOKEN, None);
        assert_eq!(res.status, 200);
    }
    #[test]
    fn chunked_body_decodes_and_keep_alive_reuses_reader() {
        // cloudflared forwards the empty-body /desktop logout POST
        // as chunked; rejecting it left the user logged in.
        let raw = "POST /desktop/logout HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\nGET /health HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n";
        let mut reader = std::io::BufReader::new(std::io::Cursor::new(raw.as_bytes().to_vec()));
        let first = read_request_from(&mut reader, None).unwrap();
        assert_eq!(first.path, "/desktop/logout");
        assert!(first.body.is_empty());
        assert!(first.keep_alive);
        let second = read_request_from(&mut reader, None).unwrap();
        assert_eq!(second.path, "/health");
        assert!(!second.keep_alive);
        assert_eq!(read_request_from(&mut reader, None).err().unwrap(), "eof");
    }

    #[test]
    fn chunked_body_with_chunks_extensions_and_trailers() {
        let raw = "POST /mcp HTTP/1.1\r\nTransfer-Encoding: gzip, chunked\r\n\r\n5;ext=1\r\nhello\r\n6\r\n world\r\n0\r\nX-Trailer: 1\r\n\r\n";
        let mut reader = std::io::BufReader::new(std::io::Cursor::new(raw.as_bytes().to_vec()));
        let req = read_request_from(&mut reader, None).unwrap();
        assert_eq!(req.body, b"hello world");
    }
}
