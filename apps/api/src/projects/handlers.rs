use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use chrono::{DateTime, Utc};
use project_model::Project;
use serde::{Deserialize, Serialize};
use sqlx::types::Json as SqlxJson;
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::routes::AppState;

#[derive(Deserialize)]
pub struct CreateProjectRequest {
    title: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProjectRequest {
    title: Option<String>,
    document: Option<Project>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectListItem {
    id: Uuid,
    title: String,
    updated_at: DateTime<Utc>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectResponse {
    id: Uuid,
    title: String,
    document: Project,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct ProjectRow {
    id: Uuid,
    title: String,
    document: SqlxJson<Project>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct ProjectListRow {
    id: Uuid,
    title: String,
    updated_at: DateTime<Utc>,
}

impl From<ProjectRow> for ProjectResponse {
    fn from(row: ProjectRow) -> Self {
        Self {
            id: row.id,
            title: row.title,
            document: row.document.0,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

impl From<ProjectListRow> for ProjectListItem {
    fn from(row: ProjectListRow) -> Self {
        Self {
            id: row.id,
            title: row.title,
            updated_at: row.updated_at,
        }
    }
}

pub async fn create(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(body): Json<CreateProjectRequest>,
) -> ApiResult<Json<ProjectResponse>> {
    let title = body.title.trim();
    if title.is_empty() {
        return Err(ApiError::BadRequest("title is required".into()));
    }

    let id = Uuid::new_v4();
    let document = SqlxJson(Project::empty(1920, 1080, 30.0));

    let row = sqlx::query_as::<_, ProjectRow>(
        r#"
        INSERT INTO projects (id, owner_id, title, document)
        VALUES ($1, $2, $3, $4)
        RETURNING id, title, document, created_at, updated_at
        "#,
    )
    .bind(id)
    .bind(auth.user_id)
    .bind(title)
    .bind(document)
    .fetch_one(&state.pool)
    .await?;

    Ok(Json(row.into()))
}

pub async fn list(
    State(state): State<AppState>,
    auth: AuthUser,
) -> ApiResult<Json<Vec<ProjectListItem>>> {
    let rows = sqlx::query_as::<_, ProjectListRow>(
        "SELECT id, title, updated_at FROM projects WHERE owner_id = $1 ORDER BY updated_at DESC",
    )
    .bind(auth.user_id)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(rows.into_iter().map(Into::into).collect()))
}

pub async fn get(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ProjectResponse>> {
    let row = sqlx::query_as::<_, ProjectRow>(
        r#"
        SELECT id, title, document, created_at, updated_at
        FROM projects
        WHERE id = $1 AND owner_id = $2
        "#,
    )
    .bind(id)
    .bind(auth.user_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| ApiError::NotFound("project not found".into()))?;

    Ok(Json(row.into()))
}

pub async fn update(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
    Json(body): Json<UpdateProjectRequest>,
) -> ApiResult<Json<ProjectResponse>> {
    if body.title.is_none() && body.document.is_none() {
        return Err(ApiError::BadRequest(
            "at least one of title or document is required".into(),
        ));
    }

    if let Some(ref title) = body.title {
        if title.trim().is_empty() {
            return Err(ApiError::BadRequest("title cannot be empty".into()));
        }
    }

    let title = body.title.as_deref().map(str::trim);
    let document = body.document.map(SqlxJson);

    let row = sqlx::query_as::<_, ProjectRow>(
        r#"
        UPDATE projects
        SET
            title = COALESCE($3, title),
            document = COALESCE($4, document),
            updated_at = now()
        WHERE id = $1 AND owner_id = $2
        RETURNING id, title, document, created_at, updated_at
        "#,
    )
    .bind(id)
    .bind(auth.user_id)
    .bind(title)
    .bind(document)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| ApiError::NotFound("project not found".into()))?;

    Ok(Json(row.into()))
}

pub async fn delete(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    let result = sqlx::query("DELETE FROM projects WHERE id = $1 AND owner_id = $2")
        .bind(id)
        .bind(auth.user_id)
        .execute(&state.pool)
        .await?;

    if result.rows_affected() == 0 {
        return Err(ApiError::NotFound("project not found".into()));
    }

    Ok(StatusCode::NO_CONTENT)
}
