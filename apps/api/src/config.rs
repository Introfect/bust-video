use std::env;

#[derive(Clone, Debug)]
pub struct Config {
    pub database_url: String,
    pub jwt_secret: String,
    pub s3_endpoint: String,
    pub s3_region: String,
    pub s3_access_key: String,
    pub s3_secret_key: String,
    pub s3_bucket: String,
    pub api_bind: String,
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        Ok(Self {
            database_url: required("DATABASE_URL")?,
            jwt_secret: required("JWT_SECRET")?,
            s3_endpoint: required("S3_ENDPOINT")?,
            s3_region: required("S3_REGION")?,
            s3_access_key: required("S3_ACCESS_KEY")?,
            s3_secret_key: required("S3_SECRET_KEY")?,
            s3_bucket: required("S3_BUCKET")?,
            api_bind: required("API_BIND")?,
        })
    }
}

fn required(key: &str) -> Result<String, String> {
    env::var(key).map_err(|_| format!("missing required env var: {key}"))
}

/// `projects/{project_id}/media/{media_id}/original`
pub fn media_original_key(project_id: &str, media_id: &str) -> String {
    format!("projects/{project_id}/media/{media_id}/original")
}

/// `projects/{project_id}/media/{media_id}/thumb.jpg`
pub fn media_thumbnail_key(project_id: &str, media_id: &str) -> String {
    format!("projects/{project_id}/media/{media_id}/thumb.jpg")
}

/// `uploads/{upload_id}/{index}`
pub fn upload_chunk_key(upload_id: &str, index: u32) -> String {
    format!("uploads/{upload_id}/{index}")
}

pub const DEFAULT_CHUNK_SIZE: i32 = 5_242_880;
pub const MAX_UPLOAD_SIZE: i64 = 2_147_483_648;
