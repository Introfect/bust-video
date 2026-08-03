mod auth;
mod config;
mod db;
mod error;
mod jobs;
mod projects;
mod routes;
mod storage;
mod uploads;

use std::net::SocketAddr;

use axum::http::{header, HeaderValue, Method};
use config::Config;
use routes::{router, AppState};
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::trace::TraceLayer;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "api=debug,tower_http=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    dotenvy::dotenv().ok();

    if !common::workspace_ok() {
        tracing::error!("workspace sanity check failed");
        std::process::exit(1);
    }

    let config = match Config::from_env() {
        Ok(config) => config,
        Err(err) => {
            tracing::error!("{err}");
            std::process::exit(1);
        }
    };

    let pool = match db::connect(&config.database_url).await {
        Ok(pool) => pool,
        Err(err) => {
            tracing::error!("database connection failed: {err}");
            std::process::exit(1);
        }
    };

    if let Err(err) = db::migrate(&pool).await {
        tracing::error!("database migration failed: {err}");
        std::process::exit(1);
    }

    let storage = match storage::Storage::from_config(&config).await {
        Ok(storage) => storage,
        Err(err) => {
            tracing::error!("storage client init failed: {err}");
            std::process::exit(1);
        }
    };

    if let Err(err) = storage.ensure_bucket().await {
        tracing::error!("bucket ensure failed: {err}");
        std::process::exit(1);
    }

    tracing::info!("storage bucket '{}' ready", storage.bucket);

    let state = AppState {
        pool,
        config: config.clone(),
        storage,
    };

    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::list([
            HeaderValue::from_static("http://localhost:5173"),
            HeaderValue::from_static("http://127.0.0.1:5173"),
        ]))
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([
            header::AUTHORIZATION,
            header::CONTENT_TYPE,
            header::CONTENT_LENGTH,
        ]);

    let app = router(state)
        .layer(TraceLayer::new_for_http())
        .layer(cors);

    let addr: SocketAddr = config
        .api_bind
        .parse()
        .expect("API_BIND must be a valid socket address");

    tracing::info!("listening on {addr}");

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("failed to bind listener");

    if let Err(err) = axum::serve(listener, app).await {
        tracing::error!("server error: {err}");
        std::process::exit(1);
    }
}
