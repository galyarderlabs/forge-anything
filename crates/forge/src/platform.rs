//! Per-OS foundations: home and config directories, the shell, and
//! program lookup. Linux is the proven platform; Windows and macOS
//! get the same shapes through their own conventions instead of
//! Linux assumptions leaking through (HOME, `sh`, XDG paths, no
//! `.exe`).

use std::env;
use std::path::PathBuf;
use std::process::Command;

/// The user's home directory: `$HOME` on Unix, `%USERPROFILE%` on
/// Windows (where HOME is usually unset).
pub fn home_dir() -> Result<PathBuf, String> {
    let vars: &[&str] = if cfg!(target_os = "windows") {
        &["USERPROFILE", "HOME"]
    } else {
        &["HOME"]
    };
    for var in vars {
        if let Ok(dir) = env::var(var) {
            if !dir.is_empty() {
                return Ok(PathBuf::from(dir));
            }
        }
    }
    Err("neither HOME nor USERPROFILE is set".to_string())
}

/// The per-user config directory for Forge Anything:
/// `$XDG_CONFIG_HOME/forge-anything` or `~/.config/forge-anything`
/// on Linux, `~/Library/Application Support/forge-anything` on
/// macOS, `%APPDATA%\forge-anything` on Windows. An existing legacy
/// `~/.config/forge-anything` wins on macOS/Windows so an install
/// that already wrote there keeps its token and settings.
pub fn config_dir() -> Result<PathBuf, String> {
    if let Ok(dir) = env::var("XDG_CONFIG_HOME") {
        if !dir.is_empty() {
            return Ok(PathBuf::from(dir).join("forge-anything"));
        }
    }
    let home = home_dir()?;
    let legacy = home.join(".config").join("forge-anything");
    if cfg!(target_os = "windows") {
        if legacy.is_dir() {
            return Ok(legacy);
        }
        if let Ok(appdata) = env::var("APPDATA") {
            if !appdata.is_empty() {
                return Ok(PathBuf::from(appdata).join("forge-anything"));
            }
        }
        return Ok(legacy);
    }
    if cfg!(target_os = "macos") {
        if legacy.is_dir() {
            return Ok(legacy);
        }
        return Ok(home
            .join("Library")
            .join("Application Support")
            .join("forge-anything"));
    }
    Ok(legacy)
}

/// A command that runs `script` in the OS shell: `sh -c` on Unix,
/// PowerShell on Windows.
pub fn shell_command(script: &str) -> Command {
    if cfg!(target_os = "windows") {
        let mut cmd = Command::new("powershell");
        cmd.args([
            "-NoProfile",
            "-Command",
            &format!("{script}\n; exit $LASTEXITCODE"),
        ]);
        cmd
    } else {
        let mut cmd = Command::new("sh");
        cmd.arg("-c").arg(script);
        cmd
    }
}

/// Candidate file names for a program on this OS: the bare name on
/// Unix; `.exe`, `.cmd`, and `.bat` variants on Windows, where a
/// bare name on PATH is not a runnable file.
pub fn program_candidates(name: &str) -> Vec<String> {
    if cfg!(target_os = "windows") && !name.contains('.') {
        vec![
            format!("{name}.exe"),
            format!("{name}.cmd"),
            format!("{name}.bat"),
        ]
    } else {
        vec![name.to_string()]
    }
}

/// Find a program on PATH (with Windows extensions), or None.
pub fn find_on_path(name: &str) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        for candidate_name in program_candidates(name) {
            let candidate = dir.join(candidate_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn program_candidates_match_the_os() {
        let names = program_candidates("forge-anything");
        if cfg!(target_os = "windows") {
            assert!(names.contains(&"forge-anything.exe".to_string()));
        } else {
            assert_eq!(names, vec!["forge-anything".to_string()]);
        }
    }
}
