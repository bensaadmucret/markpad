//! Integration tests against a real Postgres (docker, port 5433, db inkdrop_test).
//! Isolation strategy: every test registers its own random user — all data is
//! user-scoped, so tests can run in parallel without interfering.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use chrono::{DateTime, Utc};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use sqlx::postgres::PgPoolOptions;
use tokio::sync::OnceCell;
use tower::ServiceExt;
use uuid::Uuid;

use inkdrop_sync_server::{build_app, run_migrations, AppState};

use std::sync::OnceLock;
use tokio::runtime::Runtime;

/// One shared multi-threaded runtime for the whole suite.
/// Each #[tokio::test] would create its OWN runtime that shuts down when the
/// test ends — the shared sqlx pool created inside it would then die with
/// "tokio context is being shutdown" for every subsequent test.
static RT: OnceLock<Runtime> = OnceLock::new();
fn rt() -> &'static Runtime {
    RT.get_or_init(|| Runtime::new().unwrap())
}

const TEST_DATABASE_URL: &str = "postgres://postgres:testpass@localhost:5433/inkdrop_test";
const JWT_SECRET: &str = "test-secret";

static APP: OnceCell<axum::Router> = OnceCell::const_new();

async fn app() -> axum::Router {
    APP.get_or_init(|| async {
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .connect(TEST_DATABASE_URL)
            .await
            .expect("connect test db — docker postgres on :5433 required");
        run_migrations(&pool).await.expect("migrations");
        build_app(AppState {
            pool,
            jwt_secret: JWT_SECRET.into(),
        })
    })
    .await
    .clone()
}

async fn json_body(resp: axum::response::Response) -> Value {
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap_or(Value::Null)
}

async fn post(uri: &str, body: Value, token: Option<&str>) -> (StatusCode, axum::response::Response) {
    let mut builder = Request::post(uri).header("content-type", "application/json");
    if let Some(t) = token {
        builder = builder.header("authorization", format!("Bearer {t}"));
    }
    let req = builder.body(Body::from(body.to_string())).unwrap();
    let resp = app().await.oneshot(req).await.unwrap();
    (resp.status(), resp)
}

async fn get(uri: &str, token: Option<&str>) -> (StatusCode, axum::response::Response) {
    let mut builder = Request::get(uri);
    if let Some(t) = token {
        builder = builder.header("authorization", format!("Bearer {t}"));
    }
    let req = builder.body(Body::empty()).unwrap();
    let resp = app().await.oneshot(req).await.unwrap();
    (resp.status(), resp)
}

async fn delete(uri: &str, token: &str) -> StatusCode {
    let req = Request::delete(uri)
        .header("authorization", format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap();
    app().await.oneshot(req).await.unwrap().status()
}

/// Register a fresh random user, return its JWT.
async fn fresh_user() -> String {
    let email = format!("test-{}@example.com", Uuid::new_v4());
    let (status, resp) = post(
        "/auth/register",
        json!({ "email": email, "password": "motdepasse123" }),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    json_body(resp).await["token"].as_str().unwrap().to_string()
}

fn note_wire(id: Uuid, updated_at: DateTime<Utc>) -> Value {
    json!({
        "id": id,
        "notebook_id": null,
        "title": "Note test",
        "content": "# contenu",
        "tags": ["tag1"],
        "status": "active",
        "created_at": updated_at,
        "updated_at": updated_at,
        "deleted": false,
    })
}

// ---------------- tests ----------------

#[test]
fn health() { rt().block_on(health_async()) }

async fn health_async() {
    let (status, _) = get("/health", None).await;
    assert_eq!(status, StatusCode::OK);
}

#[test]
fn register_validation() { rt().block_on(register_validation_async()) }

async fn register_validation_async() {
    let (s1, _) = post("/auth/register", json!({"email": "abc", "password": "motdepasse123"}), None).await;
    assert_eq!(s1, StatusCode::BAD_REQUEST);
    let (s2, _) = post("/auth/register", json!({"email": "a@b.co", "password": "court"}), None).await;
    assert_eq!(s2, StatusCode::BAD_REQUEST);
}

#[test]
fn register_duplicate_conflict() { rt().block_on(register_duplicate_conflict_async()) }

async fn register_duplicate_conflict_async() {
    let email = format!("dup-{}@example.com", Uuid::new_v4());
    let (s1, _) = post("/auth/register", json!({"email": email, "password": "motdepasse123"}), None).await;
    assert_eq!(s1, StatusCode::OK);
    let (s2, _) = post("/auth/register", json!({"email": email, "password": "motdepasse123"}), None).await;
    assert_eq!(s2, StatusCode::CONFLICT);
}

#[test]
fn login_flow() { rt().block_on(login_flow_async()) }

async fn login_flow_async() {
    let email = format!("login-{}@example.com", Uuid::new_v4());
    post("/auth/register", json!({"email": email, "password": "motdepasse123"}), None).await;

    let (s_bad, _) = post("/auth/login", json!({"email": email, "password": "mauvais-mot-de-passe"}), None).await;
    assert_eq!(s_bad, StatusCode::UNAUTHORIZED);

    let (s_ok, resp) = post("/auth/login", json!({"email": email, "password": "motdepasse123"}), None).await;
    assert_eq!(s_ok, StatusCode::OK);
    assert!(json_body(resp).await["token"].as_str().unwrap().len() > 20);

    let (s_none, _) = post("/auth/login", json!({"email": "inconnu@example.com", "password": "motdepasse123"}), None).await;
    assert_eq!(s_none, StatusCode::UNAUTHORIZED);
}

#[test]
fn sync_requires_auth() { rt().block_on(sync_requires_auth_async()) }

async fn sync_requires_auth_async() {
    let (s1, _) = get("/sync/pull", None).await;
    assert_eq!(s1, StatusCode::UNAUTHORIZED);
    let (s2, _) = post("/sync/push", json!({"notes": [], "notebooks": []}), None).await;
    assert_eq!(s2, StatusCode::UNAUTHORIZED);
    let (s3, _) = get("/sync/pull", Some("token-invalide")).await;
    assert_eq!(s3, StatusCode::UNAUTHORIZED);
}

#[test]
fn push_pull_roundtrip() { rt().block_on(push_pull_roundtrip_async()) }

async fn push_pull_roundtrip_async() {
    let token = fresh_user().await;
    let note_id = Uuid::new_v4();
    let nb_id = Uuid::new_v4();
    let now = Utc::now();

    let (s, _) = post(
        "/sync/push",
        json!({
            "notes": [note_wire(note_id, now)],
            "notebooks": [{
                "id": nb_id, "name": "Voyages", "parent_id": null,
                "updated_at": now, "deleted": false
            }]
        }),
        Some(&token),
    )
    .await;
    assert_eq!(s, StatusCode::OK);

    let (s, resp) = get("/sync/pull", Some(&token)).await;
    assert_eq!(s, StatusCode::OK);
    let body = json_body(resp).await;
    let notes = body["notes"].as_array().unwrap();
    let notebooks = body["notebooks"].as_array().unwrap();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0]["id"], note_id.to_string());
    assert_eq!(notes[0]["title"], "Note test");
    assert_eq!(notes[0]["status"], "active");
    assert_eq!(notes[0]["tags"], json!(["tag1"]));
    assert_eq!(notebooks.len(), 1);
    assert_eq!(notebooks[0]["name"], "Voyages");
    assert!(body["server_time"].is_string());
}

#[test]
fn pull_delta_since() { rt().block_on(pull_delta_since_async()) }

async fn pull_delta_since_async() {
    let token = fresh_user().await;
    let t1 = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
    let t2 = DateTime::from_timestamp(1_800_000_000, 0).unwrap();

    post(
        "/sync/push",
        json!({ "notes": [note_wire(Uuid::new_v4(), t1), note_wire(Uuid::new_v4(), t2)], "notebooks": [] }),
        Some(&token),
    )
    .await;

    let since_ms = 1_750_000_000i64 * 1000;
    let (s, resp) = get(&format!("/sync/pull?since={since_ms}"), Some(&token)).await;
    assert_eq!(s, StatusCode::OK);
    let notes = json_body(resp).await["notes"].as_array().unwrap().clone();
    assert_eq!(notes.len(), 1);
    let returned: DateTime<Utc> = serde_json::from_value(notes[0]["updated_at"].clone()).unwrap();
    assert_eq!(returned, t2);
}

#[test]
fn last_write_wins() { rt().block_on(last_write_wins_async()) }

async fn last_write_wins_async() {
    let token = fresh_user().await;
    let id = Uuid::new_v4();
    let newer = Utc::now();
    let older = newer - chrono::Duration::hours(1);

    let mut v_new = note_wire(id, newer);
    v_new["title"] = json!("version récente");
    post("/sync/push", json!({"notes": [v_new], "notebooks": []}), Some(&token)).await;

    let mut v_old = note_wire(id, older);
    v_old["title"] = json!("version ancienne");
    post("/sync/push", json!({"notes": [v_old], "notebooks": []}), Some(&token)).await;

    let (_, resp) = get("/sync/pull", Some(&token)).await;
    let notes = json_body(resp).await["notes"].as_array().unwrap().clone();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0]["title"], "version récente");
}

#[test]
fn purge_deletes_permanently() { rt().block_on(purge_deletes_permanently_async()) }

async fn purge_deletes_permanently_async() {
    let token = fresh_user().await;
    let id = Uuid::new_v4();
    post("/sync/push", json!({"notes": [note_wire(id, Utc::now())], "notebooks": []}), Some(&token)).await;

    let s = delete(&format!("/sync/notes/{id}"), &token).await;
    assert_eq!(s, StatusCode::NO_CONTENT);

    let (_, resp) = get("/sync/pull", Some(&token)).await;
    let notes = json_body(resp).await["notes"].as_array().unwrap().clone();
    assert_eq!(notes.len(), 0, "la note purgée ne doit plus exister");

    let s2 = delete(&format!("/sync/notes/{id}"), &token).await;
    assert!(s2 == StatusCode::NO_CONTENT || s2 == StatusCode::NOT_FOUND);
}

#[test]
fn users_are_isolated() { rt().block_on(users_are_isolated_async()) }

async fn users_are_isolated_async() {
    let token_a = fresh_user().await;
    let token_b = fresh_user().await;
    post("/sync/push", json!({"notes": [note_wire(Uuid::new_v4(), Utc::now())], "notebooks": []}), Some(&token_a)).await;

    let (_, resp) = get("/sync/pull", Some(&token_b)).await;
    let notes = json_body(resp).await["notes"].as_array().unwrap().clone();
    assert_eq!(notes.len(), 0);

    let (_, resp_a) = get("/sync/pull", Some(&token_a)).await;
    let body_a = json_body(resp_a).await;
    let id_a = body_a["notes"][0]["id"].as_str().unwrap().to_string();
    delete(&format!("/sync/notes/{id_a}"), &token_b).await;
    let (_, resp_a2) = get("/sync/pull", Some(&token_a)).await;
    let notes_a = json_body(resp_a2).await["notes"].as_array().unwrap().clone();
    assert_eq!(notes_a.len(), 1, "la note de A doit être intacte");
}
