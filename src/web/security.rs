use topcoat::{
    Result,
    context::Cx,
    router::{Body, HeaderName, HeaderValue, Next, header, layer, response::Response},
};

use crate::state::config;

#[layer("/")]
pub async fn security_headers(cx: &Cx, body: Body, next: Next<'_>) -> Result<Response> {
    let mut response = match next.run(cx, body).await {
        Ok(response) => response,
        Err(error) => {
            let path = topcoat::router::request::uri(cx).path();
            if crate::observe::is_fault(&error) {
                tracing::error!("request failed on {path}: {error:?}");
            } else {
                tracing::debug!("request ended early on {path}: {error:?}");
            }
            return Err(error);
        }
    };
    let headers = response.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; base-uri 'none'; frame-ancestors 'none'; object-src 'none'; \
             form-action 'self'; img-src 'self' data: blob:; font-src 'self'; \
             style-src 'self' 'unsafe-inline'; script-src 'self'; connect-src 'self'; \
             media-src 'self' blob:",
        ),
    );
    headers.insert(
        HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static("camera=(), microphone=(), geolocation=()"),
    );
    if config(cx).base_url.starts_with("https://") {
        headers.insert(
            header::STRICT_TRANSPORT_SECURITY,
            HeaderValue::from_static("max-age=31536000; includeSubDomains"),
        );
    }
    Ok(response)
}
