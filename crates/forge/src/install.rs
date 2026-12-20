//! `forge-anything install <harness>`: install the Forge Anything
//! plugin for a harness whose plugin system is a folder on disk.
//!
//! Mistral Vibe reads plugins from `~/.vibe/plugins/<name>/` and has
//! no install command of its own, so the bundle ships inside this
//! binary (the embedded source copy) and `install vibe` writes it
//! there. No repo clone, no copy step for the user.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const VIBE_BUNDLE_PREFIX: &str = ".vibe-plugin/forge-anything/";

const HELP: &str = "forge-anything install: install the Forge Anything plugin for a harness.\n\
     \n\
     Usage: forge-anything install <harness> [--dir <path>]\n\
     \n\
     Harnesses:\n\
       vibe    Mistral Vibe (writes ~/.vibe/plugins/forge-anything)\n\
     \n\
     Options:\n\
       --dir <path>   Install into this directory instead of the default\n\
       --help         Show this help\n\
     \n\
     The plugin bundle is built into this binary, so no repo clone is\n\
     needed. Re-running replaces the installed copy with this binary's\n\
     version. After installing into Vibe, run /reload-plugins in a\n\
     running session (or start a new one), then check /plugins.\n";

pub fn run(args: &[String]) -> Result<ExitCode, (u8, String)> {
    let mut harness: Option<String> = None;
    let mut dir: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" => {
                print!("{HELP}");
                return Ok(ExitCode::from(0));
            }
            "--dir" => {
                i += 1;
                let value = args
                    .get(i)
                    .ok_or((1, "install: --dir needs a path".to_string()))?;
                dir = Some(PathBuf::from(value));
            }
            other if other.starts_with("--dir=") => {
                dir = Some(PathBuf::from(other.trim_start_matches("--dir=")));
            }
            other if !other.starts_with('-') && harness.is_none() => {
                harness = Some(other.to_string());
            }
            other => return Err((1, format!("install: unknown option '{other}' (see --help)"))),
        }
        i += 1;
    }
    match harness.as_deref() {
        Some("vibe") => install_vibe(dir),
        Some(other) => Err((
            1,
            format!("install: unknown harness '{other}' (supported: vibe)"),
        )),
        None => {
            print!("{HELP}");
            Ok(ExitCode::from(1))
        }
    }
}

/// Where Vibe looks for user plugins: `$VIBE_HOME/plugins`, else
/// `~/.vibe/plugins`.
pub(crate) fn vibe_home() -> Result<PathBuf, (u8, String)> {
    if let Ok(vibe_home) = env::var("VIBE_HOME") {
        if !vibe_home.trim().is_empty() {
            return Ok(PathBuf::from(vibe_home));
        }
    }
    let home = env::var("HOME")
        .ok()
        .filter(|h| !h.trim().is_empty())
        .or_else(|| {
            env::var("USERPROFILE")
                .ok()
                .filter(|h| !h.trim().is_empty())
        })
        .ok_or((
            2,
            "install vibe: cannot find your home directory".to_string(),
        ))?;
    Ok(Path::new(&home).join(".vibe"))
}

pub(crate) fn vibe_plugin_dir() -> Result<PathBuf, (u8, String)> {
    Ok(vibe_home()?.join("plugins").join("forge-anything"))
}

fn install_vibe(dir: Option<PathBuf>) -> Result<ExitCode, (u8, String)> {
    let target = match dir {
        Some(d) => d,
        None => vibe_plugin_dir()?,
    };
    let files = forge_scaffold::source::embedded_files(VIBE_BUNDLE_PREFIX);
    if files.is_empty() {
        return Err((
            2,
            "install vibe: this binary carries no Vibe bundle (rebuild from a full checkout)"
                .to_string(),
        ));
    }
    let count = write_bundle(&target, &files).map_err(|e| (2, e))?;
    println!(
        "Installed the Forge Anything Vibe plugin ({count} files) to {}",
        target.display()
    );
    // Vibe plugins can only ship subagents (delegation-only); /agent
    // lists user-selectable agents from ~/.vibe/agents/. Write each
    // Forge agent there too, prefixed forge- to avoid collisions with
    // the user's own agents and approval-policy names.
    let agents_dir = vibe_home().ok().map(|h| h.join("agents"));
    if let Some(agents_dir) = agents_dir {
        match write_selectable_agents(&agents_dir, &files) {
            Ok(n) => println!(
                "Installed {n} selectable agents to {} (pick one with /agent forge-<name>)",
                agents_dir.display()
            ),
            Err(e) => eprintln!("warning: could not install selectable agents: {e}"),
        }
    }
    println!("Next, in Mistral Vibe:");
    println!("  /reload-plugins   (or start a new session)");
    println!("  /plugins          (check forge-anything is listed)");
    println!("  /forge-anything:using-forge-anything");
    Ok(ExitCode::from(0))
}

/// Write each bundled subagent as a user-selectable agent
/// (`forge-<name>.toml`, agent_type = "agent") in Vibe's agents dir.
/// Stale forge-*.toml from a previous install are removed first.
fn write_selectable_agents(agents_dir: &Path, files: &[(&str, &[u8])]) -> Result<usize, String> {
    fs::create_dir_all(agents_dir)
        .map_err(|e| format!("cannot create '{}': {e}", agents_dir.display()))?;
    // Remove only agents a previous install wrote (recorded in the
    // manifest), never user files that happen to start with forge-.
    let manifest = agents_dir.join(".forge-managed-agents");
    if let Ok(previous) = fs::read_to_string(&manifest) {
        for name in previous.lines() {
            if name.starts_with("forge-") && name.ends_with(".toml") && !name.contains('/') {
                let _ = fs::remove_file(agents_dir.join(name));
            }
        }
    }
    let mut count = 0;
    let mut written: Vec<String> = Vec::new();
    for (rel, bytes) in files {
        let Some(name) = rel
            .strip_prefix("ai.mistral.vibe/agents/")
            .and_then(|n| n.strip_suffix(".toml"))
        else {
            continue;
        };
        let text = String::from_utf8_lossy(bytes);
        let mut out = String::new();
        for line in text.lines() {
            // schema_version/safety are subagent-file keys; Vibe reports
            // safety on a selectable agent as a config issue.
            if line.starts_with("schema_version") || line.starts_with("safety") {
                continue;
            }
            if line.starts_with("agent_type") {
                out.push_str("agent_type = \"agent\"\n");
            } else {
                out.push_str(line);
                out.push('\n');
            }
        }
        let dst = agents_dir.join(format!("forge-{name}.toml"));
        fs::write(&dst, out).map_err(|e| format!("cannot write '{}': {e}", dst.display()))?;
        written.push(format!("forge-{name}.toml"));
        count += 1;
    }
    let _ = fs::write(&manifest, written.join("\n") + "\n");
    Ok(count)
}

/// Write the bundle to `target`, replacing any previous install.
/// Writes to a staging sibling first, then swaps, so a failed write
/// never leaves a half-installed plugin behind.
fn write_bundle(target: &Path, files: &[(&str, &[u8])]) -> Result<usize, String> {
    let parent = target.parent().ok_or_else(|| {
        format!(
            "install vibe: '{}' has no parent directory",
            target.display()
        )
    })?;
    fs::create_dir_all(parent).map_err(|e| format!("cannot create '{}': {e}", parent.display()))?;
    let staging = parent.join(format!(".forge-anything.installing-{}", std::process::id()));
    let _ = fs::remove_dir_all(&staging);
    let write_all = || -> Result<usize, String> {
        let mut count = 0;
        for (rel, bytes) in files {
            let dst = staging.join(rel);
            if let Some(p) = dst.parent() {
                fs::create_dir_all(p)
                    .map_err(|e| format!("cannot create '{}': {e}", p.display()))?;
            }
            fs::write(&dst, bytes).map_err(|e| format!("cannot write '{}': {e}", dst.display()))?;
            count += 1;
        }
        Ok(count)
    };
    let count = match write_all() {
        Ok(c) => c,
        Err(e) => {
            let _ = fs::remove_dir_all(&staging);
            return Err(e);
        }
    };
    if target.exists() {
        fs::remove_dir_all(target)
            .map_err(|e| format!("cannot replace '{}': {e}", target.display()))?;
    }
    fs::rename(&staging, target).map_err(|e| {
        let _ = fs::remove_dir_all(&staging);
        format!("cannot install to '{}': {e}", target.display())
    })?;
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundle_is_embedded_with_manifest_and_mcp() {
        let files = forge_scaffold::source::embedded_files(VIBE_BUNDLE_PREFIX);
        let names: Vec<&str> = files.iter().map(|(rel, _)| *rel).collect();
        assert!(names.contains(&"plugin.json"), "manifest embedded");
        assert!(names.contains(&"mcp.json"), "mcp config embedded");
        assert!(
            names.iter().any(|n| n.starts_with("skills/")),
            "skills embedded"
        );
        assert!(
            names
                .iter()
                .any(|n| n.starts_with("ai.mistral.vibe/agents/")),
            "subagents embedded"
        );
        assert!(
            names.contains(&"ai.mistral.vibe/hooks.toml"),
            "hooks embedded"
        );
    }

    #[test]
    fn selectable_agents_are_written_as_agent_type() {
        let base = env::temp_dir().join(format!("forge-agents-test-{}", std::process::id()));
        let agents_dir = base.join("agents");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&agents_dir).unwrap();
        fs::write(agents_dir.join("forge-stale.toml"), b"old").unwrap();
        fs::write(
            agents_dir.join(".forge-managed-agents"),
            b"forge-stale.toml\n",
        )
        .unwrap();
        fs::write(agents_dir.join("forge-mine.toml"), b"keep").unwrap();
        fs::write(agents_dir.join("mine.toml"), b"keep").unwrap();
        let files: Vec<(&str, &[u8])> = vec![(
            "ai.mistral.vibe/agents/software-engineer.toml",
            b"schema_version = 1\nagent_type = \"subagent\"\ndescription = \"x\"\nsafety = \"neutral\"\ninstructions = \"y\"\n",
        )];
        assert_eq!(write_selectable_agents(&agents_dir, &files).unwrap(), 1);
        let written = fs::read_to_string(agents_dir.join("forge-software-engineer.toml")).unwrap();
        assert!(written.contains("agent_type = \"agent\""));
        assert!(!written.contains("safety"));
        assert!(!written.contains("schema_version"));
        assert!(
            !agents_dir.join("forge-stale.toml").exists(),
            "stale removed"
        );
        assert!(agents_dir.join("mine.toml").exists(), "user agent kept");
        assert!(
            agents_dir.join("forge-mine.toml").exists(),
            "user forge- agent kept"
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn write_bundle_replaces_previous_install() {
        let base = env::temp_dir().join(format!("forge-install-test-{}", std::process::id()));
        let target = base.join("plugins").join("forge-anything");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join("stale.txt"), b"old").unwrap();
        let files: Vec<(&str, &[u8])> =
            vec![("plugin.json", b"{}"), ("skills/demo/SKILL.md", b"# demo")];
        assert_eq!(write_bundle(&target, &files).unwrap(), 2);
        assert!(!target.join("stale.txt").exists(), "stale file removed");
        assert_eq!(fs::read(target.join("plugin.json")).unwrap(), b"{}");
        assert!(target.join("skills/demo/SKILL.md").is_file());
        let _ = fs::remove_dir_all(&base);
    }
}
