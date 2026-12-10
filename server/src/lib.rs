pub mod auth;
pub mod handlers;

use axum::{
    routing::{delete, get, post},
    Router,
};
use sqlx::PgPool;
use tower_http::cors::CorsLayer;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub jwt_secret: String,
}

pub fn build_app(state: AppState) -> Router {
    Router::new()
        .route("/health", get(handlers::health))
        .route("/auth/register", post(handlers::register))
        .route("/auth/login", post(handlers::login))
        .route("/sync/pull", get(handlers::pull))
        .route("/sync/push", post(handlers::push))
        .route("/sync/notes/{id}", delete(handlers::purge_note))
        .layer(CorsLayer::permissive())
        .with_state(state)
}

/// Apply migrations — statements are split on ';' so keep them simple
/// (no procedural SQL). Idempotent by design (IF NOT EXISTS / ADD COLUMN guarded).
pub async fn run_migrations(pool: &PgPool) -> Result<(), sqlx::Error> {
    let migration = include_str!("../migrations/0001_init.sql");
    for statement in migration.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        sqlx::query(statement).execute(pool).await?;
    }
    Ok(())
}
