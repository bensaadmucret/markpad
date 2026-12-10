use chrono::{DateTime, TimeZone, Utc};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::State;
use uuid::Uuid;

struct Db(Mutex<Connection>);

#[derive(Serialize, Deserialize, Clone)]
struct Note {
    id: String,
    notebook_id: Option<String>,
    title: String,
    content: String,
    tags: Vec<String>,
    #[serde(default)]
    status: String,
    created_at: i64,
    updated_at: i64,
    deleted: bool,
}

#[derive(Serialize, Deserialize, Clone)]
struct Notebook {
    id: String,
    name: String,
    parent_id: Option<String>,
    updated_at: i64,
    deleted: bool,
    note_count: i64,
}

fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

fn ms_to_rfc3339(ms: i64) -> String {
    let dt: DateTime<Utc> = Utc.timestamp_millis_opt(ms).unwrap();
    dt.to_rfc3339()
}

fn rfc3339_to_ms(s: &str) -> i64 {
    DateTime::parse_from_rfc3339(s)
        .map(|d| d.timestamp_millis())
        .unwrap_or(0)
}

fn init_schema(conn: &Connection) {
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

fn get_meta(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT value FROM meta WHERE key = ?1", params![key], |r| {
        r.get(0)
    })
    .ok()
}

fn set_meta(conn: &Connection, key: &str, value: &str) {
    conn.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )
    .unwrap();
}

fn row_to_note(r: &rusqlite::Row) -> rusqlite::Result<Note> {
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

const NOTE_COLS: &str =
    "id, notebook_id, title, content, tags, status, created_at, updated_at, deleted";

// ---------- Notebooks ----------

#[tauri::command]
fn list_notebooks(db: State<Db>) -> Vec<Notebook> {
    let conn = db.0.lock().unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT nb.id, nb.name, nb.parent_id, nb.updated_at, nb.deleted,
                    (SELECT COUNT(*) FROM notes n WHERE n.notebook_id = nb.id AND n.deleted = 0)
             FROM notebooks nb WHERE nb.deleted = 0 ORDER BY nb.name",
        )
        .unwrap();
    stmt.query_map([], |r| {
        Ok(Notebook {
            id: r.get(0)?,
            name: r.get(1)?,
            parent_id: r.get(2)?,
            updated_at: r.get(3)?,
            deleted: r.get::<_, i64>(4)? != 0,
            note_count: r.get(5)?,
        })
    })
    .unwrap()
    .filter_map(|r| r.ok())
    .collect()
}

#[tauri::command]
fn create_notebook(db: State<Db>, name: String, parent_id: Option<String>) -> Notebook {
    let conn = db.0.lock().unwrap();
    let id = Uuid::new_v4().to_string();
    let ts = now_ms();
    conn.execute(
        "INSERT INTO notebooks (id, name, parent_id, updated_at) VALUES (?1, ?2, ?3, ?4)",
        params![id, name, parent_id, ts],
    )
    .unwrap();
    Notebook {
        id,
        name,
        parent_id,
        updated_at: ts,
        deleted: false,
        note_count: 0,
    }
}

#[tauri::command]
fn rename_notebook(db: State<Db>, id: String, name: String) {
    let conn = db.0.lock().unwrap();
    conn.execute(
        "UPDATE notebooks SET name = ?1, updated_at = ?2, dirty = 1 WHERE id = ?3",
        params![name, now_ms(), id],
    )
    .unwrap();
}

#[tauri::command]
fn delete_notebook(db: State<Db>, id: String) {
    let conn = db.0.lock().unwrap();
    let ts = now_ms();
    conn.execute(
        "UPDATE notebooks SET deleted = 1, updated_at = ?1, dirty = 1 WHERE id = ?2",
        params![ts, id],
    )
    .unwrap();
    // notes of the deleted notebook go back to the inbox
    conn.execute(
        "UPDATE notes SET notebook_id = NULL, updated_at = ?1, dirty = 1 WHERE notebook_id = ?2",
        params![ts, id],
    )
    .unwrap();
    // child notebooks become top-level
    conn.execute(
        "UPDATE notebooks SET parent_id = NULL, updated_at = ?1, dirty = 1 WHERE parent_id = ?2 AND deleted = 0",
        params![ts, id],
    )
    .unwrap();
}

// ---------- Notes ----------

#[tauri::command]
fn list_notes(
    db: State<Db>,
    notebook_id: Option<String>,
    tag: Option<String>,
    trashed: Option<bool>,
    status: Option<String>,
) -> Vec<Note> {
    let conn = db.0.lock().unwrap();
    let trashed = trashed.unwrap_or(false);
    let mut sql = format!("SELECT {NOTE_COLS} FROM notes WHERE deleted = ?1");
    let mut params_vec: Vec<Box<dyn rusqlite::types::ToSql>> = vec![Box::new(trashed as i64)];
    if let Some(nb) = &notebook_id {
        sql.push_str(" AND notebook_id = ?2");
        params_vec.push(Box::new(nb.clone()));
    }
    if let Some(t) = &tag {
        sql.push_str(" AND EXISTS (SELECT 1 FROM json_each(notes.tags) WHERE json_each.value = ?");
        sql.push_str(&(params_vec.len() + 1).to_string());
        sql.push(')');
        params_vec.push(Box::new(t.clone()));
    }
    if let Some(s) = &status {
        sql.push_str(&format!(" AND status = ?{}", params_vec.len() + 1));
        params_vec.push(Box::new(s.clone()));
    }
    sql.push_str(" ORDER BY updated_at DESC");
    let mut stmt = conn.prepare(&sql).unwrap();
    let refs: Vec<&dyn rusqlite::types::ToSql> = params_vec.iter().map(|b| b.as_ref()).collect();
    stmt.query_map(refs.as_slice(), row_to_note)
        .unwrap()
        .filter_map(|r| r.ok())
        .collect()
}

#[tauri::command]
fn create_note(db: State<Db>, notebook_id: Option<String>) -> Note {
    let conn = db.0.lock().unwrap();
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

#[tauri::command]
fn update_note(db: State<Db>, id: String, title: String, content: String, tags: Vec<String>) {
    let conn = db.0.lock().unwrap();
    let ts = now_ms();
    let tags_json = serde_json::to_string(&tags).unwrap();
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

#[tauri::command]
fn move_note(db: State<Db>, id: String, notebook_id: Option<String>) {
    let conn = db.0.lock().unwrap();
    conn.execute(
        "UPDATE notes SET notebook_id = ?1, updated_at = ?2, dirty = 1 WHERE id = ?3",
        params![notebook_id, now_ms(), id],
    )
    .unwrap();
}

#[tauri::command]
fn set_note_deleted(db: State<Db>, id: String, deleted: bool) {
    let conn = db.0.lock().unwrap();
    conn.execute(
        "UPDATE notes SET deleted = ?1, updated_at = ?2, dirty = 1 WHERE id = ?3",
        params![deleted as i64, now_ms(), id],
    )
    .unwrap();
}

#[tauri::command]
fn set_note_status(db: State<Db>, id: String, status: String) {
    let conn = db.0.lock().unwrap();
    conn.execute(
        "UPDATE notes SET status = ?1, updated_at = ?2, dirty = 1 WHERE id = ?3",
        params![status, now_ms(), id],
    )
    .unwrap();
}

#[tauri::command]
fn count_by_status(db: State<Db>) -> Vec<(String, i64)> {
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
fn search_notes(db: State<Db>, query: String) -> Vec<Note> {
    let conn = db.0.lock().unwrap();
    let fts_query: String = query
        .split_whitespace()
        .filter(|w| !w.is_empty())
        .map(|w| format!("\"{}\"*", w.replace('"', "")))
        .collect::<Vec<_>>()
        .join(" ");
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

#[tauri::command]
fn count_all_notes(db: State<Db>) -> i64 {
    let conn = db.0.lock().unwrap();
    conn.query_row("SELECT COUNT(*) FROM notes WHERE deleted = 0", [], |r| {
        r.get(0)
    })
    .unwrap_or(0)
}

#[tauri::command]
fn list_tags(db: State<Db>) -> Vec<(String, i64)> {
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

// ---------- Auth & Sync ----------

#[derive(Serialize)]
struct SyncState {
    logged_in: bool,
    email: Option<String>,
    server_url: Option<String>,
    last_sync: Option<i64>,
}

#[tauri::command]
fn get_sync_state(db: State<Db>) -> SyncState {
    let conn = db.0.lock().unwrap();
    SyncState {
        logged_in: get_meta(&conn, "token").is_some(),
        email: get_meta(&conn, "email"),
        server_url: get_meta(&conn, "server_url"),
        last_sync: get_meta(&conn, "last_sync").and_then(|v| v.parse().ok()),
    }
}

#[derive(Deserialize)]
struct AuthApiResponse {
    token: String,
    user_id: String,
}

#[tauri::command]
async fn auth(
    db: State<'_, Db>,
    server_url: String,
    email: String,
    password: String,
    register: bool,
) -> Result<(), String> {
    let url = format!(
        "{}/auth/{}",
        server_url.trim_end_matches('/'),
        if register { "register" } else { "login" }
    );
    let client = reqwest::Client::new();
    let resp = client
        .post(&url)
        .json(&serde_json::json!({ "email": email, "password": password }))
        .send()
        .await
        .map_err(|e| format!("network error: {e}"))?;
    if !resp.status().is_success() {
        return Err(match resp.status().as_u16() {
            401 => "email ou mot de passe incorrect".into(),
            409 => "cet email est déjà utilisé".into(),
            400 => "email invalide ou mot de passe trop court (8 caractères min)".into(),
            _ => format!("erreur serveur ({})", resp.status()),
        });
    }
    let body: AuthApiResponse = resp.json().await.map_err(|e| e.to_string())?;
    let conn = db.0.lock().unwrap();
    set_meta(&conn, "token", &body.token);
    set_meta(&conn, "user_id", &body.user_id);
    set_meta(&conn, "email", &email);
    set_meta(&conn, "server_url", server_url.trim_end_matches('/'));
    Ok(())
}

#[tauri::command]
fn purge_note(db: State<Db>, id: String) -> Result<(), String> {
    let conn = db.0.lock().unwrap();
    conn.execute("DELETE FROM notes WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM notes_fts WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    // tombstone: never re-pull this note, and propagate deletion to server on next sync
    conn.execute(
        "INSERT INTO purged_ids (id, purged_at, synced) VALUES (?1, ?2, 0)
         ON CONFLICT(id) DO NOTHING",
        params![id, now_ms()],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn logout(db: State<Db>) {
    let conn = db.0.lock().unwrap();
    for key in ["token", "user_id", "email"] {
        conn.execute("DELETE FROM meta WHERE key = ?1", params![key])
            .unwrap();
    }
}

#[derive(Serialize, Deserialize)]
struct NoteWire {
    id: String,
    notebook_id: Option<String>,
    title: String,
    content: String,
    tags: Vec<String>,
    #[serde(default = "default_status_wire")]
    status: String,
    created_at: String,
    updated_at: String,
    deleted: bool,
}

fn default_status_wire() -> String {
    "none".to_string()
}

#[derive(Serialize, Deserialize)]
struct NotebookWire {
    id: String,
    name: String,
    parent_id: Option<String>,
    updated_at: String,
    deleted: bool,
}

#[derive(Deserialize)]
struct PullResponseWire {
    notes: Vec<NoteWire>,
    notebooks: Vec<NotebookWire>,
    server_time: String,
}

#[derive(Serialize)]
struct SyncResult {
    pushed: usize,
    pulled: usize,
    server_time: String,
}

#[tauri::command]
async fn sync_now(db: State<'_, Db>) -> Result<SyncResult, String> {
    let (token, server_url, last_sync) = {
        let conn = db.0.lock().unwrap();
        (
            get_meta(&conn, "token").ok_or("non connecté")?,
            get_meta(&conn, "server_url").ok_or("pas de serveur configuré")?,
            get_meta(&conn, "last_sync").and_then(|v| v.parse::<i64>().ok()),
        )
    };
    let client = reqwest::Client::new();

    // ---- Flush pending purges (tombstones) ----
    {
        let pending: Vec<String> = {
            let conn = db.0.lock().unwrap();
            let mut stmt = conn
                .prepare("SELECT id FROM purged_ids WHERE synced = 0")
                .unwrap();
            stmt.query_map([], |r| r.get(0))
                .unwrap()
                .filter_map(|r| r.ok())
                .collect()
        };
        for pid in pending {
            let resp = client
                .delete(format!("{server_url}/sync/notes/{pid}"))
                .bearer_auth(&token)
                .send()
                .await;
            // mark done on success or if already gone (404); retry later otherwise
            let done = matches!(&resp, Ok(r) if r.status().is_success() || r.status().as_u16() == 404);
            if done {
                let conn = db.0.lock().unwrap();
                conn.execute(
                    "UPDATE purged_ids SET synced = 1 WHERE id = ?1",
                    params![pid],
                )
                .ok();
            }
        }
    }

    // ---- Push dirty rows ----
    let (dirty_notes, dirty_notebooks) = {
        let conn = db.0.lock().unwrap();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {NOTE_COLS} FROM notes WHERE dirty = 1"
            ))
            .unwrap();
        let notes: Vec<Note> = stmt
            .query_map([], row_to_note)
            .unwrap()
            .filter_map(|r| r.ok())
            .collect();
        let mut nb_stmt = conn
            .prepare("SELECT id, name, parent_id, updated_at, deleted FROM notebooks WHERE dirty = 1")
            .unwrap();
        let notebooks: Vec<Notebook> = nb_stmt
            .query_map([], |r| {
                Ok(Notebook {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    parent_id: r.get(2)?,
                    updated_at: r.get(3)?,
                    deleted: r.get::<_, i64>(4)? != 0,
                    note_count: 0,
                })
            })
            .unwrap()
            .filter_map(|r| r.ok())
            .collect();
        (notes, notebooks)
    };

    let pushed = dirty_notes.len() + dirty_notebooks.len();
    if pushed > 0 {
        let payload = serde_json::json!({
            "notes": dirty_notes.iter().map(|n| serde_json::json!({
                "id": n.id,
                "notebook_id": n.notebook_id,
                "title": n.title,
                "content": n.content,
                "tags": n.tags,
                "status": n.status,
                "created_at": ms_to_rfc3339(n.created_at),
                "updated_at": ms_to_rfc3339(n.updated_at),
                "deleted": n.deleted,
            })).collect::<Vec<_>>(),
            "notebooks": dirty_notebooks.iter().map(|nb| serde_json::json!({
                "id": nb.id,
                "name": nb.name,
                "parent_id": nb.parent_id,
                "updated_at": ms_to_rfc3339(nb.updated_at),
                "deleted": nb.deleted,
            })).collect::<Vec<_>>(),
        });
        let resp = client
            .post(format!("{server_url}/sync/push"))
            .bearer_auth(&token)
            .json(&payload)
            .send()
            .await
            .map_err(|e| format!("push failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("push rejected ({})", resp.status()));
        }
    }

    // ---- Pull changes since last sync ----
    let url = format!("{server_url}/sync/pull");
    let mut req = client.get(&url).bearer_auth(&token);
    if let Some(since) = last_sync {
        req = req.query(&[("since", ms_to_rfc3339(since))]);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("pull failed: {e}"))?;
    if !resp.status().is_success() {
        if resp.status().as_u16() == 401 {
            return Err("session expirée, reconnecte-toi".into());
        }
        return Err(format!("pull rejected ({})", resp.status()));
    }
    let pulled_data: PullResponseWire = resp.json().await.map_err(|e| e.to_string())?;
    let pulled = pulled_data.notes.len() + pulled_data.notebooks.len();

    // Apply with last-write-wins
    {
        let conn = db.0.lock().unwrap();
        for nb in &pulled_data.notebooks {
            let remote_ts = rfc3339_to_ms(&nb.updated_at);
            conn.execute(
                "INSERT INTO notebooks (id, name, parent_id, updated_at, deleted, dirty)
                 VALUES (?1, ?2, ?3, ?4, ?5, 0)
                 ON CONFLICT(id) DO UPDATE SET
                   name = excluded.name, parent_id = excluded.parent_id,
                   updated_at = excluded.updated_at, deleted = excluded.deleted, dirty = 0
                 WHERE notebooks.updated_at < excluded.updated_at AND notebooks.dirty = 0",
                params![nb.id, nb.name, nb.parent_id, remote_ts, nb.deleted as i64],
            )
            .map_err(|e| e.to_string())?;
        }
        for n in &pulled_data.notes {
            // never resurrect locally purged notes
            let was_purged: bool = conn
                .query_row("SELECT 1 FROM purged_ids WHERE id = ?1", params![n.id], |_| Ok(true))
                .unwrap_or(false);
            if was_purged {
                continue;
            }
            let created = rfc3339_to_ms(&n.created_at);
            let updated = rfc3339_to_ms(&n.updated_at);
            let tags_json = serde_json::to_string(&n.tags).unwrap();
            conn.execute(
                "INSERT INTO notes (id, notebook_id, title, content, tags, status, created_at, updated_at, deleted, dirty)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0)
                 ON CONFLICT(id) DO UPDATE SET
                   notebook_id = excluded.notebook_id, title = excluded.title,
                   content = excluded.content, tags = excluded.tags, status = excluded.status,
                   updated_at = excluded.updated_at, deleted = excluded.deleted, dirty = 0
                 WHERE notes.updated_at < excluded.updated_at AND notes.dirty = 0",
                params![n.id, n.notebook_id, n.title, n.content, tags_json, n.status, created, updated, n.deleted as i64],
            )
            .map_err(|e| e.to_string())?;
            // refresh FTS only if the row matches the pulled timestamp (i.e. remote won or is new)
            let local_updated: Option<i64> = conn
                .query_row("SELECT updated_at FROM notes WHERE id = ?1", params![n.id], |r| r.get(0))
                .ok();
            if local_updated == Some(updated) {
                conn.execute("DELETE FROM notes_fts WHERE id = ?1", params![n.id])
                    .ok();
                conn.execute(
                    "INSERT INTO notes_fts (id, title, content) VALUES (?1, ?2, ?3)",
                    params![n.id, n.title, n.content],
                )
                .ok();
            }
        }
        // Clear dirty flags only for rows actually pushed at the exact timestamp we pushed:
        // rows edited during the sync round-trip keep their dirty flag for the next sync.
        for n in &dirty_notes {
            conn.execute(
                "UPDATE notes SET dirty = 0 WHERE id = ?1 AND updated_at = ?2",
                params![n.id, n.updated_at],
            )
            .map_err(|e| e.to_string())?;
        }
        for nb in &dirty_notebooks {
            conn.execute(
                "UPDATE notebooks SET dirty = 0 WHERE id = ?1 AND updated_at = ?2",
                params![nb.id, nb.updated_at],
            )
            .map_err(|e| e.to_string())?;
        }

        let server_ms = rfc3339_to_ms(&pulled_data.server_time);
        set_meta(&conn, "last_sync", &server_ms.to_string());
    }

    Ok(SyncResult {
        pushed,
        pulled,
        server_time: pulled_data.server_time,
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            use tauri::Manager;
            let dir = app
                .path()
                .app_data_dir()
                .expect("no app data dir");
            std::fs::create_dir_all(&dir).ok();
            let conn = Connection::open(dir.join("inkdrop-clone.db")).expect("failed to open db");
            init_schema(&conn);
            app.manage(Db(Mutex::new(conn)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_notebooks,
            create_notebook,
            rename_notebook,
            delete_notebook,
            list_notes,
            create_note,
            update_note,
            move_note,
            set_note_deleted,
            purge_note,
            set_note_status,
            count_by_status,
            search_notes,
            count_all_notes,
            list_tags,
            get_sync_state,
            auth,
            logout,
            sync_now,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
