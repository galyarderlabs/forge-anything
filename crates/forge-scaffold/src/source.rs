//! Where the scaffold's source material lives.
//!
//! The scaffold copies from a Forge Anything checkout (the repo that ships
//! `docs/skills/`, `docs/agents/`, `docs/commands/`, `docs/templates/` and the host
//! manifests). The binary also carries an embedded copy of that source
//! (built by `build.rs` from the checkout at compile time), so the scaffold
//! and the MCP server work from any working directory with no checkout on
//! disk: a real checkout always wins, and the embedded copy is the last
//! fallback. The scaffolded repo always matches the source the binary was
//! built from, whether that source is a checkout or the embedded copy.
//!
//! Resolution order:
//! 1. `--source <dir>` on the command line.
//! 2. `FORGE_SOURCE` environment variable.
//! 3. Walk up from the current directory looking for a checkout marker.
//! 4. Look next to the executable (`<exe-dir>/..` and `<exe-dir>/../..`).
//! 5. The copy built into the binary, extracted once to a hash-keyed
//!    cache dir.
//!
//! A directory counts as a source when it contains
//! `docs/skills/using-forge-anything/SKILL.md` and `docs/agents/forge-ceo/SOUL.md`. If
//! nothing is found and the embedded copy cannot be extracted, the error
//! tells the user exactly how to point the scaffold at a source.

/// The embedded source bundle, generated at compile time by `build.rs`.
mod embedded {
    include!(concat!(env!("OUT_DIR"), "/embedded.rs"));
}

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// Marker files that identify a Forge Anything source checkout.
const MARKERS: &[&str] = &[
    "docs/skills/using-forge-anything/SKILL.md",
    "docs/agents/forge-ceo/SOUL.md",
];

/// True when `dir` looks like a Forge Anything source checkout.
pub fn is_source(dir: &Path) -> bool {
    MARKERS.iter().all(|m| dir.join(m).is_file())
}

/// Resolve the source directory, or return a human-readable error.
pub fn resolve(explicit: Option<&Path>) -> Result<PathBuf, String> {
    // 1. Explicit --source.
    if let Some(dir) = explicit {
        let dir = absolutize(dir);
        if is_source(&dir) {
            return Ok(dir);
        }
        return Err(format!(
            "--source '{}' is not a Forge Anything checkout (missing {}). \
             Get a checkout with: git clone https://github.com/galyarderlabs/forge-anything.git",
            dir.display(),
            MARKERS.join(" and ")
        ));
    }

    // 2. FORGE_SOURCE env var.
    if let Ok(val) = env::var("FORGE_SOURCE") {
        if !val.trim().is_empty() {
            let dir = absolutize(Path::new(&val));
            if is_source(&dir) {
                return Ok(dir);
            }
            return Err(format!(
                "FORGE_SOURCE '{}' is not a Forge Anything checkout (missing {}). \
                 Get a checkout with: git clone https://github.com/galyarderlabs/forge-anything.git",
                dir.display(),
                MARKERS.join(" and ")
            ));
        }
    }

    // 3. Walk up from the current directory.
    if let Ok(cwd) = env::current_dir() {
        let mut dir: Option<&Path> = Some(&cwd);
        while let Some(d) = dir {
            if is_source(d) {
                return Ok(d.to_path_buf());
            }
            dir = d.parent();
        }
    }

    // 4. Walk up from the executable's directory (installed layouts, and
    // binaries built inside a checkout, e.g. crates/forge/target/debug/).
    if let Ok(exe) = env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            let mut dir: Option<&Path> = Some(exe_dir);
            while let Some(d) = dir {
                if is_source(d) {
                    return Ok(d.to_path_buf());
                }
                dir = d.parent();
            }
        }
    }

    // 5. The copy built into the binary: extract it once to its
    // hash-keyed cache dir and use that, so the scaffold and the MCP
    // server work from any working directory with no checkout on disk.
    if let Ok(dir) = ensure_embedded() {
        return Ok(dir);
    }

    Err("could not find a Forge Anything source checkout.\n\
         Run this from inside a forge-anything checkout, pass --source <dir>, \
         or set FORGE_SOURCE to the checkout directory.\n\
         Get a checkout with: git clone https://github.com/galyarderlabs/forge-anything.git\n\
         A source checkout contains docs/skills/using-forge-anything/SKILL.md and docs/agents/forge-ceo/SOUL.md."
        .to_string())
}

/// The directory the embedded source extracts to, keyed by the bundle's
/// content hash so a rebuild with changed content gets a fresh dir.
pub fn embedded_cache_dir() -> PathBuf {
    cache_root().join(format!("source-{}", embedded::EMBEDDED_HASH))
}

/// True when `dir` is the extracted embedded source rather than a real
/// checkout on disk. Plans and other user output belong in the working
/// directory then, not in the cache.
pub fn is_embedded_cache(dir: &Path) -> bool {
    dir == embedded_cache_dir()
}

/// Where the extracted embedded source lives: the user's cache dir, with
/// platform fallbacks and the temp dir as a last resort.
fn cache_root() -> PathBuf {
    if let Ok(home) = env::var("HOME") {
        if !home.trim().is_empty() {
            return Path::new(&home).join(".cache").join("forge-anything");
        }
    }
    if let Ok(local) = env::var("LOCALAPPDATA") {
        if !local.trim().is_empty() {
            return Path::new(&local).join("forge-anything");
        }
    }
    if let Ok(profile) = env::var("USERPROFILE") {
        if !profile.trim().is_empty() {
            return Path::new(&profile).join(".cache").join("forge-anything");
        }
    }
    env::temp_dir().join("forge-anything")
}

/// Extract the embedded source to its cache dir (once) and return that
/// dir. Extraction goes to a process-unique staging dir first and is then
/// renamed into place, so a concurrent process never sees a half-written
/// source: if the rename loses the race, the winner's dir is used.
fn ensure_embedded() -> Result<PathBuf, String> {
    let dir = embedded_cache_dir();
    if is_source(&dir) {
        return Ok(dir);
    }
    let staging = cache_root().join(format!(
        "source-{}.staging-{}",
        embedded::EMBEDDED_HASH,
        std::process::id()
    ));
    let write_all = || -> Result<(), String> {
        fs::create_dir_all(&staging)
            .map_err(|e| format!("cannot create '{}': {e}", staging.display()))?;
        for (rel, bytes) in embedded::EMBEDDED {
            let dst = staging.join(rel);
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("cannot create '{}': {e}", parent.display()))?;
            }
            fs::write(&dst, bytes).map_err(|e| format!("cannot write '{}': {e}", dst.display()))?;
        }
        Ok(())
    };
    if let Err(e) = write_all() {
        let _ = fs::remove_dir_all(&staging);
        return Err(e);
    }
    match fs::rename(&staging, &dir) {
        Ok(()) => {
            eprintln!(
                "forge-anything: using the source built into the binary (no checkout needed; extracted to '{}')",
                dir.display()
            );
            Ok(dir)
        }
        Err(_) => {
            let _ = fs::remove_dir_all(&staging);
            if is_source(&dir) {
                Ok(dir)
            } else {
                Err(format!(
                    "cannot place the extracted source at '{}'",
                    dir.display()
                ))
            }
        }
    }
}

/// Make a path absolute (relative to the current directory) without requiring
/// it to exist. Canonicalize when possible so the result is clean.
fn absolutize(path: &Path) -> PathBuf {
    if path.is_absolute() {
        return path.to_path_buf();
    }
    match env::current_dir() {
        Ok(cwd) => cwd.join(path),
        Err(_) => path.to_path_buf(),
    }
}
