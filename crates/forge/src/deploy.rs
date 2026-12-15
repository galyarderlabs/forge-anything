//! `forge-anything deploy`: put the MCP server on the internet.
//!
//! One command, for any user, with their own Cloudflare account —
//! nothing here is tied to the maintainer or any one account, domain,
//! or token. The operator only gives the domain:
//!
//! ```text
//! forge-anything deploy --domain mcp.example.com
//! ```
//!
//! The command does the rest, in order:
//!
//! 1. Cloudflare login, once: `cloudflared tunnel login` opens the
//!    browser and stores the certificate in `~/.cloudflared/cert.pem`.
//!    No API token is typed or exported anywhere: Cloudflare auth is
//!    the browser login, only.
//! 2. Finds the named tunnel, or creates it (`cloudflared tunnel
//!    create`, reusing the saved one by name).
//! 3. Points the hostname at the tunnel (`cloudflared tunnel route
//!    dns`: automatic DNS CNAME). A stale login is refreshed once,
//!    the way `notchfolk-mcp-tunnel setup` does it.
//! 4. Generates a bearer token for the MCP server (or reuses the one
//!    in the state file).
//! 5. Writes the state (tunnel, hostname, tokens) to
//!    `~/.config/forge-anything/deploy-<name>.json` (mode 0600), the
//!    cloudflared config, and a 0600 env file with the tokens.
//! 6. Installs and starts two services for this OS (systemd user
//!    services on Linux, LaunchAgents on macOS, scheduled tasks on
//!    Windows): the MCP server and the tunnel, so the MCP keeps
//!    running after the terminal closes and across reboots. It also
//!    installs the tunnel watchdog (a timer/agent/repeating task
//!    running `forge-anything tunnel-heal` every two minutes), which
//!    revives a tunnel whose process stayed alive with a dead
//!    connection. `--no-service` runs both in the foreground
//!    instead, with no watchdog.
//! 7. Verifies the public URL answers, retrying briefly for DNS.
//!
//! `--dry-run` prints every step (the cloudflared commands, the
//! cloudflared config, the two unit files) without touching
//! Cloudflare or writing anything. The bearer token is printed once,
//! at the end of a real deploy, and lives in the state file: anyone
//! with it can call the MCP, which can read and write files and run
//! shell commands, so keep it secret.

use crate::http::DEFAULT_PORT;
use crate::json::{self, Json};
use crate::service::{self, ServiceSpec};
use crate::token::{config_dir, generate_token};
use std::env;
use std::fs;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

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

/// `forge-anything mcp-key`: manage the bearer token for a deployed
/// MCP server, without redeploying. The token is the credential that
/// guards the MCP endpoint, and it lives in two files that must agree:
/// the deploy state (`deploy-<name>.json`, `mcp_token`) and the env
/// file the services read (`deploy-<name>.env`, `FORGE_MCP_TOKEN`).
/// Every subcommand updates both, so the operator never has to find
/// either path by hand.
///
/// - `show` prints the current token, so it can be pasted into a
///   client. It prints the raw token on purpose: that is the command.
/// - `create` generates a token for a deploy that has none (after a
///   `delete`). It refuses when a token already exists; use `rotate`.
/// - `rotate` generates a new token, stores it, and restarts the
///   services so the new token is live at once. Clients on the old
///   token stop working. This is the recovery when a token leaked.
/// - `delete` removes the token from both files and stops the
///   services, so the old token stops working and the server cannot
///   silently pick up a different token. Bring the endpoint back with
///   `mcp-key create` and `forge-anything start`.
///
/// Exit 0 when the command did what it says; exit 1 when there is no
/// deploy by that name, no token to show or delete, a token already
/// exists for `create`, or the services could not be restarted after
/// a `rotate`.
pub(crate) fn run_key(args: &[String]) -> Result<ExitCode, (u8, String)> {
    let mut action: Option<String> = None;
    let mut name = "forge-anything-mcp".to_string();
    let mut help = false;
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "--help" | "-h" => help = true,
            "--name" => {
                i += 1;
                name = args
                    .get(i)
                    .cloned()
                    .ok_or_else(|| (1, "mcp-key: --name needs a value (see --help)".to_string()))?;
            }
            _ if arg.starts_with("--name=") => {
                name = arg.trim_start_matches("--name=").to_string();
            }
            _ if arg.starts_with('-') => {
                return Err((1, format!("mcp-key: unknown option '{arg}' (see --help)")));
            }
            _ if action.is_none() => action = Some(arg.clone()),
            _ => {
                return Err((
                    1,
                    format!("mcp-key: unexpected argument '{arg}' (see --help)"),
                ));
            }
        }
        i += 1;
    }
    if help || action.is_none() {
        print!("{MCP_KEY_HELP}");
        return Ok(ExitCode::from(0));
    }
    let action = action.expect("an action was given");
    let state_path = state_path(&name).map_err(|e| (1, format!("mcp-key: {e}")))?;
    let mut state = match load_deploy_state(&name).map_err(|e| (1, format!("mcp-key: {e}")))? {
        Some(state) => state,
        None => {
            return Err((
                1,
                format!("mcp-key: no deploy named '{name}' (deploy it first)"),
            ));
        }
    };
    match action.as_str() {
        "show" => {
            if state.mcp_token.is_empty() {
                return Err((
                    1,
                    format!(
                        "mcp-key: deploy '{name}' has no token (create one with: forge-anything mcp-key create --name {name})"
                    ),
                ));
            }
            println!("{}", state.mcp_token);
            Ok(ExitCode::from(0))
        }
        "create" => {
            if !state.mcp_token.is_empty() {
                return Err((
                    1,
                    format!(
                        "mcp-key: deploy '{name}' already has a token (rotate it with: forge-anything mcp-key rotate --name {name})"
                    ),
                ));
            }
            let token = generate_token();
            store_token(&name, &mut state, &state_path, &token)
                .map_err(|e| (1, format!("mcp-key: {e}")))?;
            println!("{token}");
            println!(
                "mcp-key: token created for deploy '{name}'. Start the endpoint with: forge-anything start --name {name}"
            );
            Ok(ExitCode::from(0))
        }
        "rotate" => {
            if state.mcp_token.is_empty() {
                return Err((
                    1,
                    format!(
                        "mcp-key: deploy '{name}' has no token to rotate (create one with: forge-anything mcp-key create --name {name})"
                    ),
                ));
            }
            let token = generate_token();
            store_token(&name, &mut state, &state_path, &token)
                .map_err(|e| (1, format!("mcp-key: {e}")))?;
            // The new token is saved; it only guards the endpoint
            // once the running server restarts and reads it.
            match restart_services(&name) {
                Ok(true) => {
                    println!("{token}");
                    println!(
                        "mcp-key: token rotated for deploy '{name}'; the services were restarted, so the new token is live and the old one no longer works."
                    );
                    Ok(ExitCode::from(0))
                }
                Ok(false) => {
                    println!("{token}");
                    println!(
                        "mcp-key: token rotated for deploy '{name}', but no services are installed here; the new token takes effect the next time the server starts."
                    );
                    Ok(ExitCode::from(0))
                }
                Err(e) => Err((
                    1,
                    format!(
                        "mcp-key: token saved, but the services could not be restarted ({e}); the old token is still live in the running server until it restarts. New token: {token}"
                    ),
                )),
            }
        }
        "delete" => {
            if state.mcp_token.is_empty() {
                return Err((
                    1,
                    format!("mcp-key: deploy '{name}' has no token to delete"),
                ));
            }
            store_token(&name, &mut state, &state_path, "")
                .map_err(|e| (1, format!("mcp-key: {e}")))?;
            // The old token stays valid in the running server's
            // memory until the services stop, so stop them: a deleted
            // key must actually stop working.
            match stop_services(&name) {
                Ok(true) => println!(
                    "mcp-key: token deleted for deploy '{name}' and the services were stopped."
                ),
                Ok(false) => println!(
                    "mcp-key: token deleted for deploy '{name}'; no services were running as a service here."
                ),
                Err(e) => {
                    return Err((
                        1,
                        format!(
                            "mcp-key: token deleted, but the services could not be stopped ({e}); the old token is still live in the running server until it stops."
                        ),
                    ));
                }
            }
            println!(
                "bring the endpoint back with: forge-anything mcp-key create --name {name} && forge-anything start --name {name}"
            );
            Ok(ExitCode::from(0))
        }
        _ => Err((
            1,
            format!("mcp-key: unknown action '{action}' (see --help)"),
        )),
    }
}

/// Write a file atomically: contents go to a sibling temp file, then
/// the temp file is renamed over the destination. A failed write
/// leaves the old file intact instead of a partial one, so a caller
/// that writes two files can report exactly which one changed.
fn write_atomic(path: &Path, contents: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = path.with_file_name(format!("{file_name}.tmp-{}", std::process::id()));
    fs::write(&tmp, contents).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("cannot write {}: {e}", path.display())
    })?;
    Ok(())
}

/// Write a token into the deploy state and the env file the services
/// read, so the two never disagree about which token guards the
/// endpoint. An empty token removes it from both.
///
/// The env file goes first, because it is the file the running server
/// reads. Both writes are atomic, so a failed write leaves the old
/// file intact. If the state write then fails, the error says plainly
/// that the env file already holds the new token while the state file
/// still holds the old one, instead of letting the save error hide
/// the mismatch; the command can be re-run to reconcile the files.
/// The verification re-reads both files and confirms they hold the
/// token just written; a partial write is an error, not a silent
/// mismatch.
fn store_token(
    name: &str,
    state: &mut DeployState,
    state_path: &Path,
    token: &str,
) -> Result<(), String> {
    let env = env_path(name)?;
    store_token_at(state_path, &env, state, token)
}

fn store_token_at(
    state_path: &Path,
    env_path: &Path,
    state: &mut DeployState,
    token: &str,
) -> Result<(), String> {
    write_env_file(env_path, token, state.tunnel_token.as_deref())?;
    state.mcp_token = token.to_string();
    if let Err(e) = save_state(state_path, state) {
        return Err(format!(
            "could not save the deploy state ({e}); the env file already holds the new token while the state file still holds the old one — run the command again to reconcile them"
        ));
    }
    verify_token_files(state_path, env_path, token)
}

/// Re-read the deploy state and the env file and confirm both hold
/// the token just written (or, for an empty token, that the state is
/// empty and the env file carries no token line).
fn verify_token_files(state_path: &Path, env_path: &Path, token: &str) -> Result<(), String> {
    let saved = load_state(state_path)?;
    if saved.mcp_token != token {
        return Err("the token was written to one file but not the other (state file disagrees with the env file); run the command again to reconcile them"
            .to_string());
    }
    let env_token = read_env_token(env_path)?;
    let expected = if token.is_empty() { None } else { Some(token) };
    if env_token.as_deref() != expected {
        return Err("the token was written to one file but not the other (env file disagrees with the state file); run the command again to reconcile them"
            .to_string());
    }
    Ok(())
}

/// The `FORGE_MCP_TOKEN` value in an env file, or None when the file
/// has no token line (a deleted key).
fn read_env_token(path: &Path) -> Result<Option<String>, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("FORGE_MCP_TOKEN=") {
            let value = value.trim().to_string();
            return Ok(if value.is_empty() { None } else { Some(value) });
        }
    }
    Ok(None)
}

/// Restart the deployed services when they are installed here.
/// Returns Ok(true) when they were restarted, Ok(false) when there is
/// no service backend or nothing installed to restart.
fn restart_services(name: &str) -> Result<bool, String> {
    let Some(backend) = service::detect() else {
        return Ok(false);
    };
    if !service::installed(backend, name) {
        return Ok(false);
    }
    service::restart(backend, name)?;
    Ok(true)
}

/// Stop the deployed services when they are installed here. Returns
/// Ok(true) when they were stopped, Ok(false) when there is no service
/// backend or nothing installed to stop.
fn stop_services(name: &str) -> Result<bool, String> {
    let Some(backend) = service::detect() else {
        return Ok(false);
    };
    if !service::installed(backend, name) {
        return Ok(false);
    }
    service::stop(backend, name)?;
    Ok(true)
}

const MCP_KEY_HELP: &str = "forge-anything mcp-key: show, create, rotate, or delete the bearer token for a deployed MCP server.\\n\\
\\n\\
Usage:\\n\\
\\x20 forge-anything mcp-key <show|create|rotate|delete> [--name <name>]\\n\\
\\n\\
\\x20 show    Print the current token, so it can be pasted into a client\\n\\
\\x20 create  Generate a token for a deploy that has none (after a delete)\\n\\
\\x20 rotate  Generate a new token and restart the services, so the new\\n\\
\\x20         token is live at once and the old one stops working\\n\\
\\x20 delete  Remove the token and stop the services, so the old token\\n\\
\\x20         stops working\\n\\
\\n\\
\\x20 --name <name>  The deploy to manage (default: forge-anything-mcp)\\n\\
\\n\\
The token guards the MCP endpoint. `rotate` is the recovery when a\\n\\
token leaked: it saves the new token and restarts the services, so\\n\\
clients on the old token stop working at once. `deploy --force` does\\n\\
the same rotation as part of a full redeploy; `mcp-key` does it\\n\\
without touching the tunnel, the DNS, or the unit files.\\n";

#[derive(Debug, PartialEq, Clone, Copy)]
enum ServiceMode {
    /// Install the services for this OS when possible, else run in
    /// the foreground.
    Auto,
    /// Install the services (fail when the install itself fails).
    Service,
    /// Run the MCP server and the tunnel in the foreground.
    Foreground,
}

#[derive(Debug)]
struct DeployArgs {
    help: bool,
    domain: String,
    name: String,
    port: u16,
    host: String,
    cloudflared: String,
    force: bool,
    dry_run: bool,
    service: ServiceMode,
}

fn parse_args(args: &[String]) -> Result<DeployArgs, String> {
    let mut parsed = DeployArgs {
        help: false,
        domain: String::new(),
        name: "forge-anything-mcp".to_string(),
        port: DEFAULT_PORT,
        host: "127.0.0.1".to_string(),
        cloudflared: "cloudflared".to_string(),
        force: false,
        dry_run: false,
        service: ServiceMode::Auto,
    };
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "--help" | "-h" => parsed.help = true,
            "--force" | "-f" => parsed.force = true,
            "--dry-run" => parsed.dry_run = true,
            "--service" => parsed.service = ServiceMode::Service,
            "--no-service" => parsed.service = ServiceMode::Foreground,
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
pub(crate) fn sanitize_name(name: &str) -> Result<String, String> {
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
    let tunnel_token: Option<String>;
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
        // Cloudflare auth is the browser login, only: no API token
        // path exists, so a token sitting in the shell can never
        // silently take over the login flow.
        if let Err(e) = ensure_cloudflared_login(&args.cloudflared) {
            eprintln!("forge-anything deploy: {e}");
            return ExitCode::from(1);
        }
        match find_or_create_tunnel_cli(&args.cloudflared, &args.name) {
            Ok(id) => tunnel_id = id,
            Err(e) => {
                eprintln!("forge-anything deploy: cannot create the tunnel: {e}");
                return ExitCode::from(1);
            }
        }
        match route_dns_cli(&args.cloudflared, &tunnel_id, &args.domain) {
            Ok(()) => {}
            Err(e) => {
                eprintln!("forge-anything deploy: cannot set the DNS record: {e}");
                return ExitCode::from(1);
            }
        }
        tunnel_token = None;
        let creds_file = match cloudflared_credentials_path(&tunnel_id) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("forge-anything deploy: {e}");
                return ExitCode::from(1);
            }
        };
        if !creds_file.exists() {
            eprintln!(
                "forge-anything deploy: the tunnel credentials file {} is missing; recreate the tunnel with:\n  {} tunnel delete {} && forge-anything deploy --domain {}",
                creds_file.display(),
                args.cloudflared,
                args.name,
                args.domain
            );
            return ExitCode::from(1);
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
    let creds_file = match &tunnel_token {
        Some(_) => None,
        None => match cloudflared_credentials_path(&tunnel_id) {
            Ok(p) => Some(p),
            Err(e) => {
                eprintln!("forge-anything deploy: {e}");
                return ExitCode::from(1);
            }
        },
    };
    let config = cloudflared_config(
        &tunnel_id,
        &args.domain,
        &args.host,
        args.port,
        creds_file.as_deref(),
    );
    if let Err(e) = fs::write(&config_path, &config) {
        eprintln!(
            "forge-anything deploy: cannot write {}: {e}",
            config_path.display()
        );
        return ExitCode::from(1);
    }
    let env_path = match env_path(&args.name) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("forge-anything deploy: {e}");
            return ExitCode::from(1);
        }
    };
    // The env file holds only the bearer token (and, for a deploy made
    // before the API path was removed, its tunnel token). Image/video
    // keys are never written here: the deployed server reads them from
    // the saved config (`forge-anything config set`), exactly like a
    // local run, so there is nothing to pass at deploy time.
    if let Err(e) = write_env_file(&env_path, &mcp_token, tunnel_token.as_deref()) {
        eprintln!("forge-anything deploy: {e}");
        return ExitCode::from(1);
    }

    match args.service {
        ServiceMode::Foreground => {
            println!("starting the MCP server and the tunnel (Ctrl-C stops both)...");
            let children =
                match spawn_children(args, &config_path, &mcp_token, tunnel_token.as_deref()) {
                    Ok(c) => c,
                    Err(e) => {
                        eprintln!("forge-anything deploy: {e}");
                        return ExitCode::from(2);
                    }
                };
            print_live_message(&args.domain, &state_path, &mcp_token);
            verify_public(&args.domain);
            watch_children(children)
        }
        mode => {
            let spec = match service_spec(
                args,
                &config_path,
                &env_path,
                &mcp_token,
                tunnel_token.as_deref(),
            ) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("forge-anything deploy: {e}");
                    return ExitCode::from(1);
                }
            };
            // A re-deploy rewrites the unit files and the binary on
            // disk, but `enable --now` only starts services that are
            // not running yet: an already running service keeps the
            // old binary until it is restarted. Remember whether the
            // services were already there, so they are restarted
            // below and the deployed server runs what was just
            // installed.
            let backend = service::detect();
            let already_installed = backend.is_some_and(|b| service::installed(b, &args.name));
            let installed = match backend {
                Some(b) => service::install(b, &spec),
                None => Ok(false),
            };
            match installed {
                Ok(true) => {
                    let backend = backend.expect("a backend installed the services");
                    if already_installed {
                        println!(
                            "services were already installed, so they are restarted to pick up the new binary."
                        );
                        if let Err(e) = service::restart(backend, &args.name) {
                            eprintln!("forge-anything deploy: could not restart the services: {e}");
                            return ExitCode::from(1);
                        }
                    }
                    print_live_message(&args.domain, &state_path, &mcp_token);
                    let (mcp, tunnel) = service::service_names(backend, &args.name);
                    println!(
                        "installed as {}: {}, {}, and the {} watchdog (manage them with: forge-anything start|stop|restart|status --name {}).",
                        service::describe(backend),
                        mcp,
                        tunnel,
                        service::watchdog_name(backend, &args.name),
                        args.name
                    );
                    verify_public(&args.domain);
                    ExitCode::from(0)
                }
                Ok(false) => {
                    match service::detect() {
                        Some(backend) => println!(
                            "the {} backend is not available here; running in the foreground instead (pass --no-service to always do this).",
                            service::describe(backend)
                        ),
                        None => println!(
                            "no service backend is available on this machine (no systemd, launchd, or Task Scheduler); running in the foreground instead (pass --no-service to always do this)."
                        ),
                    }
                    println!("starting the MCP server and the tunnel (Ctrl-C stops both)...");
                    let children = match spawn_children(
                        args,
                        &config_path,
                        &mcp_token,
                        tunnel_token.as_deref(),
                    ) {
                        Ok(c) => c,
                        Err(e) => {
                            eprintln!("forge-anything deploy: {e}");
                            return ExitCode::from(2);
                        }
                    };
                    print_live_message(&args.domain, &state_path, &mcp_token);
                    verify_public(&args.domain);
                    watch_children(children)
                }
                Err(e) => {
                    if mode == ServiceMode::Service {
                        eprintln!("forge-anything deploy: cannot install the services: {e}");
                        ExitCode::from(1)
                    } else {
                        println!(
                            "could not install the services ({e}); running in the foreground instead."
                        );
                        println!("starting the MCP server and the tunnel (Ctrl-C stops both)...");
                        let children = match spawn_children(
                            args,
                            &config_path,
                            &mcp_token,
                            tunnel_token.as_deref(),
                        ) {
                            Ok(c) => c,
                            Err(e) => {
                                eprintln!("forge-anything deploy: {e}");
                                return ExitCode::from(2);
                            }
                        };
                        print_live_message(&args.domain, &state_path, &mcp_token);
                        verify_public(&args.domain);
                        watch_children(children)
                    }
                }
            }
        }
    }
}

/// The success message: the public URL plus the bearer token. It is
/// printed only once the server is actually running, after the
/// services installed (and restarted, on a re-deploy) or the
/// foreground children spawned. Printing it earlier would call the
/// MCP live and then fail with an error, which is what the token
/// holder would remember.
fn print_live_message(domain: &str, state_path: &Path, mcp_token: &str) {
    println!("MCP is live at https://{domain}/mcp");
    println!(
        "bearer token (printed once, saved in {}):",
        state_path.display()
    );
    println!("{mcp_token}");
    println!("Keep the token secret: anyone with it can call the MCP.");
    println!(
        "Browser clients (Gemini web, Claude web, ChatGPT) connect with OAuth at the same URL;"
    );
    println!("the authorize screen asks for this token as the secret.");
}

/// Print the whole plan without doing any of it. The plan is always
/// the `cloudflared` login (browser once, no API token): there is no
/// API path to switch to.
fn print_dry_run(args: &DeployArgs) {
    println!("[dry-run] no tunnel, DNS record, key, or file is created.");
    println!("[dry-run] 1. Cloudflare login (browser opens once, only if not logged in yet):");
    println!("  {} tunnel login", args.cloudflared);
    println!("[dry-run] 2. find the named tunnel, or create it:");
    println!("  {} tunnel list -o json", args.cloudflared);
    println!("  {} tunnel create {}", args.cloudflared, args.name);
    println!("[dry-run] 3. point the hostname at the tunnel (automatic DNS):");
    println!(
        "  {} tunnel route dns <tunnel-id> {}",
        args.cloudflared, args.domain
    );
    println!(
        "[dry-run] 4. write the cloudflared config to {}",
        config_path(&args.name)
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| "<config dir>".to_string())
    );
    println!(
        "[dry-run] 5. install and start the services for this OS (or run in the foreground with --no-service):"
    );
    match service::detect() {
        Some(backend) => match service::dry_run_lines(backend, &args.name) {
            Ok(lines) => {
                for line in lines {
                    println!("  {line}");
                }
            }
            Err(e) => println!("  (cannot show the service plan: {e})"),
        },
        None => println!(
            "  no service backend on this machine; the server and tunnel run in the foreground."
        ),
    }
    println!("[dry-run] 6. verify https://{}/mcp answers", args.domain);
    println!(
        "[dry-run] the MCP server runs as: forge-anything mcp --http --host {} --port {} --public-url https://{}",
        args.host, args.port, args.domain
    );
    // Image/video generation on the deployed server comes from the
    // saved config, exactly like a local run — nothing is passed at
    // deploy time. The service reads the same config file, so a key
    // saved with `forge-anything config set` is already there. (A
    // variable set only in the deploy shell does not reach the
    // service, so it is not counted here.)
    let config = crate::config::load();
    let found: Vec<&str> = ["FORGE_IMAGE_API_KEY", "FORGE_VIDEO_API_KEY"]
        .into_iter()
        .filter(|name| {
            config
                .get(*name)
                .map(|v| !v.trim().is_empty())
                .unwrap_or(false)
        })
        .collect();
    if found.is_empty() {
        println!(
            "[dry-run] no image/video keys in the saved config; the deployed server's image-generate/video-generate will report not configured until a key is set (save it once with forge-anything config set image-api-key <key>)."
        );
    } else {
        println!(
            "[dry-run] image/video keys found ({}) in the saved config, so the deployed server can use image-generate/video-generate.",
            found.join(", ")
        );
    }
}

/// Start the MCP server and cloudflared side by side, returning both
/// children so the caller can verify the public URL before watching
/// them.
fn spawn_children(
    args: &DeployArgs,
    config_path: &Path,
    mcp_token: &str,
    tunnel_token: Option<&str>,
) -> Result<(Child, Child), String> {
    let exe =
        env::current_exe().map_err(|e| format!("cannot find the forge-anything binary: {e}"))?;
    let mcp = Command::new(&exe)
        .arg("mcp")
        .arg("--http")
        .arg("--host")
        .arg(&args.host)
        .arg("--port")
        .arg(args.port.to_string())
        .arg("--auth-token")
        .arg(mcp_token)
        .arg("--public-url")
        .arg(format!("https://{}", args.domain))
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| format!("cannot start the MCP server: {e}"))?;
    let mut tunnel_cmd = Command::new(&args.cloudflared);
    tunnel_cmd
        .arg("tunnel")
        .arg("--config")
        .arg(config_path)
        .arg("run")
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
    if let Some(t) = tunnel_token {
        tunnel_cmd.arg("--token").arg(t);
    }
    let tunnel = tunnel_cmd
        .spawn()
        .map_err(|e| format!("cannot start cloudflared: {e}"))?;
    Ok((mcp, tunnel))
}

/// Watch two children; when either stops, stop the other and exit
/// with the first child's code.
fn watch_children((mut mcp, mut tunnel): (Child, Child)) -> ExitCode {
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
/// local MCP server, and answer 404 for anything else. The login path
/// adds the tunnel's credentials file, so `cloudflared tunnel run`
/// needs no token argument. A deploy made before the API path was
/// removed has no credentials file and runs the tunnel with its saved
/// token instead.
fn cloudflared_config(
    tunnel_id: &str,
    hostname: &str,
    host: &str,
    port: u16,
    credentials_file: Option<&Path>,
) -> String {
    let mut out = format!("tunnel: {tunnel_id}\n");
    if let Some(f) = credentials_file {
        out.push_str(&format!("credentials-file: {}\n", f.display()));
    }
    out.push_str(&format!(
        "\n\
         ingress:\n\
         \x20 - hostname: {hostname}\n\
         \x20   service: http://{host}:{port}\n\
         \x20 - service: http_status:404\n"
    ));
    out
}

/// The `cloudflared` login certificate: present means the machine is
/// already logged in to Cloudflare.
fn cloudflared_cert_path() -> Result<PathBuf, String> {
    Ok(service::home_dir()?.join(".cloudflared").join("cert.pem"))
}

/// The credentials file `cloudflared tunnel create` writes for one
/// tunnel.
fn cloudflared_credentials_path(tunnel_id: &str) -> Result<PathBuf, String> {
    Ok(service::home_dir()?
        .join(".cloudflared")
        .join(format!("{tunnel_id}.json")))
}

/// Run a `cloudflared` command and capture its output as text.
fn run_cloudflared(cloudflared: &str, args: &[&str]) -> Result<(String, String, bool), String> {
    let out = Command::new(cloudflared)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cannot run '{cloudflared}': {e}"))?;
    Ok((
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        out.status.success(),
    ))
}

/// Make sure the machine is logged in to Cloudflare. A missing
/// certificate opens the browser once (`cloudflared tunnel login`);
/// that needs a terminal, so a non-interactive run says so instead of
/// hanging.
fn ensure_cloudflared_login(cloudflared: &str) -> Result<(), String> {
    let cert = cloudflared_cert_path()?;
    if cert.exists() {
        return Ok(());
    }
    if !std::io::stdin().is_terminal() {
        return Err(format!(
            "not logged in to Cloudflare (no {}). Run `{} tunnel login` once in a terminal first.",
            cert.display(),
            cloudflared
        ));
    }
    println!("Cloudflare login (opens your browser once)...");
    let status = Command::new(cloudflared)
        .arg("tunnel")
        .arg("login")
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .map_err(|e| format!("cannot run '{cloudflared} tunnel login': {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("Cloudflare login failed".to_string())
    }
}

/// The tunnel id for a name in `cloudflared tunnel list -o json`
/// output: a JSON array of objects with `name` and `id`.
fn parse_tunnel_list(output: &str, name: &str) -> Option<String> {
    let doc = json::parse(output).ok()?;
    let Json::Arr(tunnels) = doc else {
        return None;
    };
    for tunnel in &tunnels {
        let t_name = tunnel.get("name").and_then(Json::as_str).unwrap_or("");
        if t_name == name {
            return tunnel
                .get("id")
                .and_then(Json::as_str)
                .map(|s| s.to_string());
        }
    }
    None
}

/// The tunnel id `cloudflared tunnel create` prints:
/// `Created tunnel <name> with id <uuid>`.
fn parse_created_tunnel_id(output: &str) -> Option<String> {
    let marker = "Created tunnel ";
    let start = output.find(marker)? + marker.len();
    let rest = &output[start..];
    let id_start = rest.find("with id ")? + "with id ".len();
    let id = rest[id_start..]
        .chars()
        .take_while(|c| c.is_ascii_hexdigit() || *c == '-')
        .collect::<String>();
    if id.len() == 36 { Some(id) } else { None }
}

/// Find the named tunnel, or create it. `create` prints the id, and a
/// second list is the fallback when the print cannot be parsed.
fn find_or_create_tunnel_cli(cloudflared: &str, name: &str) -> Result<String, String> {
    let (out, err, ok) = run_cloudflared(cloudflared, &["tunnel", "list", "-o", "json"])?;
    if !ok {
        return Err(format!("cloudflared tunnel list failed: {err}{out}"));
    }
    if let Some(id) = parse_tunnel_list(&out, name) {
        return Ok(id);
    }
    let (out, err, ok) = run_cloudflared(cloudflared, &["tunnel", "create", name])?;
    if !ok {
        return Err(format!("cloudflared tunnel create failed: {err}{out}"));
    }
    if let Some(id) = parse_created_tunnel_id(&format!("{out}\n{err}")) {
        return Ok(id);
    }
    let (out, err, ok) = run_cloudflared(cloudflared, &["tunnel", "list", "-o", "json"])?;
    if !ok {
        return Err(format!("cloudflared tunnel list failed: {err}{out}"));
    }
    parse_tunnel_list(&out, name).ok_or_else(|| "could not create or find the tunnel".to_string())
}

/// Point the hostname at the tunnel (automatic DNS CNAME). A stale
/// login shows up as an authentication error; refresh it once and
/// retry, the way `notchfolk-mcp-tunnel setup` does it. The old
/// certificate is kept as a backup when the refresh fails.
fn route_dns_cli(cloudflared: &str, tunnel_id: &str, hostname: &str) -> Result<(), String> {
    let (out, err, ok) = run_cloudflared(
        cloudflared,
        &["tunnel", "route", "dns", tunnel_id, hostname],
    )?;
    if ok {
        if !out.trim().is_empty() {
            println!("{out}");
        }
        return Ok(());
    }
    let combined = format!("{out}\n{err}");
    if combined.to_lowercase().contains("authentication error") {
        let cert = cloudflared_cert_path()?;
        let backup = cert.with_extension(format!("backup-{}", now_unix()));
        if cert.exists() {
            let _ = fs::rename(&cert, &backup);
            println!("Cloudflare rejected the saved login; opening the browser to refresh access.");
        }
        match ensure_cloudflared_login(cloudflared) {
            Ok(()) => {
                let (out, err, ok) = run_cloudflared(
                    cloudflared,
                    &["tunnel", "route", "dns", tunnel_id, hostname],
                )?;
                if ok {
                    return Ok(());
                }
                Err(format!(
                    "could not create the DNS record for {hostname}: {out}{err}"
                ))
            }
            Err(e) => {
                if !cert.exists() && backup.exists() {
                    let _ = fs::rename(&backup, &cert);
                }
                Err(format!(
                    "{e}; the previous certificate is preserved at {}",
                    backup.display()
                ))
            }
        }
    } else {
        Err(format!(
            "could not create the DNS record for {hostname}: {combined}"
        ))
    }
}

/// The env file for one deploy: the tokens the services read. Mode
/// 0600; the MCP token is always there, the tunnel token only for a
/// deploy made before the API path was removed (new deploys run the
/// tunnel from its credentials file).
fn env_path(name: &str) -> Result<PathBuf, String> {
    Ok(config_dir()?.join(format!("deploy-{name}.env")))
}

fn write_env_file(path: &Path, mcp_token: &str, tunnel_token: Option<&str>) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    // No token line at all when the token was deleted: an empty
    // FORGE_MCP_TOKEN= would make the server fall through to a
    // different saved token instead of having none.
    let mut text = if mcp_token.is_empty() {
        String::new()
    } else {
        format!("FORGE_MCP_TOKEN={mcp_token}\n")
    };
    // The tunnel token only exists for a deploy made before the API
    // path was removed; a new deploy runs the tunnel from its
    // credentials file and writes no token here.
    if let Some(t) = tunnel_token {
        text.push_str(&format!("TUNNEL_TOKEN={t}\n"));
    }
    write_atomic(path, &text)
}

/// The service spec for this deploy: what the service backend
/// needs to install and start the MCP server and the tunnel.
fn service_spec(
    args: &DeployArgs,
    config_path: &Path,
    env_path: &Path,
    mcp_token: &str,
    tunnel_token: Option<&str>,
) -> Result<ServiceSpec, String> {
    let exe =
        env::current_exe().map_err(|e| format!("cannot find the forge-anything binary: {e}"))?;
    Ok(ServiceSpec {
        name: args.name.clone(),
        exe,
        host: args.host.clone(),
        port: args.port,
        domain: args.domain.clone(),
        cloudflared: args.cloudflared.clone(),
        config_path: config_path.to_path_buf(),
        env_path: env_path.to_path_buf(),
        mcp_token: mcp_token.to_string(),
        tunnel_token: tunnel_token.map(|t| t.to_string()),
    })
}

/// The HTTP code curl reports for a URL, or -1 when curl cannot reach
/// it at all.
fn curl_code(url: &str) -> i32 {
    curl_code_timeout(url, 5)
}

/// The HTTP code curl reports for a URL within `timeout_secs`, or -1
/// when curl cannot run at all. A URL curl reaches but that never
/// answers reports 0 (curl's `000`), so callers classify 200 as
/// answering, any other positive code as an HTTP error, and 0 or -1
/// as not answering. The lifecycle probes use this with a short
/// timeout so `status` and the watchdog never hang on a dead tunnel.
pub(crate) fn curl_code_timeout(url: &str, timeout_secs: u64) -> i32 {
    let out = Command::new("curl")
        .arg("-sS")
        .arg("--max-time")
        .arg(timeout_secs.to_string())
        .arg("-o")
        .arg("/dev/null")
        .arg("-w")
        .arg("%{http_code}")
        .arg(url)
        .stdin(Stdio::null())
        .output();
    match out {
        Ok(o) => String::from_utf8_lossy(&o.stdout)
            .trim()
            .parse()
            .unwrap_or(-1),
        Err(_) => -1,
    }
}

/// Check the public URL answers: the health endpoint and the OAuth
/// discovery document. DNS and the tunnel take a moment, so retry
/// briefly; a failure is a note, not a deploy failure, since the
/// services keep running and DNS catches up.
fn verify_public(domain: &str) {
    let health = format!("https://{domain}/health");
    let metadata = format!("https://{domain}/.well-known/oauth-protected-resource/mcp");
    for _ in 0..6 {
        if curl_code(&health) == 200 && curl_code(&metadata) == 200 {
            println!("verified: https://{domain}/mcp answers");
            return;
        }
        std::thread::sleep(std::time::Duration::from_secs(5));
    }
    println!(
        "note: https://{domain}/mcp does not answer yet (DNS or the tunnel may still be coming up). Check with: curl -sS https://{domain}/health"
    );
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// The deploy state: tunnel, hostname, and both tokens. Saved under the
/// user's config dir, mode 0600, never in the repo. `tunnel_token` is
/// only set for a deploy made before the API path was removed; new
/// deploys run the tunnel from its credentials file instead.
pub(crate) struct DeployState {
    tunnel_id: String,
    tunnel_name: String,
    pub(crate) hostname: String,
    pub(crate) port: u16,
    mcp_token: String,
    tunnel_token: Option<String>,
    created_at: u64,
}

/// The saved deploy for a name, or None when no deploy by that name
/// exists yet. A state file that exists but cannot be read is an
/// error, not a missing deploy.
pub(crate) fn load_deploy_state(name: &str) -> Result<Option<DeployState>, String> {
    let path = state_path(name)?;
    if !path.exists() {
        return Ok(None);
    }
    load_state(&path).map(Some)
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
    let mut pairs: Vec<(&str, Json)> = vec![
        ("tunnel_id", Json::Str(state.tunnel_id.clone())),
        ("tunnel_name", Json::Str(state.tunnel_name.clone())),
        ("hostname", Json::Str(state.hostname.clone())),
        ("port", Json::Num(state.port as f64)),
        ("mcp_token", Json::Str(state.mcp_token.clone())),
    ];
    if let Some(t) = &state.tunnel_token {
        pairs.push(("tunnel_token", Json::Str(t.clone())));
    }
    pairs.push(("created_at", Json::Num(state.created_at as f64)));
    let doc = json::obj(pairs);
    write_atomic(path, &doc.to_string_compact())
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
        tunnel_token: get("tunnel_token"),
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
       --cloudflared <p> cloudflared binary (default cloudflared)\n\
       --service         Install the services for this OS (the default\n\
                         when a service backend is available)\n\
       --no-service      Run the MCP server and the tunnel in the\n\
                         foreground instead (Ctrl-C stops both)\n\
       --force           Recreate the bearer token and redo the tunnel\n\
                         and DNS even when a saved deploy exists\n\
       --dry-run         Print every step without doing any of it\n\
       --help            Show this help\n\
     \n\
     One command does it all: Cloudflare login (browser once, only if\n\
     not logged in yet), find or create the tunnel, point the hostname\n\
     at it (automatic DNS), generate the bearer token, save everything\n\
     to ~/.config/forge-anything/deploy-<name>.json (mode 0600), install\n\
     and start the services for this OS (systemd user services on\n\
     Linux, LaunchAgents on macOS, scheduled tasks on Windows), and\n\
     verify the public URL answers. The MCP is served at\n\
     https://<host>/mcp; clients pass the bearer token as\n\
     Authorization: Bearer <token>. Manage the services with\n\
     forge-anything start|stop|status. See docs/DEPLOY.md.\n";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_round_trips_through_json() {
        let dir =
            std::env::temp_dir().join(format!("forge-deploy-test-state-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("make temp dir");
        let path = dir.join("deploy-test.json");
        let state = DeployState {
            tunnel_id: "tunnel-1".to_string(),
            tunnel_name: "test".to_string(),
            hostname: "mcp.example.com".to_string(),
            port: 8931,
            mcp_token: "mcp-secret".to_string(),
            tunnel_token: Some("tunnel-secret".to_string()),
            created_at: 1_700_000_000,
        };
        save_state(&path, &state).expect("save state");
        let back = load_state(&path).expect("load state");
        assert_eq!(back.tunnel_id, "tunnel-1");
        assert_eq!(back.hostname, "mcp.example.com");
        assert_eq!(back.port, 8931);
        assert_eq!(back.mcp_token, "mcp-secret");
        assert_eq!(back.tunnel_token.as_deref(), Some("tunnel-secret"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn state_without_a_tunnel_token_loads_as_none() {
        let dir =
            std::env::temp_dir().join(format!("forge-deploy-test-no-token-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("make temp dir");
        let path = dir.join("deploy-test.json");
        let state = DeployState {
            tunnel_id: "tunnel-1".to_string(),
            tunnel_name: "test".to_string(),
            hostname: "mcp.example.com".to_string(),
            port: 8931,
            mcp_token: "mcp-secret".to_string(),
            tunnel_token: None,
            created_at: 1_700_000_000,
        };
        save_state(&path, &state).expect("save state");
        let back = load_state(&path).expect("load state");
        assert_eq!(back.tunnel_token, None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn token_files_verify_when_they_agree() {
        let dir =
            std::env::temp_dir().join(format!("forge-deploy-test-verify-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("make temp dir");
        let state_path = dir.join("deploy-test.json");
        let env_path = dir.join("deploy-test.env");
        let state = DeployState {
            tunnel_id: "tunnel-1".to_string(),
            tunnel_name: "test".to_string(),
            hostname: "mcp.example.com".to_string(),
            port: 8931,
            mcp_token: "mcp-secret".to_string(),
            tunnel_token: None,
            created_at: 1_700_000_000,
        };
        save_state(&state_path, &state).expect("save state");
        write_env_file(&env_path, "mcp-secret", None).expect("write env");
        assert!(verify_token_files(&state_path, &env_path, "mcp-secret").is_ok());
        // An empty token verifies when both files carry none.
        save_state(
            &state_path,
            &DeployState {
                tunnel_id: "tunnel-1".to_string(),
                tunnel_name: "test".to_string(),
                hostname: "mcp.example.com".to_string(),
                port: 8931,
                mcp_token: String::new(),
                tunnel_token: None,
                created_at: 1_700_000_000,
            },
        )
        .expect("save empty state");
        write_env_file(&env_path, "", None).expect("write empty env");
        assert!(verify_token_files(&state_path, &env_path, "").is_ok());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn token_files_fail_verification_when_they_disagree() {
        let dir = std::env::temp_dir().join(format!(
            "forge-deploy-test-verify-mismatch-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("make temp dir");
        let state_path = dir.join("deploy-test.json");
        let env_path = dir.join("deploy-test.env");
        let state = DeployState {
            tunnel_id: "tunnel-1".to_string(),
            tunnel_name: "test".to_string(),
            hostname: "mcp.example.com".to_string(),
            port: 8931,
            mcp_token: "mcp-secret".to_string(),
            tunnel_token: None,
            created_at: 1_700_000_000,
        };
        save_state(&state_path, &state).expect("save state");
        // Env file still holds the old token: the partial write Kilo
        // flagged (state saved, env not yet written).
        write_env_file(&env_path, "old-token", None).expect("write env");
        let err = verify_token_files(&state_path, &env_path, "mcp-secret")
            .expect_err("mismatched files must fail verification");
        assert!(err.contains("one file but not the other"), "{err}");
        assert!(err.contains("run the command again"), "{err}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn failed_state_write_names_the_mismatch_instead_of_hiding_it() {
        let dir = std::env::temp_dir().join(format!(
            "forge-deploy-test-store-mismatch-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("make temp dir");
        // The state path is a directory, so the atomic rename fails
        // and the state is never updated.
        let state_path = dir.join("deploy-test.json");
        fs::create_dir_all(&state_path).expect("make state a directory");
        let env_path = dir.join("deploy-test.env");
        let mut state = DeployState {
            tunnel_id: "tunnel-1".to_string(),
            tunnel_name: "test".to_string(),
            hostname: "mcp.example.com".to_string(),
            port: 8931,
            mcp_token: "old-token".to_string(),
            tunnel_token: None,
            created_at: 1_700_000_000,
        };
        let err = store_token_at(&state_path, &env_path, &mut state, "new-token")
            .expect_err("a failed state write must error");
        assert!(
            err.contains("env file already holds the new token"),
            "{err}"
        );
        assert!(err.contains("state file still holds the old one"), "{err}");
        assert!(err.contains("run the command again"), "{err}");
        assert_eq!(
            read_env_token(&env_path).expect("read env").as_deref(),
            Some("new-token"),
            "the env file holds the new token"
        );
        assert!(state_path.is_dir(), "the state path is untouched");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_env_token_finds_the_token_line() {
        let dir = std::env::temp_dir().join(format!(
            "forge-deploy-test-env-token-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("make temp dir");
        let path = dir.join("deploy-test.env");
        fs::write(&path, "FORGE_MCP_TOKEN=abc123\nTUNNEL_TOKEN=xyz\n").expect("write env");
        assert_eq!(
            read_env_token(&path).expect("read token").as_deref(),
            Some("abc123")
        );
        fs::write(&path, "TUNNEL_TOKEN=xyz\n").expect("write env without token");
        assert_eq!(read_env_token(&path).expect("read token"), None);
        let _ = fs::remove_dir_all(&dir);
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
        let config = cloudflared_config("tunnel-abc", "mcp.example.com", "127.0.0.1", 8931, None);
        assert!(config.contains("tunnel: tunnel-abc"), "{config}");
        assert!(config.contains("hostname: mcp.example.com"), "{config}");
        assert!(
            config.contains("service: http://127.0.0.1:8931"),
            "{config}"
        );
        assert!(config.contains("http_status:404"), "{config}");
        assert!(!config.contains("credentials-file"), "{config}");
        let with_creds = cloudflared_config(
            "tunnel-abc",
            "mcp.example.com",
            "127.0.0.1",
            8931,
            Some(Path::new("/home/u/.cloudflared/tunnel-abc.json")),
        );
        assert!(
            with_creds.contains("credentials-file: /home/u/.cloudflared/tunnel-abc.json"),
            "{with_creds}"
        );
    }

    #[test]
    fn tunnel_list_finds_a_tunnel_by_name() {
        let out = r#"[{"id":"abc-123","name":"other","created_at":"2026-01-01T00:00:00Z"},{"id":"def-456","name":"forge-anything-mcp","created_at":"2026-01-01T00:00:00Z"}]"#;
        assert_eq!(
            parse_tunnel_list(out, "forge-anything-mcp").as_deref(),
            Some("def-456")
        );
        assert_eq!(parse_tunnel_list(out, "missing"), None);
        assert_eq!(parse_tunnel_list("not json", "forge-anything-mcp"), None);
        assert_eq!(parse_tunnel_list("[]", "forge-anything-mcp"), None);
    }

    #[test]
    fn created_tunnel_output_yields_the_uuid() {
        let out = "2026-12-01T00:00:00Z INF Created tunnel forge-anything-mcp with id 123e4567-e89b-12d3-a456-426614174000\n";
        assert_eq!(
            parse_created_tunnel_id(out).as_deref(),
            Some("123e4567-e89b-12d3-a456-426614174000")
        );
        assert_eq!(parse_created_tunnel_id("nothing here"), None);
    }

    #[test]
    fn env_file_holds_both_tokens_when_present() {
        // The tunnel token only survives for a deploy made before the
        // API path was removed; a new deploy writes no token here.
        let dir =
            std::env::temp_dir().join(format!("forge-deploy-test-env-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("make temp dir");
        let path = dir.join("deploy-test.env");
        write_env_file(&path, "mcp-secret", Some("tunnel-secret")).expect("write env");
        let text = fs::read_to_string(&path).expect("read env");
        assert!(text.contains("FORGE_MCP_TOKEN=mcp-secret"), "{text}");
        assert!(text.contains("TUNNEL_TOKEN=tunnel-secret"), "{text}");
        write_env_file(&path, "mcp-secret", None).expect("rewrite env");
        let text = fs::read_to_string(&path).expect("read env");
        assert!(!text.contains("TUNNEL_TOKEN"), "{text}");
        // No media keys are ever written: the deployed server reads
        // them from the saved config instead.
        assert!(!text.contains("FORGE_IMAGE_API_KEY"), "{text}");
        assert!(!text.contains("FORGE_VIDEO_API_KEY"), "{text}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn removed_flags_are_rejected() {
        // The API-token and image/video deploy flags are gone: auth is
        // the browser login, and media keys come from the saved config
        // only. A stale script passing them must fail loudly instead
        // of silently taking a different path.
        for flag in [
            "--api-token",
            "--account-id",
            "--image-api-key",
            "--image-api-base",
            "--image-model",
            "--video-api-key",
            "--video-api-base",
            "--video-model",
        ] {
            let err = parse_args(&[
                "--domain".to_string(),
                "mcp.example.com".to_string(),
                flag.to_string(),
                "x".to_string(),
            ])
            .expect_err("removed flag must fail to parse");
            assert!(err.contains("unknown option"), "{err}");
        }
    }

    #[test]
    fn service_flags_parse() {
        let def =
            parse_args(&["--domain".to_string(), "mcp.example.com".to_string()]).expect("parse");
        assert_eq!(def.service, ServiceMode::Auto);
        let on = parse_args(&[
            "--domain".to_string(),
            "mcp.example.com".to_string(),
            "--service".to_string(),
        ])
        .expect("parse");
        assert_eq!(on.service, ServiceMode::Service);
        let off = parse_args(&[
            "--domain".to_string(),
            "mcp.example.com".to_string(),
            "--no-service".to_string(),
        ])
        .expect("parse");
        assert_eq!(off.service, ServiceMode::Foreground);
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
