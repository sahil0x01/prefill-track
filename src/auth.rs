use chrono::{DateTime, Duration, Utc};
use sqlx::PgPool;
use topcoat::{
    Result,
    context::Cx,
    cookie::{Cookie, Cookies, SameSite, cookies, time::Duration as CookieDuration},
    router::{
        Body, Next,
        error::{SeeOther, see_other},
        layer,
        request::{self, headers},
        response::{IntoResponse, Response},
    },
};
use uuid::Uuid;

use crate::{
    config::{Config, random_token},
    crypto::token_hash,
    models::User,
};

pub const SESSION_COOKIE: &str = "prefill_session";
pub const SESSION_DAYS: i64 = 30;

#[derive(Debug, Clone)]
pub struct CurrentUser(pub User);

#[derive(Debug, Clone, Copy)]
pub struct SessionInfo(pub Uuid);

pub fn current(cx: &Cx) -> &User {
    &topcoat::context::context::<CurrentUser>(cx).0
}

pub fn session_id(cx: &Cx) -> Uuid {
    topcoat::context::context::<SessionInfo>(cx).0
}

pub fn current_optional(cx: &Cx) -> Option<&User> {
    topcoat::context::try_context::<CurrentUser>(cx).map(|u| &u.0)
}

pub async fn session_user(pool: &PgPool, token: &str) -> Result<Option<(User, Uuid)>> {
    let hash = token_hash(token);
    let session: Option<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT s.id, s.user_id FROM sessions s
         WHERE s.token_hash = $1 AND s.expires_at > now()",
    )
    .bind(hash.as_slice())
    .fetch_optional(pool)
    .await?;

    let Some((session_id, user_id)) = session else {
        return Ok(None);
    };

    let user: Option<User> = sqlx::query_as("SELECT * FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_optional(pool)
        .await?;
    Ok(user.map(|user| (user, session_id)))
}

pub async fn user_from_cookies(cx: &Cx, pool: &PgPool) -> Result<Option<(User, Uuid)>> {
    let Some(cookie) = cookies(cx).get(SESSION_COOKIE) else {
        return Ok(None);
    };
    session_user(pool, cookie.value()).await
}

pub fn set_session_cookie(cx: &Cx, token: &str, config: &Config) {
    cookies(cx).add(
        Cookie::build((SESSION_COOKIE, token.to_owned()))
            .path("/")
            .http_only(true)
            .same_site(SameSite::Lax)
            .secure(config.cookie_secure)
            .max_age(CookieDuration::days(SESSION_DAYS))
            .build(),
    );
}

pub fn clear_session_cookie(cx: &Cx, config: &Config) {
    cookies(cx).remove(
        Cookie::build((SESSION_COOKIE, ""))
            .path("/")
            .http_only(true)
            .same_site(SameSite::Lax)
            .secure(config.cookie_secure)
            .build(),
    );
}

pub async fn start_session(
    pool: &PgPool,
    user_id: Uuid,
    user_agent: &str,
) -> Result<(String, Uuid)> {
    let token = random_token();
    let hash = token_hash(&token);
    let expires = Utc::now() + Duration::days(SESSION_DAYS);
    let user_agent: String = user_agent.chars().take(300).collect();
    let session_id: Uuid = sqlx::query_scalar(
        "INSERT INTO sessions (user_id, token_hash, user_agent, expires_at)
         VALUES ($1, $2, $3, $4) RETURNING id",
    )
    .bind(user_id)
    .bind(hash.as_slice())
    .bind(&user_agent)
    .bind(expires)
    .fetch_one(pool)
    .await?;
    let _ = sqlx::query("DELETE FROM sessions WHERE user_id = $1 AND expires_at <= now()")
        .bind(user_id)
        .execute(pool)
        .await;
    Ok((token, session_id))
}

pub async fn end_session(pool: &PgPool, session_id: Uuid) -> Result<()> {
    sqlx::query("DELETE FROM sessions WHERE id = $1")
        .bind(session_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub fn hash_password(password: &str) -> Result<String> {
    use argon2::{
        Argon2, PasswordHasher,
        password_hash::{SaltString, rand_core::OsRng},
    };
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|error| topcoat::Error::msg(format!("password hash failed: {error}")))
}

pub fn verify_password(hash: &str, password: &str) -> bool {
    use argon2::{Argon2, PasswordHash, PasswordVerifier};
    PasswordHash::new(hash)
        .map(|parsed| {
            Argon2::default()
                .verify_password(password.as_bytes(), &parsed)
                .is_ok()
        })
        .unwrap_or(false)
}

/// Returns the retry-after instant when a key is currently locked.
pub async fn throttle_lock(pool: &PgPool, key: &str) -> Result<Option<DateTime<Utc>>> {
    let row: Option<(Option<DateTime<Utc>>,)> =
        sqlx::query_as("SELECT locked_until FROM auth_throttle WHERE id = $1")
            .bind(key)
            .fetch_optional(pool)
            .await?;
    Ok(row.and_then(|(locked,)| locked).filter(|locked| *locked > Utc::now()))
}

pub async fn record_failure(pool: &PgPool, key: &str) -> Result<()> {
    let mut tx = pool.begin().await?;
    let row: Option<(i32, DateTime<Utc>, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT attempts, window_started, locked_until FROM auth_throttle WHERE id = $1 FOR UPDATE",
    )
    .bind(key)
    .fetch_optional(&mut *tx)
    .await?;

    let now = Utc::now();
    let (attempts, window_started, locked_until) = row.unwrap_or((0, now, None));
    let attempts = if now - window_started > Duration::minutes(15) {
        1
    } else {
        attempts + 1
    };
    let window_started = if now - window_started > Duration::minutes(15) {
        now
    } else {
        window_started
    };
    let locked_until = if attempts >= 8 {
        Some(now + Duration::minutes(2))
    } else {
        locked_until.filter(|locked| *locked > now)
    };

    sqlx::query(
        "INSERT INTO auth_throttle (id, attempts, window_started, locked_until)
         VALUES ($1, $2, $3, $4)
         ON CONFLICT (id) DO UPDATE SET attempts = $2, window_started = $3, locked_until = $4",
    )
    .bind(key)
    .bind(attempts)
    .bind(window_started)
    .bind(locked_until)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn clear_throttle(pool: &PgPool, key: &str) -> Result<()> {
    sqlx::query("DELETE FROM auth_throttle WHERE id = $1")
        .bind(key)
        .execute(pool)
        .await?;
    Ok(())
}

pub fn normalize_email(email: &str) -> String {
    email.trim().to_lowercase()
}

pub fn valid_email(email: &str) -> bool {
    static EMAIL_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let regex = EMAIL_RE.get_or_init(|| {
        regex::Regex::new(r"^[^@\s]{1,64}@[^@\s]{1,190}\.[^@\s]{2,63}$").expect("email regex")
    });
    email.len() <= 254 && regex.is_match(email) && !email.contains("..")
}

pub fn password_problem(password: &str) -> Option<&'static str> {
    if password.chars().count() < 12 {
        Some("Use at least 12 characters.")
    } else if password.chars().count() > 200 {
        Some("Use 200 characters or fewer.")
    } else if password.trim() != password {
        Some("Don't start or end the password with a space.")
    } else {
        None
    }
}

pub async fn create_user(
    pool: &PgPool,
    email: &str,
    password: &str,
    display_name: &str,
) -> Result<Option<User>> {
    let hash = hash_password(password)?;
    let mut tx = pool.begin().await?;
    let inserted: Option<User> = sqlx::query_as(
        "INSERT INTO users (email, password_hash, display_name)
         VALUES ($1, $2, $3)
         ON CONFLICT (email) DO NOTHING
         RETURNING *",
    )
    .bind(email)
    .bind(hash)
    .bind(display_name)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(user) = inserted else {
        tx.rollback().await.ok();
        return Ok(None);
    };

    sqlx::query("INSERT INTO journals (user_id, name, description, color) VALUES ($1, 'Personal', 'Private journal', 'dot-purple')")
        .bind(user.id)
        .execute(&mut *tx)
        .await?;
    let daily: Uuid = sqlx::query_scalar(
        "INSERT INTO folders (user_id, name, sort_order) VALUES ($1, 'Daily', 1) RETURNING id",
    )
    .bind(user.id)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO folders (user_id, name, sort_order) VALUES ($1, 'Templates', 2)",
    )
    .bind(user.id)
    .execute(&mut *tx)
    .await?;
    let personal: Uuid =
        sqlx::query_scalar("SELECT id FROM journals WHERE user_id = $1 AND name = 'Personal'")
            .bind(user.id)
            .fetch_one(&mut *tx)
            .await?;
    sqlx::query("UPDATE users SET default_journal_id = $2 WHERE id = $1")
        .bind(user.id)
        .bind(personal)
        .execute(&mut *tx)
        .await?;
    let _ = daily;
    let user: User = sqlx::query_as("SELECT * FROM users WHERE id = $1")
        .bind(user.id)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Some(user))
}

pub async fn user_by_email(pool: &PgPool, email: &str) -> Result<Option<User>> {
    Ok(sqlx::query_as("SELECT * FROM users WHERE email = $1")
        .bind(email)
        .fetch_optional(pool)
        .await?)
}

pub async fn create_reset_token(pool: &PgPool, user_id: Uuid) -> Result<String> {
    sqlx::query("DELETE FROM password_resets WHERE user_id = $1 AND used_at IS NULL")
        .bind(user_id)
        .execute(pool)
        .await?;
    let token = random_token();
    let hash = token_hash(&token);
    sqlx::query(
        "INSERT INTO password_resets (user_id, token_hash, expires_at)
         VALUES ($1, $2, now() + interval '30 minutes')",
    )
    .bind(user_id)
    .bind(hash.as_slice())
    .execute(pool)
    .await?;
    Ok(token)
}

pub async fn consume_reset_token(pool: &PgPool, token: &str, new_password: &str) -> Result<bool> {
    let hash = token_hash(token);
    let mut tx = pool.begin().await?;
    let user_id: Option<Uuid> = sqlx::query_scalar(
        "UPDATE password_resets SET used_at = now()
         WHERE token_hash = $1 AND used_at IS NULL AND expires_at > now()
         RETURNING user_id",
    )
    .bind(hash.as_slice())
    .fetch_optional(&mut *tx)
    .await?;
    let Some(user_id) = user_id else {
        tx.rollback().await.ok();
        return Ok(false);
    };
    let password_hash = hash_password(new_password)?;
    sqlx::query("UPDATE users SET password_hash = $2, updated_at = now() WHERE id = $1")
        .bind(user_id)
        .bind(password_hash)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM sessions WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(true)
}

pub async fn log_activity(
    pool: &PgPool,
    user_id: Uuid,
    kind: &str,
    title: &str,
    detail: &str,
    entity_type: Option<&str>,
    entity_id: Option<Uuid>,
) {
    let result = sqlx::query(
        "INSERT INTO activity_events (user_id, kind, title, detail, entity_type, entity_id)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(user_id)
    .bind(kind)
    .bind(title)
    .bind(detail)
    .bind(entity_type)
    .bind(entity_id)
    .execute(pool)
    .await;
    if let Err(error) = result {
        tracing::warn!("failed to record activity: {error}");
    }
}

/// The signed-in user's session, looked up directly for routes outside the app group.
pub async fn require_session(cx: &Cx, pool: &PgPool) -> Result<(User, Uuid)> {
    let Some((user, session_id)) = user_from_cookies(cx, pool).await? else {
        return Err(unauthorized().into());
    };
    Ok((user, session_id))
}

pub fn unauthorized() -> SeeOther {
    see_other("/login")
}

#[layer("/(app)")]
pub async fn require_login(cx: &Cx, body: Body, next: Next<'_>) -> Result<Response> {
    let state = crate::state::state(cx);
    match user_from_cookies(cx, &state.pool).await? {
        Some((user, session_id)) => {
            let cx = cx.with_many((CurrentUser(user), SessionInfo(session_id)));
            next.run(&cx, body).await
        }
        None => {
            let target = request::uri(cx)
                .path_and_query()
                .map(|value| value.as_str())
                .unwrap_or("/");
            let user_agent = headers(cx)
                .get("user-agent")
                .and_then(|value| value.to_str().ok())
                .unwrap_or("");
            let _ = user_agent;
            let login = format!(
                "/login?next={}",
                urlencoding::encode(target).to_string()
            );
            Ok(see_other(login).into_response(cx)?)
        }
    }
}
