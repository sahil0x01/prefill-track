use std::sync::Arc;

use topcoat::{
    cookie::CookieLayer,
    router::{Router, RouterBuilderDirectoryExt, RouterBuilderDiscoverExt, TrustedProxies},
};

mod auth;
mod config;
mod crypto;
mod db;
mod email;
mod models;
mod services;
mod state;
mod storage;
mod views;
mod web;

#[tokio::main]
async fn main() {
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "prefill=info,topcoat=warn".into()),
        )
        .compact()
        .init();

    let config = match config::Config::from_env() {
        Ok(config) => config,
        Err(error) => {
            tracing::error!("configuration error: {error}");
            eprintln!("configuration error: {error}");
            std::process::exit(1);
        }
    };
    let pool = match db::connect_with_retry(&config.database_url).await {
        Ok(pool) => pool,
        Err(error) => {
            tracing::error!("database connection failed: {error}");
            eprintln!("database connection failed: {error}");
            std::process::exit(1);
        }
    };
    let storage = storage::Storage::from_config(&config.storage).await;
    storage.ensure_bucket().await;
    let mailer = email::Mailer::new(config.email.clone());
    let trusted_proxy = config.trusted_proxy;
    let app_state = state::AppState {
        pool,
        config: Arc::new(config),
        storage: Arc::new(storage),
        mailer: Arc::new(mailer),
    };

    services::reminders::spawn(app_state.clone());

    let mut builder = Router::builder().with(app_state).layer(CookieLayer::new());
    if let Some(proxy) = trusted_proxy {
        builder = builder.trusted_proxies(TrustedProxies::new().networks([proxy]));
    }
    let router = builder.discover().public_dir("./static").build();

    tracing::info!("prefill listening");
    if let Err(error) = topcoat::start(router).await {
        tracing::error!("server error: {error}");
        eprintln!("server error: {error}");
    }
}
