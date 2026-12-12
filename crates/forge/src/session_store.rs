//! Layer 3 of the Forge Memory System v3 (issue #247): persisted
//! session records in SQLite with FTS5, the store behind
//! `session-search` and the `session` source of `memory-reflect`.
//!
//! A session is one host agent session. One stdio MCP server process
//! serves one client session, so the server mints one session id at
//! process start. Every tool call in the session is appended here as
//! it happens: tool name, full arguments, result text, timestamp,
//! session id. That trace is the session as the server sees it.
//! Conversation text lives in the host and is not recorded.
//!
//! The database is Forge user state: `~/.forge-anything/state.db`,
//! WAL mode. A legacy `~/.agents/state.db` moves over on first open.
//! `FORGE_STATE_DB` overrides the path (tests, operators). CLI
//! one-shot commands never write records; they only read.

use rusqlite::{Connection, params};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// One persisted tool-call record.
#[derive(Debug, Clone)]
pub(crate) struct SessionRecord {
    pub session_id: String,
    pub timestamp: i64,
    pub tool: String,
    pub arguments: String,
    pub result: String,
}

thread_local! {
    static TEST_DB: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// The state database path: `FORGE_STATE_DB` when set, else
/// `~/.forge-anything/state.db`.
pub(crate) fn state_db_path() -> PathBuf {
    if let Some(path) = TEST_DB.with(|cell| cell.borrow().clone()) {
        return path;
    }
    if let Ok(path) = std::env::var("FORGE_STATE_DB") {
        if !path.is_empty() {
            return PathBuf::from(path);
        }
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join(".forge-anything").join("state.db")
}

fn open() -> Result<Connection, String> {
    open_at(&state_db_path())
}

fn open_at(path: &std::path::Path) -> Result<Connection, String> {
    // Migrate the legacy ~/.agents/state.db once.
    if !path.exists() {
        if let Some(home) = std::env::var_os("HOME") {
            let legacy = PathBuf::from(home).join(".agents").join("state.db");
            if legacy.is_file() {
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if std::fs::rename(&legacy, path).is_ok() {
                    for suffix in ["-wal", "-shm"] {
                        let from = legacy.with_extension(format!("db{suffix}"));
                        let to = path.with_extension(format!("db{suffix}"));
                        let _ = std::fs::rename(from, to);
                    }
                }
            }
        }
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    let conn =
        Connection::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         CREATE VIRTUAL TABLE IF NOT EXISTS session_records USING fts5(
           session_id, tool, arguments, result,
           timestamp UNINDEXED
         );",
    )
    .map_err(|e| format!("cannot init {}: {e}", path.display()))?;
    Ok(conn)
}

/// Append one tool-call record. Best effort from the caller's side:
/// a store failure must never fail the tool call itself, so the
/// caller logs and moves on.
pub(crate) fn record(
    session_id: &str,
    tool: &str,
    arguments: &str,
    result: &str,
) -> Result<(), String> {
    let conn = open()?;
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    conn.execute(
        "INSERT INTO session_records (session_id, tool, arguments, result, timestamp)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![session_id, tool, arguments, result, timestamp],
    )
    .map_err(|e| format!("cannot record session event: {e}"))?;
    Ok(())
}

/// FTS5 search over all persisted records, ranked by `bm25()`.
/// `session` restricts to one session id. The query is an FTS5
/// query; a bare word matches that word.
pub(crate) fn search(
    query: &str,
    session: Option<&str>,
    max_results: usize,
) -> Result<Vec<SessionRecord>, String> {
    let conn = open()?;
    let limit = max_results.clamp(1, 50) as i64;
    let mut stmt = conn
        .prepare(
            "SELECT session_id, timestamp, tool, arguments, result
             FROM session_records
             WHERE session_records MATCH ?1
               AND (?2 IS NULL OR session_id = ?2)
             ORDER BY bm25(session_records)
             LIMIT ?3",
        )
        .map_err(|e| format!("session-search: {e}"))?;
    let rows = stmt
        .query_map(params![query, session, limit], |row| {
            Ok(SessionRecord {
                session_id: row.get(0)?,
                timestamp: row.get(1)?,
                tool: row.get(2)?,
                arguments: row.get(3)?,
                result: row.get(4)?,
            })
        })
        .map_err(|e| format!("session-search: bad query '{query}': {e}"))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| format!("session-search: {e}"))?);
    }
    Ok(out)
}

/// All records of one session, oldest first. The reflect source.
pub(crate) fn session_records(session_id: &str) -> Result<Vec<SessionRecord>, String> {
    let conn = open()?;
    let mut stmt = conn
        .prepare(
            "SELECT session_id, timestamp, tool, arguments, result
             FROM session_records WHERE session_id = ?1 ORDER BY timestamp, rowid",
        )
        .map_err(|e| format!("session records: {e}"))?;
    let rows = stmt
        .query_map(params![session_id], |row| {
            Ok(SessionRecord {
                session_id: row.get(0)?,
                timestamp: row.get(1)?,
                tool: row.get(2)?,
                arguments: row.get(3)?,
                result: row.get(4)?,
            })
        })
        .map_err(|e| format!("session records: {e}"))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| format!("session records: {e}"))?);
    }
    Ok(out)
}

/// The most recent session id in the store, if any.
pub(crate) fn latest_session() -> Result<Option<String>, String> {
    let conn = open()?;
    let mut stmt = conn
        .prepare(
            "SELECT session_id FROM session_records ORDER BY timestamp DESC, rowid DESC LIMIT 1",
        )
        .map_err(|e| format!("session records: {e}"))?;
    let mut rows = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| format!("session records: {e}"))?;
    match rows.next() {
        Some(row) => Ok(Some(row.map_err(|e| format!("session records: {e}"))?)),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    fn with_temp_db<T>(f: impl FnOnce() -> T) -> T {
        let _guard = ENV_LOCK.lock().unwrap();
        let dir = std::env::temp_dir().join(format!(
            "forge-session-store-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        TEST_DB.with(|cell| *cell.borrow_mut() = Some(dir.join("state.db")));
        let out = f();
        TEST_DB.with(|cell| *cell.borrow_mut() = None);
        let _ = std::fs::remove_dir_all(&dir);
        out
    }

    #[test]
    fn records_persist_and_search_ranks_exact_term_first() {
        with_temp_db(|| {
            record(
                "s1",
                "shell",
                "{\"command\":\"deploy the widget\"}",
                "widget deployed",
            )
            .unwrap();
            record(
                "s1",
                "read",
                "{\"path\":\"widget-notes.md\"}",
                "notes about widgets and gadgets and widgets",
            )
            .unwrap();
            record("s2", "shell", "{\"command\":\"echo hello\"}", "hello").unwrap();
            let hits = search("widget", None, 10).unwrap();
            assert_eq!(hits.len(), 2);
            assert_eq!(hits[0].tool, "shell");
            let only_s2 = search("hello", Some("s2"), 10).unwrap();
            assert_eq!(only_s2.len(), 1);
            assert!(search("hello", Some("s1"), 10).unwrap().is_empty());
            assert_eq!(session_records("s1").unwrap().len(), 2);
            assert_eq!(latest_session().unwrap().as_deref(), Some("s2"));
        });
    }

    #[test]
    fn max_results_is_capped() {
        with_temp_db(|| {
            for i in 0..60 {
                record("s1", "shell", &format!("{{\"n\":{i}}}"), "common token").unwrap();
            }
            assert_eq!(search("common", None, 500).unwrap().len(), 50);
            assert_eq!(search("common", None, 3).unwrap().len(), 3);
        });
    }
}
