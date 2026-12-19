//! Build the embedded Forge Anything source bundle.
//!
//! The `forge-anything` binary carries a copy of the source it reads from
//! (.agents/skills, .agents/agents, .agents/commands, harness renders, MCP configs, hooks, and the
//! top-level docs the scaffold copies), so the MCP server and the scaffold
//! work from any working directory with no checkout on disk. This script
//! walks the repo root at compile time, collects those files, and emits
//! `OUT_DIR/embedded.rs` with a content hash plus an `EMBEDDED` map of
//! relative path -> file bytes (via `include_bytes!`, so the paths are
//! resolved at compile time and only the contents land in the binary).
//!
//! The bundle is the full scaffold input set, so a scaffold from the
//! embedded copy produces exactly what a scaffold from the checkout
//! produces. The hash keys the on-disk cache dir the binary extracts the
//! bundle to on first use.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// Directories (relative to the repo root) bundled whole.
const BUNDLE_DIRS: &[&str] = &[
    ".agents/skills",
    ".agents/agents",
    ".agents/commands",
    "docs/templates",
    ".claude/agents",
    ".cursor/agents",
    ".opencode/agents",
    ".codex/agents",
    ".pi/agents",
    ".omp/agents",
    ".github/agents",
    ".opencode/commands",
    ".cursor/commands",
    ".github/extensions",
    "hooks",
    ".vibe-plugin/forge-anything",
];

/// Single files (relative to the repo root) bundled alongside.
const BUNDLE_FILES: &[&str] = &[
    "AGENTS.md",
    "WORKFLOW.md",
    "DESIGN.md",
    ".mcp.json",
    "mcp.json",
    ".cursor/mcp.json",
    ".codex/config.toml",
    ".opencode/opencode.json",
    ".codex/hooks.json",
];

/// Marker files that must be in the bundle, or the build fails loudly
/// instead of shipping a binary that cannot serve skills.
const MARKERS: &[&str] = &[
    ".agents/skills/using-forge-anything/SKILL.md",
    ".agents/agents/forge-ceo/SOUL.md",
    ".vibe-plugin/forge-anything/plugin.json",
];

/// FNV-1a 64-bit, std-only. The hash keys the extraction cache dir, so a
/// rebuild with changed content extracts to a fresh dir.
fn fnv1a(files: &BTreeMap<String, Vec<u8>>) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for (rel, bytes) in files {
        for b in rel.as_bytes() {
            hash ^= *b as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash ^= 0;
        hash = hash.wrapping_mul(0x100000001b3);
        for b in (bytes.len() as u64).to_le_bytes() {
            hash ^= b as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        for b in bytes {
            hash ^= *b as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    hash
}

fn collect_dir(root: &Path, dir: &str, out: &mut BTreeMap<String, Vec<u8>>) {
    let base = root.join(dir);
    if !base.is_dir() {
        return;
    }
    let mut stack = vec![base.clone()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = fs::read_dir(&d) else {
            continue;
        };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let ft = match entry.file_type() {
                Ok(ft) => ft,
                Err(_) => continue,
            };
            // Symlinks are skipped: the bundle is plain files only, and a
            // loop must never hang the build.
            if ft.is_symlink() {
                continue;
            }
            let path = entry.path();
            if ft.is_dir() {
                stack.push(path);
            } else if ft.is_file() {
                let rel = path
                    .strip_prefix(root)
                    .expect("bundled file is under the repo root")
                    .to_string_lossy()
                    .replace('\\', "/");
                if let Ok(bytes) = fs::read(&path) {
                    out.insert(rel, bytes);
                }
            }
        }
    }
}

fn main() {
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    let root = fs::canonicalize(&root).expect("repo root resolves");
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));

    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for dir in BUNDLE_DIRS {
        collect_dir(&root, dir, &mut files);
    }
    for file in BUNDLE_FILES {
        let path = root.join(file);
        if path.is_file() {
            let rel = file.replace('\\', "/");
            if let Ok(bytes) = fs::read(&path) {
                files.insert(rel, bytes);
            }
        }
    }
    for marker in MARKERS {
        assert!(
            files.contains_key(*marker),
            "embedded bundle is missing the marker file {marker}"
        );
    }

    let hash = fnv1a(&files);
    let mut generated = String::new();
    generated.push_str(&format!(
        "pub const EMBEDDED_HASH: &str = \"{hash:016x}\";\n"
    ));
    generated.push_str("pub static EMBEDDED: &[(&str, &[u8])] = &[\n");
    for rel in files.keys() {
        let abs = root.join(rel);
        generated.push_str(&format!(
            "    ({rel:?}, include_bytes!({abs:?})),\n",
            rel = rel,
            abs = abs.display().to_string()
        ));
    }
    generated.push_str("];\n");
    fs::write(out_dir.join("embedded.rs"), generated).expect("write embedded.rs");

    // Rebuild the bundle when any bundled file changes.
    for rel in files.keys() {
        println!("cargo:rerun-if-changed={}", root.join(rel).display());
    }
}
