use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    cookie::{Cookies, cookies},
    router::{
        content::Form,
        error::{SeeOther, see_other},
        page,
        request::{self, client_ip},
        route,
    },
    view::{View, view},
};

use crate::{
    auth::{
        self, SESSION_COOKIE, clear_session_cookie, normalize_email, password_problem,
        record_failure, set_session_cookie, throttle_lock, valid_email,
    },
    state::{config, pool, state},
    views::common::query,
};

#[derive(Debug, Deserialize, Default)]
struct LoginQuery {
    next: Option<String>,
    error: Option<String>,
    email: Option<String>,
    reset: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LoginForm {
    email: String,
    password: String,
    next: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SignupForm {
    email: String,
    password: String,
}

#[derive(Debug, Deserialize)]
struct ForgotForm {
    email: String,
}

#[derive(Debug, Deserialize)]
struct ResetForm {
    token: String,
    password: String,
    confirm: String,
}

#[derive(Debug, Deserialize, Default)]
struct ForgotQuery {
    sent: Option<String>,
    email: Option<String>,
    error: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
struct ResetQuery {
    token: Option<String>,
    error: Option<String>,
}

fn login_error(code: Option<&str>) -> Option<&'static str> {
    match code {
        Some("missing") => Some("Enter your email and password."),
        Some("invalid") => Some("That email and password don't match. Try again."),
        Some("throttled") => Some("Too many attempts. Try again in a couple of minutes."),
        Some("expired") => Some("Your session ended. Sign in to continue."),
        _ => None,
    }
}

fn signup_error(code: Option<&str>) -> Option<&'static str> {
    match code {
        Some("exists") => Some("An account with this email already exists. Sign in instead."),
        Some("email") => Some("Enter a valid email."),
        Some("password") => {
            Some("Use at least 12 characters, without spaces at either end.")
        }
        _ => None,
    }
}

fn safe_next(next: Option<&str>) -> String {
    match next.map(str::trim) {
        Some(value)
            if value.starts_with('/')
                && !value.starts_with("//")
                && !value.starts_with("/login")
                && !value.starts_with("/signup") =>
        {
            value.to_owned()
        }
        _ => "/".to_owned(),
    }
}

fn login_redirect(query: &LoginQuery, code: &str) -> SeeOther {
    let mut url = format!(
        "/login?error={}",
        urlencoding::encode(code)
    );
    if let Some(email) = &query.email {
        url.push_str("&email=");
        url.push_str(&urlencoding::encode(email));
    }
    if let Some(next) = &query.next {
        url.push_str("&next=");
        url.push_str(&urlencoding::encode(next));
    }
    see_other(url)
}

#[page("/(auth)/login")]
pub async fn login(cx: &Cx) -> Result<impl View> {
    if auth::current_optional(cx).is_some() {
        return Err(see_other("/").into());
    }
    let query: LoginQuery = query(cx);
    let next = query.next.clone().unwrap_or_default();
    Ok(view! {
        <div class="pf-auth-card">
            <div class="pf-eyebrow">"prefill / sign in"</div>
            <h1>"Sign in to prefill"</h1>
            <p class="sub">"Use the email you signed up with."</p>
            if query.reset.is_some() {
                <div class="pf-alert success" role="status">"Password saved. Sign in with the new one."</div>
            }
            if let Some(error) = login_error(query.error.as_deref()) {
                <div class="pf-form-error" role="alert" style="margin-bottom:14px">(error)</div>
            }
            <form method="post" action="/login" class="pf-form">
                <input type="hidden" name="next" value=(next)>
                <div class="pf-field pf-auth-field">
                    <label for="login-email">"Email"</label>
                    <input
                        class="pf-input"
                        type="email"
                        id="login-email"
                        name="email"
                        autocomplete="email"
                        required="true"
                        value=(query.email.unwrap_or_default())
                    >
                </div>
                <div class="pf-field pf-auth-field">
                    <label for="login-password">"Password"</label>
                    <div class="row" style="gap:4px">
                        <input
                            class="pf-input"
                            type="password"
                            id="login-password"
                            name="password"
                            autocomplete="current-password"
                            required="true"
                            data-password-input="true"
                        >
                        <button class="pf-btn icon-only" type="button" data-toggle-password="login-password" aria-label="Show password" aria-pressed="false">
                            <span class="icon icon-sm">"visibility"</span>
                        </button>
                    </div>
                </div>
                <div class="pf-auth-actions">
                    <button class="pf-btn primary" type="submit">"Sign in"</button>
                </div>
            </form>
            <div class="pf-auth-footer">
                <a href="/forgot-password">"Forgot password?"</a>
                <a href="/signup">"Create account"</a>
            </div>
            <div class="pf-auth-aside">
                <div class="line"><span class="pf-dot dot-green"></span><span>"Every call is server-rendered, every workspace private."</span></div>
                <div class="line"><span class="pf-dot dot-amber"></span><span>"Journal bodies are encrypted at rest with AES-256-GCM."</span></div>
                <div class="line"><span class="pf-dot dot-blue"></span><span>"Notes, tasks and books export at any time."</span></div>
            </div>
        </div>
        <div class="pf-auth-footer" style="justify-content:center">
            <span>"No account yet? "<a href="/signup">"Create one."</a></span>
        </div>
    })
}

#[route(POST "/(auth)/login")]
pub async fn login_submit(cx: &Cx, Form(form): Form<LoginForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let email = normalize_email(&form.email);
    let query = LoginQuery {
        next: form.next.clone(),
        email: Some(email.clone()),
        ..Default::default()
    };
    if email.is_empty() || form.password.is_empty() {
        return Ok(login_redirect(&query, "missing"));
    }
    if !valid_email(&email) {
        return Ok(login_redirect(&query, "invalid"));
    }
    let ip = client_ip(cx)
        .map(|ip| ip.to_string())
        .unwrap_or_else(|| "unknown".into());
    let throttle_key = format!("login:{email}:{ip}");
    if throttle_lock(pool, &throttle_key).await?.is_some() {
        return Ok(login_redirect(&query, "throttled"));
    }
    let Some(user) = auth::user_by_email(pool, &email).await? else {
        record_failure(pool, &throttle_key).await?;
        return Ok(login_redirect(&query, "invalid"));
    };
    if !auth::verify_password(&user.password_hash, &form.password) {
        record_failure(pool, &throttle_key).await?;
        return Ok(login_redirect(&query, "invalid"));
    }
    auth::clear_throttle(pool, &throttle_key).await?;
    let user_agent = request::headers(cx)
        .get("user-agent")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let (token, _session) = auth::start_session(pool, user.id, &user_agent).await?;
    set_session_cookie(cx, &token, config(cx));
    let next = safe_next(query.next.as_deref());
    Ok(see_other(next))
}

#[page("/(auth)/signup")]
pub async fn signup(cx: &Cx) -> Result<impl View> {
    if auth::current_optional(cx).is_some() {
        return Err(see_other("/").into());
    }
    let query: LoginQuery = query(cx);
    Ok(view! {
        <div class="pf-auth-card">
            <div class="pf-eyebrow">"prefill / create account"</div>
            <h1>"Create your workspace"</h1>
            <p class="sub">"One account, one private workspace. You can export everything at any time."</p>
            if let Some(error) = signup_error(query.error.as_deref()) {
                <div class="pf-form-error" role="alert" style="margin-bottom:14px">(error)</div>
            }
            <form method="post" action="/signup" class="pf-form" data-signup-form="true">
                <div class="pf-field pf-auth-field">
                    <label for="signup-email">"Email"</label>
                    <input
                        class="pf-input"
                        type="email"
                        id="signup-email"
                        name="email"
                        autocomplete="email"
                        required="true"
                        value=(query.email.unwrap_or_default())
                    >
                </div>
                <div class="pf-field pf-auth-field">
                    <label for="signup-password">"Password"</label>
                    <div class="row" style="gap:4px">
                        <input
                            class="pf-input"
                            type="password"
                            id="signup-password"
                            name="password"
                            autocomplete="new-password"
                            minlength="12"
                            required="true"
                            data-password-input="true"
                        >
                        <button class="pf-btn icon-only" type="button" data-toggle-password="signup-password" aria-label="Show password" aria-pressed="false">
                            <span class="icon icon-sm">"visibility"</span>
                        </button>
                    </div>
                    <div class="pf-hint">"At least 12 characters. A passphrase is easier to remember."</div>
                </div>
                <div class="pf-auth-actions">
                    <button class="pf-btn primary" type="submit">"Create account"</button>
                </div>
            </form>
            <div class="pf-auth-footer">
                <span>"Already have an account? "<a href="/login">"Sign in."</a></span>
            </div>
            <div class="pf-auth-aside">
                <div class="line"><span class="pf-dot dot-green"></span><span>"Your workspace starts empty. No demo rows, no mock data."</span></div>
                <div class="line"><span class="pf-dot dot-amber"></span><span>"Daily folders and a Personal journal are ready; everything else is yours to create."</span></div>
            </div>
        </div>
    })
}

fn signup_redirect(email: &str, code: &str) -> SeeOther {
    see_other(format!(
        "/signup?error={}&email={}",
        urlencoding::encode(code),
        urlencoding::encode(email)
    ))
}

#[route(POST "/(auth)/signup")]
pub async fn signup_submit(cx: &Cx, Form(form): Form<SignupForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let email = normalize_email(&form.email);
    if !valid_email(&email) {
        return Ok(signup_redirect(&email, "email"));
    }
    if password_problem(&form.password).is_some() {
        return Ok(signup_redirect(&email, "password"));
    }
    let display_name = email
        .split('@')
        .next()
        .unwrap_or("")
        .replace(['.', '_', '-'], " ");
    let display_name = display_name
        .split_whitespace()
        .map(|part| {
            let mut chars = part.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().collect::<String>() + chars.as_str())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ");
    let Some(user) = auth::create_user(pool, &email, &form.password, &display_name).await? else {
        return Ok(signup_redirect(&email, "exists"));
    };
    let user_agent = request::headers(cx)
        .get("user-agent")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let (token, _session) = auth::start_session(pool, user.id, &user_agent).await?;
    set_session_cookie(cx, &token, config(cx));
    auth::log_activity(
        pool,
        user.id,
        "account",
        "Created the workspace",
        "",
        None,
        None,
    )
    .await;
    Ok(see_other("/"))
}

#[page("/(auth)/forgot-password")]
pub async fn forgot(cx: &Cx) -> Result<impl View> {
    let query: ForgotQuery = query(cx);
    let sent = query.sent.as_deref() == Some("1");
    let error = query.error.as_deref() == Some("send");
    Ok(view! {
        <div class="pf-auth-card">
            <div class="pf-eyebrow">"prefill / reset password"</div>
            if sent {
                <h1>"Check your email"</h1>
                <p class="sub">
                    "If an account exists for "
                    <strong>(query.email.unwrap_or_default())</strong>
                    ", a reset link is on its way. It expires in 30 minutes."
                </p>
                <div class="pf-alert success" role="status">
                    <span class="icon icon-sm">"outgoing_mail"</span>
                    " The link can be used once."
                </div>
                <div class="pf-auth-actions">
                    <a class="pf-btn" href="/forgot-password">"Use a different email"</a>
                    <a class="pf-btn primary" href="/login">"Back to sign in"</a>
                </div>
            } else {
                <h1>"Reset your password"</h1>
                <p class="sub">"Enter your email. We'll send a link that expires in 30 minutes."</p>
                if error {
                    <div class="pf-form-error" role="alert" style="margin-bottom:14px">
                        "Couldn't send the link. Check your connection and try again."
                    </div>
                }
                <form method="post" action="/forgot-password" class="pf-form">
                    <div class="pf-field pf-auth-field">
                        <label for="forgot-email">"Email"</label>
                        <input class="pf-input" type="email" id="forgot-email" name="email" autocomplete="email" required="true">
                    </div>
                    <div class="pf-auth-actions">
                        <button class="pf-btn primary" type="submit">"Send reset link"</button>
                    </div>
                </form>
                <div class="pf-auth-footer">
                    <a href="/login">"Back to sign in"</a>
                    <a href="/signup">"Create account"</a>
                </div>
            }
        </div>
    })
}

#[route(POST "/(auth)/forgot-password")]
pub async fn forgot_submit(cx: &Cx, Form(form): Form<ForgotForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let email = normalize_email(&form.email);
    if !valid_email(&email) {
        return Ok(see_other(format!(
            "/forgot-password?sent=1&email={}",
            urlencoding::encode(&email)
        )));
    }
    let throttle_key = format!("forgot:{email}");
    if throttle_lock(pool, &throttle_key).await?.is_some() {
        return Ok(see_other(format!(
            "/forgot-password?sent=1&email={}",
            urlencoding::encode(&email)
        )));
    }
    record_failure(pool, &throttle_key).await?;
    if let Some(user) = auth::user_by_email(pool, &email).await? {
        let token = auth::create_reset_token(pool, user.id).await?;
        let reset_url = format!(
            "{}/reset-password?token={}",
            config(cx).base_url,
            urlencoding::encode(&token)
        );
        if state(cx)
            .mailer
            .send_password_reset(&email, &reset_url)
            .await
            .is_err()
        {
            return Ok(see_other(format!(
                "/forgot-password?error=send&email={}",
                urlencoding::encode(&email)
            )));
        }
    }
    Ok(see_other(format!(
        "/forgot-password?sent=1&email={}",
        urlencoding::encode(&email)
    )))
}

#[page("/(auth)/reset-password")]
pub async fn reset(cx: &Cx) -> Result<impl View> {
    let query: ResetQuery = query(cx);
    let token = query.token.unwrap_or_default();
    let error = query.error.as_deref();
    let error_message = match error {
        Some("invalid") => Some("This reset link has expired or was already used. Request a new one."),
        Some("password") => Some("Use at least 12 characters, without spaces at either end."),
        Some("confirm") => Some("The two passwords don't match."),
        _ => None,
    };
    Ok(view! {
        <div class="pf-auth-card">
            <div class="pf-eyebrow">"prefill / set password"</div>
            if token.is_empty() {
                <h1>"This link has expired"</h1>
                <p class="sub">"Reset links can only be used once. Request a new one."</p>
                <div class="pf-auth-actions">
                    <a class="pf-btn primary" href="/forgot-password">"Request new link"</a>
                    <a class="pf-btn" href="/login">"Back to sign in"</a>
                </div>
            } else {
                <h1>"Set a new password"</h1>
                <p class="sub">"Use at least 12 characters. Signing in again will end every other session."</p>
                if let Some(message) = error_message {
                    <div class="pf-form-error" role="alert" style="margin-bottom:14px">(message)</div>
                }
                <form method="post" action="/reset-password" class="pf-form">
                    <input type="hidden" name="token" value=(token)>
                    <div class="pf-field pf-auth-field">
                        <label for="reset-password">"New password"</label>
                        <input class="pf-input" type="password" id="reset-password" name="password" autocomplete="new-password" minlength="12" required="true" data-password-input="true">
                    </div>
                    <div class="pf-field pf-auth-field">
                        <label for="reset-confirm">"Confirm password"</label>
                        <input class="pf-input" type="password" id="reset-confirm" name="confirm" autocomplete="new-password" minlength="12" required="true">
                    </div>
                    <div class="pf-auth-actions">
                        <button class="pf-btn primary" type="submit">"Save password"</button>
                    </div>
                </form>
                <div class="pf-auth-footer">
                    <a href="/login">"Back to sign in"</a>
                </div>
            }
        </div>
    })
}

#[route(POST "/(auth)/reset-password")]
pub async fn reset_submit(cx: &Cx, Form(form): Form<ResetForm>) -> Result<SeeOther> {
    let token = form.token.trim();
    if token.is_empty() {
        return Ok(see_other("/reset-password?error=invalid"));
    }
    if form.password != form.confirm {
        return Ok(see_other(format!(
            "/reset-password?token={}&error=confirm",
            urlencoding::encode(token)
        )));
    }
    if password_problem(&form.password).is_some() {
        return Ok(see_other(format!(
            "/reset-password?token={}&error=password",
            urlencoding::encode(token)
        )));
    }
    let ok = auth::consume_reset_token(pool(cx), token, &form.password).await?;
    if !ok {
        return Ok(see_other("/reset-password?error=invalid"));
    }
    Ok(see_other("/login?reset=1"))
}

#[route(POST "/(app)/logout")]
pub async fn logout(cx: &Cx) -> Result<SeeOther> {
    if let Some(cookie) = cookies(cx).get(SESSION_COOKIE) {
        if let Some((_user, session_id)) = auth::session_user(pool(cx), cookie.value()).await? {
            auth::end_session(pool(cx), session_id).await?;
        }
    }
    clear_session_cookie(cx, config(cx));
    Ok(see_other("/login"))
}
