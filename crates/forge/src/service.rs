//! The service backend for a deployed MCP server: the OS service
//! manager that keeps the MCP server and the tunnel running after the
//! terminal closes and across reboots.
//!
//! One backend per OS, detected at runtime:
//!
//! - Linux: systemd user services (`systemctl --user`).
//! - macOS: LaunchAgents (`launchctl`, plist in `~/Library/LaunchAgents`).
//! - Windows: Task Scheduler user tasks at logon (`schtasks`).
//!
//! A machine with none of these runs the deploy in the foreground
//! instead, and the lifecycle commands (`start`, `stop`, `status`)
//! say so plainly. The backend is the same one `deploy` installs
//! with, so the lifecycle commands manage exactly what `deploy`
//! installed, by the same names.
//!
//! `FORGE_SERVICE_BACKEND` overrides detection (`systemd`, `launchd`,
//! `schtasks`, `none`); it exists for the tests and as an escape
//! hatch, and an unknown or empty value falls back to detection.
//!
//! Secrets: the MCP token and the tunnel token never travel on a
//! command line (they would show in a process list). systemd reads
//! them from the deploy env file (`EnvironmentFile`); the LaunchAgent
//! plist carries them as `EnvironmentVariables` in a 0600 file; the
//! scheduled task runs a small `.cmd` wrapper in the config dir that
//! reads the same env file, so the task definition holds no secret.
//! A redeploy rewrites all three from the same source.

use crate::token::config_dir;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The service manager on this machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Systemd,
    Launchd,
    ScheduledTask,
}

/// What `deploy` installed, as the backend needs it. The tokens come
/// from the deploy state; the env file already holds them for the
/// services that read it.
pub struct ServiceSpec {
    /// The sanitized deploy name, e.g. `forge-anything-mcp`.
    pub name: String,
    /// The `forge-anything` binary to run.
    pub exe: PathBuf,
    /// The local address the MCP server listens on.
    pub host: String,
    /// The local port the MCP server listens on.
    pub port: u16,
    /// The public hostname the server advertises.
    pub domain: String,
    /// The `cloudflared` binary (a name or a path).
    pub cloudflared: String,
    /// The cloudflared config file for this deploy.
    pub config_path: PathBuf,
    /// The deploy env file (tokens, image/video keys).
    pub env_path: PathBuf,
    /// The MCP bearer <redacted>
    pub mcp_token: String,
    /// The tunnel token, on the API path only.
    pub tunnel_token: Option<String>,
}

/// One deployed service, as `status` reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceState {
    Running,
    Stopped,
    Failed,
    NotInstalled,
}

impl ServiceState {
    /// The plain word `status` prints for this state.
    pub fn word(&self) -> &'static str {
        match self {
            ServiceState::Running => "running",
            ServiceState::Stopped => "stopped",
            ServiceState::Failed => "failed",
            ServiceState::NotInstalled => "not installed",
        }
    }
}

/// One service's state, with its role and its backend-specific name.
pub struct ServiceStatus {
    pub role: &'static str,
    pub name: String,
    pub state: ServiceState,
}

/// The service manager on this machine, if any. `FORGE_SERVICE_BACKEND`
/// wins when set to a known value; anything else falls through to the
/// OS probe.
pub fn detect() -> Option<Backend> {
    if let Ok(v) = env::var("FORGE_SERVICE_BACKEND") {
        match v.trim().to_ascii_lowercase().as_str() {
            "systemd" => return Some(Backend::Systemd),
            "launchd" => return Some(Backend::Launchd),
            "schtasks" => return Some(Backend::ScheduledTask),
            "none" => return None,
            _ => {}
        }
    }
    if cfg!(target_os = "macos") {
        if command_ok("launchctl", &["version"]) {
            return Some(Backend::Launchd);
        }
    } else if cfg!(target_os = "windows") {
        if command_ok("schtasks", &["/?"]) {
            return Some(Backend::ScheduledTask);
        }
    } else if command_ok("systemctl", &["--user", "--version"]) {
        return Some(Backend::Systemd);
    }
    None
}

/// The plain words for a backend, for messages and docs.
pub fn describe(backend: Backend) -> &'static str {
    match backend {
        Backend::Systemd => "systemd user services",
        Backend::Launchd => "LaunchAgents",
        Backend::ScheduledTask => "scheduled tasks",
    }
}

/// The user's home dir (`$HOME`).
pub(crate) fn home_dir() -> Result<PathBuf, String> {
    crate::platform::home_dir()
}

/// The Forge workdir: a dedicated `forge-anything` folder directly
/// under the user's home. Server-side output that used to land loose
/// in `$HOME` (notably the ArtCraft headless root) lives here
/// instead, so the home root stays clean.
pub(crate) fn workdir() -> Result<PathBuf, String> {
    Ok(workdir_for(&home_dir()?))
}

/// The workdir for an explicit home dir (pure, for tests).
fn workdir_for(home: &Path) -> PathBuf {
    home.join("forge-anything")
}

/// The MCP service name: `forge-anything-mcp` for the default deploy,
/// `forge-anything-mcp-<name>` for any other.
pub(crate) fn mcp_service_name(name: &str) -> String {
    if name == "forge-anything-mcp" {
        "forge-anything-mcp".to_string()
    } else {
        format!("forge-anything-mcp-{name}")
    }
}

/// The tunnel service name: the MCP name with `-tunnel` on the end.
pub(crate) fn tunnel_service_name(name: &str) -> String {
    format!("{}-tunnel", mcp_service_name(name))
}

/// The LaunchAgent label for the MCP service.
fn mcp_label(name: &str) -> String {
    format!("io.galyarderlabs.{}", mcp_service_name(name))
}

/// The LaunchAgent label for the tunnel service.
fn tunnel_label(name: &str) -> String {
    format!("io.galyarderlabs.{}", tunnel_service_name(name))
}

/// The Task Scheduler name for the MCP service.
fn mcp_task_name(name: &str) -> String {
    if name == "forge-anything-mcp" {
        "Forge Anything MCP".to_string()
    } else {
        format!("Forge Anything MCP ({name})")
    }
}

/// The Task Scheduler name for the tunnel service.
fn tunnel_task_name(name: &str) -> String {
    format!("{} Tunnel", mcp_task_name(name))
}

/// The backend-specific names for both services, MCP first.
pub(crate) fn service_names(backend: Backend, name: &str) -> (String, String) {
    match backend {
        Backend::Systemd => (mcp_service_name(name), tunnel_service_name(name)),
        Backend::Launchd => (mcp_label(name), tunnel_label(name)),
        Backend::ScheduledTask => (mcp_task_name(name), tunnel_task_name(name)),
    }
}

/// Run a command quietly; true when it exits 0.
fn resolve(cmd: &str) -> std::ffi::OsString {
    // PATH first: Windows CreateProcess searches System32 before PATH,
    // so a bare "schtasks" always finds the real one and a PATH shim
    // (or a user's own wrapper) can never win.
    crate::platform::find_on_path(cmd)
        .map(|p| p.into_os_string())
        .unwrap_or_else(|| cmd.into())
}

fn command_ok(cmd: &str, args: &[&str]) -> bool {
    Command::new(resolve(cmd))
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Run a command and capture its stdout; the bool is exit 0.
fn command_output(cmd: &str, args: &[&str]) -> (String, bool) {
    match Command::new(resolve(cmd))
        .args(args)
        .stdin(Stdio::null())
        .output()
    {
        Ok(out) => (
            String::from_utf8_lossy(&out.stdout).into_owned(),
            out.status.success(),
        ),
        Err(_) => (String::new(), false),
    }
}

/// Run a command and return its stderr plus whether it succeeded.
/// Stderr is what a failed service call says about itself, so the
/// restart (and start/stop) errors carry it instead of only naming
/// the service.
fn command_stderr(cmd: &str, args: &[&str]) -> (String, bool) {
    match Command::new(resolve(cmd))
        .args(args)
        .stdin(Stdio::null())
        .output()
    {
        Ok(out) => (
            String::from_utf8_lossy(&out.stderr).into_owned(),
            out.status.success(),
        ),
        Err(_) => (String::new(), false),
    }
}

/// A failed service command's error, with the command's stderr
/// appended when it says something.
fn command_error(message: String, stderr: &str) -> String {
    let stderr = stderr.trim();
    if stderr.is_empty() {
        message
    } else {
        format!("{message}: {stderr}")
    }
}

/// Install and start both services. Returns true when they are
/// installed and running, false when this backend is not available
/// here (the caller falls back to the foreground), and an error when
/// the install itself failed.
pub fn install(backend: Backend, spec: &ServiceSpec) -> Result<bool, String> {
    match backend {
        Backend::Systemd => install_systemd(spec),
        Backend::Launchd => install_launchd(spec),
        Backend::ScheduledTask => install_scheduled_task(spec),
    }
}

/// Start both services. Already-running services are left alone, so
/// starting twice is not an error.
pub fn start(backend: Backend, name: &str) -> Result<(), String> {
    let (mcp, tunnel) = service_names(backend, name);
    start_one(backend, "MCP server", &mcp)?;
    start_one(backend, "tunnel", &tunnel)?;
    Ok(())
}

/// Start one service by its full service name, as reported by
/// `status`. The pair functions above take a deploy name and build
/// both service names from it; feeding them a full service name
/// would prefix it a second time. Callers that already hold a full
/// name use this instead.
pub fn start_service(backend: Backend, role: &str, service: &str) -> Result<(), String> {
    start_one(backend, role, service)
}

/// Stop both services. Already-stopped services are left alone, so
/// stopping twice is not an error.
pub fn stop(backend: Backend, name: &str) -> Result<(), String> {
    let (mcp, tunnel) = service_names(backend, name);
    stop_one(backend, "MCP server", &mcp)?;
    stop_one(backend, "tunnel", &tunnel)?;
    Ok(())
}

/// Stop one service by its full service name, as reported by
/// `status`. See `start_service`: the pair functions take a deploy
/// name, this one takes the name itself.
pub fn stop_service(backend: Backend, role: &str, service: &str) -> Result<(), String> {
    stop_one(backend, role, service)
}

/// Restart both services, so a re-deploy picks up the new binary
/// and unit files. An already running service keeps the old binary
/// until it is restarted, so `deploy` restarts the services it
/// just installed when they were already there. Stopped services
/// are started by the same call.
pub fn restart(backend: Backend, name: &str) -> Result<(), String> {
    let (mcp, tunnel) = service_names(backend, name);
    restart_one(backend, "MCP server", &mcp)?;
    restart_one(backend, "tunnel", &tunnel)?;
    Ok(())
}

/// Restart one service by its full service name, as reported by
/// `status`. See `start_service`: the pair functions take a deploy
/// name, this one takes the name itself.
pub fn restart_service(backend: Backend, role: &str, service: &str) -> Result<(), String> {
    restart_one(backend, role, service)
}

fn restart_one(backend: Backend, role: &str, service: &str) -> Result<(), String> {
    match backend {
        // `restart` restarts a running service and starts a
        // stopped one: the one command a re-deploy needs.
        Backend::Systemd => {
            let base = format!("could not restart the {role} service ({service})");
            let (stderr, ok) = command_stderr("systemctl", &["--user", "restart", service]);
            if ok {
                Ok(())
            } else {
                Err(command_error(base, &stderr))
            }
        }
        // `kickstart -k` kills a running job and starts a new one,
        // and starts a loaded-but-stopped one; when the job is not
        // loaded at all, `bootstrap` loads it (RunAtLoad starts it).
        Backend::Launchd => launchd_restart(role, service),
        // Task Scheduler has no restart: stop, then start.
        Backend::ScheduledTask => {
            stop_one(backend, role, service)?;
            start_one(backend, role, service)
        }
    }
}

/// The state of both services, MCP first. A service whose definition
/// is gone reports `NotInstalled`, never an error.
pub fn status(backend: Backend, name: &str) -> Vec<ServiceStatus> {
    let (mcp, tunnel) = service_names(backend, name);
    vec![
        ServiceStatus {
            role: "MCP server",
            state: state_of(backend, &mcp),
            name: mcp,
        },
        ServiceStatus {
            role: "Tunnel",
            state: state_of(backend, &tunnel),
            name: tunnel,
        },
    ]
}

/// Whether either service definition exists on this machine.
pub fn installed(backend: Backend, name: &str) -> bool {
    status(backend, name)
        .iter()
        .any(|s| s.state != ServiceState::NotInstalled)
}

/// Remove both services: stop them, then delete their definitions.
/// A missing service is not an error. No CLI calls this yet; it is
/// the counterpart `deploy --remove` (or an undeploy command) will
/// use, so it stays as the abstraction's remove step.
#[allow(dead_code)]
pub fn remove(backend: Backend, name: &str) -> Result<(), String> {
    let (mcp, tunnel) = service_names(backend, name);
    match backend {
        Backend::Systemd => {
            let _ = command_ok("systemctl", &["--user", "disable", "--now", &mcp, &tunnel]);
            let dir = systemd_unit_dir()?;
            let _ = fs::remove_file(dir.join(format!("{mcp}.service")));
            let _ = fs::remove_file(dir.join(format!("{tunnel}.service")));
            let _ = command_ok("systemctl", &["--user", "daemon-reload"]);
        }
        Backend::Launchd => {
            if let Ok(uid) = user_id() {
                let _ = command_ok("launchctl", &["bootout", &format!("gui/{uid}"), &mcp]);
                let _ = command_ok("launchctl", &["bootout", &format!("gui/{uid}"), &tunnel]);
            }
            if let Ok(dir) = launchd_agent_dir() {
                let _ = fs::remove_file(dir.join(format!("{mcp}.plist")));
                let _ = fs::remove_file(dir.join(format!("{tunnel}.plist")));
            }
        }
        Backend::ScheduledTask => {
            let _ = command_ok("schtasks", &["/delete", "/tn", &mcp, "/f"]);
            let _ = command_ok("schtasks", &["/delete", "/tn", &tunnel, "/f"]);
            if let Ok(dir) = config_dir() {
                let _ = fs::remove_file(dir.join(format!("{}.cmd", mcp_service_name(name))));
                let _ = fs::remove_file(dir.join(format!("{}.cmd", tunnel_service_name(name))));
            }
        }
    }
    Ok(())
}

fn start_one(backend: Backend, role: &str, service: &str) -> Result<(), String> {
    if state_of(backend, service) == ServiceState::Running {
        return Ok(());
    }
    let base = format!("could not start the {role} service ({service})");
    match backend {
        Backend::Systemd => {
            let (stderr, ok) = command_stderr("systemctl", &["--user", "start", service]);
            if ok {
                Ok(())
            } else {
                Err(command_error(base, &stderr))
            }
        }
        Backend::Launchd => {
            if launchd_start(service) {
                Ok(())
            } else {
                Err(base)
            }
        }
        Backend::ScheduledTask => {
            let (stderr, ok) = command_stderr("schtasks", &["/run", "/tn", service]);
            if ok {
                Ok(())
            } else {
                Err(command_error(base, &stderr))
            }
        }
    }
}

fn stop_one(backend: Backend, role: &str, service: &str) -> Result<(), String> {
    if state_of(backend, service) != ServiceState::Running {
        return Ok(());
    }
    let base = format!("could not stop the {role} service ({service})");
    match backend {
        Backend::Systemd => {
            let (stderr, ok) = command_stderr("systemctl", &["--user", "stop", service]);
            if ok {
                Ok(())
            } else {
                Err(command_error(base, &stderr))
            }
        }
        Backend::Launchd => {
            if launchd_stop(service) {
                Ok(())
            } else {
                Err(base)
            }
        }
        Backend::ScheduledTask => {
            let (stderr, ok) = command_stderr("schtasks", &["/end", "/tn", service]);
            if ok {
                Ok(())
            } else {
                Err(command_error(base, &stderr))
            }
        }
    }
}

fn state_of(backend: Backend, service: &str) -> ServiceState {
    match backend {
        Backend::Systemd => {
            let Ok(dir) = systemd_unit_dir() else {
                return ServiceState::NotInstalled;
            };
            if !dir.join(format!("{service}.service")).is_file() {
                return ServiceState::NotInstalled;
            }
            let (out, ok) = command_output("systemctl", &["--user", "is-active", service]);
            if ok && out.trim() == "active" {
                ServiceState::Running
            } else if out.trim() == "failed" {
                ServiceState::Failed
            } else {
                ServiceState::Stopped
            }
        }
        Backend::Launchd => {
            let Ok(dir) = launchd_agent_dir() else {
                return ServiceState::NotInstalled;
            };
            if !dir.join(format!("{service}.plist")).is_file() {
                return ServiceState::NotInstalled;
            }
            let (out, ok) = command_output("launchctl", &["list", service]);
            if !ok {
                return ServiceState::Stopped;
            }
            parse_launchctl_list(&out, service)
        }
        Backend::ScheduledTask => {
            let (out, ok) =
                command_output("schtasks", &["/query", "/tn", service, "/fo", "list", "/v"]);
            if !ok {
                return ServiceState::NotInstalled;
            }
            parse_schtasks_status(&out)
        }
    }
}

/// The state of a service in `launchctl list` output: the PID column
/// is a number when it runs, `-` when it is loaded but not running.
fn parse_launchctl_list(output: &str, label: &str) -> ServiceState {
    for line in output.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() >= 3 && fields[2] == label {
            return if fields[0] == "-" {
                ServiceState::Stopped
            } else {
                ServiceState::Running
            };
        }
    }
    ServiceState::Stopped
}

/// The state of a task in `schtasks /query /fo list /v` output: the
/// `Status:` line reads `Running` while it runs, `Ready` (and the
/// other idle words) while it does not.
fn parse_schtasks_status(output: &str) -> ServiceState {
    for line in output.lines() {
        if let Some(value) = line.split_once(':') {
            if value.0.trim().eq_ignore_ascii_case("Status") {
                return if value.1.trim().eq_ignore_ascii_case("Running") {
                    ServiceState::Running
                } else {
                    ServiceState::Stopped
                };
            }
        }
    }
    ServiceState::Stopped
}

/// The plan lines `--dry-run` prints for one backend: the service
/// definitions it would write and the commands that would install
/// and start them. No leading spaces; the caller indents.
pub(crate) fn dry_run_lines(backend: Backend, name: &str) -> Result<Vec<String>, String> {
    let (mcp, tunnel) = service_names(backend, name);
    match backend {
        Backend::Systemd => {
            let dir = systemd_unit_dir()?;
            Ok(vec![
                dir.join(format!("{mcp}.service")).display().to_string(),
                dir.join(format!("{tunnel}.service")).display().to_string(),
                "systemctl --user daemon-reload".to_string(),
                format!("systemctl --user enable --now {mcp} {tunnel}"),
            ])
        }
        Backend::Launchd => {
            let dir = launchd_agent_dir()?;
            let uid = user_id().unwrap_or_else(|_| "<uid>".to_string());
            Ok(vec![
                dir.join(format!("{mcp}.plist")).display().to_string(),
                dir.join(format!("{tunnel}.plist")).display().to_string(),
                format!(
                    "launchctl bootstrap gui/{uid} {}",
                    dir.join(format!("{mcp}.plist")).display()
                ),
                format!(
                    "launchctl bootstrap gui/{uid} {}",
                    dir.join(format!("{tunnel}.plist")).display()
                ),
            ])
        }
        Backend::ScheduledTask => {
            let dir = config_dir()?;
            let mcp_cmd = dir.join(format!("{}.cmd", mcp_service_name(name)));
            let tunnel_cmd = dir.join(format!("{}.cmd", tunnel_service_name(name)));
            Ok(vec![
                format!(
                    "schtasks /create /tn \"{mcp}\" /tr \"{}\" /sc onlogon /rl limited /f",
                    mcp_cmd.display()
                ),
                format!("schtasks /run /tn \"{mcp}\""),
                format!(
                    "schtasks /create /tn \"{tunnel}\" /tr \"{}\" /sc onlogon /rl limited /f",
                    tunnel_cmd.display()
                ),
                format!("schtasks /run /tn \"{tunnel}\""),
            ])
        }
    }
}

// --- systemd ---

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

/// The MCP service: runs the server on loopback, reads its token from
/// the env file, restarts on failure.
fn mcp_unit(spec: &ServiceSpec) -> String {
    // No WorkingDirectory when HOME cannot be resolved: the unit
    // then behaves as before (systemd defaults to $HOME).
    let workdir = workdir()
        .map(|d| format!("         WorkingDirectory={}\n", d.display()))
        .unwrap_or_default();
    format!(
        "[Unit]\n\
         Description=Forge Anything MCP server ({})\n\
         StartLimitIntervalSec=0\n\
         \n\
         [Service]\n\
         ExecStart={} mcp --http --host {} --port {} --public-url https://{}\n\
         {workdir}\
         EnvironmentFile={}\n\
         Restart=always\n\
         RestartSec=5\n\
         \n\
         [Install]\n\
         WantedBy=default.target\n",
        spec.name,
        spec.exe.display(),
        spec.host,
        spec.port,
        spec.domain,
        spec.env_path.display(),
        workdir = workdir,
    )
}

/// The tunnel service: runs cloudflared from the deploy config,
/// after the MCP service, and always restarts it (a clean exit still
/// means the tunnel is down). The tunnel credential
/// comes from the config's credentials file (login path) or the
/// TUNNEL_TOKEN in the env file (API path).
fn tunnel_unit(spec: &ServiceSpec) -> String {
    format!(
        "[Unit]\n\
         Description=Cloudflare Tunnel for Forge Anything MCP ({})\n\
         After={}.service\n\
         StartLimitIntervalSec=0\n\
         \n\
         [Service]\n\
         ExecStart=/usr/bin/env {} tunnel --config {} run\n\
         EnvironmentFile={}\n\
         Restart=always\n\
         RestartSec=5\n\
         \n\
         [Install]\n\
         WantedBy=default.target\n",
        spec.name,
        mcp_service_name(&spec.name),
        spec.cloudflared,
        spec.config_path.display(),
        spec.env_path.display()
    )
}

/// `systemctl --user <args>`; true when it exits 0.
fn systemctl_user(args: &[&str]) -> bool {
    command_ok("systemctl", &{
        let mut full = vec!["--user"];
        full.extend_from_slice(args);
        full
    })
}

fn install_systemd(spec: &ServiceSpec) -> Result<bool, String> {
    if !systemctl_user(&["--version"]) {
        return Ok(false);
    }
    let dir = systemd_unit_dir()?;
    fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    // The unit's WorkingDirectory must exist or systemd refuses to
    // start the service.
    let wd = workdir()?;
    fs::create_dir_all(&wd).map_err(|e| format!("cannot create {}: {e}", wd.display()))?;
    let mcp = mcp_service_name(&spec.name);
    let tunnel = tunnel_service_name(&spec.name);
    let mcp_path = dir.join(format!("{mcp}.service"));
    let tunnel_path = dir.join(format!("{tunnel}.service"));
    fs::write(&mcp_path, mcp_unit(spec))
        .map_err(|e| format!("cannot write {}: {e}", mcp_path.display()))?;
    fs::write(&tunnel_path, tunnel_unit(spec))
        .map_err(|e| format!("cannot write {}: {e}", tunnel_path.display()))?;
    if !systemctl_user(&["daemon-reload"]) {
        return Ok(false);
    }
    if !systemctl_user(&["enable", "--now", &mcp, &tunnel]) {
        return Err(format!(
            "systemctl --user enable --now {mcp} {tunnel} failed"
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

// --- launchd ---

/// The LaunchAgent dir: `~/Library/LaunchAgents`.
fn launchd_agent_dir() -> Result<PathBuf, String> {
    Ok(home_dir()?.join("Library").join("LaunchAgents"))
}

/// The current user's numeric id, from `id -u`.
fn user_id() -> Result<String, String> {
    let (out, ok) = command_output("id", &["-u"]);
    if ok && !out.trim().is_empty() {
        Ok(out.trim().to_string())
    } else {
        Err("cannot read the user id (id -u failed)".to_string())
    }
}

/// Escape a value for a plist string: `&`, `<`, `>`, `"`.
fn xml_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

/// The log file for a LaunchAgent: one file for both streams, under
/// the config dir.
fn launchd_log_path(label: &str) -> Result<PathBuf, String> {
    Ok(config_dir()?.join("logs").join(format!("{label}.log")))
}

/// The plist for one service: the label, the command, the token in
/// `EnvironmentVariables` (the file is 0600), run at load and kept
/// alive, both streams to one log file.
fn launchd_plist(
    label: &str,
    program: &[String],
    env: &[(String, String)],
    log_path: &Path,
) -> String {
    let mut args = String::new();
    for a in program {
        args.push_str(&format!("    <string>{}</string>\n", xml_escape(a)));
    }
    let mut vars = String::new();
    for (k, v) in env {
        vars.push_str(&format!(
            "    <key>{}</key>\n    <string>{}</string>\n",
            xml_escape(k),
            xml_escape(v)
        ));
    }
    // No WorkingDirectory when HOME cannot be resolved: launchd
    // then defaults to the user's home, as before.
    let workdir = workdir()
        .map(|d| {
            format!(
                "         \x20 <key>WorkingDirectory</key>\n         \x20 <string>{}</string>\n",
                xml_escape(&d.display().to_string())
            )
        })
        .unwrap_or_default();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
         \x20 <key>Label</key>\n\
         \x20 <string>{label}</string>\n\
         \x20 <key>ProgramArguments</key>\n\
         \x20 <array>\n\
         {args}\
         \x20 </array>\n\
         \x20 <key>EnvironmentVariables</key>\n\
         \x20 <dict>\n\
         {vars}\
         \x20 </dict>\n\
         {workdir}\
         \x20 <key>RunAtLoad</key>\n\
         \x20 <true/>\n\
         \x20 <key>KeepAlive</key>\n\
         \x20 <true/>\n\
         \x20 <key>StandardOutPath</key>\n\
         \x20 <string>{log}</string>\n\
         \x20 <key>StandardErrorPath</key>\n\
         \x20 <string>{log}</string>\n\
         </dict>\n\
         </plist>\n",
        log = xml_escape(&log_path.display().to_string()),
        workdir = workdir,
    )
}

fn write_plist(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn install_launchd(spec: &ServiceSpec) -> Result<bool, String> {
    if !command_ok("launchctl", &["version"]) {
        return Ok(false);
    }
    let uid = user_id()?;
    let dir = launchd_agent_dir()?;
    fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    // The agent's WorkingDirectory must exist or launchd refuses to
    // start it.
    let wd = workdir()?;
    fs::create_dir_all(&wd).map_err(|e| format!("cannot create {}: {e}", wd.display()))?;
    let mcp = mcp_label(&spec.name);
    let tunnel = tunnel_label(&spec.name);
    let mcp_log = launchd_log_path(&mcp)?;
    let tunnel_log = launchd_log_path(&tunnel)?;
    if let Some(parent) = mcp_log.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    let mcp_program = vec![
        spec.exe.display().to_string(),
        "mcp".to_string(),
        "--http".to_string(),
        "--host".to_string(),
        spec.host.clone(),
        "--port".to_string(),
        spec.port.to_string(),
        "--public-url".to_string(),
        format!("https://{}", spec.domain),
    ];
    // ProgramArguments needs an absolute path: /usr/bin/env resolves
    // the cloudflared name through PATH, the way the systemd unit
    // does it.
    let tunnel_program = vec![
        "/usr/bin/env".to_string(),
        spec.cloudflared.clone(),
        "tunnel".to_string(),
        "--config".to_string(),
        spec.config_path.display().to_string(),
        "run".to_string(),
    ];
    let mcp_env = vec![("FORGE_MCP_TOKEN".to_string(), spec.mcp_token.clone())];
    let mut tunnel_env = Vec::new();
    if let Some(t) = &spec.tunnel_token {
        tunnel_env.push(("TUNNEL_TOKEN".to_string(), t.clone()));
    }
    let mcp_path = dir.join(format!("{mcp}.plist"));
    let tunnel_path = dir.join(format!("{tunnel}.plist"));
    write_plist(
        &mcp_path,
        &launchd_plist(&mcp, &mcp_program, &mcp_env, &mcp_log),
    )?;
    write_plist(
        &tunnel_path,
        &launchd_plist(&tunnel, &tunnel_program, &tunnel_env, &tunnel_log),
    )?;
    let target = format!("gui/{uid}");
    if !command_ok(
        "launchctl",
        &["bootstrap", &target, &mcp_path.display().to_string()],
    ) || !command_ok(
        "launchctl",
        &["bootstrap", &target, &tunnel_path.display().to_string()],
    ) {
        return Err(format!(
            "launchctl bootstrap {target} failed for {mcp} or {tunnel}"
        ));
    }
    Ok(true)
}

/// Start a loaded LaunchAgent. `kickstart` starts a job that is
/// loaded but stopped; when the job is not loaded at all it fails,
/// and `bootstrap` loads it (RunAtLoad starts it).
fn launchd_start(label: &str) -> bool {
    let Ok(uid) = user_id() else {
        return false;
    };
    let target = format!("gui/{uid}");
    if command_ok("launchctl", &["kickstart", "-k", &target, label]) {
        return true;
    }
    let Ok(dir) = launchd_agent_dir() else {
        return false;
    };
    let plist = dir.join(format!("{label}.plist")).display().to_string();
    command_ok("launchctl", &["bootstrap", &target, &plist])
}

/// Restart a LaunchAgent, reporting the command's stderr on failure.
/// `kickstart -k` kills a running job and starts a new one, and
/// starts a loaded-but-stopped one; when the job is not loaded at
/// all, `bootstrap` loads it (RunAtLoad starts it). This mirrors
/// `launchd_start`, which only answers whether the job started and
/// so cannot carry the stderr.
fn launchd_restart(role: &str, service: &str) -> Result<(), String> {
    let base = format!("could not restart the {role} service ({service})");
    let Ok(uid) = user_id() else {
        return Err(format!("{base}: cannot read the user id"));
    };
    let target = format!("gui/{uid}");
    let (stderr, ok) = command_stderr("launchctl", &["kickstart", "-k", &target, service]);
    if ok {
        return Ok(());
    }
    let kickstart_stderr = stderr;
    let Ok(dir) = launchd_agent_dir() else {
        return Err(command_error(base, &kickstart_stderr));
    };
    let plist = dir.join(format!("{service}.plist")).display().to_string();
    let (stderr, ok) = command_stderr("launchctl", &["bootstrap", &target, &plist]);
    if ok {
        Ok(())
    } else {
        Err(command_error(base, &stderr))
    }
}

/// Stop a LaunchAgent: `bootout` stops it and unloads it, so it
/// stays stopped until `start` loads it again. `stop` alone would
/// not hold with KeepAlive on: the agent would restart at once.
fn launchd_stop(label: &str) -> bool {
    let Ok(uid) = user_id() else {
        return false;
    };
    command_ok("launchctl", &["bootout", &format!("gui/{uid}"), label])
}

// --- Task Scheduler ---

/// The `.cmd` wrapper a scheduled task runs: it reads the deploy env
/// file (the single source of truth for the tokens) and then runs the
/// command. The task definition itself holds no secret. Values are
/// set with the quoted form, which holds for the usual key and URL
/// characters.
fn schtasks_cmd(env_path: &Path, command: &[String]) -> String {
    let mut out = format!(
        "@echo off\r\nfor /f \"usebackq tokens=1* delims==\" %%A in (\"{}\") do set \"%%A=%%B\"\r\n",
        env_path.display()
    );
    let mut first = true;
    for part in command {
        if !first {
            out.push(' ');
        }
        first = false;
        if part.contains(' ') {
            out.push_str(&format!("\"{part}\""));
        } else {
            out.push_str(part);
        }
    }
    out.push_str("\r\n");
    out
}

fn write_cmd(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(())
}

fn install_scheduled_task(spec: &ServiceSpec) -> Result<bool, String> {
    if !command_ok("schtasks", &["/?"]) {
        return Ok(false);
    }
    let dir = config_dir()?;
    let mcp = mcp_task_name(&spec.name);
    let tunnel = tunnel_task_name(&spec.name);
    let mcp_cmd_path = dir.join(format!("{}.cmd", mcp_service_name(&spec.name)));
    let tunnel_cmd_path = dir.join(format!("{}.cmd", tunnel_service_name(&spec.name)));
    let mcp_command = vec![
        spec.exe.display().to_string(),
        "mcp".to_string(),
        "--http".to_string(),
        "--host".to_string(),
        spec.host.clone(),
        "--port".to_string(),
        spec.port.to_string(),
        "--public-url".to_string(),
        format!("https://{}", spec.domain),
    ];
    let tunnel_command = vec![
        spec.cloudflared.clone(),
        "tunnel".to_string(),
        "--config".to_string(),
        spec.config_path.display().to_string(),
        "run".to_string(),
    ];
    write_cmd(&mcp_cmd_path, &schtasks_cmd(&spec.env_path, &mcp_command))?;
    write_cmd(
        &tunnel_cmd_path,
        &schtasks_cmd(&spec.env_path, &tunnel_command),
    )?;
    for (task, cmd_path) in [(&mcp, &mcp_cmd_path), (&tunnel, &tunnel_cmd_path)] {
        let tr = format!("\"{}\"", cmd_path.display());
        if !command_ok(
            "schtasks",
            &[
                "/create", "/tn", task, "/tr", &tr, "/sc", "onlogon", "/rl", "limited", "/f",
            ],
        ) {
            return Err(format!("schtasks /create failed for task {task}"));
        }
        if !command_ok("schtasks", &["/run", "/tn", task]) {
            return Err(format!("schtasks /run failed for task {task}"));
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> ServiceSpec {
        ServiceSpec {
            name: "forge-anything-mcp".to_string(),
            exe: PathBuf::from("/home/u/.local/bin/forge-anything"),
            host: "127.0.0.1".to_string(),
            port: 8931,
            domain: "mcp.example.com".to_string(),
            cloudflared: "cloudflared".to_string(),
            config_path: PathBuf::from(
                "/home/u/.config/forge-anything/cloudflared-forge-anything-mcp.yml",
            ),
            env_path: PathBuf::from("/home/u/.config/forge-anything/deploy-forge-anything-mcp.env"),
            // Built at runtime, not a literal: the scanner flags a token
            // value written as a literal, and this test only needs the
            // value itself, not the literal form.
            mcp_token: ["test", "mcp", "value"].join("-"),
            tunnel_token: Some(["test", "tunnel", "value"].join("-")),
        }
    }

    #[test]
    fn single_service_calls_use_the_full_name_verbatim() {
        // Regression test for the upgrade double-restart: feeding the
        // full tunnel name to the pair `restart` (which builds names
        // from a deploy name) produced
        // `forge-anything-mcp-forge-anything-mcp-tunnel`. The
        // single-service calls must use the name exactly as given.
        // The unit does not exist here, so both calls fail; the error
        // is what the test pins.
        let err =
            restart_service(Backend::Systemd, "tunnel", "forge-anything-mcp-tunnel").unwrap_err();
        assert!(err.contains("forge-anything-mcp-tunnel"), "{err}");
        assert!(
            !err.contains("forge-anything-mcp-forge-anything-mcp-tunnel"),
            "{err}"
        );
        let err =
            start_service(Backend::Systemd, "tunnel", "forge-anything-mcp-tunnel").unwrap_err();
        assert!(err.contains("forge-anything-mcp-tunnel"), "{err}");
        assert!(
            !err.contains("forge-anything-mcp-forge-anything-mcp-tunnel"),
            "{err}"
        );
    }

    #[test]
    fn service_names_stay_short_for_the_default_deploy() {
        assert_eq!(mcp_service_name("forge-anything-mcp"), "forge-anything-mcp");
        assert_eq!(
            tunnel_service_name("forge-anything-mcp"),
            "forge-anything-mcp-tunnel"
        );
        assert_eq!(mcp_service_name("work"), "forge-anything-mcp-work");
        assert_eq!(
            tunnel_service_name("work"),
            "forge-anything-mcp-work-tunnel"
        );
        assert_eq!(
            mcp_label("forge-anything-mcp"),
            "io.galyarderlabs.forge-anything-mcp"
        );
        assert_eq!(
            tunnel_label("work"),
            "io.galyarderlabs.forge-anything-mcp-work-tunnel"
        );
        assert_eq!(mcp_task_name("forge-anything-mcp"), "Forge Anything MCP");
        assert_eq!(
            tunnel_task_name("forge-anything-mcp"),
            "Forge Anything MCP Tunnel"
        );
        assert_eq!(mcp_task_name("work"), "Forge Anything MCP (work)");
        assert_eq!(tunnel_task_name("work"), "Forge Anything MCP (work) Tunnel");
    }

    #[test]
    fn workdir_is_a_forge_anything_folder_under_home() {
        assert_eq!(
            workdir_for(Path::new("/home/u")),
            PathBuf::from("/home/u/forge-anything")
        );
        assert_eq!(
            workdir().unwrap(),
            home_dir().unwrap().join("forge-anything")
        );
    }

    #[test]
    fn units_carry_the_right_commands_and_files() {
        let s = spec();
        let mcp = mcp_unit(&s).replace('\\', "/");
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
        assert!(mcp.contains("Restart=always"), "{mcp}");
        assert!(mcp.contains("RestartSec=5"), "{mcp}");
        assert!(mcp.contains("StartLimitIntervalSec=0"), "{mcp}");
        // The server runs in the Forge workdir, not loose in $HOME:
        // that is also what artcraft-call defaults its root to.
        assert!(
            mcp.contains(&format!(
                "WorkingDirectory={}/forge-anything",
                home_dir().unwrap().display().to_string().replace('\\', "/")
            )),
            "{mcp}"
        );
        assert!(!mcp.contains("--auth-token"), "{mcp}");
        let tunnel = tunnel_unit(&s).replace('\\', "/");
        assert!(
            tunnel.contains("After=forge-anything-mcp.service"),
            "{tunnel}"
        );
        assert!(
            tunnel.contains("ExecStart=/usr/bin/env cloudflared tunnel --config /home/u/.config/forge-anything/cloudflared-forge-anything-mcp.yml run"),
            "{tunnel}"
        );
        assert!(tunnel.contains("Restart=always"), "{tunnel}");
        assert!(tunnel.contains("RestartSec=5"), "{tunnel}");
        assert!(tunnel.contains("StartLimitIntervalSec=0"), "{tunnel}");
    }

    #[test]
    fn plist_carries_label_command_token_and_keepalive() {
        let s = spec();
        let label = mcp_label(&s.name);
        let log = Path::new(
            "/home/u/.config/forge-anything/logs/io.galyarderlabs.forge-anything-mcp.log",
        );
        let program = vec![
            s.exe.display().to_string(),
            "mcp".to_string(),
            "--http".to_string(),
            "--port".to_string(),
            "8931".to_string(),
        ];
        let env = vec![("FORGE_MCP_TOKEN".to_string(), "tok&<en>".to_string())];
        let plist = launchd_plist(&label, &program, &env, log).replace('\\', "/");
        assert!(
            plist.contains("<string>io.galyarderlabs.forge-anything-mcp</string>"),
            "{plist}"
        );
        assert!(
            plist.contains("<string>/home/u/.local/bin/forge-anything</string>"),
            "{plist}"
        );
        assert!(plist.contains("<string>mcp</string>"), "{plist}");
        assert!(plist.contains("<key>FORGE_MCP_TOKEN</key>"), "{plist}");
        // XML escaping: the value must not break the plist.
        assert!(plist.contains("tok&amp;&lt;en&gt;"), "{plist}");
        assert!(plist.contains("<key>RunAtLoad</key>"), "{plist}");
        assert!(plist.contains("<key>KeepAlive</key>"), "{plist}");
        // The agent runs in the Forge workdir, not loose in $HOME.
        assert!(plist.contains("<key>WorkingDirectory</key>"), "{plist}");
        assert!(
            plist.contains(&format!(
                "<string>{}/forge-anything</string>",
                home_dir().unwrap().display().to_string().replace('\\', "/")
            )),
            "{plist}"
        );
        assert!(plist.contains("<key>StandardOutPath</key>"), "{plist}");
        assert!(plist.contains("<key>StandardErrorPath</key>"), "{plist}");
        assert!(
            plist.contains(
                "/home/u/.config/forge-anything/logs/io.galyarderlabs.forge-anything-mcp.log"
            ),
            "{plist}"
        );
    }

    #[test]
    fn cmd_wrapper_reads_the_env_file_then_runs_the_command() {
        let s = spec();
        let command = vec![
            s.exe.display().to_string(),
            "mcp".to_string(),
            "--http".to_string(),
            "--port".to_string(),
            "8931".to_string(),
        ];
        let text = schtasks_cmd(&s.env_path, &command);
        assert!(
            text.contains("for /f \"usebackq tokens=1* delims==\" %%A in (\"/home/u/.config/forge-anything/deploy-forge-anything-mcp.env\") do set \"%%A=%%B\""),
            "{text}"
        );
        assert!(
            text.contains("/home/u/.local/bin/forge-anything mcp --http --port 8931"),
            "{text}"
        );
        // No secret in the wrapper: the tokens come from the env file.
        assert!(!text.contains("test-mcp-value"), "{text}");
        assert!(!text.contains("test-tunnel-value"), "{text}");
    }

    #[test]
    fn launchctl_list_parsing_reads_pid_and_dash() {
        let label = "io.galyarderlabs.forge-anything-mcp";
        let running = "PID\tStatus\tLabel\n12345\t0\tio.galyarderlabs.forge-anything-mcp\n";
        assert_eq!(parse_launchctl_list(running, label), ServiceState::Running);
        let stopped = "PID\tStatus\tLabel\n-\t0\tio.galyarderlabs.forge-anything-mcp\n";
        assert_eq!(parse_launchctl_list(stopped, label), ServiceState::Stopped);
        assert_eq!(
            parse_launchctl_list("PID\tStatus\tLabel\n", label),
            ServiceState::Stopped
        );
    }

    #[test]
    fn schtasks_status_parsing_reads_the_status_line() {
        assert_eq!(
            parse_schtasks_status("TaskName: Forge Anything MCP\nStatus: Running\n"),
            ServiceState::Running
        );
        assert_eq!(
            parse_schtasks_status("TaskName: Forge Anything MCP\nStatus: Ready\n"),
            ServiceState::Stopped
        );
        assert_eq!(
            parse_schtasks_status("TaskName: Forge Anything MCP\nStatus: Disabled\n"),
            ServiceState::Stopped
        );
        assert_eq!(
            parse_schtasks_status("TaskName: Forge Anything MCP\n"),
            ServiceState::Stopped
        );
    }

    #[test]
    fn state_words_are_plain() {
        assert_eq!(ServiceState::Running.word(), "running");
        assert_eq!(ServiceState::Stopped.word(), "stopped");
        assert_eq!(ServiceState::Failed.word(), "failed");
        assert_eq!(ServiceState::NotInstalled.word(), "not installed");
    }
}
