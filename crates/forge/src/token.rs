//! Random tokens, shared by `deploy` and the OAuth shim.
//!
//! All tokens are random hex. The bearer token is 32 random bytes
//! (64 hex chars); OAuth codes and client ids are shorter random hex
//! strings with a prefix.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// A bearer token: 32 random bytes, hex-encoded (64 chars).
pub fn generate_token() -> String {
    hex_encode(&random_bytes(32))
}

/// `n` random bytes, hex-encoded.
pub fn random_hex(n: usize) -> String {
    hex_encode(&random_bytes(n))
}

fn random_bytes(n: usize) -> Vec<u8> {
    use std::io::Read;
    if let Ok(mut f) = fs::File::open("/dev/urandom") {
        let mut bytes = vec![0u8; n];
        if f.read_exact(&mut bytes).is_ok() {
            return bytes;
        }
    }
    // Fallback (non-Unix): mix time, pid, and a counter through a xorshift.
    let mut seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
        ^ ((std::process::id() as u64) << 32);
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        out.push((seed >> 32) as u8);
    }
    out
}

pub fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// The per-user config dir for the CLI: `$XDG_CONFIG_HOME/forge-anything`
/// or `~/.config/forge-anything`.
pub fn config_dir() -> Result<PathBuf, String> {
    if let Ok(dir) = env::var("XDG_CONFIG_HOME") {
        if !dir.is_empty() {
            return Ok(PathBuf::from(dir).join("forge-anything"));
        }
    }
    let home = env::var("HOME").map_err(|_| "HOME is not set".to_string())?;
    Ok(PathBuf::from(home).join(".config").join("forge-anything"))
}

/// The saved bearer token for a bare `mcp --http` run: the CLI
/// generates it once and reuses it, so the operator never has to make
/// a token by hand.
pub fn mcp_token_path() -> Result<PathBuf, String> {
    Ok(config_dir()?.join("mcp-token"))
}

/// Load the saved bearer token, or generate one and save it (mode
/// 0600). Returns the token and whether it was just generated. The
/// file holds the raw token and nothing else; a blank or unreadable
/// file is replaced, never trusted.
pub fn load_or_generate_token(path: &std::path::Path) -> Result<(String, bool), String> {
    if let Ok(saved) = fs::read_to_string(path) {
        let saved = saved.trim().to_string();
        if saved.len() >= 32 && saved.chars().all(|c| c.is_ascii_hexdigit()) {
            return Ok((saved, false));
        }
    }
    let token = generate_token();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    fs::write(path, &token).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    Ok((token, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_is_64_hex_chars_and_unique() {
        let a = generate_token();
        let b = generate_token();
        assert_eq!(a.len(), 64, "{a}");
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()), "{a}");
        assert_ne!(a, b);
    }

    #[test]
    fn hex_encoding_is_lowercase_and_padded() {
        assert_eq!(hex_encode(&[0, 15, 255]), "000fff");
    }

    #[test]
    fn token_file_generates_once_then_reuses() {
        let dir =
            std::env::temp_dir().join(format!("forge-token-test-reuse-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("make temp dir");
        let path = dir.join("mcp-token");
        let (first, generated) = load_or_generate_token(&path).expect("generate");
        assert!(generated);
        assert_eq!(first.len(), 64);
        let (second, generated) = load_or_generate_token(&path).expect("reload");
        assert!(!generated);
        assert_eq!(second, first);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).expect("stat").permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "token file must be 0600");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn token_file_replaces_a_blank_or_short_file() {
        let dir =
            std::env::temp_dir().join(format!("forge-token-test-replace-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("make temp dir");
        let path = dir.join("mcp-token");
        fs::write(&path, "short").expect("write a bad token");
        let (token, generated) = load_or_generate_token(&path).expect("regenerate");
        assert!(generated);
        assert_eq!(token.len(), 64);
        let _ = fs::remove_dir_all(&dir);
    }
}
