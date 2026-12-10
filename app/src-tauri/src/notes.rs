use rusqlite::{params, Connection};
use tauri::State;
use uuid::Uuid;

use crate::db::{now_ms, row_to_note, Db, Note, NOTE_COLS};

// ---------- inner testable logic (takes &Connection, no Tauri runtime) ----------

pub fn list_notes_impl(
    conn: &Connection,
    notebook_id: Option<&str>,
    tag: Option<&str>,
    trashed: bool,
    status: Option<&str>,
) -> Vec<Note> {
    let mut sql = format!("SELECT {NOTE_COLS} FROM notes WHERE deleted = ?1");
    let mut params_vec: Vec<Box<dyn rusqlite::types::ToSql>> = vec![Box::new(trashed as i64)];
    if let Some(nb) = notebook_id {
        sql.push_str(" AND notebook_id = ?2");
        params_vec.push(Box::new(nb.to_string()));
    }
    if let Some(t) = tag {
        sql.push_str(" AND EXISTS (SELECT 1 FROM json_each(notes.tags) WHERE json_each.value = ?");
        sql.push_str(&(params_vec.len() + 1).to_string());
        sql.push(')');
        params_vec.push(Box::new(t.to_string()));
    }
    if let Some(s) = status {
        sql.push_str(&format!(" AND status = ?{}", params_vec.len() + 1));
        params_vec.push(Box::new(s.to_string()));
    }
    sql.push_str(" ORDER BY updated_at DESC");
    let mut stmt = conn.prepare(&sql).unwrap();
    let refs: Vec<&dyn rusqlite::types::ToSql> = params_vec.iter().map(|b| b.as_ref()).collect();
    stmt.query_map(refs.as_slice(), row_to_note)
        .unwrap()
        .filter_map(|r| r.ok())
        .collect()
}

pub fn create_note_impl(conn: &Connection, notebook_id: Option<String>) -> Note {
    let id = Uuid::new_v4().to_string();
    let ts = now_ms();
    conn.execute(
        "INSERT INTO notes (id, notebook_id, created_at, updated_at) VALUES (?1, ?2, ?3, ?4)",
        params![id, notebook_id, ts, ts],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO notes_fts (id, title, content) VALUES (?1, '', '')",
        params![id],
    )
    .unwrap();
    Note {
        id,
        notebook_id,
        title: String::new(),
        content: String::new(),
        tags: vec![],
        status: "none".to_string(),
        created_at: ts,
        updated_at: ts,
        deleted: false,
    }
}

pub fn update_note_impl(conn: &Connection, id: &str, title: &str, content: &str, tags: &[String]) {
    let ts = now_ms();
    let tags_json = serde_json::to_string(tags).unwrap();
    conn.execute(
        "UPDATE notes SET title = ?1, content = ?2, tags = ?3, updated_at = ?4, dirty = 1 WHERE id = ?5",
        params![title, content, tags_json, ts, id],
    )
    .unwrap();
    conn.execute("DELETE FROM notes_fts WHERE id = ?1", params![id])
        .unwrap();
    conn.execute(
        "INSERT INTO notes_fts (id, title, content) VALUES (?1, ?2, ?3)",
        params![id, title, content],
    )
    .unwrap();
}

/// Build the FTS5 MATCH expression: whitespace-separated words become
/// independent prefix queries ("word"*), quotes stripped to avoid syntax errors.
pub fn build_fts_query(input: &str) -> String {
    input
        .split_whitespace()
        .filter(|w| !w.is_empty())
        .map(|w| format!("\"{}\"*", w.replace('"', "")))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn search_notes_impl(conn: &Connection, query: &str) -> Vec<Note> {
    let fts_query = build_fts_query(query);
    if fts_query.is_empty() {
        return vec![];
    }
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {NOTE_COLS} FROM notes WHERE deleted = 0 AND id IN (SELECT id FROM notes_fts WHERE notes_fts MATCH ?1) ORDER BY updated_at DESC"
        ))
        .unwrap();
    stmt.query_map(params![fts_query], row_to_note)
        .unwrap()
        .filter_map(|r| r.ok())
        .collect()
}

pub fn purge_note_impl(conn: &Connection, id: &str) -> Result<(), String> {
    conn.execute("DELETE FROM notes WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM notes_fts WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    // tombstone: never re-pull this note, propagate deletion to server on next sync
    conn.execute(
        "INSERT INTO purged_ids (id, purged_at, synced) VALUES (?1, ?2, 0)
         ON CONFLICT(id) DO NOTHING",
        params![id, now_ms()],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

// ---------- Tauri commands (thin wrappers) ----------

#[tauri::command]
pub fn list_notes(
    db: State<Db>,
    notebook_id: Option<String>,
    tag: Option<String>,
    trashed: Option<bool>,
    status: Option<String>,
) -> Vec<Note> {
    let conn = db.0.lock().unwrap();
    list_notes_impl(
        &conn,
        notebook_id.as_deref(),
        tag.as_deref(),
        trashed.unwrap_or(false),
        status.as_deref(),
    )
}

#[tauri::command]
pub fn create_note(db: State<Db>, notebook_id: Option<String>) -> Note {
    let conn = db.0.lock().unwrap();
    create_note_impl(&conn, notebook_id)
}

#[tauri::command]
pub fn update_note(db: State<Db>, id: String, title: String, content: String, tags: Vec<String>) {
    let conn = db.0.lock().unwrap();
    update_note_impl(&conn, &id, &title, &content, &tags);
}

#[tauri::command]
pub fn move_note(db: State<Db>, id: String, notebook_id: Option<String>) {
    let conn = db.0.lock().unwrap();
    conn.execute(
        "UPDATE notes SET notebook_id = ?1, updated_at = ?2, dirty = 1 WHERE id = ?3",
        params![notebook_id, now_ms(), id],
    )
    .unwrap();
}

#[tauri::command]
pub fn set_note_deleted(db: State<Db>, id: String, deleted: bool) {
    let conn = db.0.lock().unwrap();
    conn.execute(
        "UPDATE notes SET deleted = ?1, updated_at = ?2, dirty = 1 WHERE id = ?3",
        params![deleted as i64, now_ms(), id],
    )
    .unwrap();
}

#[tauri::command]
pub fn purge_note(db: State<Db>, id: String) -> Result<(), String> {
    let conn = db.0.lock().unwrap();
    purge_note_impl(&conn, &id)
}

#[tauri::command]
pub fn set_note_status(db: State<Db>, id: String, status: String) {
    let conn = db.0.lock().unwrap();
    conn.execute(
        "UPDATE notes SET status = ?1, updated_at = ?2, dirty = 1 WHERE id = ?3",
        params![status, now_ms(), id],
    )
    .unwrap();
}

#[tauri::command]
pub fn count_by_status(db: State<Db>) -> Vec<(String, i64)> {
    let conn = db.0.lock().unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT status, COUNT(*) FROM notes WHERE deleted = 0 AND status != 'none' GROUP BY status",
        )
        .unwrap();
    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .filter_map(|r| r.ok())
        .collect()
}

#[tauri::command]
pub fn search_notes(db: State<Db>, query: String) -> Vec<Note> {
    let conn = db.0.lock().unwrap();
    search_notes_impl(&conn, &query)
}

#[tauri::command]
pub fn count_all_notes(db: State<Db>) -> i64 {
    let conn = db.0.lock().unwrap();
    conn.query_row("SELECT COUNT(*) FROM notes WHERE deleted = 0", [], |r| {
        r.get(0)
    })
    .unwrap_or(0)
}

#[tauri::command]
pub fn count_inbox_notes(db: State<Db>) -> i64 {
    let conn = db.0.lock().unwrap();
    conn.query_row(
        "SELECT COUNT(*) FROM notes WHERE deleted = 0 AND notebook_id IS NULL",
        [],
        |r| r.get(0),
    )
    .unwrap_or(0)
}

#[tauri::command]
pub fn list_tags(db: State<Db>) -> Vec<(String, i64)> {
    let conn = db.0.lock().unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT json_each.value, COUNT(*) FROM notes, json_each(notes.tags)
             WHERE notes.deleted = 0 GROUP BY json_each.value ORDER BY json_each.value",
        )
        .unwrap();
    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .filter_map(|r| r.ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_schema;

    fn setup() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn);
        conn
    }

    fn is_dirty(conn: &Connection, id: &str) -> bool {
        conn.query_row("SELECT dirty FROM notes WHERE id = ?1", params![id], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap()
            != 0
    }

    #[test]
    fn create_then_list_roundtrip() {
        let conn = setup();
        let note = create_note_impl(&conn, None);
        let notes = list_notes_impl(&conn, None, None, false, None);
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].id, note.id);
    }

    #[test]
    fn update_marks_dirty_and_indexes_fts() {
        let conn = setup();
        let note = create_note_impl(&conn, None);
        // a freshly created note is dirty = 1 already; clear to prove update re-marks it
        conn.execute("UPDATE notes SET dirty = 0 WHERE id = ?1", params![note.id])
            .unwrap();
        update_note_impl(&conn, &note.id, "Titre", "contenu unique xyzzy", &["t1".into()]);
        assert!(is_dirty(&conn, &note.id), "update must re-mark dirty");

        let found = search_notes_impl(&conn, "xyzzy");
        assert_eq!(found.len(), 1, "FTS must index updated content");
        assert_eq!(found[0].title, "Titre");
    }

    #[test]
    fn fts_search_by_title_and_content() {
        let conn = setup();
        let n1 = create_note_impl(&conn, None);
        update_note_impl(&conn, &n1.id, "Recette crêpes", "farine oeufs", &[]);
        let n2 = create_note_impl(&conn, None);
        update_note_impl(&conn, &n2.id, "Autre", "rien à voir", &[]);

        assert_eq!(search_notes_impl(&conn, "crêpes").len(), 1, "par titre");
        assert_eq!(search_notes_impl(&conn, "farine").len(), 1, "par contenu");
        assert_eq!(search_notes_impl(&conn, "inexistant").len(), 0);
    }

    #[test]
    fn fts_query_builder_is_injection_safe() {
        // quotes and fts operators must not crash the search
        assert_eq!(build_fts_query("hello world"), "\"hello\"* \"world\"*");
        assert_eq!(build_fts_query("say \"hi\""), "\"say\"* \"hi\"*");
        assert_eq!(build_fts_query("   "), "");
        assert_eq!(build_fts_query("a*b OR"), "\"a*b\"* \"OR\"*");
    }

    #[test]
    fn fts_search_never_panics_on_weird_input() {
        let conn = setup();
        let n = create_note_impl(&conn, None);
        update_note_impl(&conn, &n.id, "t", "c", &[]);
        for q in ["\"\"", "OR AND", "***", "((", "a^b"] {
            let _ = search_notes_impl(&conn, q); // must not panic
        }
    }

    #[test]
    fn search_excludes_trashed_notes() {
        let conn = setup();
        let n = create_note_impl(&conn, None);
        update_note_impl(&conn, &n.id, "secret", "xyzzy", &[]);
        conn.execute(
            "UPDATE notes SET deleted = 1 WHERE id = ?1",
            params![n.id],
        )
        .unwrap();
        assert_eq!(search_notes_impl(&conn, "xyzzy").len(), 0);
    }

    #[test]
    fn list_filters_by_status_tag_trash() {
        let conn = setup();
        let n = create_note_impl(&conn, None);
        update_note_impl(&conn, &n.id, "t", "c", &["rust".into()]);
        conn.execute("UPDATE notes SET status = 'active' WHERE id = ?1", params![n.id])
            .unwrap();

        assert_eq!(list_notes_impl(&conn, None, None, false, Some("active")).len(), 1);
        assert_eq!(list_notes_impl(&conn, None, None, false, Some("onhold")).len(), 0);
        assert_eq!(list_notes_impl(&conn, None, Some("rust"), false, None).len(), 1);
        assert_eq!(list_notes_impl(&conn, None, Some("autre"), false, None).len(), 0);
        // not trashed yet → absent from trash view
        assert_eq!(list_notes_impl(&conn, None, None, true, None).len(), 0);
    }

    #[test]
    fn purge_removes_note_and_writes_tombstone() {
        let conn = setup();
        let n = create_note_impl(&conn, None);
        update_note_impl(&conn, &n.id, "t", "xyzzy", &[]);
        purge_note_impl(&conn, &n.id).unwrap();

        assert_eq!(list_notes_impl(&conn, None, None, false, None).len(), 0);
        assert_eq!(search_notes_impl(&conn, "xyzzy").len(), 0, "FTS cleaned");
        let tombstone: bool = conn
            .query_row("SELECT 1 FROM purged_ids WHERE id = ?1 AND synced = 0", params![n.id], |_| Ok(true))
            .unwrap_or(false);
        assert!(tombstone, "tombstone must exist for sync propagation");
        // idempotent
        purge_note_impl(&conn, &n.id).unwrap();
    }

    #[test]
    fn count_inbox_logic() {
        let conn = setup();
        let inbox = create_note_impl(&conn, None);
        let _filed = create_note_impl(&conn, Some("nb1".into()));
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM notes WHERE deleted = 0 AND notebook_id IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
        drop(inbox);
    }
}
