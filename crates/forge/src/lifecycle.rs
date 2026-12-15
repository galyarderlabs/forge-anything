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
//!   alone) and arms the tunnel watchdog, installing it first when
//!   the deploy predates it.
//! - `stop` stops both services (already-stopped ones are left
//!   alone) and disarms the watchdog, so a stopped deploy stays
//!   stopped.
//! - `restart` restarts both services (stopped ones are started),
//!   so a re-deploy picks up the new binary and unit files, and
//!   refreshes and re-arms the watchdog.
//! - `status` prints each service in plain words (running, stopped,
//!   failed, not installed) plus the public URL, and probes real
//!   connectivity: the local health endpoint and the public one. A
//!   service process can be running while its connection is dead
//!   (cloudflared after a wifi drop), so process state alone would
//!   lie; the probe results and a plain-words Connection line say
//!   whether the endpoint actually answers.
//! - `tunnel-heal` is the watchdog's internal check, run every two
//!   minutes by the timer/agent/task `deploy` installs: when the
//!   local server answers but the public health endpoint fails on
//!   two probes spaced about ten seconds apart, it restarts only
//!   the tunnel. `--install` only installs/refreshes the watchdog
//!   (the upgrade path uses it).
//!
//! Exit 0 when the command did what it says; exit 1 when there is
//! no deploy, no service backend, nothing installed as a service,
//! or a service failed to start or stop. `status` exits 0 whenever
//! it could answer, even when a service is stopped.

use crate::deploy::{DeployState, curl_code_timeout, load_deploy_state, sanitize_name};
use crate::service::{self, Backend, ServiceState};
use std::process::ExitCode;
use std::time::Duration;

/// How long one health probe may take. Bounded so `status` answers
/// in seconds even when the tunnel connection is dead, and the
/// watchdog check stays well inside its two-minute interval.
const PROBE_TIMEOUT_SECS: u64 = 4;

/// How long the heal check waits between its two public probes, so
/// one transient failure (a wifi flap mid-check) never restarts
/// the tunnel. `FORGE_TUNNEL_HEAL_DELAY_SECS` overrides it, for the
/// tests; the watchdog units never set it.
const HEAL_DELAY_SECS: u64 = 10;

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
    let watchdog_before = service::watchdog_status(backend, &args.name);
    service::start(backend, &args.name).map_err(|e| (1, format!("start: {e}")))?;
    for s in before {
        if s.state == ServiceState::Running {
            println!("{} is already running ({}).", s.role, s.name);
        } else {
            println!("started the {} service ({}).", s.role, s.name);
        }
    }
    // Arm the watchdog, installing it first on a deploy that
    // predates it. A watchdog failure does not undo the start; it
    // is a loud warning, because without it a dead tunnel
    // connection will not revive itself.
    match current_exe().and_then(|exe| service::ensure_watchdog(backend, &args.name, &exe)) {
        Ok(true) => println!(
            "installed the tunnel watchdog ({}), which revives a dead tunnel connection.",
            watchdog_before.name
        ),
        Ok(false) => {
            if watchdog_before.state != ServiceState::Running {
                println!("started the Watchdog service ({}).", watchdog_before.name);
            }
        }
        Err(e) => eprintln!(
            "warning: the services are running, but the tunnel watchdog could not be installed or armed ({e}); a dead tunnel connection will not revive itself. Redeploy to install it: forge-anything deploy --domain {} --name {}",
            state.hostname, args.name
        ),
    }
    println!("MCP is live at https://{}/mcp", state.hostname);
    Ok(ExitCode::from(0))
}

fn current_exe() -> Result<std::path::PathBuf, String> {
    std::env::current_exe().map_err(|e| format!("cannot find the forge-anything binary: {e}"))
}

fn run_stop(args: &LifecycleArgs) -> Result<ExitCode, (u8, String)> {
    let state = require_deploy(args, "stop")?;
    let backend = require_backend("stop")?;
    if !service::installed(backend, &args.name) {
        return Err(not_installed_error(args, "stop", &state));
    }
    let before = service::status(backend, &args.name);
    let watchdog_before = service::watchdog_status(backend, &args.name);
    service::stop(backend, &args.name).map_err(|e| (1, format!("stop: {e}")))?;
    for s in before {
        if s.state != ServiceState::Running {
            println!("{} is already stopped ({}).", s.role, s.name);
        } else {
            println!("stopped the {} service ({}).", s.role, s.name);
        }
    }
    // Disarm the watchdog too: a stopped deploy must stay stopped,
    // and the heal check must not revive its tunnel. (Even armed,
    // the heal check does nothing while the local server is down;
    // disarming is the operator's intent made explicit.)
    match service::stop_watchdog(backend, &args.name) {
        Ok(true) => println!("stopped the Watchdog service ({}).", watchdog_before.name),
        Ok(false) => {}
        Err(e) => eprintln!(
            "warning: the services are stopped, but the tunnel watchdog could not be disarmed ({e}); it will not restart the tunnel while the local server is down."
        ),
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
    let watchdog_before = service::watchdog_status(backend, &args.name);
    service::restart(backend, &args.name).map_err(|e| (1, format!("restart: {e}")))?;
    for s in before {
        if s.state == ServiceState::Running {
            println!("restarted the {} service ({}).", s.role, s.name);
        } else {
            println!("started the {} service ({}).", s.role, s.name);
        }
    }
    // Refresh and re-arm the watchdog, installing it first on a
    // deploy that predates it: `restart` is the fix `status`
    // points at for a dead tunnel, so it is also how an old
    // install picks the watchdog up.
    match current_exe().and_then(|exe| service::restart_watchdog(backend, &args.name, &exe)) {
        Ok(true) => println!(
            "installed the tunnel watchdog ({}), which revives a dead tunnel connection.",
            watchdog_before.name
        ),
        Ok(false) => println!("restarted the Watchdog service ({}).", watchdog_before.name),
        Err(e) => eprintln!(
            "warning: the services were restarted, but the tunnel watchdog could not be installed or armed ({e}); a dead tunnel connection will not revive itself. Redeploy to install it: forge-anything deploy --domain {} --name {}",
            state.hostname, args.name
        ),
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
    // Probe real connectivity, not just process state: cloudflared
    // can stay alive with a dead connection after a wifi drop, and
    // "Tunnel: running" alone would call that healthy. Both probes
    // run at once, each bounded, so status answers in seconds.
    let local_url = local_health_url(&state);
    let public_url = public_health_url(&state);
    let (local, public) = std::thread::scope(|scope| {
        let local = scope.spawn(|| probe_health(&local_url));
        let public = scope.spawn(|| probe_health(&public_url));
        (
            local.join().unwrap_or(Probe::Unreachable),
            public.join().unwrap_or(Probe::Unreachable),
        )
    });
    println!("{} (https://{}/mcp)", args.name, state.hostname);
    for s in service::status(backend, &args.name) {
        let probe = if s.role == "Tunnel" {
            format!(" (public health {public_url}: {})", public.describe())
        } else {
            format!(" (local health {local_url}: {})", local.describe())
        };
        println!("  {}: {}{}", s.role, s.state.word(), probe);
        if s.state == ServiceState::NotInstalled {
            println!("    ({} is not installed)", s.name);
        }
    }
    let watchdog = service::watchdog_status(backend, &args.name);
    println!("  {}: {}", watchdog.role, watchdog.state.word());
    if watchdog.state == ServiceState::NotInstalled {
        println!(
            "    ({} is not installed, so a dead tunnel connection will not revive itself; install it with: {})",
            watchdog.name,
            restart_hint(&args.name)
        );
    }
    println!("  {}", connection_line(local, public, &args.name));
    Ok(ExitCode::from(0))
}

/// The local health endpoint of a deploy, on loopback at the port
/// the deploy saved.
fn local_health_url(state: &DeployState) -> String {
    format!("http://127.0.0.1:{}/health", state.port)
}

/// The public health endpoint of a deploy, through the tunnel.
fn public_health_url(state: &DeployState) -> String {
    format!("https://{}/health", state.hostname)
}

/// One health probe's outcome, in plain words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Probe {
    /// HTTP 200: the endpoint answers.
    Ok,
    /// An HTTP error code answered (for example Cloudflare's 530
    /// when the tunnel has no live connection).
    Http(i32),
    /// Nothing answered: connection refused, DNS failure, timeout,
    /// or curl itself could not run.
    Unreachable,
}

impl Probe {
    fn describe(&self) -> String {
        match self {
            Probe::Ok => "answering, HTTP 200".to_string(),
            Probe::Http(code) => format!("HTTP {code}"),
            Probe::Unreachable => "not answering".to_string(),
        }
    }

    fn is_ok(&self) -> bool {
        matches!(self, Probe::Ok)
    }
}

/// Classify the HTTP code curl reported for a health probe. Curl
/// reports 0 (`000`) when nothing answered and the helper reports
/// -1 when curl could not run; both are "not answering", never an
/// HTTP error.
fn classify_probe(code: i32) -> Probe {
    match code {
        200 => Probe::Ok,
        1..=599 => Probe::Http(code),
        _ => Probe::Unreachable,
    }
}

fn probe_health(url: &str) -> Probe {
    classify_probe(curl_code_timeout(url, PROBE_TIMEOUT_SECS))
}

/// The restart command that fixes a disconnected deploy, with
/// `--name` only when the deploy is not the default one.
fn restart_hint(name: &str) -> String {
    if name == LIFECYCLE_NAME_DEFAULT {
        "forge-anything restart".to_string()
    } else {
        format!("forge-anything restart --name {name}")
    }
}

/// The plain-words Connection line for one pair of probe results:
/// connected when both endpoints answer, disconnected (with the
/// reason and the fix) when the endpoint does not answer, and
/// error when the probes contradict each other.
fn connection_line(local: Probe, public: Probe, name: &str) -> String {
    let fix = restart_hint(name);
    match (local, public) {
        (Probe::Ok, Probe::Ok) => {
            "Connection: connected (local and public health both answer)".to_string()
        }
        (Probe::Ok, public) => format!(
            "Connection: disconnected — the MCP server answers locally but the public URL does not ({}); the tunnel connection is dead. Fix: {fix}",
            public.describe()
        ),
        (local, Probe::Ok) => format!(
            "Connection: error — the public URL answers but the local MCP server does not ({}); something else may be serving the hostname, or the deploy port is stale. Fix: {fix}",
            local.describe()
        ),
        (local, public) => format!(
            "Connection: disconnected — the local MCP server does not answer ({}) and neither does the public URL ({}). Fix: {fix}",
            local.describe(),
            public.describe()
        ),
    }
}

/// What one heal check decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HealDecision {
    /// Restart only the tunnel service.
    RestartTunnel,
    /// Do nothing; the string says why, for the watchdog log.
    NoAction(&'static str),
}

/// The heal decision from two rounds of probes. The tunnel is
/// restarted only when the local server answered in both rounds,
/// the public endpoint failed in both rounds, and the tunnel
/// process is running: a running process with a dead connection is
/// the failure `Restart=always` cannot see. A stopped tunnel is
/// left alone (the operator stopped it, or the service manager
/// owns bringing it back), and a local server that does not answer
/// is never fixed by restarting the tunnel.
fn heal_decision(
    tunnel_running: bool,
    local_first: Probe,
    public_first: Probe,
    local_second: Probe,
    public_second: Probe,
) -> HealDecision {
    if !tunnel_running {
        return HealDecision::NoAction("the tunnel service is not running");
    }
    if !local_first.is_ok() || !local_second.is_ok() {
        return HealDecision::NoAction("the local MCP server does not answer");
    }
    if public_first.is_ok() || public_second.is_ok() {
        return HealDecision::NoAction("the public health endpoint answers");
    }
    HealDecision::RestartTunnel
}

/// `forge-anything tunnel-heal [--name <name>] [--install]`: the
/// watchdog's internal check. It is run by the timer/agent/task
/// `deploy` installs, not typed by hand, so a missing deploy, a
/// missing backend, or nothing installed is a quiet note and exit
/// 0 (the watchdog must not fail-loop after a deploy is removed),
/// and a healthy tunnel is one line for the log. Only a failed
/// tunnel restart exits 1. `--install` installs or refreshes the
/// watchdog definition and arms it, without probing; the upgrade
/// path runs it with the new binary so an existing install picks
/// the watchdog up.
pub fn run_tunnel_heal(args: &[String]) -> Result<ExitCode, (u8, String)> {
    let mut name = LIFECYCLE_NAME_DEFAULT.to_string();
    let mut install = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" => {
                print!("{}", help_text("tunnel-heal"));
                return Ok(ExitCode::from(0));
            }
            "--install" => install = true,
            "--name" => {
                i += 1;
                name = args.get(i).cloned().ok_or_else(|| {
                    (
                        1,
                        "tunnel-heal: --name needs a value (see --help)".to_string(),
                    )
                })?;
            }
            arg if arg.starts_with("--name=") => {
                name = arg.trim_start_matches("--name=").to_string();
            }
            arg => {
                return Err((
                    1,
                    format!("tunnel-heal: unknown option '{arg}' (see --help)"),
                ));
            }
        }
        i += 1;
    }
    let name = sanitize_name(&name).map_err(|e| (1, format!("tunnel-heal: {e}")))?;
    let state = match load_deploy_state(&name) {
        Ok(Some(state)) => state,
        Ok(None) => {
            println!("tunnel-heal: no deploy named '{name}'; nothing to heal.");
            return Ok(ExitCode::from(0));
        }
        Err(e) => return Err((1, format!("tunnel-heal: {e}"))),
    };
    let Some(backend) = service::detect() else {
        println!("tunnel-heal: no service backend on this machine; nothing to heal.");
        return Ok(ExitCode::from(0));
    };
    if !service::installed(backend, &name) {
        println!("tunnel-heal: deploy '{name}' is not installed as a service; nothing to heal.");
        return Ok(ExitCode::from(0));
    }
    if install {
        let exe = current_exe().map_err(|e| (1, format!("tunnel-heal: {e}")))?;
        return match service::ensure_watchdog(backend, &name, &exe) {
            Ok(true) => {
                println!(
                    "tunnel watchdog installed ({}) and armed; it revives a dead tunnel connection.",
                    service::watchdog_name(backend, &name)
                );
                Ok(ExitCode::from(0))
            }
            Ok(false) => {
                println!(
                    "tunnel watchdog already installed ({}); definition refreshed and armed.",
                    service::watchdog_name(backend, &name)
                );
                Ok(ExitCode::from(0))
            }
            Err(e) => Err((
                1,
                format!("tunnel-heal: could not install the watchdog: {e}"),
            )),
        };
    }
    let tunnel_running = service::status(backend, &name)
        .iter()
        .any(|s| s.role == "Tunnel" && s.state == ServiceState::Running);
    let local_url = local_health_url(&state);
    let public_url = public_health_url(&state);
    let local_first = probe_health(&local_url);
    let public_first = probe_health(&public_url);
    // Second round only when the first round could still mean a
    // dead tunnel: local answering, public failing, tunnel process
    // running. Anything else is decided without the wait.
    let (local_second, public_second) =
        if tunnel_running && local_first.is_ok() && !public_first.is_ok() {
            std::thread::sleep(heal_delay());
            (probe_health(&local_url), probe_health(&public_url))
        } else {
            (local_first, public_first)
        };
    match heal_decision(
        tunnel_running,
        local_first,
        public_first,
        local_second,
        public_second,
    ) {
        HealDecision::NoAction(reason) => {
            println!(
                "tunnel-heal: no action ({reason}; local {}, public {}).",
                local_second.describe(),
                public_second.describe()
            );
            Ok(ExitCode::from(0))
        }
        HealDecision::RestartTunnel => {
            println!(
                "tunnel-heal: the local MCP server answers but the public health endpoint failed twice ({}); restarting only the tunnel service.",
                public_second.describe()
            );
            service::restart_tunnel(backend, &name)
                .map_err(|e| (1, format!("tunnel-heal: {e}")))?;
            println!("tunnel-heal: tunnel service restarted.");
            Ok(ExitCode::from(0))
        }
    }
}

/// The wait between the heal check's two public probes.
fn heal_delay() -> Duration {
    let secs = std::env::var("FORGE_TUNNEL_HEAL_DELAY_SECS")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(HEAL_DELAY_SECS)
        .min(120);
    Duration::from_secs(secs)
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
             Services that already run are left alone. The tunnel\n\
             watchdog (which revives a tunnel whose process stayed\n\
             alive with a dead connection) is armed too, and installed\n\
             first when the deploy predates it. When no deploy by that\n\
             name exists, or nothing was installed as a service, the\n\
             command says so instead of deploying anything. See\n\
             docs/DEPLOY.md.\n"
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
             deploy (the MCP server and the tunnel) and disarms the\n\
             tunnel watchdog, so the deploy stays stopped. Services\n\
             that are already stopped are left alone. On macOS the\n\
             services are unloaded, so they stay stopped until `start`\n\
             loads them again. When no deploy by that name exists, or\n\
             nothing was installed as a service, the command says so\n\
             instead of deploying anything. See docs/DEPLOY.md.\n"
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
             that are stopped are started instead. The tunnel watchdog\n\
             is refreshed and re-armed too, and installed first when\n\
             the deploy predates it. When no deploy by that name\n\
             exists, or nothing was installed as a service, the command\n\
             says so instead of deploying anything. See docs/DEPLOY.md.\n"
        ),
        "tunnel-heal" => format!(
            "forge-anything tunnel-heal: revive a tunnel with a dead connection.\n\
             \n\
             Usage: forge-anything tunnel-heal [OPTIONS]\n\
             \n\
             Options:\n\
             \x20 --name <name>   Deploy name (default {LIFECYCLE_NAME_DEFAULT})\n\
             \x20 --install       Only install/refresh and arm the watchdog\n\
             \x20 --help          Show this help\n\
             \n\
             Internal command, run every two minutes by the watchdog\n\
             `deploy` installs (a systemd timer, a LaunchAgent, or a\n\
             repeating scheduled task). It probes the local and public\n\
             health endpoints; when the local MCP server answers but\n\
             the public endpoint fails on two probes about ten seconds\n\
             apart and the tunnel process is running, it restarts only\n\
             the tunnel service. That is the wifi-drop case: cloudflared\n\
             stays alive with a dead connection, so the service manager\n\
             never restarts it. See docs/DEPLOY.md.\n"
        ),
        _ => format!(
            "forge-anything status: show whether the deployed services run and answer.\n\
             \n\
             Usage: forge-anything status [OPTIONS]\n\
             \n\
             Options:\n\
             \x20 --name <name>   Deploy name (default {LIFECYCLE_NAME_DEFAULT})\n\
             \x20 --help          Show this help\n\
             \n\
             Prints each service for the named deploy in plain words\n\
             (running, stopped, failed, not installed) plus the public\n\
             URL, and probes real connectivity: the local health\n\
             endpoint and the public one, each with a short timeout. A\n\
             tunnel process can be running while its connection is\n\
             dead (for example after a wifi drop, when the public\n\
             health endpoint answers HTTP 530), so the probe results\n\
             and the Connection line (connected, disconnected, or\n\
             error, with the reason and the fix) say whether the\n\
             endpoint actually answers. Exits 0 whenever it could\n\
             answer, even when a service is stopped or disconnected.\n\
             When no deploy by that name exists, or nothing was\n\
             installed as a service, the command says so instead of\n\
             deploying anything. See docs/DEPLOY.md.\n"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_classification_reads_curl_codes() {
        assert_eq!(classify_probe(200), Probe::Ok);
        // Cloudflare's dead-tunnel answer.
        assert_eq!(classify_probe(530), Probe::Http(530));
        assert_eq!(classify_probe(404), Probe::Http(404));
        assert_eq!(classify_probe(503), Probe::Http(503));
        // Curl's 000 and the helper's -1 both mean nothing answered.
        assert_eq!(classify_probe(0), Probe::Unreachable);
        assert_eq!(classify_probe(-1), Probe::Unreachable);
        assert_eq!(Probe::Ok.describe(), "answering, HTTP 200");
        assert_eq!(Probe::Http(530).describe(), "HTTP 530");
        assert_eq!(Probe::Unreachable.describe(), "not answering");
    }

    #[test]
    fn connection_line_names_the_state_reason_and_fix() {
        let connected = connection_line(Probe::Ok, Probe::Ok, LIFECYCLE_NAME_DEFAULT);
        assert!(connected.contains("Connection: connected"), "{connected}");

        // The wifi-drop case: server fine locally, tunnel dead.
        let dead = connection_line(Probe::Ok, Probe::Http(530), LIFECYCLE_NAME_DEFAULT);
        assert!(dead.contains("Connection: disconnected"), "{dead}");
        assert!(dead.contains("HTTP 530"), "{dead}");
        assert!(dead.contains("Fix: forge-anything restart"), "{dead}");
        assert!(!dead.contains("--name"), "{dead}");

        let silent = connection_line(Probe::Ok, Probe::Unreachable, "work");
        assert!(silent.contains("Connection: disconnected"), "{silent}");
        assert!(silent.contains("not answering"), "{silent}");
        assert!(
            silent.contains("Fix: forge-anything restart --name work"),
            "{silent}"
        );

        let down = connection_line(Probe::Unreachable, Probe::Http(530), LIFECYCLE_NAME_DEFAULT);
        assert!(down.contains("Connection: disconnected"), "{down}");
        assert!(down.contains("local MCP server does not answer"), "{down}");

        let contradiction = connection_line(Probe::Unreachable, Probe::Ok, LIFECYCLE_NAME_DEFAULT);
        assert!(
            contradiction.contains("Connection: error"),
            "{contradiction}"
        );
    }

    #[test]
    fn heal_decision_restarts_only_a_dead_tunnel() {
        // Local answers, public fails twice, tunnel process running:
        // the dead-connection case.
        assert_eq!(
            heal_decision(
                true,
                Probe::Ok,
                Probe::Http(530),
                Probe::Ok,
                Probe::Http(530)
            ),
            HealDecision::RestartTunnel
        );
        assert_eq!(
            heal_decision(
                true,
                Probe::Ok,
                Probe::Unreachable,
                Probe::Ok,
                Probe::Unreachable
            ),
            HealDecision::RestartTunnel
        );
        // One public failure is a flap, not a dead tunnel.
        assert!(matches!(
            heal_decision(true, Probe::Ok, Probe::Http(530), Probe::Ok, Probe::Ok),
            HealDecision::NoAction(_)
        ));
        assert!(matches!(
            heal_decision(true, Probe::Ok, Probe::Ok, Probe::Ok, Probe::Ok),
            HealDecision::NoAction(_)
        ));
        // Restarting the tunnel cannot fix a local server that is down.
        assert!(matches!(
            heal_decision(
                true,
                Probe::Unreachable,
                Probe::Http(530),
                Probe::Unreachable,
                Probe::Http(530)
            ),
            HealDecision::NoAction(_)
        ));
        assert!(matches!(
            heal_decision(
                true,
                Probe::Ok,
                Probe::Http(530),
                Probe::Unreachable,
                Probe::Http(530)
            ),
            HealDecision::NoAction(_)
        ));
        // A stopped tunnel stays stopped: operator intent and the
        // service manager own that state.
        assert!(matches!(
            heal_decision(
                false,
                Probe::Ok,
                Probe::Http(530),
                Probe::Ok,
                Probe::Http(530)
            ),
            HealDecision::NoAction(_)
        ));
    }
}
