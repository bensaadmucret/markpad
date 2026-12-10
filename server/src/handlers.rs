use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::auth::{auth_user, hash_password, make_token, verify_password};
use crate::AppState;

// ---- wire types ----

#[derive(Deserialize)]
pub struct AuthRequest {
    pub email: String,
    pub password: String,
}

#[derive(Serialize)]
pub struct AuthResponse {
    pub token: String,
    pub user_id: String,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct NoteSync {
    pub id: Uuid,
    pub notebook_id: Option<Uuid>,
    pub title: String,
    pub content: String,
    pub tags: Vec<String>,
    #[serde(default = "default_status")]
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted: bool,
}

fn default_status() -> String {
    "none".to_string()
}

#[derive(Serialize, Deserialize, Clone)]
pub struct NotebookSync {
    pub id: Uuid,
    pub name: String,
    pub parent_id: Option<Uuid>,
    pub updated_at: DateTime<Utc>,
    pub deleted: bool,
}

#[derive(Deserialize)]
pub struct PushRequest {
    pub notes: Vec<NoteSync>,
    pub notebooks: Vec<NotebookSync>,
}

#[derive(Serialize)]
pub struct PullResponse {
    pub notes: Vec<NoteSync>,
    pub notebooks: Vec<NotebookSync>,
    pub server_time: DateTime<Utc>,
}

#[derive(Deserialize)]
pub struct PullQuery {
    /// epoch milliseconds — integers are URL-encoding-proof, unlike RFC 3339
    /// (a "+" offset decodes as a space in query strings)
    pub since: Option<i64>,
}


/// Log the real error server-side before collapsing to a 500 — without this,
/// failures are invisible in production logs.
fn internal_err(context: &str) -> impl Fn(sqlx::Error) -> StatusCode + '_ {
    move |e| {
        eprintln!("PUSH ERROR {context}: {e}");
        StatusCode::INTERNAL_SERVER_ERROR
    }
}

// ---- health ----

pub async fn health() -> &'static str {
    "ok"
}

// ---- auth ----

pub async fn register(
    State(state): State<AppState>,
    Json(body): Json<AuthRequest>,
) -> Result<Json<AuthResponse>, StatusCode> {
    if body.email.len() < 3 || !body.email.contains('@') || body.password.len() < 8 {
        return Err(StatusCode::BAD_REQUEST);
    }
    let id = Uuid::new_v4();
    let hash = hash_password(&body.password)?;
    sqlx::query("INSERT INTO users (id, email, password_hash) VALUES ($1, $2, $3)")
        .bind(id)
        .bind(&body.email)
        .bind(&hash)
        .execute(&state.pool)
        .await
        .map_err(|_| StatusCode::CONFLICT)?;
    let token = make_token(id, &state.jwt_secret).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(AuthResponse {
        token,
        user_id: id.to_string(),
    }))
}

pub async fn login(
    State(state): State<AppState>,
    Json(body): Json<AuthRequest>,
) -> Result<Json<AuthResponse>, StatusCode> {
    let row = sqlx::query("SELECT id, password_hash FROM users WHERE email = $1")
        .bind(&body.email)
        .fetch_optional(&state.pool)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::UNAUTHORIZED)?;
    let id: Uuid = row.get("id");
    let hash: String = row.get("password_hash");
    if !verify_password(&body.password, &hash) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let token = make_token(id, &state.jwt_secret).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(AuthResponse {
        token,
        user_id: id.to_string(),
    }))
}

// ---- sync ----

pub async fn pull(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<PullQuery>,
) -> Result<Json<PullResponse>, StatusCode> {
    let user_id = auth_user(&headers, &state.jwt_secret)?;
    let since = q
        .since
        .and_then(DateTime::<Utc>::from_timestamp_millis)
        .unwrap_or_else(|| DateTime::<Utc>::from_timestamp(0, 0).unwrap());

    let note_rows = sqlx::query(
        "SELECT id, notebook_id, title, content, tags, status, created_at, updated_at, deleted
         FROM notes WHERE user_id = $1 AND updated_at > $2",
    )
    .bind(user_id)
    .bind(since)
    .fetch_all(&state.pool)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let notes = note_rows
        .into_iter()
        .map(|r| NoteSync {
            id: r.get("id"),
            notebook_id: r.get("notebook_id"),
            title: r.get("title"),
            content: r.get("content"),
            tags: serde_json::from_value(r.get("tags")).unwrap_or_default(),
            status: r.get("status"),
            created_at: r.get("created_at"),
            updated_at: r.get("updated_at"),
            deleted: r.get("deleted"),
        })
        .collect();

    let nb_rows = sqlx::query(
        "SELECT id, name, parent_id, updated_at, deleted
         FROM notebooks WHERE user_id = $1 AND updated_at > $2",
    )
    .bind(user_id)
    .bind(since)
    .fetch_all(&state.pool)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let notebooks = nb_rows
        .into_iter()
        .map(|r| NotebookSync {
            id: r.get("id"),
            name: r.get("name"),
            parent_id: r.get("parent_id"),
            updated_at: r.get("updated_at"),
            deleted: r.get("deleted"),
        })
        .collect();

    Ok(Json(PullResponse {
        notes,
        notebooks,
        server_time: Utc::now(),
    }))
}

pub async fn push(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<PushRequest>,
) -> Result<StatusCode, StatusCode> {
    let user_id = auth_user(&headers, &state.jwt_secret)?;

    for nb in &body.notebooks {
        // Last-write-wins: only overwrite if incoming is newer
        sqlx::query(
            "INSERT INTO notebooks (id, user_id, name, parent_id, updated_at, deleted)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (id) DO UPDATE SET
               name = EXCLUDED.name,
               parent_id = EXCLUDED.parent_id,
               updated_at = EXCLUDED.updated_at,
               deleted = EXCLUDED.deleted
             WHERE notebooks.user_id = $2 AND notebooks.updated_at < EXCLUDED.updated_at",
        )
        .bind(nb.id)
        .bind(user_id)
        .bind(&nb.name)
        .bind(nb.parent_id)
        .bind(nb.updated_at)
        .bind(nb.deleted)
        .execute(&state.pool)
        .await
        .map_err(internal_err("push notebook"))?;
    }

    for note in &body.notes {
        sqlx::query(
            "INSERT INTO notes (id, user_id, notebook_id, title, content, tags, status, created_at, updated_at, deleted)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
             ON CONFLICT (id) DO UPDATE SET
               notebook_id = EXCLUDED.notebook_id,
               title = EXCLUDED.title,
               content = EXCLUDED.content,
               tags = EXCLUDED.tags,
               status = EXCLUDED.status,
               updated_at = EXCLUDED.updated_at,
               deleted = EXCLUDED.deleted
             WHERE notes.user_id = $2 AND notes.updated_at < EXCLUDED.updated_at",
        )
        .bind(note.id)
        .bind(user_id)
        .bind(note.notebook_id)
        .bind(&note.title)
        .bind(&note.content)
        .bind(serde_json::to_value(&note.tags).unwrap_or_default())
        .bind(&note.status)
        .bind(note.created_at)
        .bind(note.updated_at)
        .bind(note.deleted)
        .execute(&state.pool)
        .await
        .map_err(internal_err("push note"))?;
    }

    Ok(StatusCode::OK)
}

pub async fn purge_note(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(note_id): Path<Uuid>,
) -> Result<StatusCode, StatusCode> {
    let user_id = auth_user(&headers, &state.jwt_secret)?;
    sqlx::query("DELETE FROM notes WHERE id = $1 AND user_id = $2")
        .bind(note_id)
        .bind(user_id)
        .execute(&state.pool)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(StatusCode::NO_CONTENT)
}
