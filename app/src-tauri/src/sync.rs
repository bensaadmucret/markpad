use rusqlite::params;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::db::{
    get_meta, ms_to_rfc3339, rfc3339_to_ms, row_to_note, set_meta, Db, Note, Notebook, NOTE_COLS,
};

#[derive(Serialize)]
pub struct SyncState {
    pub logged_in: bool,
    pub email: Option<String>,
    pub server_url: Option<String>,
    pub last_sync: Option<i64>,
}

#[tauri::command]
pub fn get_sync_state(db: State<Db>) -> SyncState {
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
    #[allow(dead_code)]
    user_id: String,
}

#[tauri::command]
pub async fn auth(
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
pub fn logout(db: State<Db>) {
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
pub struct SyncResult {
    pub pushed: usize,
    pub pulled: usize,
    pub server_time: String,
}

#[tauri::command]
pub async fn sync_now(db: State<'_, Db>) -> Result<SyncResult, String> {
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
    // `since` is epoch milliseconds — integers are URL-encoding-proof (see server)
    let url = format!("{server_url}/sync/pull");
    let mut req = client.get(&url).bearer_auth(&token);
    if let Some(since) = last_sync {
        req = req.query(&[("since", since.to_string())]);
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
