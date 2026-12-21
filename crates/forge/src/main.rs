//! `forge-anything`: the Forge Anything CLI, in Rust.
//!
//! The interface, help text and exit codes:
//!
//! ```text
//! forge-anything <command> [options]
//!
//! scaffold  Initialize a new Forge Anything project (native Rust)
//! company   Import an agent-company package into a project
//! mcp       Run the Forge Anything MCP server (stdio, or HTTP with --http)
//! deploy    Put the MCP server on the internet via Cloudflare Tunnel
//! config    Store settings once (image/video keys)
//! voice     Test computer-use voice narration (voice test)
//! memory    Add, patch, or remove one memory entry
//! policy    Show or change the security policy file
//! start     Start the deployed MCP server and tunnel
//! stop      Stop the deployed MCP server and tunnel
//! restart   Restart the deployed MCP server and tunnel
//! status    Show whether the deployed services run and answer
//! install   Install the plugin for a harness (vibe)
//! upgrade   Upgrade the installed binary and the harness plugins
//! smoke     Run system integrity checks
//! verify    Run the QUICK_START phase 3 verification end to end
//! version   Show current Forge Anything version
//! help      Show this help message
//! ```
//!
//! `scaffold` runs the native Rust scaffold (`forge-scaffold`). `company
//! import` copies an agent-company package (built by the company-creator
//! skill) into `company/<slug>/` in a project. `mcp`
//! runs the MCP server (tools: list_skills, read_skill, read_command,
//! scaffold, company_import) over JSON-RPC 2.0 on stdin/stdout, or over HTTP with
//! `--http` (bearer token required). `deploy` creates a Cloudflare
//! Tunnel for the user's own account, sets the hostname's DNS, and runs
//! the MCP server plus the tunnel. `config` stores the image/video
//! settings once, so `mcp` and `deploy` read them when neither a flag
//! nor an environment variable is given. `memory` adds, patches, or
//! removes one curated memory entry (the project `MEMORY.md`, an
//! agent's `MEMORY.md`, or the user-scope `USER.md`), the CLI mirror
//! of the `memory` MCP tool. `policy` manages the security policy
//! file the MCP server reads at startup: show it, or set per-tool
//! allow/ask/deny rules and the file default, without hand-editing
//! JSON. `start`, `stop`, `restart`,
//! and `status` manage the services `deploy` installed, on the service backend
//! for the OS. `smoke`
//! still runs the repo's `scripts/smoke.sh` with the arguments passed
//! through, and the CLI exits with the script's exit code. `verify`
//! runs the QUICK_START phase 3 checks (version, scaffold, gitkeep,
//! MCP list_skills over stdio, company import and read-back) in a fresh
//! temp dir that is removed when done, and prints PASS or FAIL per step.
//! With `--http` it runs the phase 4 checks over HTTP instead: the
//! server starts on 127.0.0.1 with an ephemeral port and a generated
//! token, and is stopped when done.
//! Installation is via each harness's native plugin manifest; the one
//! exception is `install vibe`, because Mistral Vibe has no install
//! command of its own, so the CLI writes its bundled plugin folder.
//!
//! The version comes from the source checkout's `package.json`, falling
//! back to the crate version.

mod binary_inspect;
mod company;
mod config;
mod delegate;
mod deploy;
mod desktop;
mod http;
mod install;
mod js_inspect;
mod json;
mod lifecycle;
mod mcp;
mod memory;
mod oauth;
mod platform;
mod policy;
mod security;
mod service;
mod session_store;
mod token;
mod upgrade;
mod verify;
mod version;
mod voice;

use forge_scaffold::{scaffold as rs_scaffold, source as rs_source};
use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err((code, message)) => {
            eprintln!("forge-anything: {message}");
            ExitCode::from(code)
        }
    }
}

fn run() -> Result<ExitCode, (u8, String)> {
    let args: Vec<String> = env::args().skip(1).collect();
    let command = args.first().cloned();
    let rest: Vec<String> = args.iter().skip(1).cloned().collect();

    let command = match command {
        None => {
            print!("{}", help_text());
            return Ok(ExitCode::from(0));
        }
        Some(c) => c,
    };

    match command.as_str() {
        "help" | "--help" | "-h" => {
            print!("{}", help_text());
            Ok(ExitCode::from(0))
        }
        "version" | "--version" | "-v" => {
            println!("Forge Anything v{}", version::version());
            Ok(ExitCode::from(0))
        }
        "scaffold" => run_scaffold(&rest),
        "company" => company::run(&rest),
        "mcp" => Ok(mcp::run(&rest)),
        "deploy" => Ok(deploy::run(&rest)),
        "mcp-key" => deploy::run_key(&rest),
        "desktop-key" => desktop::run_key_cli(&rest),
        "voice" => crate::voice::run_cli(&rest),
        "install" => install::run(&rest),
        "config" => config::run(&rest),
        "memory" => memory::run(&rest),
        "session-search" => run_session_search(&rest),
        "policy" => policy::run(&rest),
        "start" | "stop" | "restart" | "status" => lifecycle::run(&command, &rest),
        // Internal: the tunnel watchdog's heal check, run by the
        // timer/agent/task `deploy` installs. Not in the help list.
        "tunnel-heal" => lifecycle::run_tunnel_heal(&rest),
        // Internal: the SUDO_ASKPASS helper the MCP server points
        // sudo at when a sudo password is stored. Prints the stored
        // password for sudo's prompt; not in the help list.
        "askpass" => run_askpass(),
        "upgrade" => upgrade::run(&rest),
        "smoke" => run_script_command(&command, &rest),
        "verify" => verify::run(&rest),
        _ => {
            eprintln!("[ERR] Unknown command: {command}");
            print!("{}", help_text());
            Ok(ExitCode::from(1))
        }
    }
}

/// `forge-anything askpass` (internal): print the stored sudo
/// password on stdout, for sudo's askpass mechanism. sudo invokes
/// the helper for every password prompt, so a PAM stack that runs
/// pam_fprintd first — which consumes the single line `sudo -S`
/// buffers, then times out — still gets the password when pam_unix
/// finally prompts. The password never travels in argv or stdin.
fn run_askpass() -> Result<ExitCode, (u8, String)> {
    match config::sudo_password() {
        Some(password) if !password.is_empty() => {
            println!("{password}");
            Ok(ExitCode::from(0))
        }
        _ => Ok(ExitCode::from(1)),
    }
}

/// `forge-anything scaffold [dir] [--name <name>] [--force] [--source <dir>]`.
/// No dir means the current directory; a dir argument is honored.
/// `forge-anything session-search <query> [--session <id>] [--max-results N]`.
/// Reads the persisted session records; writes none.
fn run_session_search(args: &[String]) -> Result<ExitCode, (u8, String)> {
    let mut query: Option<String> = None;
    let mut session: Option<String> = None;
    let mut max_results = 10usize;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" => {
                println!(
                    "forge-anything session-search <query> [--session <id>] [--max-results N]"
                );
                return Ok(ExitCode::from(0));
            }
            "--session" => {
                i += 1;
                session = Some(take_string(args, i, "--session")?);
            }
            "--max-results" => {
                i += 1;
                max_results = take_string(args, i, "--max-results")?
                    .parse()
                    .map_err(|_| (1, "--max-results needs a number".to_string()))?;
            }
            other if !other.starts_with('-') && query.is_none() => {
                query = Some(other.to_string());
            }
            other => return Err((1, format!("session-search: unknown option '{other}'"))),
        }
        i += 1;
    }
    let query = query.ok_or((1, "session-search needs a query".to_string()))?;
    let hits =
        session_store::search(&query, session.as_deref(), max_results).map_err(|e| (2, e))?;
    if hits.is_empty() {
        println!("no session records match '{query}'");
        return Ok(ExitCode::from(0));
    }
    for hit in hits {
        println!(
            "[{} {}] {} {} -> {}",
            hit.session_id, hit.timestamp, hit.tool, hit.arguments, hit.result
        );
    }
    Ok(ExitCode::from(0))
}

fn run_scaffold(args: &[String]) -> Result<ExitCode, (u8, String)> {
    let mut target: Option<PathBuf> = None;
    let mut source: Option<PathBuf> = None;
    let mut name = String::new();
    let mut force = false;

    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "--help" | "-h" => {
                print!("{SCAFFOLD_HELP}");
                return Ok(ExitCode::from(0));
            }
            "--force" | "-f" => force = true,
            "--source" => {
                i += 1;
                source = Some(take_path(args, i, "--source")?);
            }
            "--name" => {
                i += 1;
                name = take_string(args, i, "--name")?;
            }
            _ if arg.starts_with("--source=") => {
                source = Some(PathBuf::from(arg.trim_start_matches("--source=")));
            }
            _ if arg.starts_with("--name=") => {
                name = arg.trim_start_matches("--name=").to_string();
            }
            _ if arg.starts_with('-') => {
                return Err((1, format!("scaffold: unknown option '{arg}' (see --help)")));
            }
            _ => {
                if target.is_some() {
                    return Err((
                        1,
                        "scaffold: expected at most one target directory".to_string(),
                    ));
                }
                target = Some(PathBuf::from(arg));
            }
        }
        i += 1;
    }

    // Default target: the current directory (absolute, so the project name
    // derives from the real directory name, not ".").
    let target = match target {
        Some(t) => t,
        None => {
            env::current_dir().map_err(|e| (2, format!("cannot read current directory: {e}")))?
        }
    };

    let src = rs_source::resolve(source.as_deref()).map_err(|e| (2, e))?;
    let summary = rs_scaffold::scaffold(&src, &target, &name, force).map_err(|e| (2, e))?;

    let display_name = if name.is_empty() {
        target
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "project".to_string())
    } else {
        name
    };
    println!(
        "scaffolded {display_name} into '{}': {} design specs, {} files total",
        target.display(),
        summary.design_specs,
        summary.files,
    );
    println!("source: {}", src.display());
    Ok(ExitCode::from(0))
}

/// `forge-anything smoke [args...]`: run the repo's smoke-test script.
fn run_script_command(command: &str, args: &[String]) -> Result<ExitCode, (u8, String)> {
    let script_name = match command {
        "smoke" if cfg!(target_os = "windows") => "smoke.ps1",
        "smoke" => "smoke.sh",
        _ => unreachable!("command already matched"),
    };
    let src = rs_source::resolve(None).map_err(|e| (2, e))?;
    let script = src.join("scripts").join(script_name);
    if !script.is_file() {
        return Err((2, format!("source is missing scripts/{script_name}")));
    }
    Ok(delegate::run_script(&script, args))
}

fn take_path(args: &[String], i: usize, flag: &str) -> Result<PathBuf, (u8, String)> {
    args.get(i)
        .map(PathBuf::from)
        .ok_or_else(|| (1, format!("{flag} needs a value")))
}

fn take_string(args: &[String], i: usize, flag: &str) -> Result<String, (u8, String)> {
    args.get(i)
        .cloned()
        .ok_or_else(|| (1, format!("{flag} needs a value")))
}

/// The help text (leading blank line and trailing spaces included).
fn help_text() -> String {
    let v = version::version();
    format!(
        "\nForge Anything CLI v{v}\n\
         Forge anything with AI agents.\n\
         \n\
         Usage:\n\
         \x20 forge-anything <command> [options]\n\
         \n\
         Commands:\n\
         \x20 scaffold  Initialize a new Forge Anything project\n\
         \x20 company   Import an agent-company package into a project\n\
         \x20 mcp       Run the Forge Anything MCP server\n\
         \x20 deploy    Put the MCP server on the internet\n\
         \x20 mcp-key   Show, create, rotate, or delete the MCP bearer token\n\
         \x20 config    Store settings once (image/video keys)\n\
         \x20 voice     Test computer-use voice narration (voice test)\n\
         \x20 memory    Add, patch, or remove one memory entry\n\
         \x20 policy    Show or change the security policy file\n\
         \x20 start     Start the deployed MCP server and tunnel\n\
         \x20 stop      Stop the deployed MCP server and tunnel\n\
         \x20 restart   Restart the deployed MCP server and tunnel\n\
         \x20 status    Show whether the deployed services run and answer\n\
         \x20 install   Install the plugin for a harness (vibe)\n\
         \x20 upgrade   Upgrade the binary and the harness plugins\n\
         \x20 smoke     Run system integrity checks\n\
         \x20 verify    Run the phase 3 verification end to end\n\
         \x20 version   Show current Forge Anything version\n\
         \x20 help      Show this help message\n\
         \n\
         Examples:\n\
         \x20 forge-anything scaffold\n\
         \x20 forge-anything company import --from ./my-company\n\
         \x20 forge-anything mcp\n\
         \x20 forge-anything deploy --domain mcp.example.com\n\
         \x20 forge-anything config set image-api-key <key>\n\
         \x20 forge-anything install vibe\n\
         \x20 forge-anything start\n\
         \x20 forge-anything status\n\
         \x20 forge-anything smoke\n\
         \x20 forge-anything verify\n\
         \x20   \n"
    )
}

const SCAFFOLD_HELP: &str = "forge-anything scaffold: initialize a new Forge Anything project.\n\
     \n\
     Usage: forge-anything scaffold [OPTIONS] [dir]\n\
     \n\
     Options:\n\
       --source <dir>   Forge Anything checkout to copy from\n\
                        (default: auto-detect, else the built-in copy;\n\
                        see FORGE_SOURCE)\n\
       --name <name>    Project name for the generated README\n\
                        (default: the target directory's name)\n\
       --force          Scaffold into a non-empty directory\n\
       --help           Show this help\n\
     \n\
     No dir means the current directory. The scaffolded project gets the docs\n\
     structure, the 17 departments with their audit templates, and the empty\n\
     .agents/ layout for the project's own skills, agents, and commands.\n\
     The skills, agents, and commands themselves live in the layers, not\n\
     in the project.\n";
