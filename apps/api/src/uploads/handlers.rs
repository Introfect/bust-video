use axum::{
    body::Bytes,
    extract::{Path, State},
    http::{header, header::CONTENT_LENGTH, StatusCode},
    response::IntoResponse,
    Json,
};
use bytes::BytesMut;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::config::{self, upload_chunk_key, DEFAULT_CHUNK_SIZE, MAX_UPLOAD_SIZE};
use crate::error::{ApiError, ApiResult};
use crate::routes::AppState;
use crate::storage::original_key;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateUploadRequest {
    filename: String,
    content_type: String,
    total_size: i64,
    chunk_size: Option<i32>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateUploadResponse {
    upload_id: Uuid,
    media_id: Uuid,
    chunk_size: i32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaListItem {
    id: Uuid,
    original_filename: String,
    content_type: Option<String>,
    size_bytes: Option<i64>,
    duration_secs: Option<f64>,
    width: Option<i32>,
    height: Option<i32>,
    thumbnail_key: Option<String>,
    status: String,
    created_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct MediaRow {
    id: Uuid,
    original_filename: String,
    content_type: Option<String>,
    size_bytes: Option<i64>,
    duration_secs: Option<f64>,
    width: Option<i32>,
    height: Option<i32>,
    thumbnail_key: Option<String>,
    status: String,
    created_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct MediaForComplete {
    status: String,
    content_type: Option<String>,
}

#[derive(sqlx::FromRow)]
struct UploadSessionRow {
    id: Uuid,
    media_id: Uuid,
    project_id: Uuid,
    owner_id: Uuid,
    total_size: i64,
    chunk_size: i32,
    received_bytes: i64,
}

fn chunk_count(total_size: i64, chunk_size: i32) -> u32 {
    let chunk_size = chunk_size as i64;
    ((total_size + chunk_size - 1) / chunk_size) as u32
}

async fn verify_project_owner(
    pool: &sqlx::PgPool,
    project_id: Uuid,
    owner_id: Uuid,
) -> ApiResult<()> {
    let exists = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM projects WHERE id = $1 AND owner_id = $2)",
    )
    .bind(project_id)
    .bind(owner_id)
    .fetch_one(pool)
    .await?;

    if exists {
        Ok(())
    } else {
        Err(ApiError::NotFound("project not found".into()))
    }
}

async fn load_upload_session(
    pool: &sqlx::PgPool,
    upload_id: Uuid,
    owner_id: Uuid,
) -> ApiResult<UploadSessionRow> {
    sqlx::query_as::<_, UploadSessionRow>(
        r#"
        SELECT id, media_id, project_id, owner_id, total_size, chunk_size, received_bytes
        FROM upload_sessions
        WHERE id = $1 AND owner_id = $2
        "#,
    )
    .bind(upload_id)
    .bind(owner_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| ApiError::NotFound("upload session not found".into()))
}

pub async fn create_upload(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(project_id): Path<Uuid>,
    Json(body): Json<CreateUploadRequest>,
) -> ApiResult<Json<CreateUploadResponse>> {
    verify_project_owner(&state.pool, project_id, auth.user_id).await?;

    if body.total_size <= 0 {
        return Err(ApiError::BadRequest("totalSize must be positive".into()));
    }
    if body.total_size > MAX_UPLOAD_SIZE {
        return Err(ApiError::BadRequest(
            "totalSize exceeds 2 GiB limit".into(),
        ));
    }

    let filename = body.filename.trim();
    if filename.is_empty() {
        return Err(ApiError::BadRequest("filename is required".into()));
    }

    let chunk_size = body.chunk_size.unwrap_or(DEFAULT_CHUNK_SIZE);
    if chunk_size <= 0 {
        return Err(ApiError::BadRequest("chunkSize must be positive".into()));
    }

    let upload_id = Uuid::new_v4();
    let media_id = Uuid::new_v4();
    let storage_key = original_key(&project_id.to_string(), &media_id.to_string());

    let mut tx = state.pool.begin().await?;

    sqlx::query(
        r#"
        INSERT INTO media_objects (id, project_id, storage_key, original_filename, content_type, status)
        VALUES ($1, $2, $3, $4, $5, 'uploading')
        "#,
    )
    .bind(media_id)
    .bind(project_id)
    .bind(&storage_key)
    .bind(filename)
    .bind(body.content_type.trim())
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO upload_sessions (id, media_id, project_id, owner_id, total_size, chunk_size)
        VALUES ($1, $2, $3, $4, $5, $6)
        "#,
    )
    .bind(upload_id)
    .bind(media_id)
    .bind(project_id)
    .bind(auth.user_id)
    .bind(body.total_size)
    .bind(chunk_size)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(Json(CreateUploadResponse {
        upload_id,
        media_id,
        chunk_size,
    }))
}

pub async fn put_chunk(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((upload_id, index)): Path<(Uuid, u32)>,
    headers: axum::http::HeaderMap,
    body: Bytes,
) -> ApiResult<StatusCode> {
    let content_length = headers
        .get(CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<usize>().ok())
        .ok_or_else(|| ApiError::BadRequest("Content-Length header is required".into()))?;

    if content_length != body.len() {
        return Err(ApiError::BadRequest(
            "Content-Length does not match body size".into(),
        ));
    }

    let session = load_upload_session(&state.pool, upload_id, auth.user_id).await?;

    let expected_chunks = chunk_count(session.total_size, session.chunk_size);
    if index >= expected_chunks {
        return Err(ApiError::BadRequest("chunk index out of range".into()));
    }

    let max_chunk = session.chunk_size as usize;
    if body.len() > max_chunk {
        return Err(ApiError::BadRequest("chunk exceeds chunkSize".into()));
    }

    let is_last = index == expected_chunks - 1;
    if !is_last && body.len() != max_chunk {
        return Err(ApiError::BadRequest(
            "non-final chunk must equal chunkSize".into(),
        ));
    }

    let remaining = session.total_size - session.received_bytes;
    if body.len() as i64 > remaining {
        return Err(ApiError::BadRequest("chunk exceeds remaining bytes".into()));
    }

    let key = upload_chunk_key(&upload_id.to_string(), index);
    state
        .storage
        .put_object(&key, body.clone(), "application/octet-stream")
        .await?;

    sqlx::query(
        "UPDATE upload_sessions SET received_bytes = received_bytes + $2 WHERE id = $1",
    )
    .bind(upload_id)
    .bind(body.len() as i64)
    .execute(&state.pool)
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn complete_upload(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(upload_id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    let session = load_upload_session(&state.pool, upload_id, auth.user_id).await?;

    if session.received_bytes != session.total_size {
        return Err(ApiError::BadRequest(format!(
            "upload incomplete: received {} of {} bytes",
            session.received_bytes, session.total_size
        )));
    }

    let media = sqlx::query_as::<_, MediaForComplete>(
        "SELECT status, content_type FROM media_objects WHERE id = $1",
    )
    .bind(session.media_id)
    .fetch_one(&state.pool)
    .await?;

    if media.status == "processing" || media.status == "ready" {
        return Ok(StatusCode::NO_CONTENT);
    }

    let content_type = media
        .content_type
        .unwrap_or_else(|| "application/octet-stream".to_string());

    let num_chunks = chunk_count(session.total_size, session.chunk_size);
    let mut assembled = BytesMut::with_capacity(session.total_size as usize);

    for index in 0..num_chunks {
        let key = upload_chunk_key(&upload_id.to_string(), index);
        let chunk = state.storage.get_object(&key).await?;
        assembled.extend_from_slice(&chunk);
    }

    if assembled.len() as i64 != session.total_size {
        return Err(ApiError::Internal(
            "assembled size does not match totalSize".into(),
        ));
    }

    let final_key = config::media_original_key(
        &session.project_id.to_string(),
        &session.media_id.to_string(),
    );

    state
        .storage
        .put_object(
            &final_key,
            assembled.freeze(),
            &content_type,
        )
        .await?;

    let mut tx = state.pool.begin().await?;

    sqlx::query(
        r#"
        UPDATE media_objects
        SET status = 'processing', size_bytes = $2
        WHERE id = $1
        "#,
    )
    .bind(session.media_id)
    .bind(session.total_size)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO jobs (id, kind, media_id, project_id, status)
        VALUES ($1, 'probe', $2, $3, 'queued')
        "#,
    )
    .bind(Uuid::new_v4())
    .bind(session.media_id)
    .bind(session.project_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn list_media(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<Vec<MediaListItem>>> {
    verify_project_owner(&state.pool, project_id, auth.user_id).await?;

    let rows = sqlx::query_as::<_, MediaRow>(
        r#"
        SELECT id, original_filename, content_type, size_bytes, duration_secs,
               width, height, thumbnail_key, status, created_at
        FROM media_objects
        WHERE project_id = $1
        ORDER BY created_at DESC
        "#,
    )
    .bind(project_id)
    .fetch_all(&state.pool)
    .await?;

    let items = rows
        .into_iter()
        .map(|row| MediaListItem {
            id: row.id,
            original_filename: row.original_filename,
            content_type: row.content_type,
            size_bytes: row.size_bytes,
            duration_secs: row.duration_secs,
            width: row.width,
            height: row.height,
            thumbnail_key: row.thumbnail_key,
            status: row.status,
            created_at: row.created_at,
        })
        .collect();

    Ok(Json(items))
}

pub async fn get_thumbnail(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((project_id, media_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<impl IntoResponse> {
    verify_project_owner(&state.pool, project_id, auth.user_id).await?;

    let thumbnail_key = sqlx::query_scalar::<_, Option<String>>(
        "SELECT thumbnail_key FROM media_objects WHERE id = $1 AND project_id = $2",
    )
    .bind(media_id)
    .bind(project_id)
    .fetch_optional(&state.pool)
    .await?
    .flatten()
    .filter(|key| !key.is_empty())
    .ok_or_else(|| ApiError::NotFound("thumbnail not found".into()))?;

    let bytes = state.storage.get_object(&thumbnail_key).await?;

    Ok((
        StatusCode::OK,
        [(header::CONTENT_TYPE, "image/jpeg")],
        Bytes::from(bytes),
    ))
}
