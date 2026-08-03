use axum::{
    extract::State,
    routing::{get, post, put},
    Json, Router,
};
use serde::Serialize;
use sqlx::PgPool;

use crate::auth::handlers;
use crate::config::Config;
use crate::jobs::handlers as job_handlers;
use crate::projects::handlers as project_handlers;
use crate::storage::Storage;
use crate::uploads::handlers as upload_handlers;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Config,
    pub storage: Storage,
}

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/auth/register", post(handlers::register))
        .route("/auth/login", post(handlers::login))
        .route("/projects", post(project_handlers::create).get(project_handlers::list))
        .route(
            "/projects/{id}",
            get(project_handlers::get)
                .put(project_handlers::update)
                .delete(project_handlers::delete),
        )
        .route(
            "/projects/{id}/uploads",
            post(upload_handlers::create_upload),
        )
        .route(
            "/projects/{id}/media",
            get(upload_handlers::list_media),
        )
        .route(
            "/projects/{project_id}/media/{media_id}/thumbnail",
            get(upload_handlers::get_thumbnail),
        )
        .route(
            "/uploads/{upload_id}/chunks/{index}",
            put(upload_handlers::put_chunk),
        )
        .route(
            "/uploads/{upload_id}/complete",
            post(upload_handlers::complete_upload),
        )
        .route("/jobs/{id}", get(job_handlers::get_job))
        .with_state(state)
}

async fn health(State(_state): State<AppState>) -> Json<HealthResponse> {
    Json(HealthResponse { status: "ok" })
}
