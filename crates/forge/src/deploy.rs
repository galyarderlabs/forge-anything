//! `forge-anything deploy`: put the MCP server on the internet.
//!
//! One command, for any user, with their own Cloudflare account —
//! nothing here is tied to the maintainer or any one account, domain,
//! or token. The user brings a Cloudflare API token (with
//! `Account: Cloudflare Tunnel: Edit` and `Zone: DNS: Edit`) and an
//! account ID; the command does the rest:
//!
//! 1. generates a bearer token for the MCP server (or reuses the one in
//!    the state file),
//! 2. creates a Cloudflare Tunnel for the account over the API,
//! 3. sets the DNS `CNAME` for the hostname to
//!    `<tunnel-id>.cfargotunnel.com` over the API,
//! 4. writes the state (tunnel, hostname, tokens) to
//!    `~/.config/forge-anything/deploy-<name>.json` (mode 0600),
//! 5. runs `forge-anything mcp --http` and `cloudflared tunnel run`
//!    side by side in the foreground until one of them stops.
//!
//! `--dry-run` prints every step (API calls as curl commands with the
//! token redacted, the cloudflared config, the two child commands)
//! without touching Cloudflare or writing anything. The bearer token is
//! printed once, at the end of a real deploy, and lives in the state
//! file: anyone with it can call the MCP, which can read and write
//! files and run shell commands, so keep it secret.

use crate::http::DEFAULT_PORT;
use crate::json::{self, Json};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

const CF_API: &str = "https://api.cloudflare.com/client/v4";
const CF_INSTALL_URL: &str =
    "https://developers.cloudflare.com/cloudflare-one/connections/connect/downloads/";

pub fn run(args: &[String]) -> ExitCode {
    match parse_args(args) {
        Ok(DeployArgs { help: true, .. }) => {
            print!("{DEPLOY_HELP}");
            ExitCode::from(0)
        }
        Ok(parsed) => run_deploy(&parsed),
        Err(message) => {
            eprintln!("forge-anything deploy: {message}");
            ExitCode::from(1)
        }
    }
}

#[derive(Debug)]
struct DeployArgs {
    help: bool,
    domain: String,
    name: String,
    port: u16,
    host: String,
    api_token: Option<String>,
    account_id: Option<String>,
    cloudflared: String,
    force: bool,
    dry_run: bool,
}

fn parse_args(args: &[String]) -> Result<DeployArgs, String> {
    let mut parsed = DeployArgs {
        help: false,
        domain: String::new(),
        name: "forge-anything-mcp".to_string(),
        port: DEFAULT_PORT,
        host: "127.0.0.1".to_string(),
        api_token: None,
        account_id: None,
        cloudflared: "cloudflared".to_string(),
        force: false,
        dry_run: false,
    };
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "--help" | "-h" => parsed.help = true,
            "--force" | "-f" => parsed.force = true,
            "--dry-run" => parsed.dry_run = true,
            "--domain" => {
                i += 1;
                parsed.domain = take_string(args, i, "--domain")?;
            }
            "--name" => {
                i += 1;
                parsed.name = take_string(args, i, "--name")?;
            }
            "--port" => {
                i += 1;
                parsed.port = take_port(args, i, "--port")?;
            }
            "--host" => {
                i += 1;
                parsed.host = take_string(args, i, "--host")?;
            }
            "--api-token" => {
                i += 1;
                parsed.api_token = Some(take_string(args, i, "--api-token")?);
            }
            "--account-id" => {
                i += 1;
                parsed.account_id = Some(take_string(args, i, "--account-id")?);
            }
            "--cloudflared" => {
                i += 1;
                parsed.cloudflared = take_string(args, i, "--cloudflared")?;
            }
            _ if arg.starts_with("--domain=") => {
                parsed.domain = arg.trim_start_matches("--domain=").to_string();
            }
            _ if arg.starts_with("--name=") => {
                parsed.name = arg.trim_start_matches("--name=").to_string();
            }
            _ if arg.starts_with("--port=") => {
                parsed.port = arg
                    .trim_start_matches("--port=")
                    .parse::<u16>()
                    .map_err(|_| "--port needs a port number (see --help)".to_string())?;
            }
            _ if arg.starts_with("--host=") => {
                parsed.host = arg.trim_start_matches("--host=").to_string();
            }
            _ if arg.starts_with("--api-token=") => {
                parsed.api_token = Some(arg.trim_start_matches("--api-token=").to_string());
            }
            _ if arg.starts_with("--account-id=") => {
                parsed.account_id = Some(arg.trim_start_matches("--account-id=").to_string());
            }
            _ if arg.starts_with("--cloudflared=") => {
                parsed.cloudflared = arg.trim_start_matches("--cloudflared=").to_string();
            }
            _ if arg.starts_with('-') => {
                return Err(format!("unknown option '{arg}' (see --help)"));
            }
            _ => return Err(format!("unexpected argument '{arg}' (see --help)")),
        }
        i += 1;
    }
    if parsed.help {
        return Ok(parsed);
    }
    if parsed.domain.trim().is_empty() {
        return Err(
            "--domain <host> is required, e.g. --domain mcp.example.com (see --help)".to_string(),
        );
    }
    if parsed.domain.contains("://") || parsed.domain.contains('/') {
        return Err("--domain takes a hostname, not a URL, e.g. mcp.example.com".to_string());
    }
    parsed.name = sanitize_name(&parsed.name)?;
    Ok(parsed)
}

fn take_string(args: &[String], i: usize, flag: &str) -> Result<String, String> {
    args.get(i)
        .cloned()
        .ok_or_else(|| format!("{flag} needs a value (see --help)"))
}

fn take_port(args: &[String], i: usize, flag: &str) -> Result<u16, String> {
    args.get(i)
        .and_then(|v| v.parse::<u16>().ok())
        .ok_or_else(|| format!("{flag} needs a port number (see --help)"))
}

/// A tunnel name becomes a file name: lowercase letters, digits, and
/// dashes only; anything else turns into a dash.
fn sanitize_name(name: &str) -> Result<String, String> {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else {
            // Spaces, dashes, underscores, and anything else become one dash.
            out.push('-');
        }
    }
    let cleaned = out.trim_matches('-').to_string();
    if cleaned.is_empty() {
        return Err("--name must contain at least one letter or digit".to_string());
    }
    Ok(cleaned)
}

fn run_deploy(args: &DeployArgs) -> ExitCode {
    // A dry run prints the whole plan and needs no credentials, no
    // cloudflared, and no saved deploy.
    if args.dry_run {
        print_dry_run(args);
        return ExitCode::from(0);
    }
    let api_token = match args
        .api_token
        .clone()
        .or_else(|| env::var("CLOUDFLARE_API_TOKEN").ok())
        .filter(|t| !t.trim().is_empty())
    {
        Some(t) => t,
        None => {
            eprintln!(
                "forge-anything deploy: no Cloudflare API token. Pass --api-token <token> or set CLOUDFLARE_API_TOKEN.\n\
                 Create one at https://dash.cloudflare.com/profile/api-tokens with these permissions:\n\
                 Account: Cloudflare Tunnel: Edit, and Zone: DNS: Edit on the zone holding the hostname."
            );
            return ExitCode::from(1);
        }
    };
    let account_id = match args
        .account_id
        .clone()
        .or_else(|| env::var("CLOUDFLARE_ACCOUNT_ID").ok())
        .filter(|t| !t.trim().is_empty())
    {
        Some(t) => t,
        None => {
            eprintln!(
                "forge-anything deploy: no Cloudflare account ID. Pass --account-id <id> or set CLOUDFLARE_ACCOUNT_ID.\n\
                 It is on the Cloudflare dashboard, on the right of any zone's overview page."
            );
            return ExitCode::from(1);
        }
    };

    // The state file holds the tunnel and the tokens, so a second run
    // reuses them instead of creating a new tunnel and a new key.
    let state_path = match state_path(&args.name) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("forge-anything deploy: {e}");
            return ExitCode::from(1);
        }
    };
    let existing = if args.force {
        None
    } else if state_path.exists() {
        match load_state(&state_path) {
            Ok(state) => Some(state),
            Err(e) => {
                // A saved deploy that cannot be read is an error, not a
                // reason to silently create a second tunnel.
                eprintln!("forge-anything deploy: {e}");
                return ExitCode::from(1);
            }
        }
    } else {
        None
    };
    if let Some(state) = &existing {
        if state.hostname != args.domain {
            eprintln!(
                "forge-anything deploy: the saved deploy for '{}' uses hostname '{}', not '{}'. Pass --force to redeploy under the new hostname, or --name <other> for a separate deploy.",
                args.name, state.hostname, args.domain
            );
            return ExitCode::from(1);
        }
    }

    let tunnel_id;
    let mcp_token;
    let tunnel_token;
    if let Some(state) = existing {
        tunnel_id = state.tunnel_id;
        mcp_token = state.mcp_token;
        tunnel_token = state.tunnel_token;
        println!(
            "reusing the saved deploy '{}' (tunnel {})",
            args.name, tunnel_id
        );
    } else {
        if !cloudflared_present(&args.cloudflared) {
            eprintln!(
                "forge-anything deploy: '{}' is not on PATH. Install cloudflared first: {}",
                args.cloudflared, CF_INSTALL_URL
            );
            return ExitCode::from(1);
        }
        mcp_token = generate_token();
        match create_tunnel(&api_token, &account_id, &args.name) {
            Ok(id) => tunnel_id = id,
            Err(e) => {
                eprintln!("forge-anything deploy: cannot create the tunnel: {e}");
                return ExitCode::from(1);
            }
        }
        match create_tunnel_token(&api_token, &account_id, &tunnel_id) {
            Ok(t) => tunnel_token = t,
            Err(e) => {
                eprintln!("forge-anything deploy: cannot create the tunnel token: {e}");
                return ExitCode::from(1);
            }
        }
        match ensure_dns(&api_token, &args.domain, &tunnel_id) {
            Ok(()) => {}
            Err(e) => {
                eprintln!("forge-anything deploy: cannot set the DNS record: {e}");
                return ExitCode::from(1);
            }
        }
        let state = DeployState {
            tunnel_id: tunnel_id.clone(),
            tunnel_name: args.name.clone(),
            hostname: args.domain.clone(),
            port: args.port,
            mcp_token: mcp_token.clone(),
            tunnel_token: tunnel_token.clone(),
            created_at: now_unix(),
        };
        if let Err(e) = save_state(&state_path, &state) {
            eprintln!("forge-anything deploy: cannot save the deploy state: {e}");
            return ExitCode::from(1);
        }
    }

    let config_path = match config_path(&args.name) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("forge-anything deploy: {e}");
            return ExitCode::from(1);
        }
    };
    let config = cloudflared_config(&tunnel_id, &args.domain, &args.host, args.port);
    if let Err(e) = fs::write(&config_path, &config) {
        eprintln!(
            "forge-anything deploy: cannot write {}: {e}",
            config_path.display()
        );
        return ExitCode::from(1);
    }

    println!("MCP is live at https://{}/mcp", args.domain);
    println!(
        "bearer token (printed once, saved in {}):",
        state_path.display()
    );
    println!("{mcp_token}");
    println!("Keep the token secret: anyone with it can call the MCP.");
    println!("starting the MCP server and the tunnel (Ctrl-C stops both)...");
    run_children(args, &config_path, &mcp_token, &tunnel_token)
}

/// Print the whole plan without doing any of it: every API call as the
/// curl command it would run (token redacted), the cloudflared config,
/// and the two child commands.
fn print_dry_run(args: &DeployArgs) {
    println!("[dry-run] no tunnel, DNS record, key, or file is created.");
    println!("[dry-run] 1. create the tunnel (Cloudflare API):");
    println!(
        "  curl -sS -H \"Authorization: Bearer <redacted>\" -H \"Content-Type: application/json\" -X POST -d '{{\"name\":\"{}\"}}' {CF_API}/accounts/<account-id>/cfd_tunnel",
        args.name
    );
    println!("[dry-run] 2. create the tunnel token (Cloudflare API):");
    println!(
        "  curl -sS -H \"Authorization: Bearer <redacted>\" -X POST {CF_API}/accounts/<account-id>/cfd_tunnel/<tunnel-id>/token"
    );
    println!("[dry-run] 3. set the DNS CNAME (Cloudflare API):");
    println!(
        "  curl -sS -H \"Authorization: Bearer <redacted>\" -H \"Content-Type: application/json\" -X POST -d '{{\"type\":\"CNAME\",\"name\":\"{}\",\"content\":\"<tunnel-id>.cfargotunnel.com\",\"ttl\":1,\"proxied\":false}}' {CF_API}/zones/<zone-id>/dns_records",
        args.domain
    );
    println!(
        "[dry-run] 4. write the cloudflared config to {}",
        config_path(&args.name)
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| "<config dir>".to_string())
    );
    println!("[dry-run] 5. run the MCP server and the tunnel:");
    println!(
        "  forge-anything mcp --http --host {} --port {} --auth-token <generated>",
        args.host, args.port
    );
    println!(
        "  {} tunnel --config <config> run --token <tunnel-token>",
        args.cloudflared
    );
}

/// Run the MCP server and cloudflared side by side. When either child
/// stops, stop the other and exit with the first child's code.
fn run_children(
    args: &DeployArgs,
    config_path: &Path,
    mcp_token: &str,
    tunnel_token: &str,
) -> ExitCode {
    let exe = match env::current_exe() {
        Ok(e) => e,
        Err(e) => {
            eprintln!("forge-anything deploy: cannot find the forge-anything binary: {e}");
            return ExitCode::from(2);
        }
    };
    let mut mcp = match Command::new(&exe)
        .arg("mcp")
        .arg("--http")
        .arg("--host")
        .arg(&args.host)
        .arg("--port")
        .arg(args.port.to_string())
        .arg("--auth-token")
        .arg(mcp_token)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            eprintln!("forge-anything deploy: cannot start the MCP server: {e}");
            return ExitCode::from(2);
        }
    };
    let mut tunnel = match Command::new(&args.cloudflared)
        .arg("tunnel")
        .arg("--config")
        .arg(config_path)
        .arg("run")
        .arg("--token")
        .arg(tunnel_token)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            eprintln!("forge-anything deploy: cannot start cloudflared: {e}");
            let _ = mcp.kill();
            let _ = mcp.wait();
            return ExitCode::from(2);
        }
    };
    loop {
        match mcp.try_wait() {
            Ok(Some(status)) => {
                let _ = tunnel.kill();
                let _ = tunnel.wait();
                return ExitCode::from(status.code().unwrap_or(1) as u8);
            }
            Ok(None) => {}
            Err(e) => {
                eprintln!("forge-anything deploy: cannot watch the MCP server: {e}");
                let _ = tunnel.kill();
                let _ = tunnel.wait();
                return ExitCode::from(2);
            }
        }
        match tunnel.try_wait() {
            Ok(Some(status)) => {
                let _ = mcp.kill();
                let _ = mcp.wait();
                return ExitCode::from(status.code().unwrap_or(1) as u8);
            }
            Ok(None) => {}
            Err(e) => {
                eprintln!("forge-anything deploy: cannot watch cloudflared: {e}");
                let _ = mcp.kill();
                let _ = mcp.wait();
                return ExitCode::from(2);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}

/// The cloudflared config for one deploy: route the hostname to the
/// local MCP server, and answer 404 for anything else.
fn cloudflared_config(tunnel_id: &str, hostname: &str, host: &str, port: u16) -> String {
    format!(
        "tunnel: {tunnel_id}\n\
         \n\
         ingress:\n\
         \x20 - hostname: {hostname}\n\
         \x20   service: http://{host}:{port}\n\
         \x20 - service: http_status:404\n"
    )
}

/// Generate a bearer token: 32 random bytes, hex-encoded (64 chars).
/// Reads exactly 32 bytes from `/dev/urandom` (it never ends, so it is
/// read with a fixed buffer, never to EOF); when that is unavailable
/// (non-Unix), falls back to a hash of the time, the process id, and a
/// counter.
fn generate_token() -> String {
    use std::io::Read;
    if let Ok(mut f) = fs::File::open("/dev/urandom") {
        let mut bytes = [0u8; 32];
        if f.read_exact(&mut bytes).is_ok() {
            return hex_encode(&bytes);
        }
    }
    // Fallback: mix time, pid, and a counter through a xorshift.
    let mut seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
        ^ ((std::process::id() as u64) << 32);
    let mut out = Vec::with_capacity(32);
    for _ in 0..32 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        out.push((seed >> 32) as u8);
    }
    hex_encode(&out)
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// The deploy state: tunnel, hostname, and both tokens. Saved under the
/// user's config dir, mode 0600, never in the repo.
struct DeployState {
    tunnel_id: String,
    tunnel_name: String,
    hostname: String,
    port: u16,
    mcp_token: String,
    tunnel_token: String,
    created_at: u64,
}

fn config_dir() -> Result<PathBuf, String> {
    if let Ok(dir) = env::var("XDG_CONFIG_HOME") {
        if !dir.is_empty() {
            return Ok(PathBuf::from(dir).join("forge-anything"));
        }
    }
    let home = env::var("HOME").map_err(|_| "HOME is not set".to_string())?;
    Ok(PathBuf::from(home).join(".config").join("forge-anything"))
}

fn state_path(name: &str) -> Result<PathBuf, String> {
    Ok(config_dir()?.join(format!("deploy-{name}.json")))
}

fn config_path(name: &str) -> Result<PathBuf, String> {
    Ok(config_dir()?.join(format!("cloudflared-{name}.yml")))
}

fn save_state(path: &Path, state: &DeployState) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    let doc = json::obj(vec![
        ("tunnel_id", Json::Str(state.tunnel_id.clone())),
        ("tunnel_name", Json::Str(state.tunnel_name.clone())),
        ("hostname", Json::Str(state.hostname.clone())),
        ("port", Json::Num(state.port as f64)),
        ("mcp_token", Json::Str(state.mcp_token.clone())),
        ("tunnel_token", Json::Str(state.tunnel_token.clone())),
        ("created_at", Json::Num(state.created_at as f64)),
    ]);
    fs::write(path, doc.to_string_compact())
        .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn load_state(path: &Path) -> Result<DeployState, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let doc = json::parse(&text).map_err(|e| format!("bad state in {}: {e}", path.display()))?;
    let get = |k: &str| doc.get(k).and_then(Json::as_str).map(|s| s.to_string());
    Ok(DeployState {
        tunnel_id: get("tunnel_id").ok_or("state is missing tunnel_id")?,
        tunnel_name: get("tunnel_name").unwrap_or_default(),
        hostname: get("hostname").ok_or("state is missing hostname")?,
        port: doc
            .get("port")
            .and_then(|v| match v {
                Json::Num(n) => Some(*n as u16),
                _ => None,
            })
            .unwrap_or(DEFAULT_PORT),
        mcp_token: get("mcp_token").ok_or("state is missing mcp_token")?,
        tunnel_token: get("tunnel_token").ok_or("state is missing tunnel_token")?,
        created_at: doc
            .get("created_at")
            .and_then(|v| match v {
                Json::Num(n) => Some(*n as u64),
                _ => None,
            })
            .unwrap_or(0),
    })
}

/// `cloudflared --version` exits 0 when the binary is on PATH.
fn cloudflared_present(cloudflared: &str) -> bool {
    Command::new(cloudflared)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// One Cloudflare API call over curl. Returns the `result` of a
/// successful response, or a plain error naming what went wrong.
fn cf_api(method: &str, path: &str, api_token: &str, body: Option<&str>) -> Result<Json, String> {
    let url = format!("{CF_API}{path}");
    let mut cmd = Command::new("curl");
    cmd.arg("-sS")
        .arg("--max-time")
        .arg("30")
        .arg("-H")
        .arg(format!("Authorization: Bearer {api_token}"))
        .arg("-H")
        .arg("Content-Type: application/json")
        .arg("-X")
        .arg(method);
    if let Some(b) = body {
        cmd.arg("-d").arg(b);
    }
    cmd.arg(&url).arg("-w").arg("\n%{http_code}");
    cmd.stdin(Stdio::null());
    let out = cmd
        .output()
        .map_err(|e| format!("curl is not available: {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let (body_text, code) = split_http_code(&text);
    if code != 200 {
        return Err(format!("Cloudflare API answered HTTP {code}: {body_text}"));
    }
    let doc =
        json::parse(&body_text).map_err(|e| format!("Cloudflare API returned bad JSON: {e}"))?;
    if doc.get("success").and_then(Json::as_bool) != Some(true) {
        let errors = doc
            .get("errors")
            .map(|e| e.to_string_compact())
            .unwrap_or_else(|| "unknown error".to_string());
        return Err(format!("Cloudflare API error: {errors}"));
    }
    doc.get("result")
        .cloned()
        .ok_or_else(|| "Cloudflare API answered without a result".to_string())
}

/// Split curl's `-w "\n%{http_code}"` suffix off a response: (body, code).
fn split_http_code(out: &str) -> (String, i32) {
    match out.rfind('\n') {
        Some(i) => {
            let code = out[i + 1..].trim().parse().unwrap_or(-1);
            (out[..i].to_string(), code)
        }
        None => (out.to_string(), -1),
    }
}

/// Create a tunnel for the account. Returns the tunnel ID.
fn create_tunnel(api_token: &str, account_id: &str, name: &str) -> Result<String, String> {
    let body = json::obj(vec![
        ("name", Json::Str(name.to_string())),
        ("config_src", Json::Str("local".to_string())),
    ])
    .to_string_compact();
    let result = cf_api(
        "POST",
        &format!("/accounts/{account_id}/cfd_tunnel"),
        api_token,
        Some(&body),
    )?;
    result
        .get("id")
        .and_then(Json::as_str)
        .map(|s| s.to_string())
        .ok_or_else(|| "Cloudflare did not return a tunnel id".to_string())
}

/// Create a token cloudflared uses to run the tunnel. Returns the token.
fn create_tunnel_token(
    api_token: &str,
    account_id: &str,
    tunnel_id: &str,
) -> Result<String, String> {
    let result = cf_api(
        "POST",
        &format!("/accounts/{account_id}/cfd_tunnel/{tunnel_id}/token"),
        api_token,
        None,
    )?;
    match result {
        Json::Str(t) => Ok(t),
        _ => Err("Cloudflare did not return a tunnel token".to_string()),
    }
}

/// The zone names that could hold the hostname, longest first:
/// `mcp.example.com` tries `mcp.example.com` itself, then
/// `example.com` (a zone needs at least two labels, so a lone TLD is
/// never tried).
fn zone_candidates(hostname: &str) -> Vec<String> {
    let labels: Vec<&str> = hostname.split('.').collect();
    let mut out = Vec::new();
    for start in 0..labels.len() {
        if labels.len() - start >= 2 {
            out.push(labels[start..].join("."));
        }
    }
    out
}

/// Find the zone holding the hostname, then make sure its CNAME points
/// at the tunnel. An existing record with the same content is reused;
/// one pointing elsewhere is refused, never overwritten silently.
fn ensure_dns(api_token: &str, hostname: &str, tunnel_id: &str) -> Result<(), String> {
    let target = format!("{tunnel_id}.cfargotunnel.com");
    let mut zone_id: Option<String> = None;
    for candidate in zone_candidates(hostname) {
        let result = cf_api("GET", &format!("/zones?name={candidate}"), api_token, None)?;
        if let Json::Arr(zones) = result {
            if let Some(zone) = zones.first() {
                zone_id = zone.get("id").and_then(Json::as_str).map(|s| s.to_string());
                if zone_id.is_some() {
                    break;
                }
            }
        }
    }
    let Some(zone_id) = zone_id else {
        return Err(format!(
            "no Cloudflare zone holds '{hostname}': the API token needs Zone: DNS: Edit on that zone, or the hostname is wrong"
        ));
    };
    let existing = cf_api(
        "GET",
        &format!("/zones/{zone_id}/dns_records?type=CNAME&name={hostname}"),
        api_token,
        None,
    )?;
    if let Json::Arr(records) = &existing {
        for record in records {
            let content = record.get("content").and_then(Json::as_str).unwrap_or("");
            if content == target {
                return Ok(());
            }
        }
        if let Some(first) = records.first() {
            let content = first.get("content").and_then(Json::as_str).unwrap_or("");
            return Err(format!(
                "the DNS CNAME for '{hostname}' already exists and points at '{content}', not the tunnel. Delete or change it in the Cloudflare dashboard first."
            ));
        }
    }
    let body = json::obj(vec![
        ("type", Json::Str("CNAME".to_string())),
        ("name", Json::Str(hostname.to_string())),
        ("content", Json::Str(target)),
        ("ttl", Json::Num(1.0)),
        ("proxied", Json::Bool(false)),
    ])
    .to_string_compact();
    cf_api(
        "POST",
        &format!("/zones/{zone_id}/dns_records"),
        api_token,
        Some(&body),
    )?;
    Ok(())
}

const DEPLOY_HELP: &str = "forge-anything deploy: put the MCP server on the internet.\n\
     \n\
     Usage: forge-anything deploy --domain <host> [OPTIONS]\n\
     \n\
     Options:\n\
       --domain <host>   Hostname for the MCP, e.g. mcp.example.com\n\
                         (required; the domain must be on the user's\n\
                         Cloudflare account)\n\
       --name <name>     Tunnel and deploy name (default forge-anything-mcp)\n\
       --port <n>        Local MCP port (default 8931)\n\
       --host <addr>     Local MCP listen address (default 127.0.0.1)\n\
       --api-token <t>   Cloudflare API token (or CLOUDFLARE_API_TOKEN)\n\
       --account-id <id> Cloudflare account ID (or CLOUDFLARE_ACCOUNT_ID)\n\
       --cloudflared <p> cloudflared binary (default cloudflared)\n\
       --force           Recreate the tunnel and the bearer token even\n\
                         when a saved deploy exists\n\
       --dry-run         Print every step without doing any of it\n\
       --help            Show this help\n\
     \n\
     The command creates a Cloudflare Tunnel for the user's own account,\n\
     sets the hostname's DNS CNAME to the tunnel, generates a bearer\n\
     token for the MCP, saves everything to\n\
     ~/.config/forge-anything/deploy-<name>.json (mode 0600), then runs\n\
     `forge-anything mcp --http` and `cloudflared tunnel run` side by\n\
     side until one of them stops. The API token needs Account:\n\
     Cloudflare Tunnel: Edit and Zone: DNS: Edit. The MCP is served at\n\
     https://<host>/mcp; clients pass the bearer token as\n\
     Authorization: Bearer <token>. See docs/DEPLOY.md.\n";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_is_64_hex_chars_and_unique() {
        let a = generate_token();
        let b = generate_token();
        assert_eq!(a.len(), 64, "{a}");
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()), "{a}");
        assert_ne!(a, b);
    }

    #[test]
    fn hex_encoding_is_lowercase_and_padded() {
        assert_eq!(hex_encode(&[0, 15, 255]), "000fff");
    }

    #[test]
    fn state_round_trips_through_json() {
        let dir = std::env::temp_dir().join(format!("forge-deploy-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("make temp dir");
        let path = dir.join("deploy-test.json");
        let state = DeployState {
            tunnel_id: "tunnel-1".to_string(),
            tunnel_name: "test".to_string(),
            hostname: "mcp.example.com".to_string(),
            port: 8931,
            mcp_token: "mcp-secret".to_string(),
            tunnel_token: "tunnel-secret".to_string(),
            created_at: 1_700_000_000,
        };
        save_state(&path, &state).expect("save state");
        let back = load_state(&path).expect("load state");
        assert_eq!(back.tunnel_id, "tunnel-1");
        assert_eq!(back.hostname, "mcp.example.com");
        assert_eq!(back.port, 8931);
        assert_eq!(back.mcp_token, "mcp-secret");
        assert_eq!(back.tunnel_token, "tunnel-secret");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn zone_candidates_walk_up_the_hostname() {
        assert_eq!(
            zone_candidates("mcp.example.com"),
            vec!["mcp.example.com".to_string(), "example.com".to_string()]
        );
        assert_eq!(
            zone_candidates("a.b.example.com"),
            vec![
                "a.b.example.com".to_string(),
                "b.example.com".to_string(),
                "example.com".to_string()
            ]
        );
        assert_eq!(
            zone_candidates("example.com"),
            vec!["example.com".to_string()]
        );
        assert_eq!(zone_candidates("localhost"), Vec::<String>::new());
    }

    #[test]
    fn name_sanitizing_keeps_letters_digits_and_dashes() {
        assert_eq!(sanitize_name("My Tunnel_1").unwrap(), "my-tunnel-1");
        assert_eq!(
            sanitize_name("forge-anything-mcp").unwrap(),
            "forge-anything-mcp"
        );
        assert!(sanitize_name("!!!").is_err());
    }

    #[test]
    fn cloudflared_config_routes_the_hostname_to_the_local_mcp() {
        let config = cloudflared_config("tunnel-abc", "mcp.example.com", "127.0.0.1", 8931);
        assert!(config.contains("tunnel: tunnel-abc"), "{config}");
        assert!(config.contains("hostname: mcp.example.com"), "{config}");
        assert!(
            config.contains("service: http://127.0.0.1:8931"),
            "{config}"
        );
        assert!(config.contains("http_status:404"), "{config}");
    }

    #[test]
    fn split_http_code_reads_the_trailing_code() {
        let (body, code) = split_http_code("{\"ok\":true}\n200");
        assert_eq!(body, "{\"ok\":true}");
        assert_eq!(code, 200);
    }

    #[test]
    fn args_require_a_domain() {
        let err = parse_args(&[]).expect_err("no domain must fail");
        assert!(err.contains("--domain"), "{err}");
        let err = parse_args(&[
            "--domain".to_string(),
            "https://mcp.example.com".to_string(),
        ])
        .expect_err("a URL must fail");
        assert!(err.contains("hostname"), "{err}");
        let ok = parse_args(&["--domain".to_string(), "mcp.example.com".to_string()])
            .expect("a plain hostname parses");
        assert_eq!(ok.domain, "mcp.example.com");
        assert_eq!(ok.port, DEFAULT_PORT);
    }
}
