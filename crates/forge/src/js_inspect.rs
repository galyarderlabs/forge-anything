//! Structural analysis of a JavaScript application: entry points,
//! imports, exports, and file inventory. Std only, no parser crate:
//! a quote-aware comment stripper plus line patterns for `import`,
//! `export`, `require`, and `module.exports`.
//!
//! What a full parser would add, and this scanner does not do: dynamic
//! imports with computed specifiers (`import(x)` where `x` is a
//! variable) are reported as dynamic-without-specifier; re-exports
//! through variables are not resolved to their final names;
//! TypeScript-only syntax is scanned as text, not understood; regex
//! literals can confuse the comment stripper (a `//` inside a regex is
//! read as a comment start); minified bundles are scanned as text, so
//! their statements are found but with no scope resolution.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// A JS file over this size is skipped with a note, not read whole.
const MAX_FILE_BYTES: u64 = 10 * 1024 * 1024;
/// The directory walk stops here, with a truncation note.
const MAX_FILES: usize = 2000;
/// Directory names skipped at any depth: dependencies and VCS state
/// are not the app.
const SKIP_DIRS: [&str; 3] = ["node_modules", ".git", ".hg"];
/// The file extensions the walk counts as JavaScript.
const JS_EXTENSIONS: [&str; 6] = ["js", "mjs", "cjs", "jsx", "ts", "tsx"];

/// One import found in a file.
#[derive(Debug, Clone, PartialEq)]
pub struct Import {
    /// 1-based line number.
    pub line: usize,
    /// How the import is written.
    pub kind: ImportKind,
    /// The imported specifier, or `(computed)` when it is not a
    /// literal string.
    pub spec: String,
}

/// How an import is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportKind {
    /// `import ... from 'spec'` or `import 'spec'`.
    Static,
    /// `import('spec')`.
    Dynamic,
    /// `require('spec')`.
    Require,
}

/// What one file's scan found.
#[derive(Debug, Default)]
pub struct FileScan {
    /// `#!` on the first line.
    pub shebang: bool,
    /// Total lines in the file.
    pub lines: usize,
    /// Every import, in line order.
    pub imports: Vec<Import>,
    /// Every export as `(line, description)`.
    pub exports: Vec<(usize, String)>,
}

impl FileScan {
    fn has_esm(&self) -> bool {
        self.imports
            .iter()
            .any(|i| matches!(i.kind, ImportKind::Static | ImportKind::Dynamic))
            // `module.exports` / `exports.x` are CommonJS exports, not
            // ESM ones: only a real `export ...` statement counts here.
            || self.exports.iter().any(|(_, e)| {
                !e.starts_with("module.exports") && !e.starts_with("exports.")
            })
    }

    fn has_cjs(&self) -> bool {
        self.imports
            .iter()
            .any(|i| matches!(i.kind, ImportKind::Require))
            || self
                .exports
                .iter()
                .any(|(_, e)| e.starts_with("module.exports") || e.starts_with("exports."))
    }

    /// The module kind, guessed from what the file uses.
    pub fn kind(&self) -> &'static str {
        match (self.has_esm(), self.has_cjs()) {
            (true, true) => "mixed (ESM + CommonJS)",
            (true, false) => "ESM",
            (false, true) => "CommonJS",
            (false, false) => "plain script (no imports or exports)",
        }
    }
}

/// Strip `//` and `/* */` comments, keeping newlines (so line numbers
/// survive) and keeping comment markers inside string literals: a `//`
/// in `'http://x'` or a `/*` in a template literal does not eat the
/// line. Comment characters become spaces, so columns survive too.
///
/// The same pass also builds a masked copy: string literal contents
/// are blanked to spaces (one space per byte, so byte offsets match
/// the clean copy). Detectors run on the masked copy, so `import(` or
/// `module.exports` inside a string literal is not mistaken for code;
/// specifiers are still read from the clean copy.
fn strip_and_mask(text: &str) -> (String, String) {
    #[derive(Clone, Copy, PartialEq)]
    enum Mode {
        Code,
        Sq,
        Dq,
        Tpl,
        LineComment,
        BlockComment,
    }
    let mut clean = String::with_capacity(text.len());
    let mut masked = String::with_capacity(text.len());
    // Push one char to both copies.
    macro_rules! both {
        ($c:expr) => {{
            clean.push($c);
            masked.push($c);
        }};
    }
    // Push a char to the clean copy and spaces to the masked copy
    // (one space per byte, so byte offsets stay aligned).
    macro_rules! blank {
        ($c:expr) => {{
            clean.push($c);
            if $c == '\n' {
                masked.push('\n');
            } else {
                for _ in 0..$c.len_utf8() {
                    masked.push(' ');
                }
            }
        }};
    }
    // Push spaces to both copies (one space per char, as the old
    // stripper did for comments).
    macro_rules! spaces {
        ($c:expr) => {{
            clean.push(' ');
            masked.push(' ');
        }};
    }
    let mut stack: Vec<Mode> = vec![Mode::Code];
    // Brace depth for each Code frame pushed by a `${` inside a
    // template: a `}` at depth 0 closes the interpolation.
    let mut depths: Vec<usize> = vec![0];
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match *stack.last().unwrap_or(&Mode::Code) {
            Mode::Code => match c {
                '/' if chars.peek() == Some(&'/') => {
                    chars.next();
                    clean.push_str("  ");
                    masked.push_str("  ");
                    stack.push(Mode::LineComment);
                    depths.push(0);
                }
                '/' if chars.peek() == Some(&'*') => {
                    chars.next();
                    clean.push_str("  ");
                    masked.push_str("  ");
                    stack.push(Mode::BlockComment);
                    depths.push(0);
                }
                '\'' => {
                    stack.push(Mode::Sq);
                    depths.push(0);
                    clean.push(c);
                    masked.push(' ');
                }
                '"' => {
                    stack.push(Mode::Dq);
                    depths.push(0);
                    clean.push(c);
                    masked.push(' ');
                }
                '`' => {
                    stack.push(Mode::Tpl);
                    depths.push(0);
                    clean.push(c);
                    masked.push(' ');
                }
                '{' => {
                    if stack.len() > 1 {
                        if let Some(d) = depths.last_mut() {
                            *d += 1;
                        }
                    }
                    both!(c);
                }
                '}' => {
                    if stack.len() > 1 && *depths.last().unwrap_or(&0) == 0 {
                        stack.pop();
                        depths.pop();
                    } else if stack.len() > 1 {
                        if let Some(d) = depths.last_mut() {
                            *d -= 1;
                        }
                    }
                    both!(c);
                }
                _ => both!(c),
            },
            Mode::Sq => {
                blank!(c);
                if c == '\\' {
                    if let Some(n) = chars.next() {
                        blank!(n);
                    }
                } else if c == '\'' {
                    stack.pop();
                    depths.pop();
                }
            }
            Mode::Dq => {
                blank!(c);
                if c == '\\' {
                    if let Some(n) = chars.next() {
                        blank!(n);
                    }
                } else if c == '"' {
                    stack.pop();
                    depths.pop();
                }
            }
            Mode::Tpl => {
                blank!(c);
                if c == '\\' {
                    if let Some(n) = chars.next() {
                        blank!(n);
                    }
                } else if c == '`' {
                    stack.pop();
                    depths.pop();
                } else if c == '$' && chars.peek() == Some(&'{') {
                    chars.next();
                    both!('{');
                    stack.push(Mode::Code);
                    depths.push(0);
                }
            }
            Mode::LineComment => {
                if c == '\n' {
                    stack.pop();
                    depths.pop();
                    both!(c);
                } else {
                    spaces!(c);
                }
            }
            Mode::BlockComment => {
                if c == '*' && chars.peek() == Some(&'/') {
                    chars.next();
                    clean.push_str("  ");
                    masked.push_str("  ");
                    stack.pop();
                    depths.pop();
                } else if c == '\n' {
                    both!(c);
                } else {
                    spaces!(c);
                }
            }
        }
    }
    (clean, masked)
}

/// The first quoted string in `s` (single or double quotes), or
/// `None` when there is none.
fn first_quoted(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let q = bytes[i];
        if q == b'\'' || q == b'"' {
            let mut j = i + 1;
            let mut value = String::new();
            while j < bytes.len() {
                if bytes[j] == b'\\' && j + 1 < bytes.len() {
                    value.push(bytes[j + 1] as char);
                    j += 2;
                } else if bytes[j] == q {
                    return Some(value);
                } else {
                    value.push(bytes[j] as char);
                    j += 1;
                }
            }
            return None;
        }
        i += 1;
    }
    None
}

/// The identifier after `export const|let|var|function|class`, when
/// the line declares one.
fn declared_name(line: &str) -> Option<String> {
    let rest = line.strip_prefix("export ")?;
    let rest = rest.strip_prefix("default ").unwrap_or(rest);
    for kw in ["const ", "let ", "var ", "function ", "class "] {
        if let Some(after) = rest.strip_prefix(kw) {
            let name: String = after
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$')
                .collect();
            if !name.is_empty() {
                return Some(name);
            }
        }
    }
    None
}

/// Scan one file's text (comments stripped first) for imports and
/// exports. Line numbers are the original file's. Detection runs on
/// the masked copy (string contents blanked, so a pattern inside a
/// string literal is not mistaken for code); specifiers and names are
/// read from the clean copy at the same byte offsets.
pub fn scan_file(text: &str) -> FileScan {
    let (clean, masked) = strip_and_mask(text);
    let mut scan = FileScan {
        shebang: text.lines().next().is_some_and(|l| l.starts_with("#!")),
        lines: text.lines().count(),
        ..FileScan::default()
    };
    for (i, (line, mline)) in clean.lines().zip(masked.lines()).enumerate() {
        let n = i + 1;
        let trimmed = line.trim();
        let mtrimmed = mline.trim();
        // Static imports: a statement starting with `import`, then
        // whitespace, `{`, or a quote (so `import  'x'` and
        // `import\t'x'` count, while `import(` and `import.meta`
        // do not).
        if is_static_import(mtrimmed) {
            if let Some(spec) = first_quoted(trimmed) {
                scan.imports.push(Import {
                    line: n,
                    kind: ImportKind::Static,
                    spec,
                });
            }
        }
        // Dynamic imports and requires: every occurrence on the
        // masked line, so a minified bundle still yields its calls.
        // The specifier is read from the clean line at the same byte
        // offset (masking preserves byte lengths).
        let mut rest = mline;
        let mut clean_rest = line;
        while let Some(at) = rest.find("import(") {
            let after = &clean_rest[at + "import(".len()..];
            let spec = first_quoted(after).unwrap_or_else(|| "(computed)".to_string());
            scan.imports.push(Import {
                line: n,
                kind: ImportKind::Dynamic,
                spec,
            });
            rest = &rest[at + "import(".len()..];
            clean_rest = after;
        }
        let mut rest = mline;
        let mut clean_rest = line;
        while let Some(at) = rest.find("require(") {
            let after = &clean_rest[at + "require(".len()..];
            let spec = first_quoted(after).unwrap_or_else(|| "(computed)".to_string());
            scan.imports.push(Import {
                line: n,
                kind: ImportKind::Require,
                spec,
            });
            rest = &rest[at + "require(".len()..];
            clean_rest = after;
        }
        // Exports: detected on the masked line, described from the
        // clean line.
        if let Some(after) = mtrimmed.strip_prefix("export ") {
            if after.starts_with('*') || after.starts_with('{') {
                if let Some(spec) = trimmed.strip_prefix("export ").and_then(first_quoted) {
                    scan.exports.push((n, format!("re-export from '{spec}'")));
                    scan.imports.push(Import {
                        line: n,
                        kind: ImportKind::Static,
                        spec,
                    });
                } else if let Some(names) = trimmed
                    .strip_prefix("export ")
                    .and_then(|a| a.strip_prefix('{'))
                    .and_then(|b| b.split('}').next())
                {
                    let names = names.trim();
                    if !names.is_empty() {
                        scan.exports.push((n, format!("export {{{names}}}")));
                    }
                }
            } else if let Some(name) = declared_name(trimmed) {
                scan.exports.push((n, format!("export {name}")));
            } else {
                let shown: String = trimmed.chars().take(60).collect();
                scan.exports.push((n, shown));
            }
        }
        if mtrimmed.contains("module.exports") {
            scan.exports.push((n, "module.exports".to_string()));
        } else if let Some(at) = mtrimmed.find("exports.") {
            let name: String = trimmed[at + "exports.".len()..]
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$')
                .collect();
            if !name.is_empty() {
                scan.exports.push((n, format!("exports.{name}")));
            }
        }
    }
    scan
}

/// A static `import` statement: `import` followed by whitespace, `{`,
/// or a quote. `import(` (dynamic) and `import.meta` do not count.
fn is_static_import(trimmed: &str) -> bool {
    let Some(rest) = trimmed.strip_prefix("import") else {
        return false;
    };
    rest.is_empty() || rest.starts_with([' ', '\t', '{', '\'', '"'])
}

/// Entry points from a parsed `package.json`: `main`, `module`,
/// `bin` (a string, or an object of name to path), and `exports` (a
/// string, or an object whose string values are paths).
pub fn package_entries(pkg: &crate::json::Json) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    let str_field = |pkg: &crate::json::Json, key: &str| {
        pkg.get(key)
            .and_then(crate::json::Json::as_str)
            .map(str::to_string)
    };
    if let Some(main) = str_field(pkg, "main") {
        entries.push(("main".to_string(), main));
    }
    if let Some(module) = str_field(pkg, "module") {
        entries.push(("module".to_string(), module));
    }
    match pkg.get("bin") {
        Some(crate::json::Json::Str(path)) => {
            entries.push(("bin".to_string(), path.clone()));
        }
        Some(crate::json::Json::Obj(pairs)) => {
            for (name, value) in pairs {
                if let crate::json::Json::Str(path) = value {
                    entries.push((format!("bin:{name}"), path.clone()));
                }
            }
        }
        _ => {}
    }
    match pkg.get("exports") {
        Some(crate::json::Json::Str(path)) => {
            entries.push(("exports".to_string(), path.clone()));
        }
        Some(crate::json::Json::Obj(pairs)) => {
            for (name, value) in pairs {
                if let crate::json::Json::Str(path) = value {
                    entries.push((format!("exports:{name}"), path.clone()));
                }
            }
        }
        _ => {}
    }
    entries
}

/// The report for one file: kind, shebang, imports and exports with
/// line numbers.
pub fn analyze_file(path: &Path, text: &str) -> String {
    let scan = scan_file(text);
    let mut out = vec![
        format!("path: {}", path.display()),
        format!("kind: {}", scan.kind()),
        format!("shebang: {}", if scan.shebang { "yes" } else { "no" }),
        format!("lines: {}", scan.lines),
    ];
    if scan.imports.is_empty() {
        out.push("imports: none".to_string());
    } else {
        out.push(format!("imports ({}):", scan.imports.len()));
        for i in &scan.imports {
            let kind = match i.kind {
                ImportKind::Static => "static",
                ImportKind::Dynamic => "dynamic",
                ImportKind::Require => "require",
            };
            out.push(format!("  {}: {kind} '{}'", i.line, i.spec));
        }
    }
    if scan.exports.is_empty() {
        out.push("exports: none".to_string());
    } else {
        out.push(format!("exports ({}):", scan.exports.len()));
        for (line, desc) in &scan.exports {
            out.push(format!("  {line}: {desc}"));
        }
    }
    out.join("\n")
}

fn is_js_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| JS_EXTENSIONS.contains(&e))
}

/// Walk a directory, skipping `node_modules`, `.git`, `.hg`, and
/// symlinked directories. Returns the per-file scans in sorted path
/// order, the number of files skipped for size, and whether the walk
/// hit the file cap.
fn walk_dir(dir: &Path) -> (Vec<(PathBuf, FileScan)>, usize, bool) {
    let mut found: Vec<(PathBuf, FileScan)> = Vec::new();
    let mut skipped_large = 0;
    let mut capped = false;
    let mut stack: Vec<PathBuf> = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            if found.len() >= MAX_FILES {
                capped = true;
                break;
            }
            let path = entry.path();
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            // A symlinked directory is never descended into (a loop
            // through a symlink is not the app); a symlinked file is
            // followed, it is still the app's file. `file_type` does
            // not follow links, so a symlink's target kind comes from
            // `metadata`.
            let (is_dir, is_file) = if ft.is_symlink() {
                match std::fs::metadata(&path) {
                    Ok(m) => (m.is_dir(), m.is_file()),
                    Err(_) => continue,
                }
            } else {
                (ft.is_dir(), ft.is_file())
            };
            if is_dir {
                if ft.is_symlink() {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().into_owned();
                if SKIP_DIRS.contains(&name.as_str()) {
                    continue;
                }
                stack.push(path);
            } else if is_file && is_js_file(&path) {
                let Ok(meta) = std::fs::metadata(&path) else {
                    continue;
                };
                if meta.len() > MAX_FILE_BYTES {
                    skipped_large += 1;
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(&path) else {
                    continue;
                };
                found.push((path, scan_file(&text)));
            }
        }
        if capped {
            break;
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    (found, skipped_large, capped)
}

/// The report for a directory: inventory, entry points, aggregate
/// imports and exports.
pub fn analyze_dir(path: &Path) -> String {
    let (files, skipped_large, capped) = walk_dir(path);
    let total_lines: usize = files.iter().map(|(_, s)| s.lines).sum();
    let mut by_ext: HashMap<String, usize> = HashMap::new();
    for (p, _) in &files {
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("?")
            .to_string();
        *by_ext.entry(ext).or_insert(0) += 1;
    }
    let mut ext_list: Vec<(&String, &usize)> = by_ext.iter().collect();
    ext_list.sort();
    let ext_text = ext_list
        .iter()
        .map(|(e, n)| format!(".{e}: {n}"))
        .collect::<Vec<_>>()
        .join(", ");

    let mut out = vec![
        format!("path: {}", path.display()),
        format!(
            "files: {} ({}), total lines: {}",
            files.len(),
            ext_text,
            total_lines
        ),
    ];

    // Entry points: package.json first, then index files and shebangs.
    let mut entries: Vec<String> = Vec::new();
    if let Ok(pkg_text) = std::fs::read_to_string(path.join("package.json")) {
        if let Ok(pkg) = crate::json::parse(&pkg_text) {
            for (key, value) in package_entries(&pkg) {
                entries.push(format!("package.json {key}: {value}"));
            }
        }
    }
    for (p, scan) in &files {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.starts_with("index.") {
            entries.push(format!("index file: {}", p.display()));
        } else if scan.shebang {
            entries.push(format!("shebang: {}", p.display()));
        }
    }
    if entries.is_empty() {
        out.push("entry points: none found".to_string());
    } else {
        out.push("entry points:".to_string());
        out.extend(entries.iter().map(|e| format!("  {e}")));
    }

    // Aggregate imports: top specifiers, external vs relative.
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut total_imports = 0;
    for (_, scan) in &files {
        for i in &scan.imports {
            *counts.entry(i.spec.clone()).or_insert(0) += 1;
            total_imports += 1;
        }
    }
    let mut top: Vec<(&String, &usize)> = counts.iter().collect();
    top.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    if top.is_empty() {
        out.push("imports: none".to_string());
    } else {
        out.push(format!("imports: {total_imports} total, top specifiers:"));
        for (spec, n) in top.iter().take(20) {
            let scope = if spec.starts_with('.') || spec.starts_with('/') {
                "relative"
            } else {
                "external"
            };
            out.push(format!("  {n}x '{spec}' ({scope})"));
        }
    }

    let total_exports: usize = files.iter().map(|(_, s)| s.exports.len()).sum();
    let files_with_exports = files.iter().filter(|(_, s)| !s.exports.is_empty()).count();
    out.push(format!(
        "exports: {total_exports} total across {files_with_exports} files"
    ));

    let mut by_imports: Vec<(&PathBuf, usize)> = files
        .iter()
        .map(|(p, s)| (p, s.imports.len()))
        .filter(|(_, n)| *n > 0)
        .collect();
    by_imports.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    if !by_imports.is_empty() {
        out.push("files with most imports:".to_string());
        for (p, n) in by_imports.iter().take(10) {
            out.push(format!("  {n} imports: {}", p.display()));
        }
    }

    if skipped_large > 0 {
        out.push(format!(
            "note: skipped {skipped_large} file(s) over 10 MiB without reading them"
        ));
    }
    if capped {
        out.push(format!(
            "note: walk stopped at {MAX_FILES} files; the rest were not counted"
        ));
    }
    out.push("note: node_modules, .git, and .hg were skipped".to_string());
    out.join("\n")
}

/// Analyze a path: a file gets the single-file report, a directory
/// gets the inventory report. Anything else is an error.
pub fn analyze_path(path: &Path) -> Result<String, String> {
    if path.is_dir() {
        return Ok(analyze_dir(path));
    }
    if !path.is_file() {
        return Err(format!("path '{}' does not exist", path.display()));
    }
    if !is_js_file(path) {
        return Err(format!(
            "not a JavaScript file: '{}' (expected .js, .mjs, .cjs, .jsx, .ts, or .tsx)",
            path.display()
        ));
    }
    let meta =
        std::fs::metadata(path).map_err(|e| format!("cannot read '{}': {e}", path.display()))?;
    if meta.len() > MAX_FILE_BYTES {
        return Err(format!(
            "file '{}' is over 10 MiB; analyze a directory or a smaller file instead",
            path.display()
        ));
    }
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read '{}': {e}", path.display()))?;
    Ok(analyze_file(path, &text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stripper_keeps_slashes_inside_strings() {
        let src = "const url = 'http://example.com'; // a comment\nconst x = 1;\n";
        let clean = strip_and_mask(src).0;
        assert!(clean.contains("'http://example.com'"), "{clean}");
        assert!(!clean.contains("a comment"), "{clean}");
        assert!(clean.contains("const x = 1;"), "{clean}");
    }

    #[test]
    fn stripper_removes_block_comments_but_keeps_lines() {
        let src = "const a = 1;\n/* multi\nline\ncomment */\nconst b = 2;\n";
        let clean = strip_and_mask(src).0;
        assert!(!clean.contains("multi"), "{clean}");
        assert_eq!(clean.lines().count(), 5);
        assert!(clean.lines().nth(4).unwrap_or("").contains("const b = 2;"));
    }

    #[test]
    fn stripper_handles_template_interpolation() {
        let src = "const s = `a ${1 + 1} // not a comment`;\nconst t = 2;\n";
        let clean = strip_and_mask(src).0;
        assert!(clean.contains("// not a comment"), "{clean}");
        assert!(clean.contains("const t = 2;"), "{clean}");
    }

    #[test]
    fn scan_finds_static_dynamic_and_require_imports() {
        let src = "import React from 'react';\nimport './style.css';\nconst x = require('./util');\nimport('./lazy');\n";
        let scan = scan_file(src);
        assert_eq!(scan.imports.len(), 4);
        assert_eq!(scan.imports[0].spec, "react");
        assert_eq!(scan.imports[0].kind, ImportKind::Static);
        assert_eq!(scan.imports[1].spec, "./style.css");
        assert_eq!(scan.imports[2].kind, ImportKind::Require);
        assert_eq!(scan.imports[2].spec, "./util");
        assert_eq!(scan.imports[3].kind, ImportKind::Dynamic);
        assert_eq!(scan.kind(), "mixed (ESM + CommonJS)");
    }

    #[test]
    fn scan_commonjs_file_is_not_mixed() {
        // `module.exports` is a CommonJS export, not an ESM one: a
        // require + module.exports file is CommonJS, not mixed.
        let src = "const x = require('./util');\nmodule.exports = { x };\n";
        let scan = scan_file(src);
        assert_eq!(scan.kind(), "CommonJS");
    }

    #[test]
    fn scan_finds_exports_and_reexports() {
        let src = "export const App = 1;\nexport { a, b } from './mod';\nmodule.exports = {};\n";
        let scan = scan_file(src);
        assert!(
            scan.exports.iter().any(|(_, e)| e == "export App"),
            "{scan:?}"
        );
        assert!(
            scan.exports
                .iter()
                .any(|(_, e)| e == "re-export from './mod'"),
            "{scan:?}"
        );
        assert!(
            scan.exports.iter().any(|(_, e)| e == "module.exports"),
            "{scan:?}"
        );
        assert!(scan.imports.iter().any(|i| i.spec == "./mod"));
    }

    #[test]
    fn scan_ignores_imports_and_exports_inside_string_literals() {
        let src = "const x = \"import('malicious')\";\nconst y = \"require('also-fake')\";\nconst msg = \"module.exports = {}\";\nconst z = 'exports.fake';\n";
        let scan = scan_file(src);
        assert!(scan.imports.is_empty(), "{scan:?}");
        assert!(scan.exports.is_empty(), "{scan:?}");
        assert_eq!(scan.kind(), "plain script (no imports or exports)");
    }

    #[test]
    fn scan_finds_static_import_with_extra_whitespace() {
        let src = "import  'foo';\nimport\t'bar';\nimport{ x } from 'baz';\n";
        let scan = scan_file(src);
        assert_eq!(scan.imports.len(), 3, "{scan:?}");
        assert_eq!(scan.imports[0].spec, "foo");
        assert_eq!(scan.imports[1].spec, "bar");
        assert_eq!(scan.imports[2].spec, "baz");
    }

    #[test]
    #[cfg(unix)]
    fn analyze_dir_follows_a_symlinked_js_file() {
        let dir = std::env::temp_dir().join("forge-js-test-symlink");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let real = dir.join("real.js");
        std::fs::write(&real, "export const x = 1;\n").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&real, dir.join("linked.js")).unwrap();
        let report = analyze_dir(&dir);
        assert!(report.contains("files: 2"), "{report}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scan_computed_dynamic_import_has_no_specifier() {
        let src = "const m = await import(name);\n";
        let scan = scan_file(src);
        assert_eq!(scan.imports.len(), 1);
        assert_eq!(scan.imports[0].spec, "(computed)");
    }

    #[test]
    fn package_entries_read_main_bin_and_exports() {
        let pkg = crate::json::parse(
            r#"{"main": "index.js", "bin": {"cli": "./bin/cli.js"}, "exports": {".": "./index.js", "./other": "./other.js"}}"#,
        )
        .unwrap();
        let entries = package_entries(&pkg);
        assert!(
            entries.contains(&("main".to_string(), "index.js".to_string())),
            "{entries:?}"
        );
        assert!(
            entries.contains(&("bin:cli".to_string(), "./bin/cli.js".to_string())),
            "{entries:?}"
        );
        assert!(
            entries.contains(&("exports:.".to_string(), "./index.js".to_string())),
            "{entries:?}"
        );
    }

    #[test]
    fn analyze_path_rejects_a_text_file() {
        let dir = std::env::temp_dir().join("forge-js-test-reject");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("notes.txt");
        std::fs::write(&file, "hello\n").unwrap();
        let err = analyze_path(&file).unwrap_err();
        assert!(err.contains("not a JavaScript file"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn analyze_dir_reports_a_small_project() {
        let dir = std::env::temp_dir().join("forge-js-test-project");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("package.json"), r#"{"main": "src/index.js"}"#).unwrap();
        std::fs::write(
            dir.join("src").join("index.js"),
            "import { helper } from './helper.js';\nimport fs from 'node:fs';\nexport const main = helper;\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("src").join("helper.js"),
            "export const helper = 1;\n",
        )
        .unwrap();
        let report = analyze_dir(&dir);
        assert!(
            report.contains("package.json main: src/index.js"),
            "{report}"
        );
        assert!(report.contains("'./helper.js'"), "{report}");
        assert!(report.contains("'node:fs' (external)"), "{report}");
        assert!(report.contains("exports: 2 total"), "{report}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
