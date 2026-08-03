use axum::{
    extract::{Path, State},
    Json,
};
use serde::Serialize;
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::routes::AppState;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobResponse {
    id: Uuid,
    kind: String,
    status: String,
    error_snippet: Option<String>,
}

#[derive(sqlx::FromRow)]
struct JobRow {
    id: Uuid,
    kind: String,
    status: String,
    error_snippet: Option<String>,
}

pub async fn get_job(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(job_id): Path<Uuid>,
) -> ApiResult<Json<JobResponse>> {
    let row = sqlx::query_as::<_, JobRow>(
        r#"
        SELECT j.id, j.kind, j.status, j.error_snippet
        FROM jobs j
        JOIN projects p ON p.id = j.project_id
        WHERE j.id = $1 AND p.owner_id = $2
        "#,
    )
    .bind(job_id)
    .bind(auth.user_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| ApiError::NotFound("job not found".into()))?;

    Ok(Json(JobResponse {
        id: row.id,
        kind: row.kind,
        status: row.status,
        error_snippet: row.error_snippet,
    }))
}
