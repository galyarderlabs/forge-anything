//! `forge-anything config`: persist CLI settings once, so no flag or
//! environment variable has to be repeated on every run.
//!
//! Today the image/video settings only exist per invocation: the
//! `--image-api-key` / `--video-api-key` (and base/model) flags, or
//! the `FORGE_IMAGE_*` / `FORGE_VIDEO_*` variables. `config set`
//! stores them in `~/.config/forge-anything/config.env` (mode 0600),
//! and `mcp` and `deploy` read the stored values when neither a flag
//! nor a variable is given. Precedence, everywhere: flag beats
//! variable, variable beats saved config, saved config beats the
//! built-in default.
//!
//! The file is plain `NAME=value` lines, the same shape as the
//! `deploy-<name>.env` files `deploy` writes, so one reader serves
//! both. Values are secrets: they are never printed in full anywhere
//! (`get` and `list` show a masked form), never written to logs, and
//! never echoed in errors.
//!
//! - `config set <key> <value>` stores one setting.
//! - `config get <key>` shows whether it is set (masked).
//! - `config list` shows all nineteen settings (masked or not set).
//! - `config unset <key>` removes one setting.
//!
//! Exit 0 when the command did what it says; exit 1 on an unknown
//! setting or action, a missing value, or a value that cannot be
//! stored (empty, or spanning lines).

use crate::token::config_dir;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

/// The nineteen settings, each as (CLI name, environment variable name),
/// in the order the tools document them: key, base URL, model, for
/// each of image and video, then key and base URL for the web tools,
/// then the packages allowlist and the sudo password.
pub const SETTINGS: [(&str, &str); 19] = [
    ("image-api-key", "FORGE_IMAGE_API_KEY"),
    ("image-api-base", "FORGE_IMAGE_API_BASE"),
    ("image-model", "FORGE_IMAGE_MODEL"),
    ("video-api-key", "FORGE_VIDEO_API_KEY"),
    ("video-api-base", "FORGE_VIDEO_API_BASE"),
    ("video-model", "FORGE_VIDEO_MODEL"),
    ("web-api-key", "FORGE_WEB_API_KEY"),
    ("web-api-base", "FORGE_WEB_API_BASE"),
    ("web-search-model", "FORGE_WEB_SEARCH_MODEL"),
    ("web-fetch-model", "FORGE_WEB_FETCH_MODEL"),
    ("update-scripts", "FORGE_UPDATE_SCRIPTS"),
    ("sudo-password", "FORGE_SUDO_PASSWORD"),
    ("desktop-key", "FORGE_DESKTOP_KEY"),
    ("voice-api-key", "FORGE_VOICE_API_KEY"),
    ("voice-api-base", "FORGE_VOICE_API_BASE"),
    ("voice-model", "FORGE_VOICE_MODEL"),
    ("voice-voice", "FORGE_VOICE_VOICE"),
    ("voice-narrator-model", "FORGE_VOICE_NARRATOR_MODEL"),
    ("voice-narration", "FORGE_VOICE_NARRATION"),
];

/// The environment variable holding the operator's sudo password,
/// when they chose to store one. Plaintext in the 0600 config file,
/// the same trade Hermes Agent makes with `sudo_password`: it lets
/// the packages tool (and a literal `sudo` in the shell tool) run
/// system updates without a passwordless-sudo rule. It is never
/// printed, logged, put in argv, or returned by any tool; display
/// masks it completely, not even the last four characters.
pub const SUDO_PASSWORD_ENV: &str = "FORGE_SUDO_PASSWORD";

/// The environment variable holding the /desktop key, separate from
/// the MCP bearer token on purpose (agents vs human; revoke either
/// without breaking the other). Managed by `desktop-key`.
pub const DESKTOP_KEY_ENV: &str = "FORGE_DESKTOP_KEY";

/// The stored sudo password, resolved like every setting (the
/// environment variable beats the saved config). Read fresh on
/// every use, so `config set` applies without a server restart.
pub fn sudo_password() -> Option<String> {
    resolve(&None, SUDO_PASSWORD_ENV, &load())
}

/// Display mask for one setting. The sudo password masks fully:
/// even its last four characters are a credential hint.
pub fn mask_for(cli_name: &str, value: &str) -> String {
    if cli_name == "sudo-password" || cli_name == "desktop-key" {
        "****".to_string()
    } else {
        mask(value)
    }
}

/// The environment variable name for a CLI setting name, or None
/// when the name is not one of the nineteen settings.
pub fn env_name(cli_name: &str) -> Option<&'static str> {
    SETTINGS
        .iter()
        .find(|(cli, _)| *cli == cli_name)
        .map(|(_, env)| *env)
}

/// The eight valid setting names, comma-separated, for error messages.
fn valid_keys() -> String {
    SETTINGS
        .iter()
        .map(|(cli, _)| *cli)
        .collect::<Vec<_>>()
        .join(", ")
}

/// The saved-settings file: `~/.config/forge-anything/config.env`.
/// Same `NAME=value` shape as the `deploy-<name>.env` files, so the
/// settings and the deploy env file share one format.
pub fn config_path() -> Result<PathBuf, String> {
    Ok(config_dir()?.join("config.env"))
}

/// Load the saved settings, keyed by environment variable name. A
/// missing or unreadable file means no saved settings, never an
/// error: the server must start with no config at all.
pub fn load() -> HashMap<String, String> {
    match config_path() {
        Ok(path) => load_from(&path),
        Err(_) => HashMap::new(),
    }
}

/// Load settings from one file. Blank lines, `#` comments, and lines
/// without `=` are ignored; a value may contain `=` (split on the
/// first one). Surrounding whitespace is trimmed on both sides: a
/// stored key never means to carry it.
pub(crate) fn load_from(path: &std::path::Path) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let Ok(text) = fs::read_to_string(path) else {
        return out;
    };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        let name = name.trim();
        let value = value.trim();
        if name.is_empty() || value.is_empty() {
            continue;
        }
        out.insert(name.to_string(), value.to_string());
    }
    out
}

/// Save the settings to the config file (mode 0600). The write goes
/// through a temp file in the same directory and is renamed into
/// place, so a concurrent reader never sees a half-written file.
/// Keys are written sorted, so the file is stable to read.
fn save(values: &HashMap<String, String>) -> Result<(), String> {
    let path = config_path()?;
    save_to(&path, values)
}

pub(crate) fn save_to(
    path: &std::path::Path,
    values: &HashMap<String, String>,
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    let mut names: Vec<&String> = values.keys().collect();
    names.sort();
    let mut text = String::new();
    for name in names {
        text.push_str(&format!("{}={}\n", name, values[name]));
    }
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    fs::write(&tmp, &text).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    // The mode is part of the save, not a nicety: if it cannot be
    // set to 0600, the secret must not be stored at all, so fail
    // closed and remove the temp file instead of leaving a
    // world-readable copy behind.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Err(e) = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600)) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("cannot set permissions on {}: {e}", tmp.display()));
        }
    }
    fs::rename(&tmp, path).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(())
}

/// Mask a stored value for display: `****` plus the last four
/// characters. Short values show as `****` alone, so nothing about
/// the value leaks beyond the fact that it is set.
pub fn mask(value: &str) -> String {
    let count = value.chars().count();
    if count > 4 {
        let tail: String = value.chars().skip(count - 4).collect();
        format!("****{tail}")
    } else {
        "****".to_string()
    }
}

/// Resolve one setting in precedence order: a non-empty flag beats a
/// non-empty environment variable, which beats a non-empty saved
/// config value. `env_value` is the variable already read, so the
/// precedence is unit-testable without touching the process
/// environment.
pub fn resolve_with(
    flag: &Option<String>,
    env_value: Option<String>,
    config: &HashMap<String, String>,
    env_name: &str,
) -> Option<String> {
    let non_empty = |v: Option<String>| v.filter(|v| !v.trim().is_empty());
    non_empty(flag.clone())
        .or_else(|| non_empty(env_value))
        .or_else(|| non_empty(config.get(env_name).cloned()))
}

/// Resolve one setting, reading the environment variable itself.
pub fn resolve(
    flag: &Option<String>,
    env_name: &str,
    config: &HashMap<String, String>,
) -> Option<String> {
    resolve_with(flag, std::env::var(env_name).ok(), config, env_name)
}

/// Store one setting. The key must be one of the nineteen settings; the
/// value must be non-empty and a single line (a stored value is one
/// `NAME=value` line, so a newline in it would corrupt the file).
/// The value is trimmed: a key never means to carry surrounding
/// whitespace.
pub fn set(cli_name: &str, value: &str) -> Result<(), String> {
    let env = env_name(cli_name).ok_or_else(|| {
        format!(
            "unknown setting '{cli_name}'. Valid settings: {}",
            valid_keys()
        )
    })?;
    let value = value.trim();
    if value.is_empty() {
        return Err(format!("{cli_name}: value must not be empty"));
    }
    if value.contains('\n') || value.contains('\r') {
        return Err(format!("{cli_name}: value must be a single line"));
    }
    let mut values = load();
    values.insert(env.to_string(), value.to_string());
    save(&values)
}

/// Remove one setting. Returns whether it was set.
pub fn unset(cli_name: &str) -> Result<bool, String> {
    let env = env_name(cli_name).ok_or_else(|| {
        format!(
            "unknown setting '{cli_name}'. Valid settings: {}",
            valid_keys()
        )
    })?;
    let mut values = load();
    let was_set = values.remove(env).is_some();
    if was_set {
        save(&values)?;
    }
    Ok(was_set)
}

/// Dispatch `forge-anything config <action> ...`.
pub fn run(args: &[String]) -> Result<ExitCode, (u8, String)> {
    let action = args.first().cloned();
    let rest: &[String] = if args.is_empty() { &[] } else { &args[1..] };
    match action.as_deref() {
        None => {
            print!("{CONFIG_HELP}");
            Ok(ExitCode::from(0))
        }
        Some("--help") | Some("-h") | Some("help") => {
            print!("{CONFIG_HELP}");
            Ok(ExitCode::from(0))
        }
        Some("set") => run_set(rest),
        Some("get") => run_get(rest),
        Some("list") => run_list(rest),
        Some("unset") => run_unset(rest),
        Some(other) => Err((
            1,
            format!(
                "config: unknown action '{other}'. Actions: set, get, list, unset (see --help)"
            ),
        )),
    }
}

fn need_key_value<'a>(
    rest: &'a [String],
    action: &str,
) -> Result<(&'a str, &'a str), (u8, String)> {
    match rest {
        [key, value] => Ok((key.as_str(), value.as_str())),
        _ => Err((
            1,
            format!("config {action}: expected '<key> <value>' (see --help)"),
        )),
    }
}

fn need_key<'a>(rest: &'a [String], action: &str) -> Result<&'a str, (u8, String)> {
    match rest {
        [key] => Ok(key.as_str()),
        _ => Err((1, format!("config {action}: expected '<key>' (see --help)"))),
    }
}

fn run_set(rest: &[String]) -> Result<ExitCode, (u8, String)> {
    let (key, value) = need_key_value(rest, "set")?;
    // A value of `-` reads one line from stdin instead, so a secret
    // (the sudo password above all) never lands in shell history or
    // the process list: `forge-anything config set sudo-password -`.
    let value = if value == "-" {
        use std::io::{BufRead, IsTerminal, Write};
        if std::io::stdin().is_terminal() {
            eprint!("type the value for {key}, then press Enter: ");
            let _ = std::io::stderr().flush();
        }
        let mut line = String::new();
        std::io::stdin()
            .lock()
            .read_line(&mut line)
            .map_err(|e| (1, format!("config set: cannot read value from stdin: {e}")))?;
        line.trim_end_matches(['\n', '\r']).to_string()
    } else {
        value.to_string()
    };
    set(key, &value).map_err(|e| (1, format!("config set: {e}")))?;
    println!("{key}: set");
    Ok(ExitCode::from(0))
}

fn run_get(rest: &[String]) -> Result<ExitCode, (u8, String)> {
    let key = need_key(rest, "get")?;
    let env = env_name(key).ok_or_else(|| {
        (
            1,
            format!(
                "config get: unknown setting '{key}'. Valid settings: {}",
                valid_keys()
            ),
        )
    })?;
    match load().get(env) {
        Some(v) => println!("{key}: {}", mask_for(key, v)),
        None => println!("{key}: not set"),
    }
    Ok(ExitCode::from(0))
}

fn run_list(rest: &[String]) -> Result<ExitCode, (u8, String)> {
    if !rest.is_empty() {
        return Err((
            1,
            "config list: expected no arguments (see --help)".to_string(),
        ));
    }
    let values = load();
    for (cli, env) in SETTINGS {
        match values.get(env) {
            Some(v) => println!("{cli}: {}", mask_for(cli, v)),
            None => println!("{cli}: not set"),
        }
    }
    Ok(ExitCode::from(0))
}

fn run_unset(rest: &[String]) -> Result<ExitCode, (u8, String)> {
    let key = need_key(rest, "unset")?;
    match unset(key).map_err(|e| (1, format!("config unset: {e}")))? {
        true => println!("{key}: removed"),
        false => println!("{key}: not set"),
    }
    Ok(ExitCode::from(0))
}

const CONFIG_HELP: &str = "forge-anything config: store CLI settings once.\n\
     \n\
     Usage: forge-anything config <action> [options]\n\
     \n\
     Actions:\n\
     \x20 set <key> <value>  Store one setting\n\
     \x20 get <key>          Show whether one setting is set (masked)\n\
     \x20 list               Show all nineteen settings (masked or not set)\n\
     \x20 unset <key>        Remove one setting\n\
     \x20 help               Show this help message\n\
     \n\
     Settings (key, base URL, model, for image and video; key and base URL for web):\n\
     \x20 image-api-key, image-api-base, image-model,\n\
     \x20 video-api-key, video-api-base, video-model,\n\
     \x20 web-api-key, web-api-base, web-search-model, web-fetch-model,\n\
     \x20 update-scripts, sudo-password, desktop-key,\n\
     \x20 voice-api-key, voice-api-base, voice-model, voice-voice,\n\
     \x20 voice-narrator-model, voice-narration\n\
     \n\
     sudo-password is the operator's sudo password in plaintext\n\
     (the Hermes Agent trade): with it set, the packages tool runs\n\
     system updates through `sudo -A` (askpass) and a literal `sudo` in the\n\
     shell tool is rewritten to `sudo -A` the same way. It is never printed,\n\
     logged, or returned by a tool, and get/list mask it fully.\n\
     Prefer a narrow passwordless-sudo rule when you can; store\n\
     this only on a machine whose config file only you can read.\n\
     Set it without shell history: config set sudo-password -\n\
     \n\
     Settings are stored in ~/.config/forge-anything/config.env\n\
     (mode 0600) and read by `forge-anything mcp` and\n\
     `forge-anything deploy` when neither a flag nor an environment\n\
     variable is given. Precedence: flag beats variable, variable\n\
     beats saved config, saved config beats the built-in default.\n\
     Values are never printed in full: get and list show a masked\n\
     form. Examples:\n\
     \x20 forge-anything config set image-api-key <key>\n\
     \x20 forge-anything config set image-base http://127.0.0.1:20128/v1\n\
     \x20 forge-anything config get image-api-key\n\
     \x20 forge-anything config list\n\
     \x20 forge-anything config unset image-api-key\n\
     \n";

#[cfg(test)]
mod tests {
    use super::*;

    fn test_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("forge-config-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("make temp dir");
        dir
    }

    fn test_path(dir: &std::path::Path) -> PathBuf {
        dir.join("config.env")
    }

    #[test]
    fn settings_map_to_the_eight_env_names() {
        assert_eq!(SETTINGS.len(), 19);
        assert_eq!(env_name("image-api-key"), Some("FORGE_IMAGE_API_KEY"));
        assert_eq!(env_name("image-api-base"), Some("FORGE_IMAGE_API_BASE"));
        assert_eq!(env_name("image-model"), Some("FORGE_IMAGE_MODEL"));
        assert_eq!(env_name("video-api-key"), Some("FORGE_VIDEO_API_KEY"));
        assert_eq!(env_name("video-api-base"), Some("FORGE_VIDEO_API_BASE"));
        assert_eq!(env_name("video-model"), Some("FORGE_VIDEO_MODEL"));
        assert_eq!(env_name("web-api-key"), Some("FORGE_WEB_API_KEY"));
        assert_eq!(env_name("web-api-base"), Some("FORGE_WEB_API_BASE"));
        assert_eq!(env_name("web-search-model"), Some("FORGE_WEB_SEARCH_MODEL"));
        assert_eq!(env_name("web-fetch-model"), Some("FORGE_WEB_FETCH_MODEL"));
        assert_eq!(env_name("update-scripts"), Some("FORGE_UPDATE_SCRIPTS"));
        assert_eq!(env_name("sudo-password"), Some("FORGE_SUDO_PASSWORD"));
        assert_eq!(env_name("voice-api-base"), Some("FORGE_VOICE_API_BASE"));
        assert_eq!(env_name("voice-model"), Some("FORGE_VOICE_MODEL"));
        assert_eq!(env_name("voice-narration"), Some("FORGE_VOICE_NARRATION"));
        assert_eq!(env_name("bogus-key"), None);
        assert_eq!(env_name("FORGE_IMAGE_API_KEY"), None);
    }

    #[test]
    fn setting_same_key_twice_overwrites_not_appends() {
        // Regression: repeated `config set sudo-password ...` must
        // replace the stored value, never grow it.
        let dir = test_dir("overwrite");
        let path = test_path(&dir);
        for value in ["abcdef", "your-sudo-password-here", "abcdef"] {
            let mut values = load_from(&path);
            values.insert(SUDO_PASSWORD_ENV.to_string(), value.to_string());
            save_to(&path, &values).expect("save");
            let loaded = load_from(&path);
            assert_eq!(
                loaded.get(SUDO_PASSWORD_ENV).map(String::as_str),
                Some(value)
            );
            let text = fs::read_to_string(&path).expect("read");
            assert_eq!(text.matches(SUDO_PASSWORD_ENV).count(), 1);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = test_dir("round-trip");
        let path = test_path(&dir);
        let mut values = HashMap::new();
        values.insert(
            "FORGE_IMAGE_API_KEY".to_string(),
            "sk-test-1234".to_string(),
        );
        values.insert("FORGE_IMAGE_MODEL".to_string(), "dall-e-3".to_string());
        values.insert(
            "FORGE_VIDEO_API_BASE".to_string(),
            "http://127.0.0.1:20128/v1".to_string(),
        );
        save_to(&path, &values).expect("save");
        let loaded = load_from(&path);
        assert_eq!(
            loaded.get("FORGE_IMAGE_API_KEY").map(String::as_str),
            Some("sk-test-1234")
        );
        assert_eq!(
            loaded.get("FORGE_IMAGE_MODEL").map(String::as_str),
            Some("dall-e-3")
        );
        assert_eq!(
            loaded.get("FORGE_VIDEO_API_BASE").map(String::as_str),
            Some("http://127.0.0.1:20128/v1")
        );
        assert_eq!(loaded.len(), 3);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_ignores_a_missing_file_and_malformed_lines() {
        let dir = test_dir("malformed");
        let path = test_path(&dir);
        let loaded = load_from(&path);
        assert!(loaded.is_empty(), "missing file means no settings");
        fs::write(
            &path,
            "# a comment\n\nFORGE_IMAGE_API_KEY=sk-test-1234\nno-equals-here\nFORGE_VIDEO_MODEL=sora-2=extra\n=novalue\nFORGE_IMAGE_MODEL=  \n",
        )
        .expect("write malformed file");
        let loaded = load_from(&path);
        assert_eq!(
            loaded.get("FORGE_IMAGE_API_KEY").map(String::as_str),
            Some("sk-test-1234")
        );
        assert_eq!(
            loaded.get("FORGE_VIDEO_MODEL").map(String::as_str),
            Some("sora-2=extra"),
            "a value may contain ="
        );
        assert_eq!(loaded.len(), 2, "malformed lines are ignored: {loaded:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn saved_file_is_0600() {
        let dir = test_dir("perms");
        let path = test_path(&dir);
        let mut values = HashMap::new();
        values.insert(
            "FORGE_IMAGE_API_KEY".to_string(),
            "sk-test-1234".to_string(),
        );
        save_to(&path, &values).expect("save");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).expect("stat").permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "config file must be 0600");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn mask_shows_only_the_last_four_chars() {
        assert_eq!(mask("sk-test-1234"), "****1234");
        assert_eq!(mask("dall-e-3"), "****-e-3");
        assert_eq!(mask("abcd"), "****");
        assert_eq!(mask("ab"), "****");
        assert_eq!(mask(""), "****");
        assert!(
            !mask("sk-test-1234").contains("sk-test"),
            "masked value leaks nothing"
        );
    }

    #[test]
    fn sudo_password_masks_fully() {
        assert_eq!(mask_for("sudo-password", "hunter2-secret"), "****");
        assert_eq!(mask_for("image-api-key", "sk-test-1234"), "****1234");
    }

    #[test]
    fn resolve_prefers_flag_then_env_then_config() {
        let mut config = HashMap::new();
        config.insert("FORGE_IMAGE_API_KEY".to_string(), "from-config".to_string());
        let env_name = "FORGE_IMAGE_API_KEY";
        assert_eq!(
            resolve_with(
                &Some("from-flag".to_string()),
                Some("from-env".to_string()),
                &config,
                env_name
            )
            .as_deref(),
            Some("from-flag"),
            "flag beats env and config"
        );
        assert_eq!(
            resolve_with(&None, Some("from-env".to_string()), &config, env_name).as_deref(),
            Some("from-env"),
            "env beats config"
        );
        assert_eq!(
            resolve_with(&None, None, &config, env_name).as_deref(),
            Some("from-config"),
            "config is used when flag and env are absent"
        );
        assert_eq!(
            resolve_with(&None, None, &HashMap::new(), env_name),
            None,
            "nothing set means nothing resolved"
        );
    }

    #[test]
    fn resolve_ignores_empty_flag_env_and_config_values() {
        let mut config = HashMap::new();
        config.insert("FORGE_IMAGE_API_KEY".to_string(), "   ".to_string());
        assert_eq!(
            resolve_with(
                &Some("   ".to_string()),
                Some("".to_string()),
                &config,
                "FORGE_IMAGE_API_KEY"
            ),
            None,
            "empty values fall through at every layer"
        );
        config.insert("FORGE_IMAGE_API_KEY".to_string(), "from-config".to_string());
        assert_eq!(
            resolve_with(
                &Some("".to_string()),
                Some("   ".to_string()),
                &config,
                "FORGE_IMAGE_API_KEY"
            )
            .as_deref(),
            Some("from-config"),
            "empty flag and env fall through to config"
        );
    }

    #[test]
    fn set_rejects_unknown_keys_and_bad_values() {
        let err = set("bogus-key", "x").expect_err("unknown key must fail");
        assert!(err.contains("bogus-key"), "{err}");
        assert!(
            err.contains("image-api-key"),
            "error names the valid keys: {err}"
        );
        assert!(
            err.contains("video-model"),
            "error names the valid keys: {err}"
        );
        assert!(set("image-api-key", "").is_err(), "empty value must fail");
        assert!(
            set("image-api-key", "   ").is_err(),
            "blank value must fail"
        );
        assert!(
            set("image-api-key", "one\ntwo").is_err(),
            "multi-line value must fail"
        );
        assert!(
            set("image-api-key", "one\rtwo").is_err(),
            "CR value must fail"
        );
    }
}
