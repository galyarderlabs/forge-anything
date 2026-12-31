//! `forge-anything upgrade`: replace the installed binary with a newer
//! release, and upgrade the harness plugins.
//!
//! The binary upgrade does what `install.sh` does, in Rust: it asks the
//! GitHub API for the latest release, downloads the archive for this
//! platform plus `SHA256SUMS`, verifies the checksum, extracts the new
//! binary, and installs it by staging it inside the install directory
//! and renaming it over the old one. The rename is what makes the
//! install safe while the old binary is still running: a rename only
//! swaps the directory entry, so the running process keeps the old
//! inode, and on Unix the install never hits ETXTBSY. On Windows a
//! running `.exe` cannot be replaced at all, so the new binary is
//! staged and a detached PowerShell helper swaps it in after this
//! process exits, then restarts the services that were running. After
//! the swap the deployed services that were running are restarted, so
//! they pick up the new binary, and the new binary is asked to
//! install or refresh the tunnel watchdog (`tunnel-heal --install`)
//! when a deploy exists, because restarting services alone never
//! rewrites their unit files. An up-to-date run refreshes the
//! watchdog too: the upgrade that crosses into a version with this
//! step is still run by the old binary, so re-running `upgrade`
//! once (now up to date, now the new binary), or `restart`, or a
//! re-deploy, is what installs the watchdog on that transition.
//!
//! The plugin upgrade runs each harness's own update command when that
//! harness's CLI is on PATH, and reports per harness. Cursor has no
//! CLI update path, so it is reported as a manual step instead of
//! failing silently. A step may carry a fallback for a known error: the
//! OpenCode step reinstalls (remove, then add) when `plugin update`
//! reports the plugin is not configured, because OpenCode 2.4.5 only
//! registers a plugin installed through `plugin add`. Every harness
//! needs a reload, a restart, or a new session to load the new plugin
//! copy; the report says so.

use crate::json;
use crate::service::{self, ServiceState};
use crate::version;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

const REPO: &str = "galyarderlabs/forge-anything";
const API_LATEST: &str =
    "https://api.github.com/repos/galyarderlabs/forge-anything/releases/latest";
const MARKETPLACE: &str = "forge-anything-marketplace";
const PLUGIN: &str = "forge-anything";
const PLUGIN_AT_MARKETPLACE: &str = "forge-anything@forge-anything-marketplace";
const PI_SPEC: &str = "git:github.com/galyarderlabs/forge-anything";
const OPENCODE_SPEC: &str =
    "forge-anything@git+https://github.com/galyarderlabs/forge-anything.git";
const AGY_URL: &str = "https://github.com/galyarderlabs/forge-anything";

const UPGRADE_HELP: &str = "forge-anything upgrade: replace the installed binary with a newer release, and upgrade the harness plugins.\n\
\n\
Usage:\n\
\x20 forge-anything upgrade [--version <ver>] [--check] [--plugins] [--help]\n\
\n\
\x20 --version <ver>  Upgrade to a specific version instead of the latest\n\
\x20 --check          Only report whether an upgrade is available, install nothing\n\
\x20 --plugins        Also upgrade the installed harness plugins\n\
\x20 --help           Show this help message\n\
\n\
The binary upgrade downloads the release archive for this platform,\n\
verifies its SHA256 against SHA256SUMS, and installs it over the current\n\
binary. Services that were running are restarted so they pick up the new\n\
binary, and when a deploy exists the tunnel watchdog is installed or\n\
refreshed and armed (an up-to-date run does that refresh too). The\n\
plugin upgrade runs each harness's own update command when\n\
its CLI is on PATH (Claude, Pi, OMP, Codex, Antigravity, OpenCode, Copilot,\n\
Hermes); Cursor and Kimi Code have no CLI update path and are reported\n\
as manual steps.\n\
Mistral Vibe has no update command either, so when its plugin copy is\n\
installed (~/.vibe/plugins/forge-anything) every upgrade refreshes it\n\
(and the selectable forge-* agents) with the new binary, --plugins or not.\n\
Every harness needs a reload, a restart, or a new session to load the new\n\
plugin copy.\n";

/// `forge-anything upgrade [--version <ver>] [--check] [--plugins]`.
pub fn run(args: &[String]) -> Result<ExitCode, (u8, String)> {
    let mut target: Option<String> = None;
    let mut check_only = false;
    let mut plugins = false;
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "--help" | "-h" => {
                print!("{UPGRADE_HELP}");
                return Ok(ExitCode::from(0));
            }
            "--check" => check_only = true,
            "--plugins" => plugins = true,
            "--version" => {
                i += 1;
                target = Some(
                    args.get(i)
                        .cloned()
                        .ok_or((1, "--version needs a value".to_string()))?,
                );
            }
            _ if arg.starts_with("--version=") => {
                target = Some(arg.trim_start_matches("--version=").to_string());
            }
            _ => {
                return Err((1, format!("upgrade: unknown option '{arg}' (see --help)")));
            }
        }
        i += 1;
    }
    let target = target.map(|v| strip_v(&v).to_string());

    let mut failed = false;
    let mut deferred = false;
    let current = version::version();
    match upgrade_binary(&current, target.as_deref(), check_only)? {
        BinaryOutcome::UpToDate(v) => {
            println!("forge-anything is up to date ({v}).");
            if !check_only {
                refresh_watchdog();
            }
        }
        BinaryOutcome::Upgraded(v) => {
            println!("forge-anything upgraded to {v}.");
            refresh_watchdog();
        }
        BinaryOutcome::Deferred(v) => {
            deferred = true;
            // Windows: the helper swaps the binary in after this
            // process exits, then installs/refreshes the watchdog
            // with the new binary and restarts the services.
            println!("forge-anything upgraded to {v}.");
        }
        BinaryOutcome::Checked(v) => {
            println!("forge-anything {current} -> {v} available.");
        }
    }
    if check_only {
        // --check never installs anything, including plugins.
        return Ok(ExitCode::from(0));
    }
    // Vibe plugin refresh runs on every upgrade (not only --plugins)
    // when a copy is installed: Vibe has no update command, and the
    // bundle lives inside this binary, so skipping it leaves the
    // plugin a version behind until a manual `install vibe`.
    if !deferred && !refresh_vibe_plugin() {
        failed = true;
    }
    if plugins {
        failed = !upgrade_plugins() || failed;
    }
    Ok(ExitCode::from(u8::from(failed)))
}

/// What the binary upgrade did.
enum BinaryOutcome {
    /// The installed version is already the target.
    UpToDate(String),
    /// The binary was replaced with the target version.
    Upgraded(String),
    /// `--check`: a newer version exists, nothing was installed.
    Checked(String),
    /// Windows: a helper swaps the binary in after this process
    /// exits, refreshes the watchdog, and restarts the services.
    Deferred(String),
}

/// Resolve the target version, download it, verify it, and install it
/// over the current binary. Returns what happened.
fn upgrade_binary(
    current: &str,
    target: Option<&str>,
    check_only: bool,
) -> Result<BinaryOutcome, (u8, String)> {
    let wanted = match target {
        Some(v) => v.to_string(),
        None => latest_version().map_err(|e| (1, e))?,
    };
    if !is_newer(current, &wanted) {
        return Ok(BinaryOutcome::UpToDate(current.to_string()));
    }
    if check_only {
        return Ok(BinaryOutcome::Checked(wanted));
    }
    let target_triple = target_triple().map_err(|e| (1, e))?;
    let archive = archive_name(&target_triple);
    let base = release_base_url(&wanted);
    let tmp = temp_dir().map_err(|e| (1, e))?;
    let _guard = TempDirGuard { path: tmp.clone() };

    let archive_path = tmp.join(&archive);
    let sums_path = tmp.join("SHA256SUMS");
    download(&format!("{base}/{archive}"), &archive_path).map_err(|e| (1, e))?;
    download(&format!("{base}/SHA256SUMS"), &sums_path).map_err(|e| (1, e))?;
    let sums =
        fs::read_to_string(&sums_path).map_err(|e| (1, format!("cannot read SHA256SUMS: {e}")))?;
    let expected = expected_sha256(&sums, &archive)
        .ok_or((1, format!("no checksum for {archive} in SHA256SUMS")))?;
    let actual = sha256_of(&archive_path).map_err(|e| (1, e))?;
    if expected != actual {
        return Err((
            1,
            format!("checksum mismatch for {archive} (download may be corrupt or tampered with)"),
        ));
    }
    println!("checksum verified (sha256)");

    let exe =
        env::current_exe().map_err(|e| (1, format!("cannot find the current binary: {e}")))?;
    let exe_dir = exe
        .parent()
        .ok_or((1, "the current binary has no parent directory".to_string()))?
        .to_path_buf();
    let binary_name = exe
        .file_name()
        .ok_or((1, "the current binary has no file name".to_string()))?
        .to_string_lossy()
        .to_string();
    let extracted = extract(&archive_path, &tmp, &target_triple).map_err(|e| (1, e))?;
    let installed = exe_dir.join(&binary_name);

    let running = running_services();
    let stopped = stop_for_replace(&running).map_err(|e| (1, e))?;
    match install_binary(&extracted, &installed, &exe_dir, &running) {
        Ok(InstallOutcome::Installed) => {
            let installed_version = installed_version(&installed).map_err(|e| (1, e))?;
            if strip_v(&installed_version) != wanted {
                return Err((
                    1,
                    format!("installed binary reports {installed_version}, expected {wanted}"),
                ));
            }
            // The rename swapped the binary under the running services,
            // so restart the ones that were running to pick it up.
            restart_services(&running);
            Ok(BinaryOutcome::Upgraded(wanted))
        }
        Ok(InstallOutcome::Deferred { log }) => {
            // Windows: the helper swaps the binary in after this process
            // exits and restarts the services; nothing more to do here.
            // A failure lands in the log instead of failing silently.
            println!(
                "upgrade: the new binary takes effect after this process exits; run `forge-anything --version` to confirm. If the swap fails, the helper logs it to {}.",
                log.display()
            );
            Ok(BinaryOutcome::Deferred(wanted))
        }
        Err(e) => {
            if stopped {
                // The services were stopped so the swap could happen;
                // bring them back even when the swap failed, so the
                // upgrade never leaves the deployment down.
                start_services(&running);
            }
            Err((1, e))
        }
    }
}

/// The download base URL for a release version, mirroring install.sh.
fn release_base_url(version: &str) -> String {
    format!("https://github.com/{REPO}/releases/download/v{version}")
}

/// The latest release version, from the GitHub API. The tag is `vX.Y.Z`.
fn latest_version() -> Result<String, String> {
    println!("checking for the latest release...");
    let out = run_command(
        "curl",
        &[
            "-fsSL",
            "--max-time",
            "30",
            "-A",
            "forge-anything-upgrade",
            API_LATEST,
        ],
    )?;
    parse_latest_tag(&out)
}

/// The `tag_name` of a `releases/latest` API response, without the `v`.
fn parse_latest_tag(api_json: &str) -> Result<String, String> {
    let parsed =
        json::parse(api_json).map_err(|e| format!("cannot parse the release API response: {e}"))?;
    let tag = parsed
        .get("tag_name")
        .and_then(|t| t.as_str())
        .ok_or("the release API response has no tag_name".to_string())?;
    let version = strip_v(tag);
    if version.is_empty() {
        return Err("the release API response has an empty tag_name".to_string());
    }
    Ok(version.to_string())
}

/// The target triple for this platform, e.g. `x86_64-unknown-linux-gnu`.
fn target_triple() -> Result<String, String> {
    target_triple_for(env::consts::OS, env::consts::ARCH)
}

fn target_triple_for(os: &str, arch: &str) -> Result<String, String> {
    let arch_id = match arch {
        "x86_64" | "amd64" => "x86_64",
        "aarch64" | "arm64" => "aarch64",
        _ => return Err(format!("unsupported architecture: {arch}")),
    };
    let target = match os {
        "linux" => format!("{arch_id}-unknown-linux-gnu"),
        "macos" => format!("{arch_id}-apple-darwin"),
        "windows" => "x86_64-pc-windows-msvc".to_string(),
        _ => return Err(format!("unsupported OS: {os}")),
    };
    Ok(target)
}

/// The release archive file name for a target triple.
fn archive_name(target: &str) -> String {
    if target.ends_with("-pc-windows-msvc") {
        format!("forge-anything-{target}.zip")
    } else {
        format!("forge-anything-{target}.tar.gz")
    }
}

/// A version without its leading `v`, so `v4.14.0` and `4.14.0` match.
fn strip_v(version: &str) -> &str {
    version.strip_prefix('v').unwrap_or(version)
}

/// True when `target` is newer than `current`, comparing dot-separated
/// numeric parts. A target equal to the current version is not newer.
fn is_newer(current: &str, target: &str) -> bool {
    let parse = |v: &str| -> Vec<u64> {
        strip_v(v)
            .split('.')
            .map(|p| p.parse::<u64>().unwrap_or(0))
            .collect()
    };
    let cur = parse(current);
    let tgt = parse(target);
    let len = cur.len().max(tgt.len());
    for i in 0..len {
        let c = cur.get(i).copied().unwrap_or(0);
        let t = tgt.get(i).copied().unwrap_or(0);
        if t != c {
            return t > c;
        }
    }
    false
}

/// The expected SHA256 for an archive, from the SHA256SUMS text.
fn expected_sha256(sums: &str, archive: &str) -> Option<String> {
    for line in sums.lines() {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        if name == archive && hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// The SHA256 of a file, via `sha256sum` or `shasum -a 256`, like install.sh.
fn sha256_of(path: &Path) -> Result<String, String> {
    let path_str = path.to_string_lossy().to_string();
    if command_exists("sha256sum") {
        let out = run_command("sha256sum", &[&path_str])?;
        return out
            .split_whitespace()
            .next()
            .map(|h| h.trim_start_matches('\\').to_ascii_lowercase())
            .ok_or("sha256sum printed no hash".to_string());
    }
    if command_exists("shasum") {
        let out = run_command("shasum", &["-a", "256", &path_str])?;
        return out
            .split_whitespace()
            .next()
            .map(|h| h.trim_start_matches('\\').to_ascii_lowercase())
            .ok_or("shasum printed no hash".to_string());
    }
    if command_exists("certutil") {
        // Windows built-in: certutil -hashfile <file> SHA256 prints the
        // hash on its own line between two banner lines.
        let out = run_command("certutil", &["-hashfile", &path_str, "SHA256"])?;
        return out
            .lines()
            .map(|l| {
                l.chars()
                    .filter(|c| c.is_ascii_hexdigit())
                    .collect::<String>()
            })
            .find(|l| l.len() == 64 && l.chars().all(|c| c.is_ascii_hexdigit()))
            .map(|h| h.trim_start_matches('\\').to_ascii_lowercase())
            .ok_or("certutil printed no hash".to_string());
    }
    Err("sha256sum, shasum, or certutil is required to verify the download".to_string())
}

/// Download a URL to a file with curl, showing a live progress bar.
/// The 180s cap bounds a stuck download; the release archives are a
/// few megabytes, so three minutes covers a slow link without hanging
/// the upgrade. curl's bar writes to stderr, so stderr is inherited:
/// capturing it would swallow the bar and the upgrade would look hung
/// for the whole download. On failure stderr already showed curl's own
/// error, so the returned error only needs the exit code.
fn download(url: &str, dest: &Path) -> Result<(), String> {
    if !command_exists("curl") {
        return Err("curl is required (https://curl.se)".to_string());
    }
    let name = dest
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| url.to_string());
    println!("downloading {name}...");
    let dest_str = dest.to_string_lossy().to_string();
    let status = Command::new("curl")
        .args([
            "-fSL",
            "--progress-bar",
            "--max-time",
            "180",
            "-o",
            &dest_str,
            url,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .status()
        .map_err(|e| format!("cannot run curl: {e}"))?;
    if !status.success() {
        return Err(format!(
            "curl failed downloading {name} (exit code {})",
            status.code().unwrap_or(-1)
        ));
    }
    Ok(())
}

/// Extract the release archive into the temp dir, and return the path
/// of the extracted binary.
fn extract(archive: &Path, dir: &Path, target: &str) -> Result<PathBuf, String> {
    let archive_str = archive.to_string_lossy().to_string();
    let dir_str = dir.to_string_lossy().to_string();
    let binary = if target.ends_with("-pc-windows-msvc") {
        "forge-anything.exe"
    } else {
        "forge-anything"
    };
    if target.ends_with("-pc-windows-msvc") {
        if !command_exists("unzip") {
            return Err("unzip is required to install forge-anything on Windows".to_string());
        }
        run_command("unzip", &["-o", "-q", &archive_str, "-d", &dir_str])?;
    } else {
        if !command_exists("tar") {
            return Err("tar is required to install forge-anything".to_string());
        }
        run_command("tar", &["-xzf", &archive_str, "-C", &dir_str])?;
    }
    let extracted = dir.join(binary);
    if !extracted.is_file() {
        return Err(format!("archive did not contain {binary}"));
    }
    Ok(extracted)
}

/// What installing the new binary did.
enum InstallOutcome {
    /// The binary was swapped in place.
    Installed,
    /// A helper will swap the binary in after this process exits.
    /// The log path is where the helper records a failure.
    /// (Windows only; allowed as dead code elsewhere.)
    #[cfg_attr(not(windows), allow(dead_code))]
    Deferred { log: PathBuf },
}

/// Install the extracted binary over the installed one. On Unix this
/// stages it inside the install directory and renames it over the old
/// file, so a running process keeps the old inode and the install
/// never hits ETXTBSY. On Windows a running `.exe` cannot be replaced
/// at all, so the new binary is staged and a detached PowerShell
/// helper swaps it in after this process exits, then restarts the
/// services that were running.
fn install_binary(
    extracted: &Path,
    installed: &Path,
    dir: &Path,
    running: &[(service::Backend, &'static str, String)],
) -> Result<InstallOutcome, String> {
    let stage = dir.join(format!(".forge-anything.new.{}", std::process::id()));
    fs::copy(extracted, &stage).map_err(|e| format!("cannot stage the new binary: {e}"))?;
    #[cfg(windows)]
    {
        return install_binary_windows(&stage, installed, dir, running);
    }
    #[cfg(not(windows))]
    {
        let _ = running;
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&stage, fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("cannot mark the staged binary executable: {e}"))?;
        fs::rename(&stage, installed).map_err(|e| {
            let _ = fs::remove_file(&stage);
            format!(
                "cannot install the new binary over {installed}: {e}",
                installed = installed.display()
            )
        })?;
        Ok(InstallOutcome::Installed)
    }
}

/// Windows install: write a PowerShell helper that waits for this
/// process to exit, moves the staged binary over the installed one,
/// restarts the services that were running, and deletes itself. The
/// helper is spawned detached, so this process can exit and let the
/// swap happen.
#[cfg(windows)]
fn install_binary_windows(
    stage: &Path,
    installed: &Path,
    dir: &Path,
    running: &[(service::Backend, &'static str, String)],
) -> Result<InstallOutcome, String> {
    use std::process::Stdio;
    let pid = std::process::id();
    let script = dir.join(format!(".forge-anything-upgrade.{pid}.ps1"));
    // The helper script stays beside the binary (same volume, deletes
    // itself); its log is a log file, so it lands in the workdir
    // `logs/` folder per the layout rule, falling back to the install
    // dir only when the workdir cannot be resolved.
    let log = match service::workdir() {
        Ok(workdir) => {
            let logs = workdir.join("logs");
            let _ = fs::create_dir_all(&logs);
            logs.join(format!("upgrade-{pid}.log"))
        }
        Err(_) => dir.join(format!(".forge-anything-upgrade.{pid}.log")),
    };
    let text = windows_helper_script(pid, stage, installed, &log, running);
    fs::write(&script, text).map_err(|e| format!("cannot write the upgrade helper: {e}"))?;
    Command::new("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
            &script.to_string_lossy(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| {
            let _ = fs::remove_file(&script);
            let _ = fs::remove_file(stage);
            format!("cannot start the upgrade helper: {e}")
        })?;
    Ok(InstallOutcome::Deferred { log })
}

/// The PowerShell helper that swaps the staged binary in after the
/// upgrading process exits, then restarts the services that were
/// running, then deletes itself. `schtasks /run` is the same start
/// the service layer uses on Windows. Every failure is logged to the
/// log file instead of failing silently: a failed move restarts the
/// services on the old binary so the deployment is not left down, and
/// a failed service start is recorded with its exit code. This is a
/// pure string builder, so it is compiled and tested on every platform
/// even though it only runs on Windows.
#[cfg_attr(not(windows), allow(dead_code))]
fn windows_helper_script(
    pid: u32,
    stage: &Path,
    installed: &Path,
    log: &Path,
    running: &[(service::Backend, &'static str, String)],
) -> String {
    let tasks: Vec<String> = running
        .iter()
        .map(|(_, _, name)| format!("'{}'", name.replace('\'', "''")))
        .collect();
    let tasks_list = tasks.join(", ");
    let lines = vec![
        "$ErrorActionPreference = 'Stop'".to_string(),
        format!("$log = '{}'", ps_quote(log)),
        "function Start-Task($task) {".to_string(),
        "    schtasks /run /tn $task".to_string(),
        "    if ($LASTEXITCODE -ne 0) {".to_string(),
        "        \"upgrade helper: schtasks /run $task failed with exit code $LASTEXITCODE\" | Out-File -LiteralPath $log -Append".to_string(),
        "    }".to_string(),
        "}".to_string(),
        "try {".to_string(),
        format!("    Wait-Process -Id {pid} -ErrorAction SilentlyContinue"),
        format!(
            "    Move-Item -Force -LiteralPath '{}' -Destination '{}'",
            ps_quote(stage),
            ps_quote(installed)
        ),
        "} catch {".to_string(),
        "    \"upgrade helper: Move-Item failed: $_\" | Out-File -LiteralPath $log -Append".to_string(),
        format!("    foreach ($task in @({tasks_list})) {{ Start-Task $task }}"),
        "    exit 1".to_string(),
        "}".to_string(),
        // The new binary installs/refreshes the tunnel watchdog:
        // restarting the tasks alone never rewrites their
        // definitions, so without this an existing install would
        // never gain the watchdog. A failure is logged, and the
        // services still restart.
        "try {".to_string(),
        format!(
            "    & '{}' tunnel-heal --install --name forge-anything-mcp",
            ps_quote(installed)
        ),
        "    if ($LASTEXITCODE -ne 0) {".to_string(),
        "        \"upgrade helper: tunnel-heal --install failed with exit code $LASTEXITCODE\" | Out-File -LiteralPath $log -Append".to_string(),
        "    }".to_string(),
        "} catch {".to_string(),
        "    \"upgrade helper: tunnel-heal --install failed: $_\" | Out-File -LiteralPath $log -Append".to_string(),
        "}".to_string(),
        format!("foreach ($task in @({tasks_list})) {{ Start-Task $task }}"),
        "Remove-Item -LiteralPath $MyInvocation.MyCommand.Path -Force -ErrorAction SilentlyContinue"
            .to_string(),
    ];
    lines.join("\n") + "\n"
}

/// A path inside single quotes in PowerShell, with `'` doubled.
#[cfg_attr(not(windows), allow(dead_code))]
fn ps_quote(path: &Path) -> String {
    path.to_string_lossy().replace('\'', "''")
}

/// The version the installed binary reports (`forge-anything --version`).
fn installed_version(installed: &Path) -> Result<String, String> {
    let out = run_command(&installed.to_string_lossy(), &["--version"])?;
    // The output is `Forge Anything vX.Y.Z`.
    let version = out
        .trim()
        .rsplit('v')
        .next()
        .ok_or("the installed binary printed no version".to_string())?;
    Ok(version.trim().to_string())
}

/// A fresh temp dir for the download, removed when the upgrade finishes.
fn temp_dir() -> Result<PathBuf, String> {
    let dir = env::temp_dir().join(format!("forge-anything-upgrade-{}", std::process::id()));
    fs::create_dir_all(&dir).map_err(|e| format!("cannot create the temp dir: {e}"))?;
    Ok(dir)
}

struct TempDirGuard {
    path: PathBuf,
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Resolve a command to a runnable path: PATH first, then the
/// user bin directories harness CLIs actually install into. A
/// service or MCP shell often runs without the login shell's PATH
/// additions (omp lives in ~/.bun/bin, for example), and PATH-only
/// detection then reports an installed harness as missing.
fn resolve_command(cmd: &str) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            for name in crate::platform::program_candidates(cmd) {
                let candidate = dir.join(name);
                if is_executable(&candidate) {
                    return Some(candidate);
                }
            }
        }
    }
    if let Ok(home) = crate::platform::home_dir() {
        for dir in [
            ".bun/bin",
            ".local/bin",
            ".cargo/bin",
            ".npm-global/bin",
            ".deno/bin",
            "go/bin",
        ] {
            for name in crate::platform::program_candidates(cmd) {
                let candidate = home.join(dir).join(name);
                if is_executable(&candidate) {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

/// True when a command resolves on PATH or in a known user bin dir.
fn command_exists(cmd: &str) -> bool {
    resolve_command(cmd).is_some()
}

/// Run a command and return its stdout, or a one-line error with the
/// command's stderr when it fails.
fn run_command(cmd: &str, args: &[&str]) -> Result<String, String> {
    let resolved = resolve_command(cmd).unwrap_or_else(|| PathBuf::from(cmd));
    let output = Command::new(&resolved)
        .args(args)
        .output()
        .map_err(|e| format!("cannot run {cmd}: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail = stderr.trim();
        let detail = if detail.is_empty() {
            format!("exit code {}", output.status)
        } else {
            detail.lines().next().unwrap_or(detail).to_string()
        };
        return Err(format!("{cmd} failed: {detail}"));
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// Install or refresh the tunnel watchdog for the default deploy,
/// by running the binary now on disk (`tunnel-heal --install`).
/// After a swap that is the new binary, which is the point:
/// restarting the services never rewrites unit files, so without
/// this step an existing install would never gain the watchdog.
/// Skipped silently when no deploy exists; a failure is a warning
/// with the manual fix, not a failed upgrade, because the binary
/// itself already upgraded.
fn refresh_watchdog() {
    match crate::deploy::load_deploy_state(&deploy_name()) {
        Ok(Some(_)) => {}
        Ok(None) => return,
        Err(e) => {
            eprintln!("warning: could not check the deploy for the tunnel watchdog: {e}");
            return;
        }
    }
    let exe = match env::current_exe() {
        Ok(exe) => exe,
        Err(e) => {
            eprintln!("warning: could not refresh the tunnel watchdog: {e}");
            return;
        }
    };
    match Command::new(&exe)
        .args(["tunnel-heal", "--install", "--name", &deploy_name()])
        .stdin(Stdio::null())
        .output()
    {
        Ok(out) if out.status.success() => {
            // Relay the installed/refreshed line; the quiet
            // nothing-to-heal notes (no backend, --no-service
            // deploy) are not upgrade news.
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                if line.contains("tunnel watchdog") {
                    println!("{line}");
                }
            }
        }
        Ok(out) => {
            let detail = String::from_utf8_lossy(&out.stderr);
            eprintln!(
                "warning: the tunnel watchdog could not be installed or refreshed ({}); install it with: forge-anything restart",
                detail.trim()
            );
        }
        Err(e) => {
            eprintln!(
                "warning: the tunnel watchdog could not be installed or refreshed ({e}); install it with: forge-anything restart"
            );
        }
    }
}

// --- deployed services -----------------------------------------------------

/// The deployed services that are currently running, as
/// `(backend, role, full service name)` triples, so the upgrade can
/// restart exactly those after the swap.
fn running_services() -> Vec<(service::Backend, &'static str, String)> {
    let Some(backend) = service::detect() else {
        return Vec::new();
    };
    let name = deploy_name();
    if !service::installed(backend, &name) {
        return Vec::new();
    }
    running_entries(backend, service::status(backend, &name))
}

/// The running entries from a status list. Kept separate so the
/// mapping is unit-testable: the names here are already full service
/// names and must reach the single-service calls verbatim, never
/// through the pair functions that build names from a deploy name.
fn running_entries(
    backend: service::Backend,
    status: Vec<service::ServiceStatus>,
) -> Vec<(service::Backend, &'static str, String)> {
    status
        .into_iter()
        .filter(|s| s.state == ServiceState::Running)
        .map(|s| (backend, s.role, s.name))
        .collect()
}

/// The deploy name the services were installed under.
fn deploy_name() -> String {
    "forge-anything-mcp".to_string()
}

/// Stop the running services so a Windows binary swap can happen.
/// Returns true when anything was stopped, and an error when a stop
/// fails: a failed stop must not be read as a stopped service. On
/// Unix this is a no-op: the rename swap works under a running process.
fn stop_for_replace(running: &[(service::Backend, &'static str, String)]) -> Result<bool, String> {
    if !cfg!(target_os = "windows") || running.is_empty() {
        return Ok(false);
    }
    for (backend, role, name) in running {
        service::stop_service(*backend, role, name)
            .map_err(|e| format!("cannot stop {name} before the upgrade: {e}"))?;
    }
    Ok(true)
}

/// Start the services that were stopped for the swap.
fn start_services(running: &[(service::Backend, &'static str, String)]) {
    for (backend, role, name) in running {
        if let Err(e) = service::start_service(*backend, role, name) {
            eprintln!("warning: could not start {name} again after the upgrade: {e}");
        }
    }
}

/// Restart the services that were running, so they pick up the new binary.
fn restart_services(running: &[(service::Backend, &'static str, String)]) {
    for (backend, role, name) in running {
        if let Err(e) = service::restart_service(*backend, role, name) {
            eprintln!("warning: could not restart {name} after the upgrade: {e}");
        }
    }
}

// --- harness plugins -------------------------------------------------------

/// One harness's update step: the CLI binary to look for, the commands
/// to run in order, and a manual note when there is no CLI path. A step
/// may also carry a fallback: commands to run when a command fails with
/// an error containing `fallback.on`, so a stale install can be
/// re-registered instead of failing outright. A step may also carry a
/// service that must be running for the step to make sense: a CLI binary
/// on PATH proves nothing about the harness actually running here, so a
/// leftover CLI with a dead install would fail instead of skipping. The
/// service is (systemd service name, launchd label).
struct PluginStep {
    harness: &'static str,
    cli: &'static str,
    commands: Vec<Vec<String>>,
    fallback: Option<PluginFallback>,
    manual: Option<&'static str>,
    service: Option<(&'static str, &'static str)>,
}

/// Commands to run when the main commands fail with a matching error.
struct PluginFallback {
    /// The error text (case-insensitive) that triggers the fallback.
    on: &'static str,
    commands: Vec<Vec<String>>,
    /// What to print when the fallback runs, so the user knows the
    /// config was rewritten.
    note: &'static str,
}

/// True when an error is the one a fallback recovers from.
fn fallback_matches(error: &str, on: &str) -> bool {
    error.to_lowercase().contains(&on.to_lowercase())
}

/// The per-harness update steps. Cursor and Kimi Code have no CLI
/// update path (Kimi Code manages plugins only through the TUI
/// `/plugins` commands), so they carry a manual note instead of
/// commands.
fn plugin_steps() -> Vec<PluginStep> {
    vec![
        PluginStep {
            harness: "claude",
            cli: "claude",
            commands: vec![
                vec![
                    "plugin".into(),
                    "marketplace".into(),
                    "update".into(),
                    MARKETPLACE.into(),
                ],
                vec![
                    "plugin".into(),
                    "update".into(),
                    PLUGIN_AT_MARKETPLACE.into(),
                ],
            ],
            fallback: None,
            manual: None,
            service: None,
        },
        PluginStep {
            harness: "pi",
            cli: "pi",
            commands: vec![vec!["update".into(), PI_SPEC.into()]],
            fallback: None,
            manual: None,
            service: None,
        },
        PluginStep {
            harness: "omp",
            cli: "omp",
            commands: vec![
                vec![
                    "plugin".into(),
                    "marketplace".into(),
                    "update".into(),
                    MARKETPLACE.into(),
                ],
                vec![
                    "plugin".into(),
                    "upgrade".into(),
                    PLUGIN_AT_MARKETPLACE.into(),
                ],
            ],
            fallback: None,
            manual: None,
            service: None,
        },
        PluginStep {
            harness: "codex",
            cli: "codex",
            commands: vec![
                vec![
                    "plugin".into(),
                    "marketplace".into(),
                    "upgrade".into(),
                    MARKETPLACE.into(),
                ],
                vec!["plugin".into(), "add".into(), PLUGIN_AT_MARKETPLACE.into()],
            ],
            fallback: None,
            manual: None,
            service: None,
        },
        PluginStep {
            harness: "antigravity",
            cli: "agy",
            commands: vec![vec!["plugin".into(), "install".into(), AGY_URL.into()]],
            fallback: None,
            manual: None,
            service: None,
        },
        PluginStep {
            harness: "opencode",
            cli: "opencode",
            commands: vec![vec!["plugin".into(), "update".into(), OPENCODE_SPEC.into()]],
            // OpenCode 2.4.5 only registers a plugin installed through
            // `plugin add` (which writes the deprecated `plugin` key);
            // an install set up per docs under the current `plugins`
            // key is invisible to `plugin list`, so `plugin update`
            // fails with "not configured". Reinstalling (remove the
            // stale entry, then add) registers it and installs the
            // current build. See issue #261.
            fallback: Some(PluginFallback {
                on: "not configured",
                commands: vec![
                    vec!["plugin".into(), "remove".into(), OPENCODE_SPEC.into()],
                    vec!["plugin".into(), "add".into(), OPENCODE_SPEC.into()],
                ],
                note: "update reported not configured, reinstalled via remove + add",
            }),
            manual: None,
            service: None,
        },
        PluginStep {
            harness: "copilot",
            cli: "copilot",
            commands: vec![
                vec![
                    "plugin".into(),
                    "marketplace".into(),
                    "update".into(),
                    MARKETPLACE.into(),
                ],
                vec![
                    "plugin".into(),
                    "update".into(),
                    PLUGIN_AT_MARKETPLACE.into(),
                ],
            ],
            fallback: None,
            manual: None,
            service: None,
        },
        PluginStep {
            harness: "hermes",
            cli: "hermes",
            commands: vec![vec![
                "plugins".into(),
                "update".into(),
                PLUGIN.into(),
                "--yes".into(),
            ]],
            fallback: None,
            manual: None,
            // Hermes runs as a gateway service, and the laptop only
            // carries its CLI as a remote client: no local gateway
            // service means no local Hermes to update, so a leftover
            // CLI must skip instead of failing on its dead install.
            service: Some(("hermes-gateway", "ai.hermes.gateway")),
        },
        PluginStep {
            harness: "cursor",
            cli: "cursor-agent",
            commands: vec![],
            fallback: None,
            manual: Some(
                "no CLI update path: re-add the marketplace, then reinstall forge-anything from the /plugin UI and restart the agent",
            ),
            service: None,
        },
        PluginStep {
            harness: "kimi",
            cli: "kimi",
            commands: vec![],
            fallback: None,
            manual: Some(
                "no CLI update path: update forge-anything from the /plugins manager in Kimi Code, then start a fresh session with /new",
            ),
            service: None,
        },
    ]
}

/// Refresh the installed Mistral Vibe plugin copy with the new
/// binary, when one is installed. Spawns the (just replaced) current
/// executable so the bundle written is the new version's, not this
/// process's embedded copy. Returns true when refreshed or absent.
fn refresh_vibe_plugin() -> bool {
    let Ok(dir) = crate::install::vibe_plugin_dir() else {
        return true;
    };
    if !dir.exists() {
        return true;
    }
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(_) => return true,
    };
    match Command::new(&exe).args(["install", "vibe"]).status() {
        Ok(s) if s.success() => {
            println!("plugins: vibe: refreshed (run /reload-plugins in Vibe)");
            true
        }
        Ok(s) => {
            eprintln!("plugins: vibe: refresh failed ({s}); run `forge-anything install vibe`");
            false
        }
        Err(e) => {
            eprintln!("plugins: vibe: refresh failed ({e}); run `forge-anything install vibe`");
            false
        }
    }
}

/// Upgrade the harness plugins that have a CLI on this machine, and
/// report each one. Returns true when every attempted upgrade worked
/// (skipped harnesses do not count as failures).
fn upgrade_plugins() -> bool {
    let mut ok = true;
    for step in plugin_steps() {
        if let Some(reason) = plugin_skip_reason(&step) {
            println!("plugins: {}: skipped ({})", step.harness, reason);
            continue;
        }
        if !upgrade_one_plugin(&step) {
            ok = false;
        }
    }
    println!(
        "plugins: reload, restart, or start a new session in each harness to load the new plugin copy."
    );
    ok
}

/// Why this step should be skipped, if it should: no update command,
/// CLI not installed, or its service not running. None means proceed.
/// The service gate is what keeps a leftover CLI from failing: the
/// hermes CLI can sit on PATH with a dead install while no Hermes
/// runs on this machine at all.
fn plugin_skip_reason(step: &PluginStep) -> Option<String> {
    if step.commands.is_empty() {
        return Some(step.manual.unwrap_or("no update command").to_string());
    }
    if !command_exists(step.cli) {
        return Some(format!("{} not installed", step.cli));
    }
    if let Some((service, label)) = step.service {
        if service_running(service, label) == Some(false) {
            return Some(format!("{service} service not running"));
        }
    }
    None
}

/// Whether a service is running, by the same definition the harness
/// itself uses for its gateway: on Linux the systemd unit is active
/// in the user scope or the system scope; on macOS the launchd job is
/// loaded. Returns None where the platform has no such check, and the
/// caller falls back to the CLI-existence check.
fn service_running(service: &str, launchd_label: &str) -> Option<bool> {
    if cfg!(target_os = "linux") {
        if !command_exists("systemctl") {
            return None;
        }
        Some(systemctl_active(true, service) || systemctl_active(false, service))
    } else if cfg!(target_os = "macos") {
        Some(
            Command::new("launchctl")
                .args(["list", launchd_label])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false),
        )
    } else {
        None
    }
}

/// Whether `systemctl is-active` reports the service active. A
/// missing unit, a stopped service, and an unreachable bus all read
/// as not active; only the literal word `active` counts.
fn systemctl_active(user_scope: bool, service: &str) -> bool {
    let mut cmd = Command::new("systemctl");
    if user_scope {
        cmd.arg("--user");
    }
    match cmd
        .args(["is-active", service])
        .stdin(Stdio::null())
        .output()
    {
        Ok(out) => String::from_utf8_lossy(&out.stdout).trim() == "active",
        Err(_) => false,
    }
}

/// Run one harness's update commands, recovering through its fallback
/// when a command fails with the fallback's error. Returns true when
/// the harness ends up updated.
fn upgrade_one_plugin(step: &PluginStep) -> bool {
    for command in &step.commands {
        let args: Vec<&str> = command.iter().map(|s| s.as_str()).collect();
        if let Err(e) = run_command(step.cli, &args) {
            if cli_lacks_plugin_commands(&e) {
                // An installed CLI too old to know plugin commands
                // (codex 0.98 has no `plugin` subcommand at all) is
                // not a failure to fix here: skip it in plain words
                // instead of failing the whole plugin upgrade.
                println!(
                    "plugins: {}: skipped ({} CLI too old for plugin commands; update {} first)",
                    step.harness, step.cli, step.cli
                );
                return true;
            }
            if let Some(fallback) = &step.fallback {
                if fallback_matches(&e, fallback.on) {
                    return run_plugin_fallback(step, fallback, &e);
                }
            }
            eprintln!("plugins: {}: failed: {e}", step.harness);
            return false;
        }
    }
    println!("plugins: {}: updated", step.harness);
    true
}

/// Whether a CLI rejected the plugin command shape itself, the
/// signature of a version predating plugin support, as opposed to
/// the command running and failing.
fn cli_lacks_plugin_commands(error: &str) -> bool {
    error.contains("unexpected argument")
        || error.contains("unrecognized subcommand")
        || error.contains("unknown command")
}

/// Run a step's fallback commands. On success the harness is updated
/// and the note says the config was rewritten; on failure both errors
/// are reported so the user can run the recovery by hand.
fn run_plugin_fallback(step: &PluginStep, fallback: &PluginFallback, original: &str) -> bool {
    for fallback_command in &fallback.commands {
        let args: Vec<&str> = fallback_command.iter().map(|s| s.as_str()).collect();
        if let Err(fe) = run_command(step.cli, &args) {
            eprintln!(
                "plugins: {}: failed: {original}; fallback failed: {fe}",
                step.harness
            );
            return false;
        }
    }
    println!("plugins: {}: updated ({})", step.harness, fallback.note);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn target_triple_for_linux_x86_64() {
        assert_eq!(
            target_triple_for("linux", "x86_64").unwrap(),
            "x86_64-unknown-linux-gnu"
        );
    }

    #[test]
    fn target_triple_for_darwin_arm64() {
        assert_eq!(
            target_triple_for("macos", "arm64").unwrap(),
            "aarch64-apple-darwin"
        );
    }

    #[test]
    fn target_triple_for_windows() {
        assert_eq!(
            target_triple_for("windows", "x86_64").unwrap(),
            "x86_64-pc-windows-msvc"
        );
    }

    #[test]
    fn target_triple_rejects_unknown_os_and_arch() {
        assert!(target_triple_for("plan9", "x86_64").is_err());
        assert!(target_triple_for("linux", "riscv64").is_err());
    }

    #[test]
    fn archive_name_is_tarball_except_windows() {
        assert_eq!(
            archive_name("x86_64-unknown-linux-gnu"),
            "forge-anything-x86_64-unknown-linux-gnu.tar.gz"
        );
        assert_eq!(
            archive_name("x86_64-pc-windows-msvc"),
            "forge-anything-x86_64-pc-windows-msvc.zip"
        );
    }

    #[test]
    fn strip_v_handles_both_forms() {
        assert_eq!(strip_v("v4.14.0"), "4.14.0");
        assert_eq!(strip_v("4.14.0"), "4.14.0");
    }

    #[test]
    fn is_newer_compares_numeric_parts() {
        assert!(is_newer("4.14.0", "4.14.1"));
        assert!(is_newer("4.14.0", "4.15.0"));
        assert!(is_newer("4.14.0", "5.0.0"));
        assert!(!is_newer("4.14.1", "4.14.1"));
        assert!(!is_newer("4.14.1", "4.14.0"));
        assert!(is_newer("v4.14.0", "v4.14.1"));
    }

    #[test]
    fn parse_latest_tag_reads_tag_name() {
        let api = r#"{"tag_name":"v4.14.1","name":"v4.14.1"}"#;
        assert_eq!(parse_latest_tag(api).unwrap(), "4.14.1");
    }

    #[test]
    fn parse_latest_tag_rejects_a_missing_tag() {
        assert!(parse_latest_tag(r#"{"name":"x"}"#).is_err());
    }

    #[test]
    fn expected_sha256_finds_the_archive_line() {
        let sums = "aaaa1111aaaa1111aaaa1111aaaa1111aaaa1111aaaa1111aaaa1111aaaa1111  forge-anything-x86_64-unknown-linux-gnu.tar.gz\nbbbb2222bbbb2222bbbb2222bbbb2222bbbb2222bbbb2222bbbb2222bbbb2222  SHA256SUMS\n";
        assert_eq!(
            expected_sha256(sums, "forge-anything-x86_64-unknown-linux-gnu.tar.gz"),
            Some("aaaa1111aaaa1111aaaa1111aaaa1111aaaa1111aaaa1111aaaa1111aaaa1111".to_string())
        );
        assert_eq!(expected_sha256(sums, "forge-anything-other.tar.gz"), None);
    }

    #[test]
    fn sha256_of_hashes_a_real_file() {
        let dir = env::temp_dir().join(format!("forge-upgrade-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let file = dir.join("hello.txt");
        let mut f = fs::File::create(&file).unwrap();
        f.write_all(b"hello").unwrap();
        drop(f);
        // sha256("hello") = 2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824
        assert_eq!(
            sha256_of(&file).unwrap(),
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// Build a `file://` URL for a local path that curl accepts on every OS.
    /// `Path::display()` is not portable: on Windows it yields `C:\...`,
    /// which makes `file://C:\...` — curl needs `file:///C:/...` instead.
    /// Unix absolute paths already start with `/`, so `file://` + `/tmp/...`
    /// is `file:///tmp/...` and needs no extra slash.
    fn file_url_from_str(path: &str) -> String {
        let forward = path.replace('\\', "/");
        let is_drive_path = forward.len() >= 2 && forward.as_bytes()[1] == b':';
        if is_drive_path {
            format!("file:///{forward}")
        } else {
            format!("file://{forward}")
        }
    }

    fn file_url(path: &Path) -> String {
        file_url_from_str(&path.to_string_lossy())
    }

    #[test]
    fn file_url_handles_windows_drive_paths() {
        assert_eq!(
            file_url_from_str("/tmp/x/source.txt"),
            "file:///tmp/x/source.txt"
        );
        assert_eq!(
            file_url_from_str(r"C:\Users\x\source.txt"),
            "file:///C:/Users/x/source.txt"
        );
        assert_eq!(
            file_url_from_str("C:/Users/x/source.txt"),
            "file:///C:/Users/x/source.txt"
        );
    }

    #[test]
    fn download_writes_a_local_file() {
        let dir = env::temp_dir().join(format!("forge-upgrade-download-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let src = dir.join("source.txt");
        let mut f = fs::File::create(&src).unwrap();
        f.write_all(b"upgrade download test").unwrap();
        drop(f);
        let dest = dir.join("dest.txt");
        let url = file_url(&src);
        download(&url, &dest).unwrap();
        assert_eq!(fs::read_to_string(&dest).unwrap(), "upgrade download test");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn download_of_a_missing_file_fails() {
        let dir = env::temp_dir().join(format!(
            "forge-upgrade-download-missing-{}",
            std::process::id()
        ));
        let _ = fs::create_dir_all(&dir);
        let dest = dir.join("dest.txt");
        let url = file_url(&dir.join("no-such-file.txt"));
        assert!(download(&url, &dest).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn running_entries_keep_full_names_and_roles() {
        // Regression test for the upgrade double-restart: the entries
        // must carry the full service names from status, so the
        // single-service calls use them verbatim. A stopped entry is
        // dropped, not restarted.
        let status = vec![
            service::ServiceStatus {
                role: "MCP server",
                name: "forge-anything-mcp".to_string(),
                state: service::ServiceState::Running,
            },
            service::ServiceStatus {
                role: "tunnel",
                name: "forge-anything-mcp-tunnel".to_string(),
                state: service::ServiceState::Running,
            },
            service::ServiceStatus {
                role: "tunnel",
                name: "forge-anything-mcp-tunnel".to_string(),
                state: service::ServiceState::Stopped,
            },
        ];
        assert_eq!(
            running_entries(service::Backend::Systemd, status),
            vec![
                (
                    service::Backend::Systemd,
                    "MCP server",
                    "forge-anything-mcp".to_string()
                ),
                (
                    service::Backend::Systemd,
                    "tunnel",
                    "forge-anything-mcp-tunnel".to_string()
                ),
            ]
        );
    }

    #[test]
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn service_running_reports_a_missing_service_as_not_running() {
        assert_eq!(
            service_running("forge-anything-no-such-service", "ai.no.such.service"),
            Some(false)
        );
    }

    fn test_step(cli: &'static str, service: Option<(&'static str, &'static str)>) -> PluginStep {
        PluginStep {
            harness: "test",
            cli,
            commands: vec![vec!["--version".into()]],
            fallback: None,
            manual: None,
            service,
        }
    }

    #[test]
    fn plugin_skip_reason_covers_each_gate() {
        // No commands at all: the manual note.
        let mut step = test_step("sh", None);
        step.commands = Vec::new();
        step.manual = Some("do it by hand");
        assert_eq!(plugin_skip_reason(&step).as_deref(), Some("do it by hand"));
        // CLI missing: not installed.
        assert_eq!(
            plugin_skip_reason(&test_step("definitely-not-a-real-cli", None)).as_deref(),
            Some("definitely-not-a-real-cli not installed")
        );
    }

    #[test]
    #[cfg(not(target_os = "windows"))]
    fn plugin_skip_reason_proceeds_when_cli_present_and_no_service() {
        assert_eq!(plugin_skip_reason(&test_step("sh", None)), None);
    }

    #[test]
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn plugin_skip_reason_skips_a_step_whose_service_is_not_running() {
        let step = test_step(
            "sh",
            Some(("forge-anything-no-such-service", "ai.no.such.service")),
        );
        assert_eq!(
            plugin_skip_reason(&step).as_deref(),
            Some("forge-anything-no-such-service service not running")
        );
    }

    #[test]
    fn hermes_step_requires_its_gateway_service() {
        let steps = plugin_steps();
        let hermes = steps
            .iter()
            .find(|s| s.harness == "hermes")
            .expect("hermes step");
        assert_eq!(
            hermes.service,
            Some(("hermes-gateway", "ai.hermes.gateway"))
        );
        assert!(
            steps
                .iter()
                .filter(|s| s.harness != "hermes")
                .all(|s| s.service.is_none()),
            "only hermes carries a service gate"
        );
    }

    #[test]
    fn old_cli_rejecting_plugin_commands_is_recognized() {
        // codex 0.98.0, found on a real laptop: no plugin subcommand.
        assert!(cli_lacks_plugin_commands(
            "codex failed: error: unexpected argument 'marketplace' found"
        ));
        assert!(cli_lacks_plugin_commands(
            "error: unrecognized subcommand 'plugin'"
        ));
        assert!(!cli_lacks_plugin_commands(
            "opencode failed: Error: Plugin is not configured"
        ));
    }

    #[test]
    fn plugin_steps_cover_every_harness() {
        let steps = plugin_steps();
        let names: Vec<&str> = steps.iter().map(|s| s.harness).collect();
        for harness in [
            "claude",
            "pi",
            "omp",
            "codex",
            "antigravity",
            "opencode",
            "copilot",
            "hermes",
            "cursor",
            "kimi",
        ] {
            assert!(names.contains(&harness), "missing {harness}");
        }
        let cursor = steps.iter().find(|s| s.harness == "cursor").unwrap();
        assert!(cursor.commands.is_empty());
        assert!(cursor.manual.is_some());
        // Kimi Code manages plugins only through the TUI /plugins
        // commands, so its step is manual like Cursor's.
        let kimi = steps.iter().find(|s| s.harness == "kimi").unwrap();
        assert!(kimi.commands.is_empty());
        assert!(kimi.manual.is_some());
    }

    #[test]
    fn fallback_matches_is_case_insensitive_and_specific() {
        assert!(fallback_matches(
            "opencode failed: Error: Plugin is not configured: forge-anything@git+https://example.com",
            "not configured"
        ));
        assert!(fallback_matches("NOT CONFIGURED", "not configured"));
        assert!(!fallback_matches(
            "opencode failed: exit code 1",
            "not configured"
        ));
        assert!(!fallback_matches(
            "opencode failed: Error: network timeout",
            "not configured"
        ));
    }

    #[test]
    fn opencode_step_falls_back_to_remove_then_add() {
        let steps = plugin_steps();
        let opencode = steps
            .iter()
            .find(|s| s.harness == "opencode")
            .expect("opencode step");
        let fallback = opencode.fallback.as_ref().expect("opencode fallback");
        assert_eq!(fallback.on, "not configured");
        assert_eq!(
            fallback.commands,
            vec![
                vec![
                    "plugin".to_string(),
                    "remove".to_string(),
                    OPENCODE_SPEC.to_string(),
                ],
                vec![
                    "plugin".to_string(),
                    "add".to_string(),
                    OPENCODE_SPEC.to_string(),
                ],
            ]
        );
        assert!(fallback.note.contains("remove + add"));
    }

    #[test]
    fn windows_helper_script_waits_then_moves_then_restarts() {
        let running = vec![
            (
                service::Backend::ScheduledTask,
                "MCP server",
                "forge-anything-mcp".to_string(),
            ),
            (
                service::Backend::ScheduledTask,
                "tunnel",
                "forge-anything-mcp-tunnel".to_string(),
            ),
        ];
        let script = windows_helper_script(
            1234,
            Path::new("C:\\tools\\forge-anything\\.forge-anything.new.1234"),
            Path::new("C:\\tools\\forge-anything\\forge-anything.exe"),
            Path::new("C:\\tools\\forge-anything\\.forge-anything-upgrade.1234.log"),
            &running,
        );
        assert!(
            script.contains("Wait-Process -Id 1234"),
            "waits for the upgrader to exit: {script}"
        );
        assert!(
            script.contains("Move-Item -Force -LiteralPath 'C:\\tools\\forge-anything\\.forge-anything.new.1234' -Destination 'C:\\tools\\forge-anything\\forge-anything.exe'"),
            "moves the staged binary over the installed one: {script}"
        );
        assert!(
            script.contains("schtasks /run /tn $task"),
            "restarts the services through the helper: {script}"
        );
        assert!(
            script.contains("forge-anything-mcp"),
            "names the MCP service: {script}"
        );
        assert!(
            script.contains("forge-anything-mcp-tunnel"),
            "names the tunnel service: {script}"
        );
        assert!(
            script.contains("$LASTEXITCODE -ne 0"),
            "checks each service start and logs a failure: {script}"
        );
        assert!(
            script.contains("Move-Item failed"),
            "logs a failed move instead of continuing silently: {script}"
        );
        assert!(
            script.contains("tunnel-heal --install --name forge-anything-mcp"),
            "refreshes the tunnel watchdog with the new binary: {script}"
        );
        let move_pos = script.find("Move-Item").expect("move in script");
        let heal_pos = script
            .find("tunnel-heal --install")
            .expect("heal in script");
        assert!(
            move_pos < heal_pos,
            "watchdog refresh runs after the swap, with the new binary: {script}"
        );
        assert!(
            script.contains("Remove-Item -LiteralPath $MyInvocation.MyCommand.Path"),
            "deletes itself: {script}"
        );
    }

    #[test]
    fn release_base_url_pins_the_version() {
        assert_eq!(
            release_base_url("4.14.1"),
            "https://github.com/galyarderlabs/forge-anything/releases/download/v4.14.1"
        );
    }
}
