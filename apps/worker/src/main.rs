mod config;
mod probe;
mod storage;

use std::process::Command;
use std::time::Duration;

use sqlx::PgPool;
use tracing::{error, info, warn};
use uuid::Uuid;

use crate::config::Config;
use crate::probe::{process_probe_job, truncate_error};
use crate::storage::Storage;

#[derive(sqlx::FromRow)]
struct ClaimedJob {
    id: Uuid,
    kind: String,
}

async fn claim_next_job(pool: &PgPool) -> Result<Option<ClaimedJob>, sqlx::Error> {
    let mut tx = pool.begin().await?;

    let row = sqlx::query_as::<_, ClaimedJob>(
        r#"
        SELECT id, kind
        FROM jobs
        WHERE status = 'queued'
        ORDER BY created_at
        FOR UPDATE SKIP LOCKED
        LIMIT 1
        "#,
    )
    .fetch_optional(&mut *tx)
    .await?;

    let Some(job) = row else {
        tx.commit().await?;
        return Ok(None);
    };

    sqlx::query(
        r#"
        UPDATE jobs
        SET status = 'running', attempts = attempts + 1, updated_at = now()
        WHERE id = $1
        "#,
    )
    .bind(job.id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(Some(job))
}

async fn mark_job_failed(pool: &PgPool, job_id: Uuid, error: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        UPDATE jobs
        SET status = 'failed', error_snippet = $2, updated_at = now()
        WHERE id = $1
        "#,
    )
    .bind(job_id)
    .bind(truncate_error(error))
    .execute(pool)
    .await?;
    Ok(())
}

fn ffmpeg_available(config: &Config) -> bool {
    Command::new(&config.ffprobe_bin)
        .arg("-version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
        && Command::new(&config.ffmpeg_bin)
            .arg("-version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into()),
        )
        .init();

    dotenvy::dotenv().ok();

    let config = match Config::from_env() {
        Ok(c) => c,
        Err(e) => {
            error!("{e}");
            std::process::exit(1);
        }
    };

    if !ffmpeg_available(&config) {
        error!(
            "ffprobe/ffmpeg not found (FFPROBE_BIN={}, FFMPEG_BIN={}). Install ffmpeg or set env vars.",
            config.ffprobe_bin, config.ffmpeg_bin
        );
        std::process::exit(2);
    }

    let pool = PgPool::connect(&config.database_url)
        .await
        .expect("database connection");
    let storage = Storage::from_config(&config)
        .await
        .expect("storage client");

    info!("worker started");

    loop {
        match claim_next_job(&pool).await {
            Ok(Some(job)) => {
                info!(job_id = %job.id, kind = %job.kind, "claimed job");
                if job.kind != "probe" {
                    warn!(job_id = %job.id, "unknown job kind, marking failed");
                    let _ = mark_job_failed(&pool, job.id, "unknown job kind").await;
                    continue;
                }

                if let Err(e) = process_probe_job(&pool, &storage, &config, job.id).await {
                    error!(job_id = %job.id, error = %e, "probe job failed");
                    let _ = mark_job_failed(&pool, job.id, &e.to_string()).await;
                } else {
                    info!(job_id = %job.id, "probe job succeeded");
                }
            }
            Ok(None) => {}
            Err(e) => error!(error = %e, "failed to claim job"),
        }

        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}
