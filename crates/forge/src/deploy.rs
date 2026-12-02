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
//!    No API token is typed or exported; `--api-token` and
//!    `--account-id` (or their `CLOUDFLARE_*` variables) switch to the
//!    API path instead, for users who already have a token.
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
//! 6. Installs and starts two systemd user services (the MCP server
//!    and the tunnel), so the MCP keeps running after the terminal
//!    closes and across reboots. `--no-service` runs both in the
//!    foreground instead.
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
use crate::token::{config_dir, generate_token};
use std::env;
use std::fs;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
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

#[derive(Debug, PartialEq, Clone, Copy)]
enum ServiceMode {
    /// Install the systemd user services when possible, else run in
    /// the foreground.
    Auto,
    /// Install the systemd user services (fail if systemctl is missing).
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
    api_token: Option<String>,
    account_id: Option<String>,
    cloudflared: String,
    force: bool,
    dry_run: bool,
    service: ServiceMode,
    image_key: Option<String>,
    image_base: Option<String>,
    image_model: Option<String>,
    video_key: Option<String>,
    video_base: Option<String>,
    video_model: Option<String>,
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
        service: ServiceMode::Auto,
        image_key: None,
        image_base: None,
        image_model: None,
        video_key: None,
        video_base: None,
        video_model: None,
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
            "--image-api-key" => {
                i += 1;
                parsed.image_key = Some(take_string(args, i, "--image-api-key")?);
            }
            "--image-api-base" => {
                i += 1;
                parsed.image_base = Some(take_string(args, i, "--image-api-base")?);
            }
            "--image-model" => {
                i += 1;
                parsed.image_model = Some(take_string(args, i, "--image-model")?);
            }
            "--video-api-key" => {
                i += 1;
                parsed.video_key = Some(take_string(args, i, "--video-api-key")?);
            }
            "--video-api-base" => {
                i += 1;
                parsed.video_base = Some(take_string(args, i, "--video-api-base")?);
            }
            "--video-model" => {
                i += 1;
                parsed.video_model = Some(take_string(args, i, "--video-model")?);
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
            _ if arg.starts_with("--image-api-key=") => {
                parsed.image_key = Some(arg.trim_start_matches("--image-api-key=").to_string());
            }
            _ if arg.starts_with("--image-api-base=") => {
                parsed.image_base = Some(arg.trim_start_matches("--image-api-base=").to_string());
            }
            _ if arg.starts_with("--image-model=") => {
                parsed.image_model = Some(arg.trim_start_matches("--image-model=").to_string());
            }
            _ if arg.starts_with("--video-api-key=") => {
                parsed.video_key = Some(arg.trim_start_matches("--video-api-key=").to_string());
            }
            _ if arg.starts_with("--video-api-base=") => {
                parsed.video_base = Some(arg.trim_start_matches("--video-api-base=").to_string());
            }
            _ if arg.starts_with("--video-model=") => {
                parsed.video_model = Some(arg.trim_start_matches("--video-model=").to_string());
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

/// How Cloudflare is reached: an API token the operator already has,
/// or the `cloudflared` login (browser once, no token typed).
enum CfCreds {
    Api { token: String, account_id: String },
    Cloudflared,
}

/// An API token plus an account ID, from flags or the environment,
/// means the API path. Anything less than both is an error, so a
/// half-configured token never silently falls through to the login
/// path. No token at all means the `cloudflared` login path.
fn resolve_creds(args: &DeployArgs) -> Result<CfCreds, String> {
    let token = args
        .api_token
        .clone()
        .or_else(|| env::var("CLOUDFLARE_API_TOKEN").ok())
        .filter(|t| !t.trim().is_empty());
    let account = args
        .account_id
        .clone()
        .or_else(|| env::var("CLOUDFLARE_ACCOUNT_ID").ok())
        .filter(|t| !t.trim().is_empty());
    match (token, account) {
        (Some(token), Some(account_id)) => Ok(CfCreds::Api { token, account_id }),
        (None, None) => Ok(CfCreds::Cloudflared),
        (Some(_), None) => Err(
            "a Cloudflare API token was given but no account ID: pass --account-id <id> or set CLOUDFLARE_ACCOUNT_ID (or drop the token and let deploy use the cloudflared login instead)".to_string(),
        ),
        (None, Some(_)) => Err(
            "a Cloudflare account ID was given but no API token: pass --api-token <token> or set CLOUDFLARE_API_TOKEN (or drop the account ID and let deploy use the cloudflared login instead)".to_string(),
        ),
    }
}

fn run_deploy(args: &DeployArgs) -> ExitCode {
    // A dry run prints the whole plan and needs no credentials, no
    // cloudflared, and no saved deploy.
    if args.dry_run {
        print_dry_run(args);
        return ExitCode::from(0);
    }
    let creds = match resolve_creds(args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("forge-anything deploy: {e}");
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
        match &creds {
            CfCreds::Api { token, account_id } => {
                match create_tunnel(token, account_id, &args.name) {
                    Ok(id) => tunnel_id = id,
                    Err(e) => {
                        eprintln!("forge-anything deploy: cannot create the tunnel: {e}");
                        return ExitCode::from(1);
                    }
                }
                match create_tunnel_token(token, account_id, &tunnel_id) {
                    Ok(t) => tunnel_token = Some(t),
                    Err(e) => {
                        eprintln!("forge-anything deploy: cannot create the tunnel token: {e}");
                        return ExitCode::from(1);
                    }
                }
                match ensure_dns(token, &args.domain, &tunnel_id) {
                    Ok(()) => {}
                    Err(e) => {
                        eprintln!("forge-anything deploy: cannot set the DNS record: {e}");
                        return ExitCode::from(1);
                    }
                }
            }
            CfCreds::Cloudflared => {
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
    let media = media_env(args);
    if let Err(e) = write_env_file(&env_path, &mcp_token, tunnel_token.as_deref(), &media) {
        eprintln!("forge-anything deploy: {e}");
        return ExitCode::from(1);
    }
    if !media.is_empty() {
        let names: Vec<&str> = media.iter().map(|(n, _)| n.as_str()).collect();
        println!(
            "image/video keys (flags or this shell) were written to {} ({}); the deployed server can use image-generate/video-generate.",
            env_path.display(),
            names.join(", ")
        );
    }

    println!("MCP is live at https://{}/mcp", args.domain);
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
            verify_public(&args.domain);
            watch_children(children)
        }
        mode => match install_services(args, &config_path, &env_path) {
            Ok(true) => {
                println!(
                    "installed as user services: {} and {} (systemctl --user status <name> to check, --stop to stop).",
                    mcp_unit_name(&args.name),
                    tunnel_unit_name(&args.name)
                );
                verify_public(&args.domain);
                ExitCode::from(0)
            }
            Ok(false) => {
                println!(
                    "systemd user services are not available here; running in the foreground instead (pass --no-service to always do this)."
                );
                println!("starting the MCP server and the tunnel (Ctrl-C stops both)...");
                let children =
                    match spawn_children(args, &config_path, &mcp_token, tunnel_token.as_deref()) {
                        Ok(c) => c,
                        Err(e) => {
                            eprintln!("forge-anything deploy: {e}");
                            return ExitCode::from(2);
                        }
                    };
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
                    verify_public(&args.domain);
                    watch_children(children)
                }
            }
        },
    }
}

/// Print the whole plan without doing any of it. The default plan
/// uses the `cloudflared` login (browser once, no API token); passing
/// `--api-token` switches to the API plan (calls shown as curl with
/// the token redacted).
fn print_dry_run(args: &DeployArgs) {
    println!("[dry-run] no tunnel, DNS record, key, or file is created.");
    let api = args.api_token.is_some()
        || env::var("CLOUDFLARE_API_TOKEN")
            .map(|t| !t.trim().is_empty())
            .unwrap_or(false);
    if api {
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
    } else {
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
    }
    println!(
        "[dry-run] 4. write the cloudflared config to {}",
        config_path(&args.name)
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| "<config dir>".to_string())
    );
    println!(
        "[dry-run] 5. install and start the user services (or run in the foreground with --no-service):"
    );
    println!(
        "  {}",
        systemd_unit_dir()
            .map(|d| d
                .join(format!("{}.service", mcp_unit_name(&args.name)))
                .display()
                .to_string())
            .unwrap_or_else(|_| "<systemd dir>".to_string())
    );
    println!(
        "  {}",
        systemd_unit_dir()
            .map(|d| d
                .join(format!("{}.service", tunnel_unit_name(&args.name)))
                .display()
                .to_string())
            .unwrap_or_else(|_| "<systemd dir>".to_string())
    );
    println!("  systemctl --user daemon-reload");
    println!(
        "  systemctl --user enable --now {} {}",
        mcp_unit_name(&args.name),
        tunnel_unit_name(&args.name)
    );
    println!("[dry-run] 6. verify https://{}/mcp answers", args.domain);
    println!(
        "[dry-run] the MCP server runs as: forge-anything mcp --http --host {} --port {} --public-url https://{}",
        args.host, args.port, args.domain
    );
    let media = media_env(args);
    if media.is_empty() {
        println!(
            "[dry-run] no image/video keys (flags or this shell); the deployed server's image-generate/video-generate will report not configured until a key is set (pass --image-api-key / --video-api-key, or set FORGE_IMAGE_API_KEY / FORGE_VIDEO_API_KEY in the shell and redeploy, or edit {} and restart the service).",
            env_path(&args.name)
                .map(|p| p.display().to_string())
                .unwrap_or_else(|_| "the deploy env file".to_string())
        );
    } else {
        let names: Vec<&str> = media.iter().map(|(n, _)| n.as_str()).collect();
        println!(
            "[dry-run] image/video keys found ({}) will be written to the deploy env file, so the deployed server can use image-generate/video-generate.",
            names.join(", ")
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
/// local MCP server, and answer 404 for anything else. The
/// `cloudflared` login path adds the tunnel's credentials file, so
/// `cloudflared tunnel run` needs no token argument; the API path
/// leaves it out and passes the token instead.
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

/// The user's home dir (`$HOME`).
fn home_dir() -> Result<PathBuf, String> {
    env::var("HOME")
        .map(PathBuf::from)
        .map_err(|_| "HOME is not set".to_string())
}

/// The `cloudflared` login certificate: present means the machine is
/// already logged in to Cloudflare.
fn cloudflared_cert_path() -> Result<PathBuf, String> {
    Ok(home_dir()?.join(".cloudflared").join("cert.pem"))
}

/// The credentials file `cloudflared tunnel create` writes for one
/// tunnel.
fn cloudflared_credentials_path(tunnel_id: &str) -> Result<PathBuf, String> {
    Ok(home_dir()?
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
            "not logged in to Cloudflare (no {}). Run `{} tunnel login` once in a terminal, or pass --api-token <token> --account-id <id> instead.",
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
/// 0600; the MCP token is always there, the tunnel token only on the
/// API path (the `cloudflared` login path uses the credentials file).
fn env_path(name: &str) -> Result<PathBuf, String> {
    Ok(config_dir()?.join(format!("deploy-{name}.env")))
}

fn write_env_file(
    path: &Path,
    mcp_token: &str,
    tunnel_token: Option<&str>,
    media: &[(String, String)],
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    let mut text = format!("FORGE_MCP_TOKEN={mcp_token}\n");
    if let Some(t) = tunnel_token {
        text.push_str(&format!("TUNNEL_TOKEN={t}\n"));
    }
    // The image/video keys, when set in the shell that runs the deploy:
    // a systemd service does not inherit that shell, so without this the
    // deployed server's image-generate/video-generate would report not
    // configured. Values are never printed; only the names are.
    for (name, value) in media {
        text.push_str(&format!("{name}={value}\n"));
    }
    fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

/// The image/video configuration in this shell, as (name, value) pairs
/// for the deploy env file. Only set, non-empty values pass through;
/// an empty value would make the tool send an empty key and fail with
/// 401, which is worse than the clear "not configured" error.
fn media_env(args: &DeployArgs) -> Vec<(String, String)> {
    // A flag beats the matching environment variable; without either,
    // the variable is not written and the deployed server reports the
    // tool as not configured.
    MEDIA_ENV_VARS
        .iter()
        .filter_map(|name| {
            let flag: &Option<String> = match *name {
                "FORGE_IMAGE_API_KEY" => &args.image_key,
                "FORGE_IMAGE_API_BASE" => &args.image_base,
                "FORGE_IMAGE_MODEL" => &args.image_model,
                "FORGE_VIDEO_API_KEY" => &args.video_key,
                "FORGE_VIDEO_API_BASE" => &args.video_base,
                _ => &args.video_model,
            };
            flag.as_ref()
                .filter(|v| !v.trim().is_empty())
                .map(|v| (name.to_string(), v.clone()))
                .or_else(|| {
                    env::var(name)
                        .ok()
                        .filter(|v| !v.trim().is_empty())
                        .map(|v| (name.to_string(), v))
                })
        })
        .collect()
}

/// The image/video environment variables the MCP server reads, in the
/// order the tools document them: key, base URL, model, for each of
/// image and video.
const MEDIA_ENV_VARS: &[&str] = &[
    "FORGE_IMAGE_API_KEY",
    "FORGE_IMAGE_API_BASE",
    "FORGE_IMAGE_MODEL",
    "FORGE_VIDEO_API_KEY",
    "FORGE_VIDEO_API_BASE",
    "FORGE_VIDEO_MODEL",
];

/// The systemd user unit dir: `$XDG_CONFIG_HOME/systemd/user` or
/// `~/.config/systemd/user`.
fn systemd_unit_dir() -> Result<PathBuf, String> {
    if let Ok(dir) = env::var("XDG_CONFIG_HOME") {
        if !dir.is_empty() {
            return Ok(PathBuf::from(dir).join("systemd").join("user"));
        }
    }
    Ok(home_dir()?.join(".config").join("systemd").join("user"))
}

/// The MCP service name: `forge-anything-mcp` for the default deploy,
/// `forge-anything-mcp-<name>` for any other.
fn mcp_unit_name(name: &str) -> String {
    if name == "forge-anything-mcp" {
        "forge-anything-mcp".to_string()
    } else {
        format!("forge-anything-mcp-{name}")
    }
}

/// The tunnel service name: `forge-anything-mcp-tunnel` for the
/// default deploy, `forge-anything-mcp-<name>-tunnel` otherwise.
fn tunnel_unit_name(name: &str) -> String {
    format!("{}-tunnel", mcp_unit_name(name))
}

/// The MCP service: runs the server on loopback, reads its token from
/// the env file, restarts on failure.
fn mcp_unit(exe: &Path, args: &DeployArgs, env_path: &Path) -> String {
    format!(
        "[Unit]\n\
         Description=Forge Anything MCP server ({})\n\
         \n\
         [Service]\n\
         ExecStart={} mcp --http --host {} --port {} --public-url https://{}\n\
         EnvironmentFile={}\n\
         Restart=on-failure\n\
         \n\
         [Install]\n\
         WantedBy=default.target\n",
        args.name,
        exe.display(),
        args.host,
        args.port,
        args.domain,
        env_path.display()
    )
}

/// The tunnel service: runs cloudflared from the deploy config,
/// after the MCP service, restarts on failure. The tunnel credential
/// comes from the config's credentials file (login path) or the
/// TUNNEL_TOKEN in the env file (API path).
fn tunnel_unit(args: &DeployArgs, config_path: &Path, env_path: &Path) -> String {
    format!(
        "[Unit]\n\
         Description=Cloudflare Tunnel for Forge Anything MCP ({})\n\
         After={}.service\n\
         \n\
         [Service]\n\
         ExecStart=/usr/bin/env {} tunnel --config {} run\n\
         EnvironmentFile={}\n\
         Restart=on-failure\n\
         \n\
         [Install]\n\
         WantedBy=default.target\n",
        args.name,
        mcp_unit_name(&args.name),
        args.cloudflared,
        config_path.display(),
        env_path.display()
    )
}

/// `systemctl --user <args>`; true when it exits 0.
fn systemctl_user(args: &[&str]) -> bool {
    Command::new("systemctl")
        .arg("--user")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Install and start the two user services. Returns true when they
/// are installed and running, false when systemd user services are
/// not available here (the caller falls back to the foreground).
fn install_services(
    args: &DeployArgs,
    config_path: &Path,
    env_path: &Path,
) -> Result<bool, String> {
    let exe =
        env::current_exe().map_err(|e| format!("cannot find the forge-anything binary: {e}"))?;
    if !systemctl_user(&["--version"]) {
        return Ok(false);
    }
    let dir = systemd_unit_dir()?;
    fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let mcp_path = dir.join(format!("{}.service", mcp_unit_name(&args.name)));
    let tunnel_path = dir.join(format!("{}.service", tunnel_unit_name(&args.name)));
    fs::write(&mcp_path, mcp_unit(&exe, args, env_path))
        .map_err(|e| format!("cannot write {}: {e}", mcp_path.display()))?;
    fs::write(&tunnel_path, tunnel_unit(args, config_path, env_path))
        .map_err(|e| format!("cannot write {}: {e}", tunnel_path.display()))?;
    if !systemctl_user(&["daemon-reload"]) {
        return Ok(false);
    }
    let mcp_unit = mcp_unit_name(&args.name);
    let tunnel_unit = tunnel_unit_name(&args.name);
    if !systemctl_user(&["enable", "--now", &mcp_unit, &tunnel_unit]) {
        return Err(format!(
            "systemctl --user enable --now {mcp_unit} {tunnel_unit} failed"
        ));
    }
    // Best effort: keep the services running after logout and reboot.
    // A failure here is only a note; the services still run now.
    let user = env::var("USER").unwrap_or_default();
    if !user.is_empty() {
        let lingered = Command::new("loginctl")
            .arg("enable-linger")
            .arg(&user)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if !lingered {
            println!(
                "note: loginctl enable-linger {user} did not run; the services stop when you log out unless linger is on."
            );
        }
    }
    Ok(true)
}

/// The HTTP code curl reports for a URL, or -1 when curl cannot reach
/// it at all.
fn curl_code(url: &str) -> i32 {
    let out = Command::new("curl")
        .arg("-sS")
        .arg("--max-time")
        .arg("5")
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
/// set on the API path only; the `cloudflared` login path runs the
/// tunnel from its credentials file instead.
struct DeployState {
    tunnel_id: String,
    tunnel_name: String,
    hostname: String,
    port: u16,
    mcp_token: String,
    tunnel_token: Option<String>,
    created_at: u64,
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
       --api-token <t>   Cloudflare API token (or CLOUDFLARE_API_TOKEN);\n\
                         without it, deploy uses the cloudflared login\n\
                         (browser opens once) instead\n\
       --account-id <id> Cloudflare account ID (or CLOUDFLARE_ACCOUNT_ID);\n\
                         only used with --api-token\n\
       --cloudflared <p> cloudflared binary (default cloudflared)\n\
      --image-api-key <k>\n\
                         API key for image-generate on the deployed server\n\
                         (or FORGE_IMAGE_API_KEY in this shell)\n\
      --image-api-base <u>\n\
                         Base URL for image-generate (or FORGE_IMAGE_API_BASE)\n\
      --image-model <m> Model for image-generate (or FORGE_IMAGE_MODEL)\n\
      --video-api-key <k>\n\
                         API key for video-generate on the deployed server\n\
                         (or FORGE_VIDEO_API_KEY in this shell)\n\
      --video-api-base <u>\n\
                         Base URL for video-generate (or FORGE_VIDEO_API_BASE)\n\
      --video-model <m> Model for video-generate (or FORGE_VIDEO_MODEL)\n\
       --service         Install the systemd user services (the default\n\
                         when systemd is available)\n\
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
     and start the systemd user services, and verify the public URL\n\
     answers. The MCP is served at https://<host>/mcp; clients pass\n\
     the bearer token as Authorization: Bearer <token>. Stop it with\n\
     systemctl --user disable --now forge-anything-mcp\n\
     forge-anything-mcp-tunnel. See docs/DEPLOY.md.\n";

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
    fn unit_names_stay_short_for_the_default_deploy() {
        assert_eq!(mcp_unit_name("forge-anything-mcp"), "forge-anything-mcp");
        assert_eq!(
            tunnel_unit_name("forge-anything-mcp"),
            "forge-anything-mcp-tunnel"
        );
        assert_eq!(mcp_unit_name("work"), "forge-anything-mcp-work");
        assert_eq!(tunnel_unit_name("work"), "forge-anything-mcp-work-tunnel");
    }

    #[test]
    fn units_carry_the_right_commands_and_files() {
        let args =
            parse_args(&["--domain".to_string(), "mcp.example.com".to_string()]).expect("parse");
        let exe = Path::new("/home/u/.local/bin/forge-anything");
        let env_path = Path::new("/home/u/.config/forge-anything/deploy-forge-anything-mcp.env");
        let config = Path::new("/home/u/.config/forge-anything/cloudflared-forge-anything-mcp.yml");
        let mcp = mcp_unit(exe, &args, env_path);
        assert!(
            mcp.contains("ExecStart=/home/u/.local/bin/forge-anything mcp --http --host 127.0.0.1 --port 8931 --public-url https://mcp.example.com"),
            "{mcp}"
        );
        assert!(
            mcp.contains(
                "EnvironmentFile=/home/u/.config/forge-anything/deploy-forge-anything-mcp.env"
            ),
            "{mcp}"
        );
        assert!(mcp.contains("Restart=on-failure"), "{mcp}");
        assert!(!mcp.contains("--auth-token"), "{mcp}");
        let tunnel = tunnel_unit(&args, config, env_path);
        assert!(
            tunnel.contains("After=forge-anything-mcp.service"),
            "{tunnel}"
        );
        assert!(
            tunnel.contains("ExecStart=/usr/bin/env cloudflared tunnel --config /home/u/.config/forge-anything/cloudflared-forge-anything-mcp.yml run"),
            "{tunnel}"
        );
        assert!(tunnel.contains("Restart=on-failure"), "{tunnel}");
    }

    #[test]
    fn env_file_holds_both_tokens_when_present() {
        let dir =
            std::env::temp_dir().join(format!("forge-deploy-test-env-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("make temp dir");
        let path = dir.join("deploy-test.env");
        write_env_file(&path, "mcp-secret", Some("tunnel-secret"), &[]).expect("write env");
        let text = fs::read_to_string(&path).expect("read env");
        assert!(text.contains("FORGE_MCP_TOKEN=mcp-secret"), "{text}");
        assert!(text.contains("TUNNEL_TOKEN=tunnel-secret"), "{text}");
        write_env_file(&path, "mcp-secret", None, &[]).expect("rewrite env");
        let text = fs::read_to_string(&path).expect("read env");
        assert!(!text.contains("TUNNEL_TOKEN"), "{text}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn env_file_passes_media_keys_through() {
        // The deployed MCP service reads only this env file, so the
        // image/video keys set in the deploy shell must land here, or
        // the deployed server's image-generate/video-generate report
        // not configured.
        let dir =
            std::env::temp_dir().join(format!("forge-deploy-test-media-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("make temp dir");
        let path = dir.join("deploy-test.env");
        let media = vec![
            ("FORGE_IMAGE_API_KEY".to_string(), "img-key".to_string()),
            (
                "FORGE_IMAGE_API_BASE".to_string(),
                "https://img.example.com/v1".to_string(),
            ),
            ("FORGE_VIDEO_API_KEY".to_string(), "vid-key".to_string()),
        ];
        write_env_file(&path, "mcp-secret", None, &media).expect("write env");
        let text = fs::read_to_string(&path).expect("read env");
        assert!(text.contains("FORGE_IMAGE_API_KEY=img-key"), "{text}");
        assert!(
            text.contains("FORGE_IMAGE_API_BASE=https://img.example.com/v1"),
            "{text}"
        );
        assert!(text.contains("FORGE_VIDEO_API_KEY=vid-key"), "{text}");
        write_env_file(&path, "mcp-secret", None, &[]).expect("rewrite env");
        let text = fs::read_to_string(&path).expect("read env");
        assert!(!text.contains("FORGE_IMAGE_API_KEY"), "{text}");
        assert!(!text.contains("FORGE_VIDEO_API_KEY"), "{text}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn media_env_takes_flag_values() {
        // The deploy flags are the CLI way to set the image/video keys
        // for the deployed server: they land in the deploy env file
        // (media_env), where the service reads them.
        let parsed = parse_args(&[
            "--domain".to_string(),
            "mcp.example.com".to_string(),
            "--image-api-key".to_string(),
            "flag-img-key".to_string(),
            "--image-api-base".to_string(),
            "https://img.example.com/v1".to_string(),
            "--video-api-key".to_string(),
            "flag-vid-key".to_string(),
        ])
        .expect("parse deploy flags");
        assert_eq!(parsed.image_key.as_deref(), Some("flag-img-key"));
        assert_eq!(
            parsed.image_base.as_deref(),
            Some("https://img.example.com/v1")
        );
        assert_eq!(parsed.video_key.as_deref(), Some("flag-vid-key"));
        let media = media_env(&parsed);
        let get = |name: &str| {
            media
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, v)| v.clone())
        };
        assert_eq!(get("FORGE_IMAGE_API_KEY").as_deref(), Some("flag-img-key"));
        assert_eq!(
            get("FORGE_IMAGE_API_BASE").as_deref(),
            Some("https://img.example.com/v1")
        );
        assert_eq!(get("FORGE_VIDEO_API_KEY").as_deref(), Some("flag-vid-key"));
    }

    #[test]
    fn creds_need_both_sides_or_neither() {
        let both = parse_args(&[
            "--domain".to_string(),
            "mcp.example.com".to_string(),
            "--api-token".to_string(),
            "tok".to_string(),
            "--account-id".to_string(),
            "acc".to_string(),
        ])
        .expect("parse");
        assert!(matches!(
            resolve_creds(&both).expect("resolve"),
            CfCreds::Api { .. }
        ));
        let neither =
            parse_args(&["--domain".to_string(), "mcp.example.com".to_string()]).expect("parse");
        assert!(matches!(
            resolve_creds(&neither).expect("resolve"),
            CfCreds::Cloudflared
        ));
        let half = parse_args(&[
            "--domain".to_string(),
            "mcp.example.com".to_string(),
            "--api-token".to_string(),
            "tok".to_string(),
        ])
        .expect("parse");
        assert!(resolve_creds(&half).is_err());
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
