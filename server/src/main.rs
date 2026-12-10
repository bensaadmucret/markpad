use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use sqlx::postgres::PgPoolOptions;
use sqlx::{PgPool, Row};
use tower_http::cors::CorsLayer;
use uuid::Uuid;

#[derive(Clone)]
struct AppState {
    pool: PgPool,
    jwt_secret: String,
}

#[derive(Serialize, Deserialize)]
struct Claims {
    sub: String,
    exp: usize,
}

async fn purge_note(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum::extract::Path(note_id): axum::extract::Path<Uuid>,
) -> Result<StatusCode, StatusCode> {
    let user_id = auth_user(&headers, &state)?;
    sqlx::query("DELETE FROM notes WHERE id = $1 AND user_id = $2")
        .bind(note_id)
        .bind(user_id)
        .execute(&state.pool)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct AuthRequest {
    email: String,
    password: String,
}

#[derive(Serialize)]
struct AuthResponse {
    token: String,
    user_id: String,
}

#[derive(Serialize, Deserialize, Clone)]
struct NoteSync {
    id: Uuid,
    notebook_id: Option<Uuid>,
    title: String,
    content: String,
    tags: Vec<String>,
    #[serde(default = "default_status")]
    status: String,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    deleted: bool,
}

fn default_status() -> String {
    "none".to_string()
}

#[derive(Serialize, Deserialize, Clone)]
struct NotebookSync {
    id: Uuid,
    name: String,
    parent_id: Option<Uuid>,
    updated_at: DateTime<Utc>,
    deleted: bool,
}

#[derive(Deserialize)]
struct PushRequest {
    notes: Vec<NoteSync>,
    notebooks: Vec<NotebookSync>,
}

#[derive(Serialize)]
struct PullResponse {
    notes: Vec<NoteSync>,
    notebooks: Vec<NotebookSync>,
    server_time: DateTime<Utc>,
}

#[derive(Deserialize)]
struct PullQuery {
    since: Option<DateTime<Utc>>,
}

fn make_token(user_id: Uuid, secret: &str) -> Result<String, jsonwebtoken::errors::Error> {
    let claims = Claims {
        sub: user_id.to_string(),
        exp: (Utc::now() + chrono::Duration::days(30)).timestamp() as usize,
    };
    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )
}

fn auth_user(headers: &HeaderMap, state: &AppState) -> Result<Uuid, StatusCode> {
    let header = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .ok_or(StatusCode::UNAUTHORIZED)?;
    let token = header
        .strip_prefix("Bearer ")
        .ok_or(StatusCode::UNAUTHORIZED)?;
    let data = decode::<Claims>(
        token,
        &DecodingKey::from_secret(state.jwt_secret.as_bytes()),
        &Validation::default(),
    )
    .map_err(|_| StatusCode::UNAUTHORIZED)?;
    Uuid::parse_str(&data.claims.sub).map_err(|_| StatusCode::UNAUTHORIZED)
}

fn hash_password(password: &str) -> Result<String, StatusCode> {
    use argon2::{
        password_hash::{rand_core::OsRng, PasswordHasher, SaltString},
        Argon2,
    };
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

fn verify_password(password: &str, hash: &str) -> bool {
    use argon2::{
        password_hash::{PasswordHash, PasswordVerifier},
        Argon2,
    };
    let parsed = match PasswordHash::new(hash) {
        Ok(h) => h,
        Err(_) => return false,
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

async fn register(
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

async fn login(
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

async fn pull(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<PullQuery>,
) -> Result<Json<PullResponse>, StatusCode> {
    let user_id = auth_user(&headers, &state)?;
    let since = q
        .since
        .unwrap_or(DateTime::<Utc>::from_timestamp(0, 0).unwrap());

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

async fn push(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<PushRequest>,
) -> Result<StatusCode, StatusCode> {
    let user_id = auth_user(&headers, &state)?;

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
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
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
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    }

    Ok(StatusCode::OK)
}

async fn health() -> impl IntoResponse {
    "ok"
}

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt::init();

    let database_url = std::env::var("DATABASE_URL").expect("DATABASE_URL must be set");
    let jwt_secret = std::env::var("JWT_SECRET").unwrap_or_else(|_| "dev-secret-change-me".into());
    let port = std::env::var("PORT").unwrap_or_else(|_| "4000".into());

    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&database_url)
        .await
        .expect("failed to connect to database");

    // Run migrations
    let migration = include_str!("../migrations/0001_init.sql");
    for statement in migration.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        sqlx::query(statement)
            .execute(&pool)
            .await
            .expect("migration failed");
    }

    let state = AppState { pool, jwt_secret };

    let app = Router::new()
        .route("/health", get(health))
        .route("/auth/register", post(register))
        .route("/auth/login", post(login))
        .route("/sync/pull", get(pull))
        .route("/sync/push", post(push))
        .route("/sync/notes/{id}", axum::routing::delete(purge_note))
        .layer(CorsLayer::permissive())
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{port}"))
        .await
        .unwrap();
    tracing::info!("sync server listening on port {port}");
    axum::serve(listener, app).await.unwrap();
}
