use std::sync::Arc;

use tracing_subscriber::{Layer, layer::SubscriberExt, util::SubscriberInitExt};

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
mod observe;
mod services;
mod state;
mod storage;
mod views;
mod web;

fn main() {
    let _ = dotenvy::dotenv();
    // The reporter starts before the runtime so it also sees panics in worker threads.
    let reporter = observe::init();
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "prefill=info,topcoat=warn".into()),
        )
        .with(tracing_subscriber::fmt::layer().compact())
        .with(reporter.is_some().then(|| {
            sentry::integrations::tracing::ErrorLayer::new()
                .with_filter(tracing_subscriber::filter::LevelFilter::ERROR)
        }))
        .init();

    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("the async runtime starts")
        .block_on(run(reporter));
}

async fn run(reporter: Option<sentry::ClientInitGuard>) {
    let config = match config::Config::from_env() {
        Ok(config) => config,
        Err(error) => {
            tracing::error!("configuration error: {error}");
            eprintln!("configuration error: {error}");
            flush(reporter);
            std::process::exit(1);
        }
    };
    let pool = match db::connect_with_retry(&config.database_url).await {
        Ok(pool) => pool,
        Err(error) => {
            tracing::error!("database connection failed: {error}");
            eprintln!("database connection failed: {error}");
            flush(reporter);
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

/// `exit` skips destructors, so a report about why the app is stopping is sent first.
fn flush(reporter: Option<sentry::ClientInitGuard>) {
    drop(reporter);
}
