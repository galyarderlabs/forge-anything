//! `forge-anything policy`: manage the security policy file without
//! hand-editing JSON.
//!
//! The policy file is the same one the MCP server reads at startup:
//! `--policy` first, then `FORGE_MCP_POLICY`, then
//! `~/.config/forge-anything/policy.json`. A change only takes
//! effect when the server restarts (`forge-anything restart` for a
//! deploy, or start the server again).
//!
//! - `policy show [--policy <file>]` prints the stored file: the
//!   file default and the per-tool overrides, or that no file exists
//!   and the mode defaults apply.
//! - `policy <allow|ask|deny> <tool> [--policy <file>]` sets one
//!   per-tool override, creating the file when there is none.
//! - `policy remove <tool> [--policy <file>]` removes one override;
//!   when the last rule goes, the file itself is removed.
//! - `policy default <allow|ask|deny|clear> [--policy <file>]` sets
//!   or clears the file default.
//!
//! Exit 0 when the command did what it says; exit 1 on a usage
//! error (unknown action, missing argument), exit 2 on an operation
//! error (unknown tool, unreadable file).

use crate::security::{PolicyFile, Verdict};
use std::path::PathBuf;
use std::process::ExitCode;

const POLICY_HELP: &str = "\
Usage:\n\
  forge-anything policy show [--policy <file>]\n\
  forge-anything policy <allow|ask|deny> <tool> [--policy <file>]\n\
  forge-anything policy remove <tool> [--policy <file>]\n\
  forge-anything policy default <allow|ask|deny|clear> [--policy <file>]\n\
\n\
The policy file is the same one the MCP server reads at startup:\n\
--policy first, then FORGE_MCP_POLICY, then\n\
~/.config/forge-anything/policy.json. A change only takes effect\n\
when the server restarts (forge-anything restart for a deploy).\n\
\n\
Examples:\n\
  forge-anything policy show\n\
  forge-anything policy allow artcraft-open\n\
  forge-anything policy default ask\n";

/// The reminder every mutating action prints: the server reads the
/// file once at startup, so an edit alone changes nothing until it
/// restarts.
const RESTART_REMINDER: &str =
    "restart the MCP server for this to take effect (forge-anything restart for a deploy).";

pub(crate) fn run(args: &[String]) -> Result<ExitCode, (u8, String)> {
    let mut explicit: Option<String> = None;
    let mut action: Option<String> = None;
    let mut positional: Vec<String> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "--help" | "-h" => {
                print!("{POLICY_HELP}");
                return Ok(ExitCode::from(0));
            }
            "--policy" => {
                i += 1;
                explicit = Some(take_string(args, i, "--policy")?);
            }
            _ if arg.starts_with("--policy=") => {
                explicit = Some(arg.trim_start_matches("--policy=").to_string());
            }
            _ if arg.starts_with('-') => {
                return Err((1, format!("policy: unknown option '{arg}' (see --help)")));
            }
            _ => {
                if action.is_none() {
                    action = Some(arg.clone());
                } else {
                    positional.push(arg.clone());
                }
            }
        }
        i += 1;
    }

    let action = action.ok_or((
        1,
        "policy: expected an action: show, allow, ask, deny, remove, or default (see --help)"
            .to_string(),
    ))?;

    match action.as_str() {
        "show" => {
            check_no_positional(&positional, "show")?;
            show(&explicit)
        }
        "allow" | "ask" | "deny" => {
            let tool = one_positional(&positional, &action)?;
            set_override(&explicit, &tool, verdict(&action))
        }
        "remove" => {
            let tool = one_positional(&positional, "remove")?;
            remove_override(&explicit, &tool)
        }
        "default" => {
            let value = one_positional(&positional, "default")?;
            set_default(&explicit, &value)
        }
        _ => Err((
            1,
            format!(
                "policy: unknown action '{action}' (expected show, allow, ask, deny, remove, or default)"
            ),
        )),
    }
}

fn take_string(args: &[String], i: usize, flag: &str) -> Result<String, (u8, String)> {
    args.get(i)
        .cloned()
        .ok_or((1, format!("policy: {flag} needs a value (see --help)")))
}

fn verdict(action: &str) -> Verdict {
    match action {
        "allow" => Verdict::Allow,
        "ask" => Verdict::Ask,
        _ => Verdict::Deny,
    }
}

/// No extra arguments after the action: `show` takes none.
fn check_no_positional(positional: &[String], action: &str) -> Result<(), (u8, String)> {
    if positional.is_empty() {
        Ok(())
    } else {
        Err((
            1,
            format!("policy: {action} takes no arguments (see --help)"),
        ))
    }
}

/// Exactly one positional argument, or a usage error naming the action.
fn one_positional(positional: &[String], action: &str) -> Result<String, (u8, String)> {
    match positional.len() {
        1 => Ok(positional[0].clone()),
        0 => Err((
            1,
            format!("policy: {action} needs an argument (see --help)"),
        )),
        _ => Err((
            1,
            format!("policy: {action} takes exactly one argument (see --help)"),
        )),
    }
}

/// The policy file path the command works on: the resolved file when
/// one applies, else the config-dir default (created on first write).
fn target_path(explicit: &Option<String>) -> Result<PathBuf, (u8, String)> {
    let explicit_path = explicit.as_deref().map(PathBuf::from);
    let (resolved, _) = crate::security::resolve_policy_path(explicit_path.as_deref());
    match resolved {
        Some(p) => Ok(p),
        None => crate::token::config_dir()
            .map(|d| d.join("policy.json"))
            .map_err(|e| (2, e)),
    }
}

/// Load the stored file at `path`, or an empty one when there is
/// none yet. A present file that does not parse is an error; unknown
/// tool names already in it are reported and kept out, the same way
/// the server treats them.
fn load_or_default(path: &std::path::Path) -> Result<PolicyFile, (u8, String)> {
    if !path.is_file() {
        return Ok(PolicyFile::default());
    }
    let (file, warnings) = crate::security::read_policy_file(path).map_err(|e| (2, e))?;
    for w in warnings {
        eprintln!("warning: {w}");
    }
    Ok(file)
}

/// Write the file, or remove it when no rule is left in it.
/// Unknown rules count as rules: a file holding only rules the
/// server ignores is still a file worth keeping.
fn save_or_delete(path: &std::path::Path, file: &PolicyFile) -> Result<bool, (u8, String)> {
    if file.default.is_none() && file.tools.is_empty() && file.unknown.is_empty() {
        if path.is_file() {
            std::fs::remove_file(path)
                .map_err(|e| (2, format!("cannot remove '{}': {e}", path.display())))?;
        }
        return Ok(true);
    }
    crate::security::write_policy_file(path, file).map_err(|e| (2, e))?;
    Ok(false)
}

/// `show`: the stored file, or that no file exists and the mode
/// defaults apply.
fn show(explicit: &Option<String>) -> Result<ExitCode, (u8, String)> {
    let explicit_path = explicit.as_deref().map(PathBuf::from);
    let (resolved, _) = crate::security::resolve_policy_path(explicit_path.as_deref());
    let path = match resolved {
        Some(p) => p,
        None => target_path(explicit)?,
    };
    if !path.is_file() {
        println!("no policy file at {}", path.display());
        println!(
            "the mode defaults apply: local allows everything; public allows reads, asks for mutations, denies dangerous tools."
        );
        return Ok(ExitCode::from(0));
    }
    let file = load_or_default(&path)?;
    println!("policy file: {}", path.display());
    match file.default {
        Some(v) => println!("default: {}", v.as_str()),
        None => println!("default: mode default"),
    }
    if file.tools.is_empty() {
        println!("overrides: none");
    } else {
        println!("overrides:");
        let mut names: Vec<&String> = file.tools.keys().collect();
        names.sort();
        for name in names {
            println!("  {name}: {}", file.tools[name].as_str());
        }
    }
    if !file.unknown.is_empty() {
        println!("unknown rules (kept, ignored by the server):");
        let mut unknown = file.unknown.clone();
        unknown.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, verdict) in unknown {
            println!("  {name}: {}", verdict.as_str());
        }
    }
    Ok(ExitCode::from(0))
}

/// `allow|ask|deny <tool>`: set one per-tool override.
fn set_override(
    explicit: &Option<String>,
    tool: &str,
    verdict: Verdict,
) -> Result<ExitCode, (u8, String)> {
    if !crate::security::is_policy_tool(tool) {
        return Err((
            2,
            format!(
                "unknown tool '{tool}' (not an MCP tool name; the tool names are listed in docs/MCP.md)"
            ),
        ));
    }
    let path = target_path(explicit)?;
    let mut file = load_or_default(&path)?;
    file.tools.insert(tool.to_string(), verdict);
    save_or_delete(&path, &file)?;
    println!(
        "OK: {tool} is now {} in '{}'",
        verdict.as_str(),
        path.display()
    );
    println!("{RESTART_REMINDER}");
    Ok(ExitCode::from(0))
}

/// `remove <tool>`: drop one override.
fn remove_override(explicit: &Option<String>, tool: &str) -> Result<ExitCode, (u8, String)> {
    let path = target_path(explicit)?;
    let mut file = load_or_default(&path)?;
    if file.tools.remove(tool).is_none() {
        return Err((
            2,
            format!("no override for '{tool}' in '{}'", path.display()),
        ));
    }
    let deleted = save_or_delete(&path, &file)?;
    if deleted {
        println!("OK: removed the {tool} override (no rules left, policy file deleted)");
    } else {
        println!("OK: removed the {tool} override from '{}'", path.display());
    }
    println!("{RESTART_REMINDER}");
    Ok(ExitCode::from(0))
}

/// `default <allow|ask|deny|clear>`: set or clear the file default.
fn set_default(explicit: &Option<String>, value: &str) -> Result<ExitCode, (u8, String)> {
    let path = target_path(explicit)?;
    let mut file = load_or_default(&path)?;
    if value == "clear" {
        file.default = None;
        let deleted = save_or_delete(&path, &file)?;
        if deleted {
            println!("OK: default cleared (no rules left, policy file deleted)");
        } else {
            println!("OK: default cleared in '{}'", path.display());
        }
    } else {
        let Some(v) = Verdict::parse(value) else {
            return Err((
                1,
                format!("policy: default takes allow, ask, deny, or clear (got '{value}')"),
            ));
        };
        file.default = Some(v);
        save_or_delete(&path, &file)?;
        println!("OK: default is now {} in '{}'", v.as_str(), path.display());
    }
    println!("{RESTART_REMINDER}");
    Ok(ExitCode::from(0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_file(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("forge-policy-test-{name}-{}", std::process::id()))
    }

    #[test]
    fn set_override_creates_the_file_and_round_trips() {
        let path = temp_file("create");
        let _ = fs::remove_file(&path);
        let mut file = load_or_default(&path).unwrap();
        assert!(file.tools.is_empty());
        file.tools
            .insert("artcraft-open".to_string(), Verdict::Allow);
        crate::security::write_policy_file(&path, &file).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("\"tools\":{\"artcraft-open\":\"allow\"}"),
            "file holds the override as compact JSON: {text}"
        );
        let (back, _) = crate::security::read_policy_file(&path).unwrap();
        assert_eq!(back.tools.get("artcraft-open"), Some(&Verdict::Allow));
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn set_override_keeps_the_other_rules_and_the_default() {
        let path = temp_file("keep");
        fs::write(&path, r#"{"default": "ask", "tools": {"read": "allow"}}"#).unwrap();
        let mut file = load_or_default(&path).unwrap();
        assert_eq!(file.default, Some(Verdict::Ask));
        file.tools
            .insert("artcraft-open".to_string(), Verdict::Allow);
        crate::security::write_policy_file(&path, &file).unwrap();
        let (back, _) = crate::security::read_policy_file(&path).unwrap();
        assert_eq!(back.default, Some(Verdict::Ask));
        assert_eq!(back.tools.get("read"), Some(&Verdict::Allow));
        assert_eq!(back.tools.get("artcraft-open"), Some(&Verdict::Allow));
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn save_or_delete_removes_the_file_when_no_rule_is_left() {
        let path = temp_file("delete");
        fs::write(&path, r#"{"tools": {"read": "allow"}}"#).unwrap();
        let mut file = load_or_default(&path).unwrap();
        file.tools.remove("read");
        let deleted = save_or_delete(&path, &file).unwrap();
        assert!(deleted, "empty policy deletes the file");
        assert!(!path.exists(), "file is gone");
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn run_rejects_an_unknown_tool() {
        let path = temp_file("unknown");
        let args: Vec<String> = vec![
            "allow".to_string(),
            "not-a-tool".to_string(),
            "--policy".to_string(),
            path.to_string_lossy().to_string(),
        ];
        let err = run(&args).expect_err("unknown tool must fail");
        assert_eq!(err.0, 2, "unknown tool is an operation error");
        assert!(
            err.1.contains("unknown tool"),
            "error names itself: {}",
            err.1
        );
        assert!(!path.exists(), "failed set writes nothing");
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn run_default_set_and_clear_round_trip() {
        let path = temp_file("default");
        let _ = fs::remove_file(&path);
        let p = path.to_string_lossy().to_string();
        run(&[
            "default".to_string(),
            "ask".to_string(),
            "--policy".to_string(),
            p.clone(),
        ])
        .unwrap();
        let (file, _) = crate::security::read_policy_file(&path).unwrap();
        assert_eq!(file.default, Some(Verdict::Ask));
        run(&[
            "default".to_string(),
            "clear".to_string(),
            "--policy".to_string(),
            p.clone(),
        ])
        .unwrap();
        assert!(!path.exists(), "clearing the only rule deletes the file");
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn unknown_rules_survive_a_rewrite() {
        let path = temp_file("unknown-keep");
        fs::write(
            &path,
            r#"{"tools": {"read": "allow", "not-a-tool": "deny"}}"#,
        )
        .unwrap();
        // Load strips the unknown rule from the effective set but keeps it.
        let mut file = load_or_default(&path).unwrap();
        assert_eq!(file.tools.get("read"), Some(&Verdict::Allow));
        assert_eq!(
            file.unknown,
            vec![("not-a-tool".to_string(), Verdict::Deny)]
        );
        // A mutation rewrites the file; the unknown rule must survive it.
        file.tools
            .insert("artcraft-open".to_string(), Verdict::Allow);
        crate::security::write_policy_file(&path, &file).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("\"not-a-tool\":\"deny\""),
            "unknown rule survives the rewrite: {text}"
        );
        let (back, warnings) = crate::security::read_policy_file(&path).unwrap();
        assert_eq!(warnings.len(), 1, "still warns: {warnings:?}");
        assert_eq!(
            back.unknown,
            vec![("not-a-tool".to_string(), Verdict::Deny)],
            "unknown rule still there after the round-trip"
        );
        assert_eq!(back.tools.get("artcraft-open"), Some(&Verdict::Allow));
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn save_or_delete_keeps_the_file_when_only_unknown_rules_remain() {
        let path = temp_file("unknown-only");
        fs::write(&path, r#"{"tools": {"not-a-tool": "deny"}}"#).unwrap();
        let file = load_or_default(&path).unwrap();
        assert!(file.tools.is_empty());
        let deleted = save_or_delete(&path, &file).unwrap();
        assert!(!deleted, "a file of only unknown rules is not deleted");
        assert!(path.exists(), "file is kept");
        let _ = fs::remove_file(&path);
    }
}
