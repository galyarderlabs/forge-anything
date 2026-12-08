//! `forge-anything start`, `stop`, `status`: the lifecycle of a
//! deployed MCP server.
//!
//! `deploy` installs the MCP server and the tunnel as the OS
//! services; these commands manage them. They work on the deploy
//! `deploy --name <name>` saved, nothing else: when no deploy by
//! that name exists, they say so plainly instead of deploying
//! anything. When the deploy was made with `--no-service`, or the
//! machine has no service backend, there is nothing to manage, and
//! they say that too.
//!
//! - `start` starts both services (already-running ones are left
//!   alone).
//! - `stop` stops both services (already-stopped ones are left
//!   alone).
//! - `restart` restarts both services (stopped ones are started),
//!   so a re-deploy picks up the new binary and unit files.
//! - `status` prints each service in plain words (running, stopped,
//!   failed, not installed) plus the public URL.
//!
//! Exit 0 when the command did what it says; exit 1 when there is
//! no deploy, no service backend, nothing installed as a service,
//! or a service failed to start or stop. `status` exits 0 whenever
//! it could answer, even when a service is stopped.

use crate::deploy::{DeployState, load_deploy_state, sanitize_name};
use crate::service::{self, Backend, ServiceState};
use std::process::ExitCode;

const LIFECYCLE_NAME_DEFAULT: &str = "forge-anything-mcp";

/// Dispatch `forge-anything start|stop|status [--name <name>]`.
pub fn run(command: &str, args: &[String]) -> Result<ExitCode, (u8, String)> {
    let parsed = match parse_args(command, args) {
        Ok(p) => p,
        Err(message) => return Err((1, message)),
    };
    if parsed.help {
        print!("{}", help_text(command));
        return Ok(ExitCode::from(0));
    }
    match command {
        "start" => run_start(&parsed),
        "stop" => run_stop(&parsed),
        "restart" => run_restart(&parsed),
        "status" => run_status(&parsed),
        _ => Err((1, format!("unknown lifecycle command '{command}'"))),
    }
}

struct LifecycleArgs {
    help: bool,
    name: String,
}

fn parse_args(command: &str, args: &[String]) -> Result<LifecycleArgs, String> {
    let mut parsed = LifecycleArgs {
        help: false,
        name: LIFECYCLE_NAME_DEFAULT.to_string(),
    };
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "--help" | "-h" => parsed.help = true,
            "--name" => {
                i += 1;
                parsed.name = args
                    .get(i)
                    .cloned()
                    .ok_or_else(|| format!("{command}: --name needs a value (see --help)"))?;
            }
            _ if arg.starts_with("--name=") => {
                parsed.name = arg.trim_start_matches("--name=").to_string();
            }
            _ if arg.starts_with('-') => {
                return Err(format!("{command}: unknown option '{arg}' (see --help)"));
            }
            _ => {
                return Err(format!(
                    "{command}: unexpected argument '{arg}' (see --help)"
                ));
            }
        }
        i += 1;
    }
    if parsed.help {
        return Ok(parsed);
    }
    parsed.name = sanitize_name(&parsed.name).map_err(|e| format!("{command}: {e}"))?;
    Ok(parsed)
}

/// The saved deploy for a name, or an exit-1 error naming what is
/// missing. Never deploys anything.
fn require_deploy(args: &LifecycleArgs, command: &str) -> Result<DeployState, (u8, String)> {
    match load_deploy_state(&args.name) {
        Ok(Some(state)) => Ok(state),
        Ok(None) => Err((
            1,
            format!(
                "{command}: no deploy named '{}' yet. Run: forge-anything deploy --domain <host> --name {}",
                args.name, args.name
            ),
        )),
        Err(e) => Err((1, format!("{command}: {e}"))),
    }
}

/// The service backend on this machine, or an exit-1 error saying
/// the deploy runs in the foreground instead.
fn require_backend(command: &str) -> Result<Backend, (u8, String)> {
    service::detect().ok_or_else(|| {
        (
            1,
            format!(
                "{command}: no service backend on this machine (no systemd, launchd, or Task Scheduler), so the deploy runs in the foreground and has nothing to manage."
            ),
        )
    })
}

/// The deploy exists and the backend exists, but nothing was ever
/// installed as a service: the deploy was made with `--no-service`,
/// or the definitions were removed by hand.
fn not_installed_error(args: &LifecycleArgs, command: &str, state: &DeployState) -> (u8, String) {
    (
        1,
        format!(
            "{command}: deploy '{}' is not installed as a service on this machine (it may have been deployed with --no-service). Install the services with: forge-anything deploy --domain {} --name {}",
            args.name, state.hostname, args.name
        ),
    )
}

fn run_start(args: &LifecycleArgs) -> Result<ExitCode, (u8, String)> {
    let state = require_deploy(args, "start")?;
    let backend = require_backend("start")?;
    if !service::installed(backend, &args.name) {
        return Err(not_installed_error(args, "start", &state));
    }
    let before = service::status(backend, &args.name);
    service::start(backend, &args.name).map_err(|e| (1, format!("start: {e}")))?;
    for s in before {
        if s.state == ServiceState::Running {
            println!("{} is already running ({}).", s.role, s.name);
        } else {
            println!("started the {} service ({}).", s.role, s.name);
        }
    }
    println!("MCP is live at https://{}/mcp", state.hostname);
    Ok(ExitCode::from(0))
}

fn run_stop(args: &LifecycleArgs) -> Result<ExitCode, (u8, String)> {
    let state = require_deploy(args, "stop")?;
    let backend = require_backend("stop")?;
    if !service::installed(backend, &args.name) {
        return Err(not_installed_error(args, "stop", &state));
    }
    let before = service::status(backend, &args.name);
    service::stop(backend, &args.name).map_err(|e| (1, format!("stop: {e}")))?;
    for s in before {
        if s.state != ServiceState::Running {
            println!("{} is already stopped ({}).", s.role, s.name);
        } else {
            println!("stopped the {} service ({}).", s.role, s.name);
        }
    }
    Ok(ExitCode::from(0))
}

fn run_restart(args: &LifecycleArgs) -> Result<ExitCode, (u8, String)> {
    let state = require_deploy(args, "restart")?;
    let backend = require_backend("restart")?;
    if !service::installed(backend, &args.name) {
        return Err(not_installed_error(args, "restart", &state));
    }
    let before = service::status(backend, &args.name);
    service::restart(backend, &args.name).map_err(|e| (1, format!("restart: {e}")))?;
    for s in before {
        if s.state == ServiceState::Running {
            println!("restarted the {} service ({}).", s.role, s.name);
        } else {
            println!("started the {} service ({}).", s.role, s.name);
        }
    }
    println!("MCP is live at https://{}/mcp", state.hostname);
    Ok(ExitCode::from(0))
}

fn run_status(args: &LifecycleArgs) -> Result<ExitCode, (u8, String)> {
    let state = require_deploy(args, "status")?;
    let backend = require_backend("status")?;
    if !service::installed(backend, &args.name) {
        return Err(not_installed_error(args, "status", &state));
    }
    println!("{} (https://{}/mcp)", args.name, state.hostname);
    for s in service::status(backend, &args.name) {
        println!("  {}: {}", s.role, s.state.word());
        if s.state == ServiceState::NotInstalled {
            println!("    ({} is not installed)", s.name);
        }
    }
    Ok(ExitCode::from(0))
}

fn help_text(command: &str) -> String {
    match command {
        "start" => format!(
            "forge-anything start: start the deployed MCP server and tunnel.\n\
             \n\
             Usage: forge-anything start [OPTIONS]\n\
             \n\
             Options:\n\
             \x20 --name <name>   Deploy name (default {LIFECYCLE_NAME_DEFAULT})\n\
             \x20 --help          Show this help\n\
             \n\
             Starts the two services `deploy` installed for the named\n\
             deploy (the MCP server and the tunnel), on the service\n\
             backend for this OS: systemd user services on Linux,\n\
             LaunchAgents on macOS, scheduled tasks on Windows.\n\
             Services that already run are left alone. When no deploy\n\
             by that name exists, or nothing was installed as a\n\
             service, the command says so instead of deploying\n\
             anything. See docs/DEPLOY.md.\n"
        ),
        "stop" => format!(
            "forge-anything stop: stop the deployed MCP server and tunnel.\n\
             \n\
             Usage: forge-anything stop [OPTIONS]\n\
             \n\
             Options:\n\
             \x20 --name <name>   Deploy name (default {LIFECYCLE_NAME_DEFAULT})\n\
             \x20 --help          Show this help\n\
             \n\
             Stops the two services `deploy` installed for the named\n\
             deploy (the MCP server and the tunnel). Services that are\n\
             already stopped are left alone. On macOS the services are\n\
             unloaded, so they stay stopped until `start` loads them\n\
             again. When no deploy by that name exists, or nothing was\n\
             installed as a service, the command says so instead of\n\
             deploying anything. See docs/DEPLOY.md.\n"
        ),
        "restart" => format!(
            "forge-anything restart: restart the deployed MCP server and tunnel.\n\
             \n\
             Usage: forge-anything restart [OPTIONS]\n\
             \n\
             Options:\n\
             \x20 --name <name>   Deploy name (default {LIFECYCLE_NAME_DEFAULT})\n\
             \x20 --help          Show this help\n\
             \n\
             Restarts the two services `deploy` installed for the named\n\
             deploy (the MCP server and the tunnel). A re-deploy rewrites\n\
             the unit files and the binary on disk, but an already running\n\
             service keeps the old binary until it is restarted, so this\n\
             is how a deployed server picks up a new version. Services\n\
             that are stopped are started instead. When no deploy by that\n\
             name exists, or nothing was installed as a service, the\n\
             command says so instead of deploying anything. See\n\
             docs/DEPLOY.md.\n"
        ),
        _ => format!(
            "forge-anything status: show whether the deployed services run.\n\
             \n\
             Usage: forge-anything status [OPTIONS]\n\
             \n\
             Options:\n\
             \x20 --name <name>   Deploy name (default {LIFECYCLE_NAME_DEFAULT})\n\
             \x20 --help          Show this help\n\
             \n\
             Prints each service for the named deploy in plain words\n\
             (running, stopped, failed, not installed) plus the public\n\
             URL. Exits 0 whenever it could answer, even when a service\n\
             is stopped. When no deploy by that name exists, or nothing\n\
             was installed as a service, the command says so instead of\n\
             deploying anything. See docs/DEPLOY.md.\n"
        ),
    }
}
