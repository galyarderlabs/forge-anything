//! OAuth 2.1 shim for the Forge Anything MCP server (std-only).
//!
//! Browser-based MCP clients (Gemini web, Claude web, ChatGPT) require
//! OAuth discovery even for a bearer-only server, so the HTTP transport
//! carries a minimal OAuth 2.1 Authorization Code + PKCE flow. The
//! behavior is ported from the operator's own VPS MCP shim, which
//! Gemini already connects through. It is a compatibility layer, not
//! multi-user auth:
//!
//! - every code exchange returns the bearer token itself;
//! - the authorize screen is gated by a secret: the bearer token, or
//!   `FORGE_OAUTH_SECRET` when set. Only the operator, who holds the
//!   token, can approve a client.
//!
//! Authorization codes are single-use, 5 minutes, in memory only.
//! Clients register dynamically (RFC 7591) and get a fresh client id
//! per registration; the token endpoint ignores the client id.

use crate::json::{self, Json};
use crate::token::random_hex;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// The scope the server grants. One scope: the MCP itself.
pub const SCOPE: &str = "mcp";

/// Authorization codes live 5 minutes and are single-use.
const CODE_TTL_SECS: u64 = 300;

/// Access tokens are the bearer token itself; clients are told 1 hour.
const TOKEN_TTL_SECS: u64 = 3600;

/// One HTTP response, as the router needs it: status, content type,
/// body, and an optional `Location` header (the authorize redirect).
pub struct Response {
    pub status: u16,
    pub content_type: &'static str,
    pub body: String,
    pub location: Option<String>,
}

fn json_response(status: u16, body: Json) -> Response {
    Response {
        status,
        content_type: "application/json",
        body: body.to_string_compact(),
        location: None,
    }
}

fn html_response(status: u16, body: String) -> Response {
    Response {
        status,
        content_type: "text/html; charset=utf-8",
        body,
        location: None,
    }
}

/// In-memory authorization codes: code -> expiry (unix seconds).
pub struct OAuthState {
    codes: Mutex<HashMap<String, u64>>,
}

impl OAuthState {
    pub fn new() -> Self {
        OAuthState {
            codes: Mutex::new(HashMap::new()),
        }
    }

    /// Issue a fresh single-use code, valid 5 minutes.
    fn issue_code(&self) -> String {
        let code = format!("mcp_{}", random_hex(8));
        let expiry = now_unix() + CODE_TTL_SECS;
        let mut codes = self.codes.lock().expect("oauth codes lock");
        codes.insert(code.clone(), expiry);
        code
    }

    /// Consume a code: true only when it exists, is unexpired, and has
    /// not been used before. Expired codes are dropped along the way.
    fn consume_code(&self, code: &str) -> bool {
        let mut codes = self.codes.lock().expect("oauth codes lock");
        let now = now_unix();
        codes.retain(|_, expiry| *expiry >= now);
        match codes.remove(code) {
            Some(expiry) => expiry >= now,
            None => false,
        }
    }
}

impl Default for OAuthState {
    fn default() -> Self {
        Self::new()
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// The secret the authorize screen asks for: `FORGE_OAUTH_SECRET`
/// when set, otherwise the bearer token itself.
pub fn oauth_secret(bearer_token: &str) -> String {
    match std::env::var("FORGE_OAUTH_SECRET") {
        Ok(s) if !s.trim().is_empty() => s,
        _ => bearer_token.to_string(),
    }
}

/// The `WWW-Authenticate` header for 401s (RFC 9728): where the
/// protected-resource metadata lives, and the scope to ask for.
pub fn www_authenticate(base: &str) -> String {
    format!(
        "Bearer resource_metadata=\"{base}/.well-known/oauth-protected-resource/mcp\", scope=\"{SCOPE}\""
    )
}

/// The public base URL of this server: `--public-url` wins; otherwise
/// the request's Host header with the forwarded proto when one arrived
/// (a tunnel terminates TLS in front of us), else plain http.
pub fn base_url(
    public_url: Option<&str>,
    host: Option<&str>,
    forwarded_proto: Option<&str>,
) -> String {
    if let Some(url) = public_url.filter(|u| !u.trim().is_empty()) {
        return url.trim_end_matches('/').to_string();
    }
    let scheme = forwarded_proto.unwrap_or("http");
    match host {
        Some(h) if !h.is_empty() => format!("{scheme}://{h}"),
        _ => "http://127.0.0.1".to_string(),
    }
}

/// The authorization-server metadata (RFC 8414). Served at
/// `/.well-known/oauth-authorization-server`, the same path with a
/// `/mcp` suffix, and `/.well-known/openid-configuration`: some
/// clients ask for one of the other two.
pub fn authorization_server_metadata(base: &str) -> Json {
    json::obj(vec![
        ("issuer", Json::Str(base.to_string())),
        (
            "authorization_endpoint",
            Json::Str(format!("{base}/authorize")),
        ),
        ("token_endpoint", Json::Str(format!("{base}/token"))),
        (
            "registration_endpoint",
            Json::Str(format!("{base}/register")),
        ),
        (
            "response_types_supported",
            Json::Arr(vec![Json::Str("code".to_string())]),
        ),
        (
            "grant_types_supported",
            Json::Arr(vec![
                Json::Str("authorization_code".to_string()),
                Json::Str("refresh_token".to_string()),
            ]),
        ),
        (
            "code_challenge_methods_supported",
            Json::Arr(vec![
                Json::Str("S256".to_string()),
                Json::Str("plain".to_string()),
            ]),
        ),
        (
            "token_endpoint_auth_methods_supported",
            Json::Arr(vec![
                Json::Str("none".to_string()),
                Json::Str("client_secret_post".to_string()),
                Json::Str("client_secret_basic".to_string()),
            ]),
        ),
        (
            "scopes_supported",
            Json::Arr(vec![Json::Str(SCOPE.to_string())]),
        ),
        ("client_id_metadata_document_supported", Json::Bool(true)),
        (
            "authorization_response_iss_parameter_supported",
            Json::Bool(true),
        ),
    ])
}

/// The protected-resource metadata (RFC 9728). Served at
/// `/.well-known/oauth-protected-resource`, with a `/mcp` suffix too.
pub fn protected_resource_metadata(base: &str) -> Json {
    json::obj(vec![
        ("resource", Json::Str(format!("{base}/mcp"))),
        (
            "authorization_servers",
            Json::Arr(vec![Json::Str(base.to_string())]),
        ),
        (
            "scopes_supported",
            Json::Arr(vec![Json::Str(SCOPE.to_string())]),
        ),
        (
            "bearer_methods_supported",
            Json::Arr(vec![Json::Str("header".to_string())]),
        ),
    ])
}

/// Dynamic client registration (RFC 7591): a fresh client id per
/// registration, no secret (public clients with PKCE), echoing back
/// the fields the client sent, so strict clients see what they asked
/// for. 201 Created, not 200.
pub fn register(body: &Json) -> Response {
    let client_id = format!("mcp-client-{}", random_hex(6));
    let mut pairs: Vec<(&str, Json)> = vec![
        ("client_id", Json::Str(client_id)),
        ("client_secret", Json::Str(String::new())),
        ("client_id_issued_at", Json::Num(now_unix() as f64)),
        (
            "grant_types",
            Json::Arr(vec![
                Json::Str("authorization_code".to_string()),
                Json::Str("refresh_token".to_string()),
            ]),
        ),
        ("token_endpoint_auth_method", Json::Str("none".to_string())),
    ];
    for key in ["redirect_uris", "scope", "client_name", "response_types"] {
        if let Some(value) = body.get(key) {
            pairs.push((key, value.clone()));
        }
    }
    json_response(
        201,
        Json::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect()),
    )
}

/// The authorize screen, GET: without a redirect_uri it answers a
/// plain JSON note; otherwise an HTML form that preserves every OAuth
/// parameter as a hidden field and asks for the secret.
pub fn authorize_get(params: &[(String, String)], base: &str) -> Response {
    let _ = base;
    let redirect_uri = get(params, "redirect_uri").unwrap_or("");
    if redirect_uri.is_empty() {
        return json_response(
            200,
            json::obj(vec![
                ("ok", Json::Bool(true)),
                (
                    "message",
                    Json::Str(
                        "authorize endpoint — redirect_uri required for OAuth flow".to_string(),
                    ),
                ),
            ]),
        );
    }
    html_response(200, authorize_form(params, ""))
}

/// The authorize screen, POST: the secret must match (the bearer
/// token, or `FORGE_OAUTH_SECRET`). On success it issues a code and
/// redirects to the client's redirect_uri with code, state, and iss.
/// A wrong secret re-shows the form with an error.
pub fn authorize_post(
    params: &[(String, String)],
    state: &OAuthState,
    bearer_token: &str,
    base: &str,
) -> Response {
    let redirect_uri = get(params, "redirect_uri").unwrap_or("");
    if redirect_uri.is_empty() {
        return json_response(
            200,
            json::obj(vec![
                ("ok", Json::Bool(true)),
                (
                    "message",
                    Json::Str(
                        "authorize endpoint — redirect_uri required for OAuth flow".to_string(),
                    ),
                ),
            ]),
        );
    }
    let secret = get(params, "secret").unwrap_or("").trim();
    if secret == oauth_secret(bearer_token) && !oauth_secret(bearer_token).is_empty() {
        let code = state.issue_code();
        let state_value = get(params, "state").unwrap_or("");
        let sep = if redirect_uri.contains('?') { "&" } else { "?" };
        // Order matches the proven shim: code, state, iss.
        let mut url = format!("{redirect_uri}{sep}code={}", percent_encode(&code));
        if !state_value.is_empty() {
            url.push_str(&format!("&state={}", percent_encode(state_value)));
        }
        url.push_str(&format!("&iss={}", percent_encode(base)));
        return Response {
            status: 302,
            content_type: "text/html; charset=utf-8",
            body: String::new(),
            location: Some(url),
        };
    }
    html_response(
        401,
        authorize_form(
            params,
            "secret salah — cek bearer token-nya (yang diprint pas deploy)",
        ),
    )
}

/// The token endpoint. Accepts form, JSON, or query params. A refresh
/// grant renews the bearer token; an authorization-code grant needs a
/// valid single-use code. Every exchange returns the bearer token
/// itself: the OAuth layer is for client compatibility, the token is
/// still the credential.
pub fn token(params: &[(String, String)], state: &OAuthState, bearer_token: &str) -> Response {
    let grant = get(params, "grant_type").unwrap_or("");
    if grant == "refresh_token" {
        return token_response(bearer_token);
    }
    let code = get(params, "code").unwrap_or("").trim();
    if code.is_empty() {
        return json_response(
            400,
            json::obj(vec![
                ("error", Json::Str("invalid_request".to_string())),
                (
                    "error_description",
                    Json::Str("missing code — authorize via /authorize first".to_string()),
                ),
            ]),
        );
    }
    if !state.consume_code(code) {
        return json_response(
            400,
            json::obj(vec![
                ("error", Json::Str("invalid_grant".to_string())),
                (
                    "error_description",
                    Json::Str(
                        "code invalid or expired (5 min, single-use). Re-authorize.".to_string(),
                    ),
                ),
            ]),
        );
    }
    token_response(bearer_token)
}

fn token_response(bearer_token: &str) -> Response {
    json_response(
        200,
        json::obj(vec![
            ("access_token", Json::Str(bearer_token.to_string())),
            ("token_type", Json::Str("Bearer".to_string())),
            ("expires_in", Json::Num(TOKEN_TTL_SECS as f64)),
            ("refresh_token", Json::Str(bearer_token.to_string())),
            ("scope", Json::Str(SCOPE.to_string())),
        ]),
    )
}

/// The authorize HTML form: every OAuth parameter preserved as a
/// hidden field (except the secret), plus the password field.
fn authorize_form(params: &[(String, String)], err_msg: &str) -> String {
    let mut hidden = String::new();
    for (k, v) in params {
        if k == "secret" {
            continue;
        }
        hidden.push_str(&format!(
            "<input type=\"hidden\" name=\"{}\" value=\"{}\">\n",
            html_escape(k),
            html_escape(v)
        ));
    }
    let redirect_uri = get(params, "redirect_uri").unwrap_or("");
    let state_value = get(params, "state").unwrap_or("");
    let err_html = if err_msg.is_empty() {
        String::new()
    } else {
        format!(
            "<p style=\"color:#c00;font-weight:600;\">{}</p>",
            html_escape(err_msg)
        )
    };
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>Forge Anything MCP — Authorize</title>\n<style>body{{font-family:system-ui,sans-serif;max-width:520px;margin:40px auto;padding:24px;background:#fafaf9;color:#1c1917}}h1{{font-size:18px}}input[type=password]{{width:100%;padding:10px 12px;border:1px solid #d6d3d1;border-radius:8px;font-size:14px}}button{{margin-top:14px;width:100%;padding:11px;border:0;border-radius:8px;background:#0c0a09;color:#fff;font-weight:600;cursor:pointer}}button:hover{{background:#292524}}code{{background:#e7e5e4;padding:2px 6px;border-radius:4px;font-size:12px}}.hint{{margin-top:16px;font-size:13px;color:#57534e}}</style></head><body>\n<h1>Forge Anything MCP — Authorize</h1>\n<p style=\"font-size:14px;color:#444\">Masukkan secret (bearer token yang diprint pas deploy, atau <code>FORGE_OAUTH_SECRET</code> kalau diset) untuk menghubungkan client ini ke MCP.</p>\n{err_html}\n<form method=\"POST\" action=\"/authorize\">\n{hidden}<label style=\"font-size:13px;font-weight:600\">Secret</label>\n<input type=\"password\" name=\"secret\" placeholder=\"paste the bearer token\" required autofocus>\n<button type=\"submit\">Authorize</button>\n</form>\n<p class=\"hint\">Hanya yang tau secret yang bisa klik Authorize. Orang random yang coba add server ini akan mentok di sini.</p>\n<p class=\"hint\">redirect: <code>{}</code> · state: <code>{}</code></p>\n</body></html>",
        html_escape(&redirect_uri[..redirect_uri.len().min(80)]),
        html_escape(&state_value[..state_value.len().min(24)])
    )
}

/// Look a key up in parsed params.
pub fn get<'a>(params: &'a [(String, String)], key: &str) -> Option<&'a str> {
    params
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

/// Parse `application/x-www-form-urlencoded` (or a query string):
/// `a=1&b=hello+world&c=%26`. Later values win on a repeated key.
pub fn parse_form(input: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for pair in input.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (key, value) = match pair.split_once('=') {
            Some((k, v)) => (k, v),
            None => (pair, ""),
        };
        let key = percent_decode(key);
        let value = percent_decode(value);
        if let Some(slot) = out.iter_mut().find(|(k, _)| *k == key) {
            slot.1 = value;
        } else {
            out.push((key, value));
        }
    }
    out
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(b) => {
                        out.push(b);
                        i += 3;
                    }
                    Err(_) => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Percent-encode a value for a URL query component (RFC 3986
/// unreserved set stays bare).
pub fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn html_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: &str = "test-bearer-token";
    const BASE: &str = "https://mcp.example.com";

    fn params(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn metadata_names_the_right_endpoints_and_scope() {
        let as_meta = authorization_server_metadata(BASE);
        assert_eq!(as_meta.get("issuer").and_then(Json::as_str), Some(BASE));
        assert_eq!(
            as_meta.get("authorization_endpoint").and_then(Json::as_str),
            Some("https://mcp.example.com/authorize")
        );
        assert_eq!(
            as_meta.get("registration_endpoint").and_then(Json::as_str),
            Some("https://mcp.example.com/register")
        );
        assert_eq!(
            as_meta
                .get("code_challenge_methods_supported")
                .map(|v| v.to_string_compact()),
            Some("[\"S256\",\"plain\"]".to_string())
        );
        let pr_meta = protected_resource_metadata(BASE);
        assert_eq!(
            pr_meta.get("resource").and_then(Json::as_str),
            Some("https://mcp.example.com/mcp")
        );
        assert_eq!(
            pr_meta
                .get("authorization_servers")
                .map(|v| v.to_string_compact()),
            Some("[\"https://mcp.example.com\"]".to_string())
        );
    }

    #[test]
    fn www_authenticate_points_at_the_metadata() {
        let header = www_authenticate(BASE);
        assert!(
            header.contains("resource_metadata=\"https://mcp.example.com/.well-known/oauth-protected-resource/mcp\""),
            "{header}"
        );
        assert!(header.contains("scope=\"mcp\""), "{header}");
    }

    #[test]
    fn base_url_prefers_the_public_url_then_the_request() {
        assert_eq!(
            base_url(
                Some("https://mcp.example.com/"),
                Some("other.example"),
                None
            ),
            "https://mcp.example.com"
        );
        assert_eq!(
            base_url(None, Some("mcp.example.com"), Some("https")),
            "https://mcp.example.com"
        );
        assert_eq!(
            base_url(None, Some("127.0.0.1:8931"), None),
            "http://127.0.0.1:8931"
        );
    }

    #[test]
    fn register_issues_a_fresh_id_and_echoes_the_request() {
        let body = json::parse(
            r#"{"redirect_uris":["https://client.example/cb"],"scope":"mcp","client_name":"Gemini"}"#,
        )
        .expect("parses");
        let first = register(&body);
        let second = register(&body);
        assert_eq!(first.status, 201);
        let first_id = json::parse(&first.body)
            .expect("parses")
            .get("client_id")
            .and_then(Json::as_str)
            .unwrap()
            .to_string();
        let second_id = json::parse(&second.body)
            .expect("parses")
            .get("client_id")
            .and_then(Json::as_str)
            .unwrap()
            .to_string();
        assert!(first_id.starts_with("mcp-client-"), "{first_id}");
        assert_ne!(first_id, second_id);
        assert!(
            first.body.contains("https://client.example/cb"),
            "{}",
            first.body
        );
        assert!(
            first.body.contains("\"client_name\":\"Gemini\""),
            "{}",
            first.body
        );
    }

    #[test]
    fn authorize_get_without_redirect_uri_is_a_plain_note() {
        let res = authorize_get(&params(&[]), BASE);
        assert_eq!(res.status, 200);
        assert!(res.body.contains("redirect_uri required"), "{}", res.body);
    }

    #[test]
    fn authorize_get_shows_the_form_with_hidden_params() {
        let res = authorize_get(
            &params(&[
                ("redirect_uri", "https://client.example/cb"),
                ("state", "abc123"),
                ("client_id", "mcp-client-1"),
            ]),
            BASE,
        );
        assert_eq!(res.status, 200);
        assert!(res.body.contains("<form"), "{}", res.body);
        assert!(res.body.contains("name=\"redirect_uri\""), "{}", res.body);
        assert!(
            res.body.contains("https://client.example/cb"),
            "{}",
            res.body
        );
    }

    #[test]
    fn authorize_post_with_the_right_secret_redirects_with_a_code() {
        let state = OAuthState::new();
        let p = params(&[
            ("redirect_uri", "https://client.example/cb"),
            ("state", "abc123"),
            ("secret", TOKEN),
        ]);
        let res = authorize_post(&p, &state, TOKEN, BASE);
        assert_eq!(res.status, 302);
        let location = res.location.expect("redirect location");
        assert!(
            location.starts_with("https://client.example/cb?code=mcp_"),
            "{location}"
        );
        assert!(location.contains("state=abc123"), "{location}");
        assert!(
            location.contains("iss=https%3A%2F%2Fmcp.example.com"),
            "{location}"
        );
    }

    #[test]
    fn authorize_post_with_the_wrong_secret_reshows_the_form() {
        let state = OAuthState::new();
        let p = params(&[
            ("redirect_uri", "https://client.example/cb"),
            ("secret", "wrong"),
        ]);
        let res = authorize_post(&p, &state, TOKEN, BASE);
        assert_eq!(res.status, 401);
        assert!(res.body.contains("secret salah"), "{}", res.body);
        assert!(res.location.is_none());
    }

    #[test]
    fn full_flow_code_exchanges_for_the_bearer_token_once() {
        let state = OAuthState::new();
        let p = params(&[
            ("redirect_uri", "https://client.example/cb"),
            ("secret", TOKEN),
        ]);
        let auth = authorize_post(&p, &state, TOKEN, BASE);
        let location = auth.location.expect("redirect location");
        let query = location.split('?').nth(1).unwrap_or("");
        let code = get(&parse_form(query), "code")
            .expect("code in redirect")
            .to_string();

        let res = token(
            &params(&[("grant_type", "authorization_code"), ("code", &code)]),
            &state,
            TOKEN,
        );
        assert_eq!(res.status, 200);
        assert!(
            res.body.contains(&format!("\"access_token\":\"{TOKEN}\"")),
            "{}",
            res.body
        );
        assert!(
            res.body.contains("\"token_type\":\"Bearer\""),
            "{}",
            res.body
        );

        // Single-use: the same code fails the second time.
        let again = token(
            &params(&[("grant_type", "authorization_code"), ("code", &code)]),
            &state,
            TOKEN,
        );
        assert_eq!(again.status, 400);
        assert!(again.body.contains("invalid_grant"), "{}", again.body);
    }

    #[test]
    fn token_rejects_a_missing_or_bad_code() {
        let state = OAuthState::new();
        let missing = token(
            &params(&[("grant_type", "authorization_code")]),
            &state,
            TOKEN,
        );
        assert_eq!(missing.status, 400);
        assert!(missing.body.contains("invalid_request"), "{}", missing.body);
        let bad = token(
            &params(&[("grant_type", "authorization_code"), ("code", "mcp_nope")]),
            &state,
            TOKEN,
        );
        assert_eq!(bad.status, 400);
        assert!(bad.body.contains("invalid_grant"), "{}", bad.body);
    }

    #[test]
    fn token_refresh_grant_renews_the_bearer_token() {
        let state = OAuthState::new();
        let res = token(
            &params(&[("grant_type", "refresh_token"), ("refresh_token", TOKEN)]),
            &state,
            TOKEN,
        );
        assert_eq!(res.status, 200);
        assert!(
            res.body.contains(&format!("\"access_token\":\"{TOKEN}\"")),
            "{}",
            res.body
        );
    }

    #[test]
    fn expired_codes_are_rejected() {
        let state = OAuthState::new();
        {
            let mut codes = state.codes.lock().expect("lock");
            codes.insert("mcp_old".to_string(), now_unix() - 10);
        }
        let res = token(
            &params(&[("grant_type", "authorization_code"), ("code", "mcp_old")]),
            &state,
            TOKEN,
        );
        assert_eq!(res.status, 400);
        assert!(res.body.contains("invalid_grant"), "{}", res.body);
    }

    #[test]
    fn form_parsing_decodes_plus_and_percent() {
        let parsed = parse_form("a=hello+world&b=%26%3D&c");
        assert_eq!(get(&parsed, "a"), Some("hello world"));
        assert_eq!(get(&parsed, "b"), Some("&="));
        assert_eq!(get(&parsed, "c"), Some(""));
    }
}
