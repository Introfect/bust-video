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
