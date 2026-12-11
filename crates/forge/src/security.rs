//! The Forge MCP security layer: per-tool allow/ask/deny policy, an
//! approval queue, undo snapshots, per-tool rate limits, and secret
//! redaction in tool output.
//!
//! Built-in only, no new dependency and no service: the policy, the
//! approval queue, and the snapshots are local files under the CLI
//! config dir (`~/.config/forge-anything`, the same dir the bearer
//! token lives in), or under `FORGE_MCP_POLICY` / the `--policy` flag
//! for the policy file. Nothing here opens a socket or calls an
//! outside service.
//!
//! The layer is deliberately boring about where it hooks in:
//! the policy gate sits in `call_tool` (the one choke point every tool
//! call passes through, including the nested calls inside `execute`),
//! redaction sits in `tool_result` (the one choke point every tool
//! result passes through), and snapshots are taken in the
//! file-mutation tools just before they write. Shell commands cannot
//! be snapshotted — no snapshot can undo arbitrary side effects — so
//! they get no snapshot and no undo; that is exactly why they are
//! `deny` by default on a public deploy.

use crate::json::{self, Json};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How long a pending approval stays approvable: one hour. A
/// forgotten approval must not execute a stale mutation later.
const APPROVAL_TTL_MS: u64 = 3_600_000;
/// How many approval entries the queue file keeps (oldest decided
/// dropped first).
const MAX_APPROVALS: usize = 100;
/// How many undo snapshots are kept (oldest pruned first).
const MAX_SNAPSHOTS: usize = 50;
/// The rate-limit window: calls per tool per minute.
const RATE_WINDOW: Duration = Duration::from_secs(60);

// ---------------------------------------------------------------------------
// Policy
// ---------------------------------------------------------------------------

/// One tool's verdict: run it, queue it for approval, or refuse it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Allow,
    Ask,
    Deny,
}

impl Verdict {
    pub(crate) fn parse(s: &str) -> Option<Verdict> {
        match s {
            "allow" => Some(Verdict::Allow),
            "ask" => Some(Verdict::Ask),
            "deny" => Some(Verdict::Deny),
            _ => None,
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Verdict::Allow => "allow",
            Verdict::Ask => "ask",
            Verdict::Deny => "deny",
        }
    }
}

/// What a tool does, which is what its public default follows. A tool
/// added later gets its class from what it does, not from its name —
/// including the browser tools, which slot in here with no second
/// classification site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ToolClass {
    /// Reads only: skills, files, the web (one fixed endpoint), server
    /// state that is only reported.
    Read,
    /// Changes files or server state.
    Mutate,
    /// Runs arbitrary code, spends money, fetches arbitrary URLs, or
    /// drives a browser that can act as the operator.
    Dangerous,
    /// The `security` tool itself: the control plane.
    Control,
}

/// The class of one tool by name. Anything not listed is Dangerous:
/// a future tool fails closed on a public deploy until it is
/// classified, instead of silently running.
fn classify(tool: &str) -> ToolClass {
    match tool {
        "security" => ToolClass::Control,
        "list_skills" | "read_skill" | "read_command" | "list_companies" | "read_company"
        | "read" | "glob" | "grep" | "file-diff" | "task-status" | "session-search"
        | "memory-search" | "forge" | "mcp-events" | "mcp-resource" | "machine" | "skill"
        | "subagent" | "lsp" | "question" | "websearch" | "browser-read" | "browser-screenshot"
        | "browser-close" | "artcraft-list" => ToolClass::Read,
        "write" | "edit" | "patch" | "artifact" | "plan" | "memory-retain" | "memory" | "todo"
        | "scaffold" | "company_import" | "session-interrupt" => ToolClass::Mutate,
        // Explicit, not just the fall-through: `artcraft-open` spawns
        // a GUI process on the operator's screen and `artcraft-call`
        // forwards arbitrary upstream tools, including mutations, to
        // a local app — both are denied on a public deploy.
        // `artcraft-list` is NOT in that group: it only probes the
        // filesystem for the app binaries and spawns nothing — no GUI,
        // no upstream call — so it is a read, allowed on a public
        // deploy like any other read.
        "artcraft-open" | "artcraft-call" => ToolClass::Dangerous,
        _ => ToolClass::Dangerous,
    }
}

/// The effective policy: per-tool overrides, then the file's default,
/// then the mode default (local: allow everything; public: reads
/// allow, mutations ask, dangerous deny).
#[derive(Debug, Clone)]
pub struct Policy {
    default: Option<Verdict>,
    overrides: HashMap<String, Verdict>,
    public: bool,
    source: String,
}

/// The stored policy file: the file default plus the per-tool
/// overrides. This is the shape `Policy::load` reads and the `policy`
/// CLI writes, so the two never drift apart.
///
/// `unknown` holds rules for tool names the server does not know.
/// The server warns and ignores them, but they are kept verbatim:
/// a mutating `policy` command must never silently delete a rule it
/// does not understand when it rewrites the file.
#[derive(Debug, Clone, Default)]
pub(crate) struct PolicyFile {
    pub default: Option<Verdict>,
    pub tools: HashMap<String, Verdict>,
    pub unknown: Vec<(String, Verdict)>,
}

/// Tools that do not exist on this branch yet but are a valid thing
/// to pre-write rules for: the browser tools live on a separate
/// `feat/browser-tools` branch.
const FUTURE_TOOLS: &[&str] = &[
    "browser-open",
    "browser-click",
    "browser-type",
    "browser-read",
    "browser-screenshot",
    "browser-close",
];

/// A name the policy layer accepts: a known tool, or a future one.
pub(crate) fn is_policy_tool(name: &str) -> bool {
    crate::mcp::is_known_tool(name) || FUTURE_TOOLS.contains(&name)
}

/// Resolve which policy file applies: `--policy` first, then
/// `FORGE_MCP_POLICY`, then the config-dir default (`policy.json`
/// when it exists). Returns the path plus where it came from; `None`
/// means no file, so the mode defaults apply.
pub(crate) fn resolve_policy_path(explicit: Option<&Path>) -> (Option<PathBuf>, String) {
    match explicit {
        Some(p) => (Some(p.to_path_buf()), format!("--policy {}", p.display())),
        None => match std::env::var("FORGE_MCP_POLICY") {
            Ok(v) if !v.trim().is_empty() => {
                (Some(PathBuf::from(&v)), format!("FORGE_MCP_POLICY={v}"))
            }
            _ => match crate::token::config_dir() {
                Ok(dir) => {
                    let p = dir.join("policy.json");
                    if p.is_file() {
                        (Some(p.clone()), format!("default {}", p.display()))
                    } else {
                        (None, "defaults (no policy file)".to_string())
                    }
                }
                Err(_) => (None, "defaults (no config dir)".to_string()),
            },
        },
    }
}

/// Read and validate one policy file. Unknown tool names are warned
/// and ignored (the server keeps running); a bad verdict or shape
/// is an error.
pub(crate) fn read_policy_file(path: &Path) -> Result<(PolicyFile, Vec<String>), String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("cannot read policy file '{}': {e}", path.display()))?;
    let parsed = json::parse(&text)
        .map_err(|e| format!("policy file '{}' is not valid JSON: {e}", path.display()))?;
    let Json::Obj(_) = parsed else {
        return Err(format!(
            "policy file '{}' must hold a JSON object ({{\"default\": ..., \"tools\": ...}})",
            path.display()
        ));
    };
    let mut file = PolicyFile::default();
    let mut warnings = Vec::new();
    if let Some(Json::Str(d)) = parsed.get("default") {
        file.default = Some(Verdict::parse(d).ok_or_else(|| {
            format!(
                "policy file '{}': default '{d}' is not allow, ask, or deny",
                path.display()
            )
        })?);
    } else if parsed.get("default").is_some() {
        return Err(format!(
            "policy file '{}': default must be a string (allow, ask, or deny)",
            path.display()
        ));
    }
    if let Some(tools) = parsed.get("tools") {
        let Json::Obj(pairs) = tools else {
            return Err(format!(
                "policy file '{}': tools must be an object of tool names to allow, ask, or deny",
                path.display()
            ));
        };
        for (name, value) in pairs {
            let Some(v) = value.as_str().and_then(Verdict::parse) else {
                return Err(format!(
                    "policy file '{}': tool '{name}' has verdict '{}', expected allow, ask, or deny",
                    path.display(),
                    value.as_str().unwrap_or("?")
                ));
            };
            if !is_policy_tool(name) {
                warnings.push(format!(
                    "policy file '{}': unknown tool '{name}', rule ignored",
                    path.display()
                ));
                file.unknown.push((name.clone(), v));
                continue;
            }
            file.tools.insert(name.clone(), v);
        }
    }
    Ok((file, warnings))
}

/// Write one policy file atomically (temp file plus rename, so a
/// concurrent reader never sees a half-written file). Tools are
/// written sorted, so the file is stable to read. The file holds no
/// secrets, so no permission change.
pub(crate) fn write_policy_file(path: &Path, file: &PolicyFile) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    let mut pairs: Vec<(String, Json)> = Vec::new();
    if let Some(default) = file.default {
        pairs.push((
            "default".to_string(),
            Json::Str(default.as_str().to_string()),
        ));
    }
    let mut names: Vec<&String> = file.tools.keys().collect();
    names.sort();
    let mut tool_pairs: Vec<(String, Json)> = names
        .iter()
        .map(|name| {
            (
                (*name).clone(),
                Json::Str(file.tools[*name].as_str().to_string()),
            )
        })
        .collect();
    // Unknown rules round-trip verbatim, sorted in with the known
    // ones, so a rewrite never drops a rule the server ignores.
    for (name, verdict) in &file.unknown {
        tool_pairs.push((name.clone(), Json::Str(verdict.as_str().to_string())));
    }
    tool_pairs.sort_by(|a, b| a.0.cmp(&b.0));
    pairs.push(("tools".to_string(), Json::Obj(tool_pairs)));
    let text = format!("{}\n", Json::Obj(pairs).to_string_compact());
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    fs::write(&tmp, &text).map_err(|e| format!("cannot write '{}': {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| format!("cannot write '{}': {e}", path.display()))?;
    Ok(())
}

impl Policy {
    /// Local mode with no policy file: allow everything, exactly the
    /// server's behaviour before this layer existed. Test-only: the
    /// production path loads through `Policy::load`.
    #[cfg(test)]
    pub fn default_local() -> Policy {
        Policy {
            default: None,
            overrides: HashMap::new(),
            public: false,
            source: "defaults (local mode, no policy file)".to_string(),
        }
    }

    /// The mode default for one tool: local allows everything; public
    /// follows the tool's class.
    fn mode_default(&self, tool: &str) -> Verdict {
        if !self.public {
            return Verdict::Allow;
        }
        match classify(tool) {
            ToolClass::Read | ToolClass::Control => Verdict::Allow,
            ToolClass::Mutate => Verdict::Ask,
            ToolClass::Dangerous => Verdict::Deny,
        }
    }

    /// The effective verdict for one tool, plus where it came from
    /// (for error messages that say why a call was refused).
    pub fn verdict(&self, tool: &str) -> Verdict {
        if let Some(v) = self.overrides.get(tool) {
            return *v;
        }
        if let Some(v) = self.default {
            return v;
        }
        self.mode_default(tool)
    }

    /// Where the effective verdict came from: the per-tool override,
    /// the file default, or the mode default.
    pub fn verdict_source(&self, tool: &str) -> &'static str {
        if self.overrides.contains_key(tool) {
            "per-tool override"
        } else if self.default.is_some() {
            "policy default"
        } else if self.public {
            "public mode default"
        } else {
            "local mode default"
        }
    }

    /// A human-readable summary of the effective policy, for the
    /// `security` tool's `policy` op.
    pub fn describe(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "mode: {}\npolicy file: {}\ndefault: {}\n",
            if self.public { "public" } else { "local" },
            self.source,
            match self.default {
                Some(v) => v.as_str().to_string(),
                None => format!(
                    "mode default ({})",
                    if self.public {
                        "reads allow, mutations ask, dangerous deny"
                    } else {
                        "allow all"
                    }
                ),
            },
        ));
        if self.overrides.is_empty() {
            out.push_str("overrides: none");
        } else {
            out.push_str("overrides:\n");
            let mut names: Vec<&String> = self.overrides.keys().collect();
            names.sort();
            for name in names {
                out.push_str(&format!("  {name}: {}\n", self.overrides[name].as_str()));
            }
            out.pop();
        }
        out
    }

    /// Load the policy. Resolution: `--policy` (or its argument) first,
    /// then `FORGE_MCP_POLICY`, then the config-dir default
    /// (`policy.json` when it exists). An explicitly named file that is
    /// missing, or a present file that does not parse, is an error —
    /// fail closed, so a typo can never silently open a public deploy.
    /// A missing default file is fine: the mode defaults apply.
    /// Returns the policy plus warnings for unknown tool names (warned
    /// and ignored, so rules can be pre-written for tools that do not
    /// exist yet — the browser tools, on a branch without them).
    pub fn load(explicit: Option<&Path>, public: bool) -> Result<(Policy, Vec<String>), String> {
        let (path, source) = resolve_policy_path(explicit);
        let Some(path) = path else {
            return Ok((
                Policy {
                    default: None,
                    overrides: HashMap::new(),
                    public,
                    source,
                },
                Vec::new(),
            ));
        };
        if !path.is_file() {
            return Err(format!(
                "policy file '{}' does not exist (from {source})",
                path.display()
            ));
        }
        let (file, warnings) = read_policy_file(&path)?;
        Ok((
            Policy {
                default: file.default,
                overrides: file.tools,
                public,
                source,
            },
            warnings,
        ))
    }
}

// ---------------------------------------------------------------------------
// Secret redaction
// ---------------------------------------------------------------------------

/// Word characters for token shapes: letters, digits, `_`, `-`.
fn is_word_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

/// Uppercase alphanumerics (AWS key ids).
fn is_upper_alnum(b: u8) -> bool {
    b.is_ascii_uppercase() || b.is_ascii_digit()
}

/// Bearer token characters after the `Bearer ` scheme.
fn is_bearer_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'~' | b'+' | b'/' | b'=')
}

/// One redaction rule: a prefix, the minimum token length after it,
/// the charset of the token, and whether to keep the prefix (the
/// `Bearer ` scheme) instead of redacting the whole span.
type RedactRule = (&'static str, usize, fn(u8) -> bool, bool);

/// Redact every run that starts with one of the prefixes and continues
/// for at least `min` characters of the prefix's charset. Prefixes are
/// tried longest-first at each position, so `sk-proj-` wins over `sk-`.
/// A `keep_prefix` entry (the `Bearer ` scheme) keeps the prefix and
/// redacts only the token after it; the rest redact the whole span.
fn redact_prefixed(text: &str, table: &[RedactRule]) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        let mut matched: Option<(usize, RedactRule)> = None;
        for rule in table {
            if text[i..].starts_with(rule.0) {
                let len = rule.0.len();
                if matched.map(|(l, _)| l).unwrap_or(0) < len {
                    matched = Some((len, *rule));
                }
            }
        }
        if let Some((prefix_len, (_, min, charset, keep_prefix))) = matched {
            let mut j = i + prefix_len;
            while j < bytes.len() && charset(bytes[j]) {
                j += 1;
            }
            if j - (i + prefix_len) >= min {
                if keep_prefix {
                    out.push_str(&text[i..i + prefix_len]);
                }
                out.push_str("[REDACTED]");
                i = j;
                continue;
            }
        }
        // Copy one UTF-8 character, not one byte.
        let ch_len = utf8_len(bytes[i]);
        let end = (i + ch_len).min(bytes.len());
        out.push_str(&text[i..end]);
        i = end;
    }
    out
}

/// The length in bytes of the UTF-8 character starting with `b`.
fn utf8_len(b: u8) -> usize {
    if b < 0x80 {
        1
    } else if b >> 5 == 0b110 {
        2
    } else if b >> 4 == 0b1110 {
        3
    } else {
        4
    }
}

/// Redact a whole `-----BEGIN ... PRIVATE KEY-----` ... `-----END ...
/// PRIVATE KEY-----` block. A block with no END marker is redacted to
/// the end of the text: a truncated key still leaks if left in place.
fn redact_private_keys(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    loop {
        let Some(begin) = rest.find("-----BEGIN ") else {
            out.push_str(rest);
            break;
        };
        let after_begin = &rest[begin + "-----BEGIN ".len()..];
        let Some(header_end) = after_begin.find("-----") else {
            out.push_str(rest);
            break;
        };
        let header = &after_begin[..header_end];
        if !header.ends_with("PRIVATE KEY") {
            out.push_str(&rest[..begin + "-----BEGIN ".len() + header_end + "-----".len()]);
            rest = &rest[begin + "-----BEGIN ".len() + header_end + "-----".len()..];
            continue;
        }
        let end_marker = format!("-----END {header}-----");
        match rest[begin..].find(&end_marker) {
            Some(end_rel) => {
                let end = begin + end_rel + end_marker.len();
                out.push_str(&rest[..begin]);
                out.push_str("[REDACTED PRIVATE KEY]");
                rest = &rest[end..];
            }
            None => {
                out.push_str(&rest[..begin]);
                out.push_str("[REDACTED PRIVATE KEY]");
                break;
            }
        }
    }
    out
}

/// Redact secrets from tool output: the server's own bearer token by
/// exact value when known, private-key blocks, and the token shapes
/// below. Lossy by design — a `read` of the operator's own `.env`
/// comes back with the values hidden, and the operator reads secrets
/// outside MCP.
pub fn redact(text: &str, exact_secrets: &[String]) -> String {
    let mut out = text.to_string();
    for secret in exact_secrets {
        if !secret.is_empty() {
            out = out.replace(secret.as_str(), "[REDACTED]");
        }
    }
    out = redact_private_keys(&out);
    out = redact_prefixed(
        &out,
        &[
            ("sk-proj-", 20, is_word_char as fn(u8) -> bool, false),
            ("sk-", 20, is_word_char as fn(u8) -> bool, false),
            ("github_pat_", 20, is_word_char as fn(u8) -> bool, false),
            ("ghp_", 20, is_word_char as fn(u8) -> bool, false),
            ("gho_", 20, is_word_char as fn(u8) -> bool, false),
            ("ghu_", 20, is_word_char as fn(u8) -> bool, false),
            ("ghs_", 20, is_word_char as fn(u8) -> bool, false),
            ("ghr_", 20, is_word_char as fn(u8) -> bool, false),
            ("xoxb-", 10, is_word_char as fn(u8) -> bool, false),
            ("xoxp-", 10, is_word_char as fn(u8) -> bool, false),
            ("xoxa-", 10, is_word_char as fn(u8) -> bool, false),
            ("xoxr-", 10, is_word_char as fn(u8) -> bool, false),
            ("xoxs-", 10, is_word_char as fn(u8) -> bool, false),
            ("AKIA", 16, is_upper_alnum as fn(u8) -> bool, false),
            ("Bearer ", 8, is_bearer_char as fn(u8) -> bool, true),
            ("bearer ", 8, is_bearer_char as fn(u8) -> bool, true),
        ],
    );
    out
}

// ---------------------------------------------------------------------------
// Rate limiting
// ---------------------------------------------------------------------------

/// Per-tool rate limit: calls per minute, in memory, process-wide.
/// There is no client identity to key a per-client limit on (stdio
/// has one client; HTTP has one bearer token for every client), so
/// inventing one would be fiction.
pub struct RateLimiter {
    window: Duration,
    calls: Mutex<HashMap<String, Vec<Instant>>>,
}

impl RateLimiter {
    pub fn new() -> RateLimiter {
        RateLimiter {
            window: RATE_WINDOW,
            calls: Mutex::new(HashMap::new()),
        }
    }

    #[cfg(test)]
    fn with_window(window: Duration) -> RateLimiter {
        RateLimiter {
            window,
            calls: Mutex::new(HashMap::new()),
        }
    }

    /// The per-minute limit for one tool: 10 for the tools that run
    /// code, spend money, fetch arbitrary URLs, or drive a browser;
    /// 30 for the fixed-endpoint web search and the browser reads;
    /// 60 for everything else.
    pub fn limit_for(tool: &str) -> u32 {
        match tool {
            "shell" | "automation" | "execute" | "image-generate" | "video-generate"
            | "webfetch" | "browser-open" | "browser-click" | "browser-type" => 10,
            "websearch" | "browser-read" | "browser-screenshot" => 30,
            _ => 60,
        }
    }

    /// Record one call, or refuse it when the tool is over its limit.
    /// A denied call never reaches here (it is a cheap error); a
    /// queued `ask` call counts once, at queue time, not again at
    /// replay.
    pub fn check(&self, tool: &str) -> Result<(), String> {
        let limit = Self::limit_for(tool) as usize;
        let Ok(mut calls) = self.calls.lock() else {
            return Ok(());
        };
        let now = Instant::now();
        let stamps = calls.entry(tool.to_string()).or_default();
        stamps.retain(|t| now.duration_since(*t) < self.window);
        if stamps.len() >= limit {
            return Err(format!(
                "rate limit: {tool} allows {limit} calls per minute, try again later"
            ));
        }
        stamps.push(now);
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Time, file permissions
// ---------------------------------------------------------------------------

/// Milliseconds since the Unix epoch, for queue/snapshot timestamps.
fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// "5m ago", "2h ago", "3d ago": how the queue and snapshot lists
/// show a timestamp without a date crate.
pub(crate) fn ago(ms: u64) -> String {
    let secs = now_ms().saturating_sub(ms) / 1000;
    if secs < 60 {
        format!("{secs}s ago")
    } else if secs < 3600 {
        format!("{}m ago", secs / 60)
    } else if secs < 86_400 {
        format!("{}h ago", secs / 3600)
    } else {
        format!("{}d ago", secs / 86_400)
    }
}

/// Write a file with mode 0600 on Unix (the queue and the manifests
/// hold arguments and file bytes that may contain secrets).
fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create '{}': {e}", parent.display()))?;
    }
    fs::write(path, bytes).map_err(|e| format!("cannot write '{}': {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

/// Create a directory with mode 0700 on Unix (the snapshots dir holds
/// file bytes that may contain secrets).
fn create_private_dir(path: &Path) -> Result<(), String> {
    fs::create_dir_all(path).map_err(|e| format!("cannot create '{}': {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Approval queue
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalStatus {
    Pending,
    Approved,
    Denied,
}

impl ApprovalStatus {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            ApprovalStatus::Pending => "pending",
            ApprovalStatus::Approved => "approved",
            ApprovalStatus::Denied => "denied",
        }
    }

    fn parse(s: &str) -> Option<ApprovalStatus> {
        match s {
            "pending" => Some(ApprovalStatus::Pending),
            "approved" => Some(ApprovalStatus::Approved),
            "denied" => Some(ApprovalStatus::Denied),
            _ => None,
        }
    }
}

/// One queued call: the tool, its arguments (kept raw so the approve
/// replay runs exactly what was asked), its state, and the result
/// once decided.
#[derive(Debug, Clone)]
pub struct ApprovalEntry {
    pub id: u64,
    pub tool: String,
    pub arguments: Json,
    pub status: ApprovalStatus,
    pub result: Option<String>,
    pub created_ms: u64,
    pub decided_ms: Option<u64>,
}

impl ApprovalEntry {
    fn to_json(&self) -> Json {
        json::obj(vec![
            ("id", Json::Num(self.id as f64)),
            ("tool", Json::Str(self.tool.clone())),
            ("arguments", self.arguments.clone()),
            ("status", Json::Str(self.status.as_str().to_string())),
            (
                "result",
                match &self.result {
                    Some(r) => Json::Str(r.clone()),
                    None => Json::Null,
                },
            ),
            ("created_ms", Json::Num(self.created_ms as f64)),
            (
                "decided_ms",
                match self.decided_ms {
                    Some(m) => Json::Num(m as f64),
                    None => Json::Null,
                },
            ),
        ])
    }

    fn from_json(v: &Json) -> Option<ApprovalEntry> {
        let id = match v.get("id") {
            Some(Json::Num(n)) if n.is_finite() && *n >= 0.0 => *n as u64,
            _ => return None,
        };
        let tool = v.get("tool")?.as_str()?.to_string();
        let arguments = v.get("arguments")?.clone();
        let status = v.get("status")?.as_str().and_then(ApprovalStatus::parse)?;
        let result = match v.get("result") {
            Some(Json::Str(s)) => Some(s.clone()),
            _ => None,
        };
        let created_ms = match v.get("created_ms") {
            Some(Json::Num(n)) if n.is_finite() && *n >= 0.0 => *n as u64,
            _ => return None,
        };
        let decided_ms = match v.get("decided_ms") {
            Some(Json::Num(n)) if n.is_finite() && *n >= 0.0 => Some(*n as u64),
            _ => None,
        };
        Some(ApprovalEntry {
            id,
            tool,
            arguments,
            status,
            result,
            created_ms,
            decided_ms,
        })
    }
}

/// The approval queue, persisted as one JSON file (mode 0600) so it
/// survives a server restart and the operator can inspect it with
/// ordinary tools. Without a state dir it is memory-only.
pub struct ApprovalStore {
    file: Option<PathBuf>,
    entries: Mutex<Vec<ApprovalEntry>>,
    next_id: Mutex<u64>,
}

impl ApprovalStore {
    pub fn new(file: Option<PathBuf>) -> ApprovalStore {
        let mut entries = Vec::new();
        let mut next_id = 1;
        if let Some(path) = &file {
            if let Ok(text) = fs::read_to_string(path) {
                if let Ok(Json::Arr(items)) = json::parse(&text) {
                    for item in items {
                        if let Some(entry) = ApprovalEntry::from_json(&item) {
                            next_id = next_id.max(entry.id + 1);
                            entries.push(entry);
                        }
                    }
                }
            }
        }
        ApprovalStore {
            file,
            entries: Mutex::new(entries),
            next_id: Mutex::new(next_id),
        }
    }

    fn save_locked(&self, entries: &[ApprovalEntry]) -> Result<(), String> {
        let Some(path) = &self.file else {
            return Ok(());
        };
        let doc = Json::Arr(entries.iter().map(ApprovalEntry::to_json).collect());
        write_private(path, doc.to_string_compact().as_bytes())
    }

    /// Queue one call, returning its approval id.
    pub fn queue(&self, tool: &str, arguments: &Json) -> Result<u64, String> {
        let Ok(mut entries) = self.entries.lock() else {
            return Err("approval queue is unavailable (state is poisoned)".to_string());
        };
        let Ok(mut next_id) = self.next_id.lock() else {
            return Err("approval queue is unavailable (state is poisoned)".to_string());
        };
        let id = *next_id;
        *next_id += 1;
        entries.push(ApprovalEntry {
            id,
            tool: tool.to_string(),
            arguments: arguments.clone(),
            status: ApprovalStatus::Pending,
            result: None,
            created_ms: now_ms(),
            decided_ms: None,
        });
        // Cap the file: drop the oldest decided entries first; pending
        // entries are never dropped by the cap.
        while entries.len() > MAX_APPROVALS {
            let Some(pos) = entries
                .iter()
                .position(|e| e.status != ApprovalStatus::Pending)
            else {
                break;
            };
            entries.remove(pos);
        }
        self.save_locked(&entries)?;
        Ok(id)
    }

    pub fn get(&self, id: u64) -> Option<ApprovalEntry> {
        let Ok(entries) = self.entries.lock() else {
            return None;
        };
        entries.iter().find(|e| e.id == id).cloned()
    }

    /// Pending entries first, then the last 10 decided, in id order.
    pub fn list(&self) -> Vec<ApprovalEntry> {
        let Ok(entries) = self.entries.lock() else {
            return Vec::new();
        };
        let mut pending: Vec<ApprovalEntry> = entries
            .iter()
            .filter(|e| e.status == ApprovalStatus::Pending)
            .cloned()
            .collect();
        let mut decided: Vec<ApprovalEntry> = entries
            .iter()
            .filter(|e| e.status != ApprovalStatus::Pending)
            .cloned()
            .collect();
        decided.sort_by_key(|e| e.id);
        if decided.len() > 10 {
            decided.drain(..decided.len() - 10);
        }
        pending.append(&mut decided);
        pending
    }

    /// Whether a pending entry is too old to approve.
    pub fn is_expired(&self, entry: &ApprovalEntry) -> bool {
        entry.status == ApprovalStatus::Pending
            && now_ms().saturating_sub(entry.created_ms) > APPROVAL_TTL_MS
    }

    /// Record a decision on a pending entry. A decided entry cannot be
    /// decided again.
    pub fn decide(
        &self,
        id: u64,
        status: ApprovalStatus,
        result: Option<String>,
    ) -> Result<ApprovalEntry, String> {
        let Ok(mut entries) = self.entries.lock() else {
            return Err("approval queue is unavailable (state is poisoned)".to_string());
        };
        let Some(entry) = entries.iter_mut().find(|e| e.id == id) else {
            return Err(format!("no approval #{id}"));
        };
        if entry.status != ApprovalStatus::Pending {
            return Err(format!(
                "approval #{id} is already {}",
                entry.status.as_str()
            ));
        }
        entry.status = status;
        entry.result = result;
        entry.decided_ms = Some(now_ms());
        let done = entry.clone();
        self.save_locked(&entries)?;
        Ok(done)
    }

    /// Claim a pending entry for approval, atomically moving it to
    /// Approved with no result yet, so two approvers cannot both
    /// replay the same call. The caller replays the call, then records
    /// the outcome with `set_result`.
    pub fn claim(&self, id: u64) -> Result<ApprovalEntry, String> {
        self.decide(id, ApprovalStatus::Approved, None)
    }

    /// Record the outcome of a claimed approval's replay.
    pub fn set_result(&self, id: u64, result: String) -> Result<(), String> {
        let Ok(mut entries) = self.entries.lock() else {
            return Err("approval queue is unavailable (state is poisoned)".to_string());
        };
        let Some(entry) = entries.iter_mut().find(|e| e.id == id) else {
            return Err(format!("no approval #{id}"));
        };
        entry.result = Some(result);
        self.save_locked(&entries)
    }
}

// ---------------------------------------------------------------------------
// Undo snapshots
// ---------------------------------------------------------------------------

/// One snapshot: the tool that was about to write, the target path,
/// and whether the file existed (an absent file is restored by
/// deleting it again).
#[derive(Debug, Clone)]
pub struct SnapshotEntry {
    pub id: u64,
    pub tool: String,
    pub path: String,
    pub existed: bool,
    pub created_ms: u64,
}

impl SnapshotEntry {
    fn to_json(&self) -> Json {
        json::obj(vec![
            ("id", Json::Num(self.id as f64)),
            ("tool", Json::Str(self.tool.clone())),
            ("path", Json::Str(self.path.clone())),
            ("existed", Json::Bool(self.existed)),
            ("created_ms", Json::Num(self.created_ms as f64)),
        ])
    }

    fn from_json(v: &Json) -> Option<SnapshotEntry> {
        let id = match v.get("id") {
            Some(Json::Num(n)) if n.is_finite() && *n >= 0.0 => *n as u64,
            _ => return None,
        };
        let tool = v.get("tool")?.as_str()?.to_string();
        let path = v.get("path")?.as_str()?.to_string();
        let existed = v.get("existed")?.as_bool()?;
        let created_ms = match v.get("created_ms") {
            Some(Json::Num(n)) if n.is_finite() && *n >= 0.0 => *n as u64,
            _ => return None,
        };
        Some(SnapshotEntry {
            id,
            tool,
            path,
            existed,
            created_ms,
        })
    }
}

/// Undo snapshots, persisted under `<state dir>/snapshots/`: one
/// `<id>.snap` file per snapshot plus a `snapshots.json` manifest.
/// Without a state dir, snapshots are disabled (there is nowhere to
/// put them) and `snapshot` returns `Ok(None)`.
pub struct SnapshotStore {
    dir: Option<PathBuf>,
    entries: Mutex<Vec<SnapshotEntry>>,
    next_id: Mutex<u64>,
}

impl SnapshotStore {
    pub fn new(dir: Option<PathBuf>) -> SnapshotStore {
        let mut entries = Vec::new();
        let mut next_id = 1;
        if let Some(d) = &dir {
            let manifest = d.join("snapshots.json");
            if let Ok(text) = fs::read_to_string(&manifest) {
                if let Ok(Json::Arr(items)) = json::parse(&text) {
                    for item in items {
                        if let Some(entry) = SnapshotEntry::from_json(&item) {
                            next_id = next_id.max(entry.id + 1);
                            entries.push(entry);
                        }
                    }
                }
            }
        }
        SnapshotStore {
            dir,
            entries: Mutex::new(entries),
            next_id: Mutex::new(next_id),
        }
    }

    fn snap_path(&self, id: u64) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join(format!("{id}.snap")))
    }

    fn save_locked(&self, entries: &[SnapshotEntry]) -> Result<(), String> {
        let Some(dir) = &self.dir else {
            return Ok(());
        };
        create_private_dir(dir)?;
        let doc = Json::Arr(entries.iter().map(SnapshotEntry::to_json).collect());
        write_private(
            &dir.join("snapshots.json"),
            doc.to_string_compact().as_bytes(),
        )
    }

    /// Snapshot a file's current bytes before a mutation. Returns the
    /// snapshot id, or `None` when snapshots are disabled. A snapshot
    /// that cannot be taken blocks the mutation: fail closed, so a
    /// file is never rewritten without a way back.
    pub fn snapshot(&self, tool: &str, path: &Path) -> Result<Option<u64>, String> {
        let Some(dir) = &self.dir else {
            return Ok(None);
        };
        let existed = path.is_file();
        let bytes = if existed {
            Some(fs::read(path).map_err(|e| format!("cannot snapshot '{}': {e}", path.display()))?)
        } else {
            None
        };
        create_private_dir(dir)?;
        let Ok(mut entries) = self.entries.lock() else {
            return Err("snapshot store is unavailable (state is poisoned)".to_string());
        };
        let Ok(mut next_id) = self.next_id.lock() else {
            return Err("snapshot store is unavailable (state is poisoned)".to_string());
        };
        let id = *next_id;
        *next_id += 1;
        if let Some(bytes) = &bytes {
            write_private(&dir.join(format!("{id}.snap")), bytes)?;
        }
        entries.push(SnapshotEntry {
            id,
            tool: tool.to_string(),
            path: path.display().to_string(),
            existed,
            created_ms: now_ms(),
        });
        // Prune the oldest snapshots (and their files) past the cap.
        while entries.len() > MAX_SNAPSHOTS {
            let old = entries.remove(0);
            let _ = fs::remove_file(dir.join(format!("{}.snap", old.id)));
        }
        self.save_locked(&entries)?;
        Ok(Some(id))
    }

    pub fn list(&self) -> Vec<SnapshotEntry> {
        let Ok(entries) = self.entries.lock() else {
            return Vec::new();
        };
        entries.clone()
    }

    /// Undo one snapshot: swap the file's current bytes for the
    /// snapshot's, and save the pre-undo bytes as a new snapshot, so
    /// an undo can itself be undone. Returns the path and the new
    /// snapshot id. The old snapshot is consumed.
    pub fn undo(&self, id: u64) -> Result<(String, u64), String> {
        let entry = {
            let Ok(entries) = self.entries.lock() else {
                return Err("snapshot store is unavailable (state is poisoned)".to_string());
            };
            entries
                .iter()
                .find(|e| e.id == id)
                .cloned()
                .ok_or_else(|| format!("no snapshot #{id}"))?
        };
        let path = PathBuf::from(&entry.path);
        // Capture the pre-undo bytes first, as the way back.
        let new_id = self
            .snapshot("undo", &path)?
            .ok_or("snapshots are disabled (no state dir)")?;
        let snap = self
            .snap_path(id)
            .ok_or("snapshots are disabled (no state dir)")?;
        if entry.existed {
            let bytes = fs::read(&snap)
                .map_err(|e| format!("cannot read snapshot #{id} for '{}': {e}", entry.path))?;
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("cannot create '{}': {e}", parent.display()))?;
            }
            fs::write(&path, &bytes)
                .map_err(|e| format!("cannot restore '{}': {e}", path.display()))?;
        } else if path.is_file() {
            fs::remove_file(&path)
                .map_err(|e| format!("cannot remove '{}': {e}", path.display()))?;
        }
        // Consume the old snapshot.
        if let Ok(mut entries) = self.entries.lock() {
            entries.retain(|e| e.id != id);
            let _ = self.save_locked(&entries);
        }
        let _ = fs::remove_file(&snap);
        Ok((entry.path, new_id))
    }
}

// ---------------------------------------------------------------------------
// The layer as one value, held by the server
// ---------------------------------------------------------------------------

/// The whole security layer: the policy, the approval queue, the undo
/// snapshots, the rate limiter, and the server's own bearer token for
/// exact-value redaction (known only in HTTP mode).
pub struct Security {
    pub policy: Policy,
    pub approvals: ApprovalStore,
    pub snapshots: SnapshotStore,
    pub rate: RateLimiter,
    token: Option<String>,
}

impl Security {
    /// Build the layer from a loaded policy, a state dir (the config
    /// dir, or `None` for memory-only queue/snapshots), and the
    /// server's bearer token when known.
    pub fn new(policy: Policy, state_dir: Option<PathBuf>, token: Option<String>) -> Security {
        let approvals = ApprovalStore::new(state_dir.as_ref().map(|d| d.join("approvals.json")));
        let snapshots = SnapshotStore::new(state_dir.as_ref().map(|d| d.join("snapshots")));
        Security {
            policy,
            approvals,
            snapshots,
            rate: RateLimiter::new(),
            token,
        }
    }

    /// The local default: allow-all policy, state under the config
    /// dir when one resolves. No policy file is read, so unit tests
    /// and the HTTP tests stay hermetic. Test-only: the production
    /// path builds through `Security::new`.
    #[cfg(test)]
    pub fn default_local() -> Security {
        Security::new(
            Policy::default_local(),
            crate::token::config_dir().ok(),
            None,
        )
    }

    /// Redact secrets from one tool result (success or error text).
    pub fn redact(&self, text: &str) -> String {
        match &self.token {
            Some(t) => redact(text, std::slice::from_ref(t)),
            None => redact(text, &[]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    fn tmp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("forge-security-test-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("make temp dir");
        dir
    }

    #[test]
    fn local_mode_allows_everything() {
        let p = Policy::default_local();
        assert_eq!(p.verdict("shell"), Verdict::Allow);
        assert_eq!(p.verdict("write"), Verdict::Allow);
        assert_eq!(p.verdict("read"), Verdict::Allow);
        assert_eq!(p.verdict("security"), Verdict::Allow);
    }

    #[test]
    fn public_defaults_follow_the_class_table() {
        let p = Policy {
            default: None,
            overrides: HashMap::new(),
            public: true,
            source: "test".to_string(),
        };
        assert_eq!(p.verdict("read"), Verdict::Allow);
        assert_eq!(p.verdict("websearch"), Verdict::Allow);
        assert_eq!(p.verdict("browser-read"), Verdict::Allow);
        assert_eq!(p.verdict("write"), Verdict::Ask);
        assert_eq!(p.verdict("memory-retain"), Verdict::Ask);
        assert_eq!(p.verdict("memory"), Verdict::Ask);
        assert_eq!(p.verdict("shell"), Verdict::Deny);
        assert_eq!(p.verdict("execute"), Verdict::Deny);
        assert_eq!(p.verdict("webfetch"), Verdict::Deny);
        assert_eq!(p.verdict("browser-open"), Verdict::Deny);
        assert_eq!(p.verdict("image-generate"), Verdict::Deny);
        // The ArtCraft bridge is explicitly Dangerous: opening a GUI
        // on the operator's screen and forwarding arbitrary upstream
        // tools are denied on a public deploy.
        assert_eq!(p.verdict("artcraft-open"), Verdict::Deny);
        assert_eq!(p.verdict("artcraft-call"), Verdict::Deny);
        // `artcraft-list` only probes for binaries and spawns
        // nothing, so it is a read: allowed on a public deploy.
        assert_eq!(p.verdict("artcraft-list"), Verdict::Allow);
        assert_eq!(p.verdict("security"), Verdict::Allow);
        // A tool nobody classified fails closed on public.
        assert_eq!(p.verdict("some-future-tool"), Verdict::Deny);
    }

    #[test]
    fn override_beats_file_default_beats_mode_default() {
        let mut overrides = HashMap::new();
        overrides.insert("shell".to_string(), Verdict::Ask);
        let p = Policy {
            default: Some(Verdict::Deny),
            overrides,
            public: true,
            source: "test".to_string(),
        };
        assert_eq!(p.verdict("shell"), Verdict::Ask);
        assert_eq!(p.verdict("write"), Verdict::Deny);
        assert_eq!(p.verdict("read"), Verdict::Deny);
        assert_eq!(p.verdict_source("shell"), "per-tool override");
        assert_eq!(p.verdict_source("write"), "policy default");
    }

    #[test]
    fn policy_file_parses_and_rejects_bad_files() {
        let dir = tmp_dir("policy");
        let good = dir.join("policy.json");
        fs::write(
            &good,
            r#"{"default": "ask", "tools": {"shell": "deny", "read": "allow"}}"#,
        )
        .unwrap();
        let (p, warnings) = Policy::load(Some(&good), true).expect("good policy loads");
        assert!(warnings.is_empty());
        assert_eq!(p.verdict("shell"), Verdict::Deny);
        assert_eq!(p.verdict("read"), Verdict::Allow);
        assert_eq!(p.verdict("write"), Verdict::Ask);

        let unknown = dir.join("unknown.json");
        fs::write(
            &unknown,
            r#"{"tools": {"browser-open": "deny", "not-a-tool": "deny"}}"#,
        )
        .unwrap();
        let (p, warnings) = Policy::load(Some(&unknown), true).expect("loads with warnings");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("not-a-tool"));
        assert_eq!(p.verdict("browser-open"), Verdict::Deny);

        let bad = dir.join("bad.json");
        fs::write(&bad, r#"{"default": "maybe"}"#).unwrap();
        assert!(Policy::load(Some(&bad), false).is_err());
        let missing = dir.join("missing.json");
        assert!(Policy::load(Some(&missing), false).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn redaction_covers_each_pattern_and_leaves_plain_text() {
        let text = "plain text, no secrets here";
        assert_eq!(redact(text, &[]), text);
        let key = "sk-abcdefghijklmnopqrstuvwxyz0123456789ABCD";
        assert_eq!(
            redact(&format!("key is {key} done"), &[]),
            "key is [REDACTED] done"
        );
        assert_eq!(
            redact("token ghp_abcdefghijklmnopqrstuvwxyz0123456789 end", &[]),
            "token [REDACTED] end"
        );
        assert_eq!(
            redact("aws AKIAIOSFODNN7EXAMPLE here", &[]),
            "aws [REDACTED] here"
        );
        assert_eq!(
            redact("auth Bearer abcdefgh12345678 ok", &[]),
            "auth Bearer [REDACTED] ok"
        );
        assert_eq!(
            redact("hook xoxb-123456789012-abcdefghij done", &[]),
            "hook [REDACTED] done"
        );
        // Built at runtime, not a literal block: the test verifies the
        // redactor, it holds no real key material.
        let begin = ["-----BEGIN", "RSA PRIVATE KEY-----"].join(" ");
        let end = ["-----END", "RSA PRIVATE KEY-----"].join(" ");
        let block = format!("before\n{begin}\nAAAA\n{end}\nafter");
        assert_eq!(redact(&block, &[]), "before\n[REDACTED PRIVATE KEY]\nafter");
        // The exact server token is redacted even bare, without a scheme.
        let token = "deadbeef".repeat(8);
        assert_eq!(
            redact(&format!("saw {token} here"), std::slice::from_ref(&token)),
            "saw [REDACTED] here"
        );
        // Short lookalikes are not secrets.
        assert_eq!(redact("sk-abc done", &[]), "sk-abc done");
        let _ = fs::remove_dir_all(tmp_dir("unused"));
    }

    #[test]
    fn rate_limiter_trips_at_the_limit_and_recovers() {
        let limiter = RateLimiter::with_window(Duration::from_millis(80));
        for _ in 0..10 {
            assert!(limiter.check("shell").is_ok());
        }
        assert!(limiter.check("shell").is_err());
        // Another tool has its own bucket.
        assert!(limiter.check("read").is_ok());
        std::thread::sleep(Duration::from_millis(100));
        assert!(limiter.check("shell").is_ok());
        assert_eq!(RateLimiter::limit_for("shell"), 10);
        assert_eq!(RateLimiter::limit_for("websearch"), 30);
        assert_eq!(RateLimiter::limit_for("read"), 60);
    }

    #[test]
    fn approval_queue_round_trips_and_decides_once() {
        let dir = tmp_dir("approvals");
        let store = ApprovalStore::new(Some(dir.join("approvals.json")));
        let args = json::obj(vec![("path", Json::Str("a.txt".to_string()))]);
        let id = store.queue("write", &args).expect("queue");
        assert_eq!(id, 1);
        let listed = store.list();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].status, ApprovalStatus::Pending);
        // The queue survives a reload from the same file.
        let reloaded = ApprovalStore::new(Some(dir.join("approvals.json")));
        assert_eq!(reloaded.get(1).unwrap().tool, "write");
        let done = store
            .decide(1, ApprovalStatus::Approved, Some("wrote it".to_string()))
            .expect("decide");
        assert_eq!(done.status, ApprovalStatus::Approved);
        assert!(store.decide(1, ApprovalStatus::Denied, None).is_err());
        assert!(store.decide(99, ApprovalStatus::Denied, None).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn snapshots_restore_bytes_and_delete_absent_files() {
        let dir = tmp_dir("snapshots");
        let store = SnapshotStore::new(Some(dir.join("snapshots")));
        let target = dir.join("note.txt");
        fs::write(&target, b"v1").unwrap();
        let id = store.snapshot("write", &target).expect("snapshot").unwrap();
        fs::write(&target, b"v2").unwrap();
        let (path, new_id) = store.undo(id).expect("undo");
        assert_eq!(path, target.display().to_string());
        assert_eq!(fs::read(&target).unwrap(), b"v1");
        // Undo swaps: undoing the new snapshot restores v2.
        let (_, _) = store.undo(new_id).expect("undo the undo");
        assert_eq!(fs::read(&target).unwrap(), b"v2");

        // A file that did not exist is deleted again on undo.
        let fresh = dir.join("fresh.txt");
        let id2 = store.snapshot("write", &fresh).expect("snapshot").unwrap();
        {
            let mut f = fs::File::create(&fresh).unwrap();
            f.write_all(b"new").unwrap();
        }
        store.undo(id2).expect("undo absent");
        assert!(!fresh.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn snapshots_are_disabled_without_a_state_dir() {
        let store = SnapshotStore::new(None);
        let dir = tmp_dir("nostate");
        let target = dir.join("x.txt");
        assert_eq!(store.snapshot("write", &target).unwrap(), None);
        assert!(store.list().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
