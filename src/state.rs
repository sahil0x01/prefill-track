use std::sync::Arc;

use sqlx::PgPool;
use topcoat::context::{Cx, context};

use crate::{config::Config, email::Mailer, storage::Storage};

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Arc<Config>,
    pub storage: Arc<Storage>,
    pub mailer: Arc<Mailer>,
}

pub fn state(cx: &Cx) -> &AppState {
    context::<AppState>(cx)
}

pub fn pool(cx: &Cx) -> &PgPool {
    &state(cx).pool
}

pub fn config(cx: &Cx) -> &Config {
    &state(cx).config
}
