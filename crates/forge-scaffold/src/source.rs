//! Where the scaffold's source material lives, and where the MCP reads
//! `.agents/` content from.
//!
//! A Forge Anything source checkout is the repo that ships
//! `.agents/skills/`, `.agents/agents/`, `.agents/commands/`,
//! `docs/templates/` and the host manifests. The binary also carries an
//! embedded copy of that source (built by `build.rs` from the checkout
//! at compile time), so the scaffold and the MCP server work from any
//! working directory with no checkout on disk.
//!
//! Two resolutions live here, because the two consumers need different
//! things:
//!
//! * `resolve()` is for the scaffold: one source root, strict. A
//!   directory counts only when it holds the two marker files
//!   (`.agents/skills/using-forge-anything/SKILL.md` and
//!   `.agents/agents/forge-ceo/SOUL.md`). Order: `--source`, then
//!   `FORGE_SOURCE`, then walk up from the working directory, then walk
//!   up from the executable directory, then the embedded copy. The
//!   scaffolded repo always matches the source the binary was built
//!   from, whether that source is a checkout or the embedded copy.
//! * `resolve_layers()` is for the MCP's read tools. The MCP reads
//!   `.agents/<kind>` from three layers, in priority order: the
//!   repo/project scope (the nearest directory walking up from the
//!   working directory, then from the executable directory, that
//!   carries a `.agents/skills`, `.agents/agents`, or
//!   `.agents/commands` directory), the user scope (`~/.agents`, where
//!   `npx skills add` installs skills and every harness reads them
//!   from), and the copy built into the binary. A name in an earlier
//!   layer wins over the same name in a later one, so a project's own
//!   skill overrides the global one. The home directory itself is never
//!   a repo scope: it is the user scope.

/// The embedded source bundle, generated at compile time by `build.rs`.
mod embedded {
    include!(concat!(env!("OUT_DIR"), "/embedded.rs"));
}

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// Marker files that identify a Forge Anything source checkout.
const MARKERS: &[&str] = &[
    ".agents/skills/using-forge-anything/SKILL.md",
    ".agents/agents/forge-ceo/SOUL.md",
];

/// The `.agents/` content kinds, in the order they are listed on disk.
const AGENTS_KINDS: &[&str] = &["skills", "agents", "commands"];

/// True when `dir` looks like a Forge Anything source checkout.
pub fn is_source(dir: &Path) -> bool {
    MARKERS.iter().all(|m| dir.join(m).is_file())
}

/// The explicit source from `--source` / `FORGE_SOURCE`, if one was
/// given. `Ok` when it is a Forge checkout, `Err` with the reason when
/// it was given but is not one.
fn explicit_source(explicit: Option<&Path>) -> Option<Result<PathBuf, String>> {
    let dir = match explicit {
        Some(d) => Some(absolutize(d)),
        None => match env::var("FORGE_SOURCE") {
            Ok(val) if !val.trim().is_empty() => Some(absolutize(Path::new(&val))),
            _ => None,
        },
    }?;
    if is_source(&dir) {
        Some(Ok(dir))
    } else {
        Some(Err(format!(
            "'{}' is not a Forge Anything checkout (missing {}). Get a checkout with: git clone https://github.com/galyarderlabs/forge-anything.git",
            dir.display(),
            MARKERS.join(" and ")
        )))
    }
}

/// Resolve the source directory, or return a human-readable error.
pub fn resolve(explicit: Option<&Path>) -> Result<PathBuf, String> {
    // 1. Explicit --source / FORGE_SOURCE.
    if let Some(r) = explicit_source(explicit) {
        return r.map_err(|e| {
            let flag = if explicit.is_some() {
                "--source"
            } else {
                "FORGE_SOURCE"
            };
            format!("{flag} {e}")
        });
    }

    // 2. Walk up from the current directory.
    if let Ok(cwd) = env::current_dir() {
        let mut dir: Option<&Path> = Some(&cwd);
        while let Some(d) = dir {
            if is_source(d) {
                return Ok(d.to_path_buf());
            }
            dir = d.parent();
        }
    }

    // 3. Walk up from the executable's directory (installed layouts, and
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

    // 4. The copy built into the binary: extract it once to its
    // hash-keyed cache dir and use that, so the scaffold and the MCP
    // server work from any working directory with no checkout on disk.
    if let Ok(dir) = ensure_embedded() {
        return Ok(dir);
    }

    Err("could not find a Forge Anything source checkout.\n\
         Run this from inside a forge-anything checkout, pass --source <dir>, \
         or set FORGE_SOURCE to the checkout directory.\n\
         Get a checkout with: git clone https://github.com/galyarderlabs/forge-anything.git\n\
         A source checkout contains .agents/skills/using-forge-anything/SKILL.md and .agents/agents/forge-ceo/SOUL.md."
        .to_string())
}

/// The three layers the MCP reads `.agents/` content from, in priority
/// order. A name in an earlier layer wins over the same name in a later
/// one.
pub struct Layers {
    /// The repo/project scope: the nearest directory walking up from the
    /// working directory (then from the executable directory) that
    /// carries a `.agents/skills`, `.agents/agents`, or
    /// `.agents/commands` directory. `None` when no such directory is
    /// found.
    pub repo: Option<PathBuf>,
    /// The user scope: `~/.agents` (or the platform equivalent). It may
    /// not exist on disk; callers skip missing layers. This is the
    /// skills.sh standard directory: skills and commands live here.
    pub user: PathBuf,
    /// The Forge workdir: `~/forge-anything`. The visible home of the
    /// system: `AGENTS.md` rules, `README.md`, `MEMORY.md`, `USER.md`,
    /// `state.db`, and `agents/<slug>/` with each agent's own
    /// `SOUL.md` and `MEMORY.md`. Skills stay in the standard
    /// `.agents` directory. Legacy `~/.forge-anything` and
    /// `~/.agents` locations migrate or read as fallback.
    pub forge_home: PathBuf,
    /// The copy built into the binary, extracted once to its hash-keyed
    /// cache dir. `None` when extraction fails.
    pub bundle: Option<PathBuf>,
}

impl Layers {
    /// The `.agents/<kind>` directories that exist, in priority order:
    /// repo scope, user scope, bundle.
    pub fn kind_dirs(&self, kind: &str) -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        if let Some(repo) = &self.repo {
            let d = repo.join(".agents").join(kind);
            if d.is_dir() {
                dirs.push(d);
            }
        }
        if kind == "agents" {
            let d = self.forge_home.join(kind);
            if d.is_dir() {
                dirs.push(d);
            }
        }
        let d = self.user.join(kind);
        if d.is_dir() {
            dirs.push(d);
        }
        if let Some(bundle) = &self.bundle {
            let d = bundle.join(".agents").join(kind);
            if d.is_dir() {
                dirs.push(d);
            }
        }
        dirs
    }

    /// The first existing file `rel` under any `.agents/<kind>` layer,
    /// repo scope first. The returned path's parent is the layer
    /// directory that won, so a caller can read siblings (such as a
    /// skill's `references/` directory) from the same layer.
    pub fn find_kind_file(&self, kind: &str, rel: &Path) -> Option<PathBuf> {
        for dir in self.kind_dirs(kind) {
            let p = dir.join(rel);
            if p.is_file() {
                return Some(p);
            }
        }
        None
    }
}

/// Resolve the MCP's read layers. An explicit `--source` / `FORGE_SOURCE`
/// pins the repo scope (it must be a Forge checkout; a bad value is
/// reported on stderr and ignored, the other layers still apply).
/// Otherwise the repo scope is the nearest directory walking up from
/// the working directory, then from the executable directory, that
/// carries `.agents/` content. The user scope is always `~/.agents`;
/// the bundle is the copy built into the binary.
pub fn resolve_layers(explicit: Option<&Path>) -> Layers {
    let repo = match explicit_source(explicit) {
        Some(Ok(dir)) => Some(dir),
        Some(Err(e)) => {
            eprintln!("forge-anything: ignoring the given source: {e}");
            None
        }
        None => find_agents_root(),
    };
    Layers {
        repo,
        user: user_agents_root(),
        forge_home: forge_home_root(),
        bundle: ensure_embedded().ok(),
    }
}

/// Walk up from the working directory, then from the executable
/// directory, for the nearest directory carrying `.agents/` content.
/// The home directory itself is never a repo scope: it is the user
/// scope.
fn find_agents_root() -> Option<PathBuf> {
    let home = home_dir();
    let mut starts: Vec<PathBuf> = Vec::new();
    if let Ok(cwd) = env::current_dir() {
        starts.push(cwd);
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(d) = exe.parent() {
            starts.push(d.to_path_buf());
        }
    }
    for start in starts {
        let mut dir: Option<&Path> = Some(&start);
        while let Some(d) = dir {
            if Some(d) != home.as_deref() && has_agents_content(d) {
                return Some(d.to_path_buf());
            }
            dir = d.parent();
        }
    }
    None
}

/// True when `dir` carries a `.agents/skills`, `.agents/agents`, or
/// `.agents/commands` directory.
fn has_agents_content(dir: &Path) -> bool {
    AGENTS_KINDS
        .iter()
        .any(|k| dir.join(".agents").join(k).is_dir())
}

/// The user's home directory, if one is configured.
fn home_dir() -> Option<PathBuf> {
    if let Ok(home) = env::var("HOME") {
        if !home.trim().is_empty() {
            return Some(PathBuf::from(home));
        }
    }
    if let Ok(profile) = env::var("USERPROFILE") {
        if !profile.trim().is_empty() {
            return Some(PathBuf::from(profile));
        }
    }
    None
}

/// The user scope: `~/.agents` (platform home, same fallbacks as the
/// cache root). Skills installed by `npx skills add` land here, and
/// every harness reads them from here.
/// The Forge workdir: `~/forge-anything`, or `FORGE_HOME` when set.
pub fn forge_home_root() -> PathBuf {
    if let Ok(dir) = env::var("FORGE_HOME") {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir);
        }
    }
    if let Some(home) = home_dir() {
        return home.join("forge-anything");
    }
    env::temp_dir().join("forge-anything")
}

/// The canonical Forge workdir layout. Every file a tool call or an
/// agent creates under the workdir belongs in one of these folders,
/// never scattered in the workdir root or the user's home directory:
/// log files in `logs/`, scripts in `scripts/`, render and build
/// projects in `projects/` (their output stays inside the project),
/// generated images in `images/`, generated videos in `videos/`.
/// The root holds only the workdir's own files (AGENTS.md, MEMORY.md,
/// USER.md, README.md, WORKFLOW.md, state.db, schedules.json).
pub const WORKDIR_LAYOUT: &[&str] = &[
    "agents",
    "company",
    "docs/departments",
    "docs/design",
    "docs/reports",
    "images",
    "issues",
    "logs",
    "projects",
    "scripts",
    "videos",
];

/// The layout rule as written into the workdir `AGENTS.md`, so every
/// agent that opens the workdir reads it before creating files.
pub const WORKDIR_LAYOUT_RULE: &str = "## Workdir layout\n\nHard rule, every tool call: files go in their folder, never scattered in the workdir root or the user's home directory.\n\n- `logs/` log files, including redirected shell output and upgrade logs.\n- `scripts/` scripts and one-off helpers.\n- `projects/` render and build projects; their output stays inside the project (for example `projects/<name>/out/video.mp4`).\n- `images/` generated images and screenshots.\n- `videos/` generated videos.\n- `docs/reports/` reports, `docs/design/` design docs, `docs/departments/` department work.\n\nThe workdir root holds only its own files: `AGENTS.md`, `MEMORY.md`, `USER.md`, `README.md`, `WORKFLOW.md`, `state.db`, `schedules.json`. A file that fits no folder gets a folder, not the root.\n";

/// One canonical workdir subfolder, created when missing. Tool code
/// that writes files under the workdir resolves its folder through
/// here so the layout holds by construction, not by convention.
pub fn workdir_subdir(forge_home: &Path, name: &str) -> PathBuf {
    let dir = forge_home.join(name);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Create the workdir layout when missing: `AGENTS.md` (the rules
/// for this directory), `README.md`, `MEMORY.md`, `USER.md`, and
/// the `WORKDIR_LAYOUT` folders. Existing files are never
/// overwritten; an existing `AGENTS.md` that predates the layout
/// rule gets the rule appended once. A `schedules.log` left in the
/// root by an older version moves into `logs/`. Legacy state from
/// `~/.forge-anything` (state.db, USER.md, agents/) moves in.
pub fn ensure_workdir(forge_home: &Path, bundle: Option<&Path>) {
    for dir in WORKDIR_LAYOUT {
        let _ = std::fs::create_dir_all(forge_home.join(dir));
    }
    let root_schedule_log = forge_home.join("schedules.log");
    let layout_schedule_log = forge_home.join("logs").join("schedules.log");
    if root_schedule_log.is_file() && !layout_schedule_log.exists() {
        let _ = std::fs::rename(&root_schedule_log, &layout_schedule_log);
    }
    for dept in crate::curated::DEPARTMENTS {
        let dir = forge_home.join("docs/departments").join(dept);
        let _ = std::fs::create_dir_all(&dir);
        let readme = dir.join("README.md");
        if !readme.exists() {
            let _ = std::fs::write(&readme, format!("# {dept}\n"));
        }
    }
    if let Some(home) = home_dir() {
        let legacy = home.join(".forge-anything");
        if legacy != forge_home && legacy.is_dir() {
            for name in ["state.db", "USER.md"] {
                let from = legacy.join(name);
                let to = forge_home.join(name);
                if from.is_file() && !to.exists() {
                    let _ = std::fs::rename(&from, &to);
                }
            }
            let legacy_agents = legacy.join("agents");
            if legacy_agents.is_dir() {
                if let Ok(entries) = std::fs::read_dir(&legacy_agents) {
                    for entry in entries.flatten() {
                        let to = forge_home.join("agents").join(entry.file_name());
                        if !to.exists() {
                            let _ = std::fs::rename(entry.path(), to);
                        }
                    }
                }
            }
        }
    }
    let files: [(&str, &str); 5] = [
        (
            "AGENTS.md",
            "# AGENTS.md: the Forge workdir\n\nThis directory is the Forge Anything home. Rules:\n\n- `MEMORY.md` is the shared project memory. `USER.md` is the operator profile.\n- `agents/<slug>/` holds one agent: `SOUL.md` (who it is) and `MEMORY.md` (its own memory, never shared).\n- `state.db` is the session database. Do not edit it by hand.\n- Skills live in `~/.agents/skills`, the standard directory, not here.\n- Write memory through the `memory` tool so budgets and snapshots hold.\n\n",
        ),
        (
            "README.md",
            "# Forge Anything workdir\n\nThe visible home of your Forge system: rules in `AGENTS.md`, shared memory in `MEMORY.md`, your profile in `USER.md`, one folder per agent under `agents/`, and the session database `state.db`. Skills stay in `~/.agents/skills`.\n",
        ),
        (
            "WORKFLOW.md",
            "# Workflow\n\nIdeas to goal to ship to earn to give back. Plan, build, verify inside the goal-to-ship loop. Evidence before completion: a claim counts only with proof you can check.\n",
        ),
        ("MEMORY.md", "# Project memory\n"),
        (
            "USER.md",
            "# User profile\n\nReplace this example with the real operator.\n\n- Name: replace me\n- What to call them: replace me\n- Timezone: replace me\n- What they care about: replace me\n- Hard rules: replace me\n",
        ),
    ];
    for (name, content) in files {
        let path = forge_home.join(name);
        if !path.exists() {
            let body = if name == "AGENTS.md" {
                format!("{content}{WORKDIR_LAYOUT_RULE}")
            } else {
                content.to_string()
            };
            let _ = std::fs::write(path, body);
        }
    }
    // An AGENTS.md from before the layout rule: append the rule once,
    // keeping everything the operator already wrote.
    let agents_md = forge_home.join("AGENTS.md");
    if let Ok(existing) = std::fs::read_to_string(&agents_md) {
        if !existing.contains("## Workdir layout") {
            let sep = if existing.ends_with("\n\n") {
                ""
            } else if existing.ends_with('\n') {
                "\n"
            } else {
                "\n\n"
            };
            let _ = std::fs::write(&agents_md, format!("{existing}{sep}{WORKDIR_LAYOUT_RULE}"));
        }
    }
    // Seed usable examples, never overwriting: a company profile to
    // rename, a design doc to fill, and the full bundled agent set
    // copied into agents/ so every agent is visible and editable
    // with its own SOUL.md and MEMORY.md.
    let company = forge_home.join("company/COMPANY.md");
    if !company.exists() {
        let _ = std::fs::write(
            &company,
            "# Your Company Name\n\nReplace this example with your real company. One line: what it does, for whom.\n\n- Name: Your Company Name\n- What it sells: replace me\n- Who it serves: replace me\n- How it makes money: replace me\n- Current focus: replace me\n",
        );
    }
    let design = forge_home.join("docs/design/DESIGN.md");
    if !design.exists() {
        let _ = std::fs::write(
            &design,
            "# Design\n\nReplace this example with your real design rules.\n\n- Reference: the thing new work must match.\n- Colors: one color, one meaning.\n- Type: family, sizes, weights.\n- Spacing: the scale everything uses.\n- Never: the moves that are banned here.\n",
        );
    }
    if let Some(bundle) = bundle {
        let src_agents = bundle.join(".agents/agents");
        if let Ok(entries) = std::fs::read_dir(&src_agents) {
            for entry in entries.flatten() {
                if !entry.path().is_dir() {
                    continue;
                }
                let dst = forge_home.join("agents").join(entry.file_name());
                if dst.exists() {
                    continue;
                }
                let _ = std::fs::create_dir_all(&dst);
                for name in ["SOUL.md", "MEMORY.md"] {
                    let from = entry.path().join(name);
                    if from.is_file() {
                        let _ = std::fs::copy(&from, dst.join(name));
                    }
                }
                if !dst.join("MEMORY.md").exists() {
                    let _ = std::fs::write(dst.join("MEMORY.md"), "# Agent memory\n");
                }
            }
        }
    }
}

/// Embedded bundle files under `prefix`, as (path relative to the
/// prefix, bytes). Lets a CLI command install a bundled plugin
/// folder (the Mistral Vibe bundle) with no checkout on disk.
pub fn embedded_files(prefix: &str) -> Vec<(&'static str, &'static [u8])> {
    embedded::EMBEDDED
        .iter()
        .filter_map(|(rel, bytes)| rel.strip_prefix(prefix).map(|rest| (rest, *bytes)))
        .collect()
}

pub fn user_agents_root() -> PathBuf {
    if let Some(home) = home_dir() {
        return home.join(".agents");
    }
    if let Ok(local) = env::var("LOCALAPPDATA") {
        if !local.trim().is_empty() {
            return Path::new(&local).join(".agents");
        }
    }
    env::temp_dir().join(".agents")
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
    // Windows first: HOME there may be a POSIX path from Git Bash, and
    // deep test homes overflow the 260-char path limit on extraction.
    #[cfg(windows)]
    if let Ok(local) = env::var("LOCALAPPDATA") {
        if !local.trim().is_empty() {
            return Path::new(&local).join("forge-anything");
        }
    }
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
        Ok(()) => Ok(dir),
        Err(_) => {
            // A concurrent process may be placing its own extraction:
            // Windows rename onto an existing dir fails, so poll for
            // the winner instead of giving up immediately.
            for _ in 0..50 {
                if is_source(&dir) {
                    let _ = fs::remove_dir_all(&staging);
                    return Ok(dir);
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            // Nobody won: a stale partial dir is in the way. Clear it
            // and place ours.
            let _ = fs::remove_dir_all(&dir);
            match fs::rename(&staging, &dir) {
                Ok(()) => Ok(dir),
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

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("forge-layout-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn ensure_workdir_creates_the_canonical_layout() {
        let home = scratch("layout");
        ensure_workdir(&home, None);
        for dir in ["logs", "scripts", "projects", "images", "videos"] {
            assert!(home.join(dir).is_dir(), "{dir} exists");
        }
        let agents = std::fs::read_to_string(home.join("AGENTS.md")).unwrap();
        assert!(agents.contains("## Workdir layout"), "{agents}");
        assert!(agents.contains("`projects/`"), "{agents}");
        // Idempotent: a second pass does not duplicate the rule.
        ensure_workdir(&home, None);
        let agents = std::fs::read_to_string(home.join("AGENTS.md")).unwrap();
        assert_eq!(agents.matches("## Workdir layout").count(), 1);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn ensure_workdir_appends_rule_to_existing_agents_md_once() {
        let home = scratch("append");
        std::fs::write(home.join("AGENTS.md"), "# Mine\n\nKeep this.\n").unwrap();
        ensure_workdir(&home, None);
        ensure_workdir(&home, None);
        let agents = std::fs::read_to_string(home.join("AGENTS.md")).unwrap();
        assert!(agents.starts_with("# Mine\n\nKeep this.\n"), "{agents}");
        assert_eq!(agents.matches("## Workdir layout").count(), 1);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn ensure_workdir_moves_root_schedules_log_into_logs() {
        let home = scratch("schedules");
        std::fs::write(home.join("schedules.log"), "old run\n").unwrap();
        ensure_workdir(&home, None);
        assert!(!home.join("schedules.log").exists());
        assert_eq!(
            std::fs::read_to_string(home.join("logs/schedules.log")).unwrap(),
            "old run\n"
        );
        // An existing logs/schedules.log wins; the root copy stays put
        // rather than overwriting it.
        std::fs::write(home.join("schedules.log"), "root again\n").unwrap();
        ensure_workdir(&home, None);
        assert_eq!(
            std::fs::read_to_string(home.join("logs/schedules.log")).unwrap(),
            "old run\n"
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn workdir_subdir_creates_and_returns_the_folder() {
        let home = scratch("subdir");
        let logs = workdir_subdir(&home, "logs");
        assert_eq!(logs, home.join("logs"));
        assert!(logs.is_dir());
        let _ = std::fs::remove_dir_all(&home);
    }
}
