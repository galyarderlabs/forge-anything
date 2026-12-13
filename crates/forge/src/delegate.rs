//! Run the repo's smoke-test script on behalf of the CLI.
//!
//! This is the transitional layer: the CLI surface is Rust, while the
//! `smoke` implementation is still the existing script. The script is run
//! as `bash <script> <args...>` with inherited stdio and environment, and
//! the CLI exits with the script's exit code.

use std::path::Path;
use std::process::{Command, ExitCode};

/// Run `script` (a `.sh` via bash, a `.py` via python3) with `args`.
/// Returns the script's exit code (0 when it exits cleanly).
pub fn run_script(script: &Path, args: &[String]) -> ExitCode {
    let ext = script.extension().and_then(|e| e.to_str()).unwrap_or("");
    let (program, prefix): (&str, &[&str]) = match ext {
        "py" if cfg!(target_os = "windows") => ("python", &[]),
        "py" => ("python3", &[]),
        "ps1" => (
            "powershell",
            &["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"],
        ),
        _ => ("bash", &[]),
    };

    match Command::new(program)
        .args(prefix)
        .arg(script)
        .args(args)
        .stdin(std::process::Stdio::inherit())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit())
        .status()
    {
        Ok(status) => ExitCode::from(status.code().unwrap_or(1) as u8),
        Err(e) => {
            eprintln!(
                "forge-anything: cannot run {program} '{}': {e}",
                script.display()
            );
            ExitCode::from(2)
        }
    }
}
