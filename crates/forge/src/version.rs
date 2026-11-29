//! The Forge Anything version the CLI reports.
//!
//! The version a binary reports is the version it was built from.
//! A development binary built inside a checkout reports that checkout's
//! `package.json` version (package.json is the version source of truth,
//! and the crate version is kept in sync with it). An installed binary
//! reports the crate version it was built with, and never trusts a
//! `package.json` it happens to find in the environment: a released 3.1.0
//! binary reported v0.4.37 on a machine with an old checkout around,
//! because the old lookup walked up from the working directory and the
//! install directory.

use forge_scaffold::source;
use std::env;
use std::fs;
use std::path::Path;

/// The version to report (e.g. "3.1.0").
pub fn version() -> String {
    // Development builds run from inside a checkout: report the checkout's
    // package.json version. Only the executable's own ancestors count: the
    // working directory and FORGE_SOURCE are the scaffold's business, and
    // letting them pick the version lets any stray checkout lie about it.
    if let Ok(exe) = env::current_exe() {
        let mut dir = exe.parent().map(|p| p.to_path_buf());
        while let Some(d) = dir {
            if source::is_source(&d) {
                if let Some(v) = read_package_version(&d.join("package.json")) {
                    return v;
                }
                break;
            }
            dir = d.parent().map(|p| p.to_path_buf());
        }
    }

    // Installed binaries (and anything else): the version this binary was
    // built from.
    env!("CARGO_PKG_VERSION").to_string()
}

/// Read the top-level `"version"` string from a package.json file.
/// Returns None when the file cannot be read or has no version string.
fn read_package_version(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    extract_version(&text)
}

/// Extract the first `"version": "<string>"` value from JSON text.
/// The top-level version comes before any nested ones in a package.json.
fn extract_version(text: &str) -> Option<String> {
    let key = "\"version\"";
    let mut rest = text;
    loop {
        let at = rest.find(key)?;
        rest = &rest[at + key.len()..];
        // Skip whitespace, expect ':'.
        let after_colon = rest.trim_start().strip_prefix(':')?;
        // Skip whitespace, expect an opening quote.
        let after_quote = after_colon.trim_start().strip_prefix('"')?;
        // Read until the closing quote (versions are plain semver, no escapes).
        let end = after_quote.find('"')?;
        let value = &after_quote[..end];
        if !value.is_empty() {
            return Some(value.to_string());
        }
        // An empty version string is not the one we want; keep looking.
        rest = &after_quote[end + 1..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_a_plain_version() {
        let json = "{\n  \"name\": \"forge-anything\",\n  \"version\": \"3.0.2\",\n  \"license\": \"GPL-3.0-or-later\"\n}\n";
        assert_eq!(extract_version(json), Some("3.0.2".to_string()));
    }

    #[test]
    fn extracts_the_first_version_when_nested_ones_follow() {
        let json = "{\"version\": \"3.0.2\", \"dependencies\": {\"x\": {\"version\": \"1.0.0\"}}}";
        assert_eq!(extract_version(json), Some("3.0.2".to_string()));
    }

    #[test]
    fn returns_none_without_a_version() {
        assert_eq!(extract_version("{\"name\": \"x\"}"), None);
    }

    #[test]
    fn version_is_a_semver_shape() {
        let v = version();
        assert!(v.split('.').count() >= 2, "version: {v}");
    }
}
