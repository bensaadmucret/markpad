use chrono::{DateTime, TimeZone, Utc};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;

pub struct Db(pub Mutex<Connection>);

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Note {
    pub id: String,
    pub notebook_id: Option<String>,
    pub title: String,
    pub content: String,
    pub tags: Vec<String>,
    #[serde(default)]
    pub status: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Notebook {
    pub id: String,
    pub name: String,
    pub parent_id: Option<String>,
    pub updated_at: i64,
    pub deleted: bool,
    pub note_count: i64,
}

pub fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

pub fn ms_to_rfc3339(ms: i64) -> String {
    let dt: DateTime<Utc> = Utc.timestamp_millis_opt(ms).unwrap();
    dt.to_rfc3339()
}

pub fn rfc3339_to_ms(s: &str) -> i64 {
    DateTime::parse_from_rfc3339(s)
        .map(|d| d.timestamp_millis())
        .unwrap_or(0)
}

pub fn init_schema(conn: &Connection) {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS notebooks (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            parent_id TEXT,
            updated_at INTEGER NOT NULL,
            deleted INTEGER NOT NULL DEFAULT 0,
            dirty INTEGER NOT NULL DEFAULT 1
        );
        CREATE TABLE IF NOT EXISTS notes (
            id TEXT PRIMARY KEY,
            notebook_id TEXT,
            title TEXT NOT NULL DEFAULT '',
            content TEXT NOT NULL DEFAULT '',
            tags TEXT NOT NULL DEFAULT '[]',
            status TEXT NOT NULL DEFAULT 'none',
            created_at INTEGER NOT NULL,
            updated_at INTEGER NOT NULL,
            deleted INTEGER NOT NULL DEFAULT 0,
            dirty INTEGER NOT NULL DEFAULT 1
        );
        CREATE VIRTUAL TABLE IF NOT EXISTS notes_fts USING fts5(id UNINDEXED, title, content);
        CREATE TABLE IF NOT EXISTS meta (
            key TEXT PRIMARY KEY,
            value TEXT
        );
        CREATE TABLE IF NOT EXISTS purged_ids (
            id TEXT PRIMARY KEY,
            purged_at INTEGER NOT NULL,
            synced INTEGER NOT NULL DEFAULT 0
        );
        ",
    )
    .unwrap();
    // migration for existing databases: add status column if missing
    conn.execute(
        "ALTER TABLE notes ADD COLUMN status TEXT NOT NULL DEFAULT 'none'",
        [],
    )
    .ok();
}

pub fn get_meta(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT value FROM meta WHERE key = ?1", params![key], |r| {
        r.get(0)
    })
    .ok()
}

pub fn set_meta(conn: &Connection, key: &str, value: &str) {
    conn.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )
    .unwrap();
}

pub fn row_to_note(r: &rusqlite::Row) -> rusqlite::Result<Note> {
    let tags_json: String = r.get(4)?;
    Ok(Note {
        id: r.get(0)?,
        notebook_id: r.get(1)?,
        title: r.get(2)?,
        content: r.get(3)?,
        tags: serde_json::from_str(&tags_json).unwrap_or_default(),
        status: r.get(5)?,
        created_at: r.get(6)?,
        updated_at: r.get(7)?,
        deleted: r.get::<_, i64>(8)? != 0,
    })
}

#[allow(dead_code)]
pub fn row_to_notebook(r: &rusqlite::Row) -> rusqlite::Result<Notebook> {
    Ok(Notebook {
        id: r.get(0)?,
        name: r.get(1)?,
        parent_id: r.get(2)?,
        updated_at: r.get(3)?,
        deleted: r.get::<_, i64>(4)? != 0,
        note_count: r.get(5).unwrap_or(0),
    })
}

pub const NOTE_COLS: &str =
    "id, notebook_id, title, content, tags, status, created_at, updated_at, deleted";

#[allow(dead_code)]
pub const NOTEBOOK_COLS: &str = "id, name, parent_id, updated_at, deleted, 0";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_conversion_roundtrip() {
        let ms = 1_700_000_000_123i64;
        assert_eq!(rfc3339_to_ms(&ms_to_rfc3339(ms)), ms);
    }

    #[test]
    fn rfc3339_handles_offsets_and_invalid() {
        // positive offsets parse correctly
        assert!(rfc3339_to_ms("2024-01-01T12:00:00+02:00") > 0);
        // invalid input yields 0 rather than panicking
        assert_eq!(rfc3339_to_ms("nimportequoi"), 0);
    }

    #[test]
    fn schema_init_is_idempotent() {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn);
        init_schema(&conn); // second run must not fail (migrations included)
    }

    #[test]
    fn meta_roundtrip() {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn);
        assert_eq!(get_meta(&conn, "k"), None);
        set_meta(&conn, "k", "v1");
        assert_eq!(get_meta(&conn, "k").as_deref(), Some("v1"));
        set_meta(&conn, "k", "v2"); // overwrite
        assert_eq!(get_meta(&conn, "k").as_deref(), Some("v2"));
    }
}
