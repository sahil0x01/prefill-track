use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{
        content::Form,
        error::{SeeOther, see_other},
        header, request, route,
    },
};

use crate::{
    auth::current,
    services::quick_add::{QuickTarget, execute},
    state::{config, pool},
    views::common::flash_url,
};

#[derive(Debug, Deserialize)]
pub struct QuickAddForm {
    pub text: String,
    pub target: Option<String>,
    pub redirect: Option<String>,
}

pub fn safe_return(value: Option<&str>, fallback: &str) -> String {
    match value.map(str::trim) {
        Some(path) if path.starts_with('/') && !path.starts_with("//") => path.to_owned(),
        _ => fallback.to_owned(),
    }
}

fn referer_path(cx: &Cx) -> String {
    let referer = request::headers(cx)
        .get(header::REFERER)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    if let Some(rest) = referer.split("://").nth(1) {
        if let Some((_host, path)) = rest.split_once('/') {
            let path = format!("/{path}");
            if path.starts_with('/') && !path.starts_with("//") {
                return path;
            }
        }
    }
    "/".to_owned()
}

#[route(POST "/(app)/quick-add")]
pub async fn quick_add(cx: &Cx, Form(form): Form<QuickAddForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let target = QuickTarget::parse(form.target.as_deref());
    let fallback = referer_path(cx);
    let return_to = safe_return(form.redirect.as_deref(), &fallback);
    match execute(
        pool,
        &config(cx).journal_key,
        user,
        Some(form.target.as_deref().unwrap_or(target.label())),
        &form.text,
    )
    .await
    {
        Ok(result) => Ok(see_other(flash_url(
            &result.redirect,
            Some(&result.toast),
            None,
        ))),
        Err(error) => Ok(see_other(flash_url(
            &return_to,
            None,
            Some(&error.to_string()),
        ))),
    }
}
