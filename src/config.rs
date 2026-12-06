use std::{env, net::IpAddr};

use rand::{RngCore, rngs::OsRng};

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("missing required environment variable {0}")]
    Missing(&'static str),
    #[error("invalid value for {name}: {reason}")]
    Invalid { name: &'static str, reason: String },
}

#[derive(Clone)]
pub struct Config {
    pub database_url: String,
    pub base_url: String,
    pub cookie_secure: bool,
    pub journal_key: [u8; 32],
    pub email: EmailConfig,
    pub storage: StorageConfig,
    pub upload_max_bytes: usize,
    pub trusted_proxy: Option<IpAddr>,
}

#[derive(Clone)]
pub struct EmailConfig {
    pub transport: EmailTransport,
    pub resend_api_key: Option<String>,
    pub from: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EmailTransport {
    Log,
    Resend,
}

#[derive(Clone)]
pub struct StorageConfig {
    pub endpoint: Option<String>,
    pub region: String,
    pub bucket: Option<String>,
    pub access_key_id: Option<String>,
    pub secret_access_key: Option<String>,
    pub local_dir: std::path::PathBuf,
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            endpoint: None,
            region: String::new(),
            bucket: None,
            access_key_id: None,
            secret_access_key: None,
            local_dir: std::path::PathBuf::from("uploads"),
        }
    }
}

impl StorageConfig {
    pub fn configured(&self) -> bool {
        self.bucket.is_some() && self.access_key_id.is_some() && self.secret_access_key.is_some()
    }
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        let database_url = required("DATABASE_URL")?;
        let base_url = env::var("APP_BASE_URL").unwrap_or_else(|_| "http://localhost:3000".into());
        let base_url = base_url.trim_end_matches('/').to_owned();
        let cookie_secure = env::var("SESSION_COOKIE_SECURE")
            .ok()
            .and_then(|value| match value.as_str() {
                "true" | "1" | "yes" => Some(true),
                "false" | "0" | "no" => Some(false),
                _ => None,
            })
            .unwrap_or_else(|| base_url.starts_with("https://"));

        let key_hex = required("JOURNAL_ENCRYPTION_KEY")?;
        let key_bytes = hex::decode(key_hex.trim()).map_err(|_| ConfigError::Invalid {
            name: "JOURNAL_ENCRYPTION_KEY",
            reason: "expected 64 hexadecimal characters (32 bytes)".into(),
        })?;
        let journal_key: [u8; 32] =
            key_bytes
                .try_into()
                .map_err(|_| ConfigError::Invalid {
                    name: "JOURNAL_ENCRYPTION_KEY",
                    reason: "expected exactly 32 bytes".into(),
                })?;

        let transport = match env::var("EMAIL_TRANSPORT").as_deref() {
            Ok("resend") => EmailTransport::Resend,
            _ => EmailTransport::Log,
        };
        let resend_api_key = env::var("RESEND_API_KEY").ok().filter(|v| !v.is_empty());
        let from = env::var("EMAIL_FROM").unwrap_or_else(|_| "prefill <noreply@localhost>".into());
        if transport == EmailTransport::Resend && resend_api_key.is_none() {
            return Err(ConfigError::Missing("RESEND_API_KEY"));
        }

        let endpoint = env::var("R2_ENDPOINT").ok().filter(|value| !value.is_empty());
        let region = env::var("R2_REGION").unwrap_or_else(|_| "auto".into());
        let bucket = env::var("R2_BUCKET").ok().filter(|v| !v.is_empty());
        let access_key_id = env::var("R2_ACCESS_KEY_ID").ok().filter(|v| !v.is_empty());
        let secret_access_key = env::var("R2_SECRET_ACCESS_KEY")
            .ok()
            .filter(|v| !v.is_empty());

        let upload_max_bytes = env::var("UPLOAD_MAX_BYTES")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(20 * 1024 * 1024);

        let trusted_proxy = env::var("TRUSTED_PROXY").ok().and_then(|v| v.parse().ok());

        Ok(Self {
            database_url,
            base_url,
            cookie_secure,
            journal_key,
            email: EmailConfig {
                transport,
                resend_api_key,
                from,
            },
            storage: StorageConfig {
                endpoint,
                region,
                bucket,
                access_key_id,
                secret_access_key,
                local_dir: env::var("UPLOAD_DIR")
                    .ok()
                    .filter(|value| !value.trim().is_empty())
                    .map(std::path::PathBuf::from)
                    .unwrap_or_else(|| std::path::PathBuf::from("uploads")),
            },
            upload_max_bytes,
            trusted_proxy,
        })
    }
}

fn required(name: &'static str) -> Result<String, ConfigError> {
    env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .ok_or(ConfigError::Missing(name))
}

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    OsRng.fill_bytes(&mut bytes);
    bytes
}

pub fn random_token() -> String {
    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
    URL_SAFE_NO_PAD.encode(random_bytes::<32>())
}
