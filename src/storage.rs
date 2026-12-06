use std::path::{Path, PathBuf};

use aws_sdk_s3::{
    Client,
    config::{BehaviorVersion, Credentials, Region},
    primitives::ByteStream,
};

use crate::config::StorageConfig;

#[derive(Clone)]
pub struct Storage {
    client: Option<Client>,
    bucket: Option<String>,
    local_dir: Option<PathBuf>,
}

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("file storage is not configured")]
    NotConfigured,
    #[error("file storage request failed")]
    Request,
    #[error("file storage is not available")]
    Unavailable,
}

impl Storage {
    pub async fn from_config(config: &StorageConfig) -> Self {
        if !config.configured() {
            return Self {
                client: None,
                bucket: None,
                local_dir: Some(config.local_dir.clone()),
            };
        }
        let endpoint = config.endpoint.clone();
        let region = Region::new(config.region.clone());
        let credentials = Credentials::new(
            config.access_key_id.clone().unwrap_or_default(),
            config.secret_access_key.clone().unwrap_or_default(),
            None,
            None,
            "prefill",
        );
        let mut builder = aws_sdk_s3::config::Builder::new()
            .behavior_version(BehaviorVersion::latest())
            .region(region)
            .credentials_provider(credentials)
            .force_path_style(true);
        if let Some(endpoint) = endpoint {
            builder = builder.endpoint_url(endpoint);
        }
        let client = Client::from_conf(builder.build());
        Self {
            client: Some(client),
            bucket: config.bucket.clone(),
            local_dir: None,
        }
    }

    pub fn configured(&self) -> bool {
        (self.client.is_some() && self.bucket.is_some()) || self.local_dir.is_some()
    }

    pub async fn ensure_bucket(&self) {
        let (Some(client), Some(bucket)) = (&self.client, &self.bucket) else {
            return;
        };
        if client.head_bucket().bucket(bucket).send().await.is_ok() {
            return;
        }
        match client.create_bucket().bucket(bucket).send().await {
            Ok(_) => tracing::info!("created object storage bucket {bucket}"),
            Err(error) => tracing::warn!("object storage bucket {bucket} is not ready: {error}"),
        }
    }

    fn local_path(&self, key: &str) -> Result<PathBuf, StorageError> {
        if !valid_key(key) {
            return Err(StorageError::Request);
        }
        let Some(dir) = &self.local_dir else {
            return Err(StorageError::NotConfigured);
        };
        Ok(dir.join(Path::new(key)))
    }

    pub async fn put(
        &self,
        key: &str,
        content_type: &str,
        bytes: Vec<u8>,
    ) -> Result<(), StorageError> {
        if let (Some(client), Some(bucket)) = (&self.client, &self.bucket) {
            client
                .put_object()
                .bucket(bucket)
                .key(key)
                .content_type(content_type)
                .body(ByteStream::from(bytes))
                .send()
                .await
                .map_err(|error| {
                    tracing::error!("object storage upload failed: {error}");
                    StorageError::Request
                })?;
            return Ok(());
        }
        let path = self.local_path(key)?;
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await.map_err(|error| {
                tracing::error!("local upload directory failed: {error}");
                StorageError::Unavailable
            })?;
        }
        tokio::fs::write(&path, bytes).await.map_err(|error| {
            tracing::error!("local upload write failed: {error}");
            StorageError::Unavailable
        })
    }

    pub async fn get(&self, key: &str) -> Result<Vec<u8>, StorageError> {
        if let (Some(client), Some(bucket)) = (&self.client, &self.bucket) {
            let output = client
                .get_object()
                .bucket(bucket)
                .key(key)
                .send()
                .await
                .map_err(|error| {
                    tracing::error!("object storage download failed: {error}");
                    StorageError::Request
                })?;
            let data = output.body.collect().await.map_err(|error| {
                tracing::error!("object storage body failed: {error}");
                StorageError::Request
            })?;
            return Ok(data.into_bytes().to_vec());
        }
        let path = self.local_path(key)?;
        tokio::fs::read(&path).await.map_err(|error| {
            tracing::error!("local upload read failed: {error}");
            StorageError::Unavailable
        })
    }

    pub async fn delete(&self, key: &str) {
        if let (Some(client), Some(bucket)) = (&self.client, &self.bucket) {
            if let Err(error) = client.delete_object().bucket(bucket).key(key).send().await {
                tracing::warn!("object storage delete failed: {error}");
            }
            return;
        }
        if let Ok(path) = self.local_path(key) {
            if let Err(error) = tokio::fs::remove_file(&path).await {
                if error.kind() != std::io::ErrorKind::NotFound {
                    tracing::warn!("local upload delete failed: {error}");
                }
            }
        }
    }
}

fn valid_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 1024
        && !key.starts_with('/')
        && !key.contains("..")
        && key
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '/' | '-' | '_' | '.'))
}
