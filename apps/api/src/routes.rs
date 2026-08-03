use axum::{
    extract::State,
    routing::{get, post},
    Json, Router,
};
use serde::Serialize;
use sqlx::PgPool;

use crate::auth::handlers;
use crate::config::Config;
use crate::projects::handlers as project_handlers;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Config,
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
        .with_state(state)
}

async fn health(State(_state): State<AppState>) -> Json<HealthResponse> {
    Json(HealthResponse { status: "ok" })
}
