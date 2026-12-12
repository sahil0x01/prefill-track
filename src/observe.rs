//! Error reporting to a Sentry-compatible tracker (Bugsink), when `SENTRY_DSN` is set, and
//! nowhere otherwise. Panics and everything logged at `error` become reports. A report never
//! holds request bodies, headers, cookies, IP addresses or emails.

use std::{borrow::Cow, sync::Arc};

use topcoat::{
    Error,
    router::error::{
        BadRequestError, ContentTooLargeError, ForbiddenError, MethodNotAllowedError, NotFoundError,
        RedirectError, SeeOther, TooManyRequestsError, UnauthorizedError,
    },
};

/// Start the reporter. Keep the returned guard alive for the life of the process: dropping it
/// flushes what is queued. `None` when no DSN is configured.
pub fn init() -> Option<sentry::ClientInitGuard> {
    let dsn = std::env::var("SENTRY_DSN").ok().filter(|v| !v.trim().is_empty())?;
    let mut options = sentry::ClientOptions::default();
    options.release = Some(Cow::Borrowed(concat!("track@", env!("CARGO_PKG_VERSION"))));
    options.environment = Some(
        std::env::var("SENTRY_ENVIRONMENT")
            .ok()
            .filter(|v| !v.is_empty())
            .map_or(Cow::Borrowed("production"), Cow::Owned),
    );
    options.send_default_pii = false;
    options.attach_stacktrace = true;
    options.server_name = None;
    options.before_send = Some(Arc::new(|event| Some(scrub(event))));
    let guard = sentry::init((dsn, options));
    guard.is_enabled().then_some(guard)
}

fn scrub(mut event: sentry::protocol::Event<'static>) -> sentry::protocol::Event<'static> {
    event.request = None;
    event.server_name = None;
    event.user = None;
    event.contexts.retain(|k, _| matches!(k.as_str(), "os" | "runtime" | "rust" | "Rust Tracing Fields"));
    event.extra.clear();
    event
}

/// Redirects, missing pages and refused requests travel as errors in the router. They are
/// normal answers, not faults worth a report.
pub fn is_fault(error: &Error) -> bool {
    !(error.is::<RedirectError>()
        || error.is::<SeeOther>()
        || error.is::<NotFoundError>()
        || error.is::<BadRequestError>()
        || error.is::<UnauthorizedError>()
        || error.is::<ForbiddenError>()
        || error.is::<MethodNotAllowedError>()
        || error.is::<ContentTooLargeError>()
        || error.is::<TooManyRequestsError>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_answers_are_not_faults() {
        assert!(!is_fault(&topcoat::router::error::not_found().into()));
        assert!(!is_fault(&topcoat::router::error::see_other("/login").into()));
        assert!(is_fault(&Error::msg("database is down")));
    }

    #[test]
    fn reports_carry_no_request_data() {
        let mut e = sentry::protocol::Event::default();
        e.request = Some(Default::default());
        e.user = Some(sentry::protocol::User { email: Some("a@b.c".into()), ..Default::default() });
        e.extra.insert("body".into(), "secret".into());
        let e = scrub(e);
        assert!(e.request.is_none() && e.user.is_none() && e.extra.is_empty());
    }
}
