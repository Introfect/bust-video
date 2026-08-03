use std::process::Command;

use project_model::{MediaAsset, MediaKind, Project};
use serde::Deserialize;
use sqlx::types::Json as SqlxJson;
use sqlx::PgPool;
use uuid::Uuid;

use crate::config::{media_thumbnail_key, Config};
use crate::storage::Storage;

#[derive(Debug, Clone, PartialEq)]
pub struct ProbeMeta {
    pub duration_secs: f64,
    pub width: Option<i32>,
    pub height: Option<i32>,
}

#[derive(Debug, thiserror::Error)]
pub enum ProbeError {
    #[error("ffprobe failed: {0}")]
    Ffprobe(String),
    #[error("ffmpeg failed: {0}")]
    Ffmpeg(String),
    #[error("parse ffprobe json: {0}")]
    Parse(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("storage error: {0}")]
    Storage(#[from] crate::storage::StorageError),
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
}

pub type Result<T> = std::result::Result<T, ProbeError>;

#[derive(Deserialize)]
struct FfprobeOutput {
    format: Option<FfprobeFormat>,
    streams: Option<Vec<FfprobeStream>>,
}

#[derive(Deserialize)]
struct FfprobeFormat {
    duration: Option<String>,
}

#[derive(Deserialize)]
struct FfprobeStream {
    codec_type: Option<String>,
    width: Option<i32>,
    height: Option<i32>,
}

pub fn parse_ffprobe_json(json: &str) -> Result<ProbeMeta> {
    let output: FfprobeOutput =
        serde_json::from_str(json).map_err(|e| ProbeError::Parse(e.to_string()))?;

    let duration_secs = output
        .format
        .as_ref()
        .and_then(|f| f.duration.as_deref())
        .ok_or_else(|| ProbeError::Parse("missing format.duration".into()))?
        .parse::<f64>()
        .map_err(|e| ProbeError::Parse(format!("invalid duration: {e}")))?;

    let video = output
        .streams
        .as_ref()
        .and_then(|streams| {
            streams
                .iter()
                .find(|s| s.codec_type.as_deref() == Some("video"))
        });

    Ok(ProbeMeta {
        duration_secs,
        width: video.and_then(|s| s.width),
        height: video.and_then(|s| s.height),
    })
}

pub fn run_ffprobe(config: &Config, input_path: &str) -> Result<ProbeMeta> {
    let output = Command::new(&config.ffprobe_bin)
        .args([
            "-v",
            "quiet",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
            input_path,
        ])
        .output()?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(ProbeError::Ffprobe(stderr.trim().to_string()));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_ffprobe_json(&stdout)
}

pub fn run_ffmpeg_thumbnail(config: &Config, input_path: &str, output_path: &str) -> Result<()> {
    let output = Command::new(&config.ffmpeg_bin)
        .args([
            "-y",
            "-ss",
            "00:00:00",
            "-i",
            input_path,
            "-frames:v",
            "1",
            "-q:v",
            "3",
            output_path,
        ])
        .output()?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(ProbeError::Ffmpeg(stderr.trim().to_string()));
    }

    Ok(())
}

#[derive(sqlx::FromRow)]
struct JobContext {
    media_id: Uuid,
    project_id: Uuid,
    storage_key: String,
    content_type: Option<String>,
}

pub async fn process_probe_job(
    pool: &PgPool,
    storage: &Storage,
    config: &Config,
    job_id: Uuid,
) -> Result<()> {
    let ctx = sqlx::query_as::<_, JobContext>(
        r#"
        SELECT m.id AS media_id, m.project_id, m.storage_key, m.content_type
        FROM jobs j
        JOIN media_objects m ON m.id = j.media_id
        WHERE j.id = $1
        "#,
    )
    .bind(job_id)
    .fetch_one(pool)
    .await?;

    let temp_dir = tempfile::tempdir().map_err(ProbeError::Io)?;
    let input_path = temp_dir.path().join("input");
    let thumb_path = temp_dir.path().join("thumb.jpg");

    let bytes = storage.get_object(&ctx.storage_key).await?;
    std::fs::write(&input_path, &bytes)?;

    let meta = run_ffprobe(config, input_path.to_str().unwrap())?;
    run_ffmpeg_thumbnail(config, input_path.to_str().unwrap(), thumb_path.to_str().unwrap())?;

    let thumb_bytes = std::fs::read(&thumb_path)?;
    let thumb_key = media_thumbnail_key(&ctx.project_id.to_string(), &ctx.media_id.to_string());

    storage
        .put_object(&thumb_key, bytes::Bytes::from(thumb_bytes), "image/jpeg")
        .await?;

    let mut tx = pool.begin().await?;

    sqlx::query(
        r#"
        UPDATE media_objects
        SET duration_secs = $2, width = $3, height = $4, thumbnail_key = $5, status = 'ready'
        WHERE id = $1
        "#,
    )
    .bind(ctx.media_id)
    .bind(meta.duration_secs)
    .bind(meta.width)
    .bind(meta.height)
    .bind(&thumb_key)
    .execute(&mut *tx)
    .await?;

    append_media_asset(&mut tx, ctx.project_id, &ctx, &meta).await?;

    sqlx::query(
        r#"
        UPDATE jobs
        SET status = 'succeeded', error_snippet = NULL, updated_at = now()
        WHERE id = $1
        "#,
    )
    .bind(job_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

async fn append_media_asset(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    project_id: Uuid,
    ctx: &JobContext,
    meta: &ProbeMeta,
) -> Result<()> {
    let row = sqlx::query_scalar::<_, SqlxJson<Project>>(
        "SELECT document FROM projects WHERE id = $1 FOR UPDATE",
    )
    .bind(project_id)
    .fetch_one(&mut **tx)
    .await?;

    let mut document = row.0;
    let kind = match ctx.content_type.as_deref() {
        Some(ct) if ct.starts_with("audio/") => MediaKind::Audio,
        _ => MediaKind::Video,
    };

    let asset = MediaAsset {
        id: ctx.media_id.to_string(),
        kind,
        storage_key: ctx.storage_key.clone(),
        duration_secs: Some(meta.duration_secs),
        proxies: Vec::new(),
    };

    if !document.media.iter().any(|m| m.id == asset.id) {
        document.media.push(asset);
    }

    sqlx::query(
        r#"
        UPDATE projects
        SET document = $2, updated_at = now()
        WHERE id = $1
        "#,
    )
    .bind(project_id)
    .bind(SqlxJson(document))
    .execute(&mut **tx)
    .await?;

    Ok(())
}

pub async fn mark_job_failed(
    pool: &PgPool,
    job_id: Uuid,
    error: &str,
) -> std::result::Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;

    sqlx::query(
        r#"
        UPDATE jobs
        SET status = 'failed', error_snippet = $2, updated_at = now()
        WHERE id = $1
        "#,
    )
    .bind(job_id)
    .bind(truncate_error(error))
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        UPDATE media_objects
        SET status = 'failed'
        WHERE id = (SELECT media_id FROM jobs WHERE id = $1)
        "#,
    )
    .bind(job_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

pub fn truncate_error(err: &str) -> String {
    const MAX_LEN: usize = 2000;
    if err.len() <= MAX_LEN {
        err.to_string()
    } else {
        err[..MAX_LEN].to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ffprobe_duration() {
        let sample = r#"{"format":{"duration":"2.000000"},"streams":[{"codec_type":"video","width":320,"height":240}]}"#;
        let meta = parse_ffprobe_json(sample).unwrap();
        assert!((meta.duration_secs - 2.0).abs() < 0.01);
        assert_eq!(meta.width, Some(320));
        assert_eq!(meta.height, Some(240));
    }

    #[test]
    fn truncate_error_caps_length() {
        let long = "x".repeat(3000);
        assert_eq!(truncate_error(&long).len(), 2000);
        assert_eq!(truncate_error("short"), "short");
    }
}
