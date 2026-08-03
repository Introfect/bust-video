use axum::{extract::State, Json};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};
use crate::routes::AppState;

use super::jwt;
use super::password;

const MIN_PASSWORD_LEN: usize = 8;

#[derive(Deserialize)]
pub struct AuthRequest {
    email: String,
    password: String,
}

#[derive(Serialize)]
pub struct AuthResponse {
    token: String,
    #[serde(rename = "userId")]
    user_id: Uuid,
    email: String,
}

fn normalize_email(email: &str) -> String {
    email.trim().to_lowercase()
}

fn validate_register_credentials(email: &str, password: &str) -> ApiResult<(String, String)> {
    let email = normalize_email(email);
    if email.is_empty() {
        return Err(ApiError::BadRequest("email is required".into()));
    }
    if password.len() < MIN_PASSWORD_LEN {
        return Err(ApiError::BadRequest(
            "password must be at least 8 characters".into(),
        ));
    }
    Ok((email, password.to_string()))
}

fn normalize_login_credentials(email: &str, password: &str) -> ApiResult<(String, String)> {
    let email = normalize_email(email);
    if email.is_empty() {
        return Err(ApiError::BadRequest("email is required".into()));
    }
    if password.is_empty() {
        return Err(ApiError::BadRequest("password is required".into()));
    }
    Ok((email, password.to_string()))
}

pub async fn register(
    State(state): State<AppState>,
    Json(body): Json<AuthRequest>,
) -> ApiResult<Json<AuthResponse>> {
    let (email, password) = validate_register_credentials(&body.email, &body.password)?;
    let password_hash = password::hash_password(&password)?;
    let user_id = Uuid::new_v4();

    let result = sqlx::query(
        "INSERT INTO users (id, email, password_hash) VALUES ($1, $2, $3)",
    )
    .bind(user_id)
    .bind(&email)
    .bind(&password_hash)
    .execute(&state.pool)
    .await;

    match result {
        Ok(_) => {}
        Err(sqlx::Error::Database(db_err)) if db_err.code() == Some("23505".into()) => {
            return Err(ApiError::Conflict("email already registered".into()));
        }
        Err(err) => return Err(err.into()),
    }

    let token = jwt::create_token(user_id, &state.config)?;

    Ok(Json(AuthResponse {
        token,
        user_id,
        email,
    }))
}

pub async fn login(
    State(state): State<AppState>,
    Json(body): Json<AuthRequest>,
) -> ApiResult<Json<AuthResponse>> {
    let (email, password) = normalize_login_credentials(&body.email, &body.password)?;

    let row = sqlx::query_as::<_, UserRow>(
        "SELECT id, email, password_hash FROM users WHERE email = $1",
    )
    .bind(&email)
    .fetch_optional(&state.pool)
    .await?;

    let user = row.ok_or_else(|| ApiError::Unauthorized("invalid email or password".into()))?;

    let valid = password::verify_password(&password, &user.password_hash)?;
    if !valid {
        return Err(ApiError::Unauthorized("invalid email or password".into()));
    }

    let token = jwt::create_token(user.id, &state.config)?;

    Ok(Json(AuthResponse {
        token,
        user_id: user.id,
        email: user.email,
    }))
}

#[derive(sqlx::FromRow)]
struct UserRow {
    id: Uuid,
    email: String,
    password_hash: String,
}
