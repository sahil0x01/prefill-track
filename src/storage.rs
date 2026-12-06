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
}

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("file storage is not configured")]
    NotConfigured,
    #[error("file storage request failed")]
    Request,
}

impl Storage {
    pub async fn from_config(config: &StorageConfig) -> Self {
        if !config.configured() {
            return Self {
                client: None,
                bucket: None,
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
        }
    }

    pub fn configured(&self) -> bool {
        self.client.is_some() && self.bucket.is_some()
    }

    pub async fn put(
        &self,
        key: &str,
        content_type: &str,
        bytes: Vec<u8>,
    ) -> Result<(), StorageError> {
        let (Some(client), Some(bucket)) = (&self.client, &self.bucket) else {
            return Err(StorageError::NotConfigured);
        };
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
        Ok(())
    }

    pub async fn get(&self, key: &str) -> Result<Vec<u8>, StorageError> {
        let (Some(client), Some(bucket)) = (&self.client, &self.bucket) else {
            return Err(StorageError::NotConfigured);
        };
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
        Ok(data.into_bytes().to_vec())
    }

    pub async fn delete(&self, key: &str) {
        let (Some(client), Some(bucket)) = (&self.client, &self.bucket) else {
            return;
        };
        if let Err(error) = client.delete_object().bucket(bucket).key(key).send().await {
            tracing::warn!("object storage delete failed: {error}");
        }
    }
}
