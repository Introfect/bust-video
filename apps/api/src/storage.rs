use aws_config::Region;
use aws_sdk_s3::config::{Builder as S3ConfigBuilder, Credentials};
use aws_sdk_s3::Client;
use bytes::Bytes;

use crate::config::Config;

#[derive(Clone, Debug)]
pub struct Storage {
    pub client: Client,
    pub bucket: String,
}

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("S3 head bucket failed: {0}")]
    HeadBucket(String),
    #[error("S3 create bucket failed: {0}")]
    CreateBucket(String),
    #[error("S3 put object failed: {0}")]
    PutObject(String),
    #[error("S3 get object failed: {0}")]
    GetObject(String),
    #[error("S3 read body failed: {0}")]
    ReadBody(String),
}

pub type Result<T> = std::result::Result<T, StorageError>;

impl Storage {
    pub async fn from_config(config: &Config) -> Result<Self> {
        let creds = Credentials::new(
            &config.s3_access_key,
            &config.s3_secret_key,
            None,
            None,
            "static",
        );

        let s3_config = S3ConfigBuilder::new()
            .endpoint_url(&config.s3_endpoint)
            .region(Region::new(config.s3_region.clone()))
            .credentials_provider(creds)
            .force_path_style(true)
            .build();

        Ok(Self {
            client: Client::from_conf(s3_config),
            bucket: config.s3_bucket.clone(),
        })
    }

    pub async fn ensure_bucket(&self) -> Result<()> {
        match self
            .client
            .head_bucket()
            .bucket(&self.bucket)
            .send()
            .await
        {
            Ok(_) => Ok(()),
            Err(err) => {
                let not_found = err
                    .as_service_error()
                    .map(|e| e.is_not_found())
                    .unwrap_or(false);

                if not_found {
                    self.client
                        .create_bucket()
                        .bucket(&self.bucket)
                        .send()
                        .await
                        .map_err(|e| StorageError::CreateBucket(e.to_string()))?;
                    Ok(())
                } else {
                    Err(StorageError::HeadBucket(err.to_string()))
                }
            }
        }
    }

    pub async fn put_object(
        &self,
        key: &str,
        bytes: Bytes,
        content_type: &str,
    ) -> Result<()> {
        self.client
            .put_object()
            .bucket(&self.bucket)
            .key(key)
            .body(bytes.into())
            .content_type(content_type)
            .send()
            .await
            .map_err(|e| StorageError::PutObject(e.to_string()))?;
        Ok(())
    }

    pub async fn get_object(&self, key: &str) -> Result<Vec<u8>> {
        let resp = self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(key)
            .send()
            .await
            .map_err(|e| StorageError::GetObject(e.to_string()))?;

        let data = resp
            .body
            .collect()
            .await
            .map_err(|e| StorageError::ReadBody(e.to_string()))?;

        Ok(data.into_bytes().to_vec())
    }
}

pub fn original_key(project_id: &str, media_id: &str) -> String {
    crate::config::media_original_key(project_id, media_id)
}

pub fn thumbnail_key(project_id: &str, media_id: &str) -> String {
    crate::config::media_thumbnail_key(project_id, media_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;
    use uuid::Uuid;

    #[tokio::test]
    async fn put_get_roundtrip() {
        dotenvy::dotenv().ok();

        // Integration test — skip cleanly when MinIO env is absent (e.g. plain `cargo test`).
        if env::var("S3_ENDPOINT").is_err() {
            eprintln!("skipping put_get_roundtrip: S3_ENDPOINT not set");
            return;
        }

        // Config::from_env requires full boot env; fill API/DB secrets with harmless defaults.
        if env::var("DATABASE_URL").is_err() {
            env::set_var(
                "DATABASE_URL",
                "postgres://bust:bust@localhost:5432/bust_video",
            );
        }
        if env::var("JWT_SECRET").is_err() {
            env::set_var("JWT_SECRET", "test-secret");
        }
        if env::var("API_BIND").is_err() {
            env::set_var("API_BIND", "127.0.0.1:0");
        }

        let config = Config::from_env().expect("env vars for integration test");
        let storage = match Storage::from_config(&config).await {
            Ok(s) => s,
            Err(e) => {
                eprintln!("skipping put_get_roundtrip: storage client unavailable ({e})");
                return;
            }
        };
        if let Err(e) = storage.ensure_bucket().await {
            eprintln!("skipping put_get_roundtrip: MinIO unreachable ({e})");
            return;
        }

        let project_id = Uuid::new_v4().to_string();
        let media_id = Uuid::new_v4().to_string();
        let key = original_key(&project_id, &media_id);
        let payload = Bytes::from_static(b"hello-minio");

        storage
            .put_object(&key, payload.clone(), "application/octet-stream")
            .await
            .expect("put");

        let got = storage.get_object(&key).await.expect("get");
        assert_eq!(got, payload.as_ref());
    }
}
