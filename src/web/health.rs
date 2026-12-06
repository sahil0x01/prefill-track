use serde_json::json;
use topcoat::{
    Result,
    context::Cx,
    router::{StatusCode, content::Json, route},
};

use crate::state::state;

#[route(GET "/health")]
pub async fn health(cx: &Cx) -> Result<(StatusCode, Json<serde_json::Value>)> {
    let state = state(cx);
    let db_ok = sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(&state.pool)
        .await
        .is_ok();
    let status = if db_ok {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    Ok((
        status,
        Json(json!({
            "status": if db_ok { "ok" } else { "degraded" },
            "version": env!("CARGO_PKG_VERSION"),
            "database": if db_ok { "ok" } else { "unavailable" },
            "storage": if state.storage.configured() { "configured" } else { "unconfigured" },
            "email": match state.config.email.transport {
                crate::config::EmailTransport::Resend => "resend",
                crate::config::EmailTransport::Log => "log",
            }
        })),
    ))
}
