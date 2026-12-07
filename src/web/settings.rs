use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{
        content::Form,
        error::{SeeOther, see_other},
        page, route,
    },
    view::{View, view},
};
use uuid::Uuid;

use crate::{
    auth::{current, hash_password, verify_password},
    models::Journal,
    state::{config, pool},
    views::common::{flash_url, fmt_day_year},
};

#[derive(Debug, Deserialize)]
pub struct ProfileForm {
    pub display_name: String,
    pub timezone: String,
}

#[derive(Debug, Deserialize)]
pub struct PreferencesForm {
    pub week_start: Option<i16>,
    pub default_view_mode: Option<String>,
    pub vim_mode: Option<String>,
    pub spellcheck: Option<String>,
    pub link_format: Option<String>,
    pub auto_update_links: Option<String>,
    pub reading_goal: Option<i32>,
    pub default_journal_id: Option<String>,
    pub reminders_enabled: Option<String>,
    pub evening_nudge: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PasswordForm {
    pub current_password: String,
    pub new_password: String,
    pub confirm_password: String,
}

#[derive(Debug, Deserialize)]
pub struct EmptyForm {}

const TIMEZONES: [&str; 12] = [
    "UTC",
    "America/Los_Angeles",
    "America/Denver",
    "America/Chicago",
    "America/New_York",
    "Europe/London",
    "Europe/Berlin",
    "Europe/Lisbon",
    "Asia/Kolkata",
    "Asia/Singapore",
    "Asia/Tokyo",
    "Australia/Sydney",
];

fn parse_uuid(value: Option<&str>) -> Option<Uuid> {
    value
        .filter(|value| !value.trim().is_empty())
        .and_then(|value| Uuid::parse_str(value.trim()).ok())
}

#[page("/(app)/settings")]
pub async fn settings_page(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let journals: Vec<Journal> =
        sqlx::query_as("SELECT * FROM journals WHERE user_id=$1 ORDER BY sort_order, name")
            .bind(user.id)
            .fetch_all(pool)
            .await?;
    let session_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM sessions WHERE user_id=$1 AND expires_at > now()")
            .bind(user.id)
            .fetch_one(pool)
            .await?;
    let media_count: i64 = sqlx::query_scalar("SELECT count(*) FROM media WHERE user_id=$1")
        .bind(user.id)
        .fetch_one(pool)
        .await?;
    let note_count: i64 = sqlx::query_scalar("SELECT count(*) FROM notes WHERE user_id=$1")
        .bind(user.id)
        .fetch_one(pool)
        .await?;
    let last_backup = match user.last_backup_at {
        Some(date) => fmt_day_year(date.date_naive()),
        None => "never".to_owned(),
    };
    let storage_ready = config(cx).storage.configured();
    let journal_ready = config(cx).journal_key != [0; 32];
    let max_mb = config(cx).upload_max_bytes / (1024 * 1024);

    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div>
                        <div class="pf-eyebrow">"prefill / Settings"</div>
                        <h1 class="pf-page-title display">"Settings"</h1>
                        <p class="pf-page-sub">"Account, writing preferences, encryption and the data you can take with you."</p>
                    </div>
                    <div class="pf-actions"><span class="pf-badge">"v1.0"</span></div>
                </div>

                <div class="pf-settings-nav">
                    <a href="#account">"Account"</a>
                    <a href="#preferences">"Preferences"</a>
                    <a href="#editor">"Editor"</a>
                    <a href="#files">"Files & links"</a>
                    <a href="#journal">"Journal"</a>
                    <a href="#reminders">"Reminders"</a>
                    <a href="#hotkeys">"Hotkeys"</a>
                    <a href="#data">"Data & encryption"</a>
                </div>

                <section class="pf-card" id="account" style="margin-bottom:18px">
                    <div class="pf-card-head"><span class="pf-card-title">"Account"</span><span class="tiny muted">(format!("{} active session{}", session_count, if session_count == 1 { "" } else { "s" }))</span></div>
                    <form method="post" action="/settings/profile" class="pf-form">
                        <div class="pf-field-row"><label for="set-name">"Display name"</label><div class="value"><input id="set-name" class="pf-input" name="display_name" value=(user.display_name.as_str()) maxlength="120" required="true"></div></div>
                        <div class="pf-field-row"><label for="set-email">"Email"</label><div class="value"><input id="set-email" class="pf-input" value=(user.email.as_str()) disabled="true"><span class="hint">"Sign-in address. Password reset goes through Resend."</span></div></div>
                        <div class="pf-field-row">
                            <label for="set-tz">"Time zone"</label>
                            <div class="value"><select id="set-tz" class="pf-select" name="timezone">
                                for zone in TIMEZONES {
                                    <option value=(zone) if user.timezone == zone { selected="true" }>(zone)</option>
                                }
                                <option value=(user.timezone.as_str()) if !TIMEZONES.contains(&user.timezone.as_str()) { selected="true" }>(user.timezone.as_str())</option>
                            </select></div>
                        </div>
                        <div class="row between"><span class="hint">"Used for today, due dates and the journal calendar."</span><button class="pf-btn primary" type="submit">"Save profile"</button></div>
                    </form>
                    <div class="pf-divider"></div>
                    <form method="post" action="/settings/password" class="pf-form">
                        <div class="pf-field-row"><label for="set-current">"Current password"</label><div class="value"><input id="set-current" class="pf-input" type="password" name="current_password" required="true" autocomplete="current-password"></div></div>
                        <div class="pf-field-row"><label for="set-new">"New password"</label><div class="value"><input id="set-new" class="pf-input" type="password" name="new_password" minlength="10" maxlength="200" required="true" autocomplete="new-password"><input class="pf-input" type="password" name="confirm_password" minlength="10" maxlength="200" required="true" placeholder="Repeat new password" autocomplete="new-password" aria-label="Confirm new password"></div></div>
                        <div class="row between"><span class="hint">"At least 10 characters. Other sessions are kept."</span><button class="pf-btn" type="submit">"Change password"</button></div>
                    </form>
                    <div class="pf-divider"></div>
                    <form method="post" action="/settings/sessions/revoke">
                        <div class="row between"><span class="small muted">"Sign out every other browser session."</span><button class="pf-btn danger sm" type="submit">"Sign out other sessions"</button></div>
                    </form>
                </section>

                <section class="pf-card" id="preferences" style="margin-bottom:18px">
                    <div class="pf-card-head"><span class="pf-card-title">"Preferences"</span><span class="tiny muted">"saved to your account"</span></div>
                    <form method="post" action="/settings/preferences" class="pf-form">
                        <div class="pf-field-row">
                            <label for="set-week">"Week starts"</label>
                            <div class="value"><select id="set-week" class="pf-select" name="week_start">
                                for (value, label) in [(0, "Sunday"), (1, "Monday"), (6, "Saturday")] {
                                    <option value=(value.to_string()) if user.week_start == value { selected="true" }>(label)</option>
                                }
                            </select></div>
                        </div>
                        <div class="pf-field-row">
                            <label for="set-view">"Default note view"</label>
                            <div class="value"><select id="set-view" class="pf-select" name="default_view_mode">
                                for (value, label) in [("live", "Live preview"), ("source", "Markdown source"), ("reading", "Reading")] {
                                    <option value=(value) if user.default_view_mode == value { selected="true" }>(label)</option>
                                }
                            </select></div>
                        </div>
                        <div class="pf-field-row">
                            <label for="set-links">"Link format"</label>
                            <div class="value"><select id="set-links" class="pf-select" name="link_format">
                                <option value="wikilink" if user.link_format == "wikilink" { selected="true" }>"[[Wikilinks]]"</option>
                                <option value="markdown" if user.link_format == "markdown" { selected="true" }>"Markdown links"</option>
                            </select><span class="hint">"Wikilinks resolve by title and build the graph."</span></div>
                        </div>
                        <div class="pf-field-row">
                            <label for="set-goal">"Reading goal"</label>
                            <div class="value"><input id="set-goal" class="pf-input" type="number" name="reading_goal" min="1" max="999" value=(user.reading_goal.to_string()) style="max-width:100px"><span class="hint">"books per year"</span></div>
                        </div>
                        <div class="pf-field-row">
                            <label>"Editor"</label>
                            <div class="value">
                                <label class="pf-checkline"><input type="checkbox" name="vim_mode" value="true" if user.vim_mode { checked="true" }>" Vim mode"</label>
                                <label class="pf-checkline"><input type="checkbox" name="spellcheck" value="true" if user.spellcheck { checked="true" }>" Spellcheck"</label>
                                <label class="pf-checkline"><input type="checkbox" name="auto_update_links" value="true" if user.auto_update_links { checked="true" }>" Update links on rename"</label>
                            </div>
                        </div>
                        <div class="pf-field-row">
                            <label for="set-journal">"Default journal"</label>
                            <div class="value"><select id="set-journal" class="pf-select" name="default_journal_id">
                                <option value="">"None"</option>
                                for journal in &journals {
                                    <option value=(journal.id.to_string()) if user.default_journal_id == Some(journal.id) { selected="true" }>(journal.name.as_str())</option>
                                }
                            </select></div>
                        </div>
                        <div class="pf-field-row">
                            <label>"Reminders"</label>
                            <div class="value">
                                <label class="pf-checkline"><input type="checkbox" name="reminders_enabled" value="true" if user.reminders_enabled { checked="true" }>" Evening nudge"</label>
                                <input class="pf-input" type="time" name="evening_nudge" value=(user.evening_nudge.map(|time| time.format("%H:%M").to_string()).unwrap_or_else(|| "21:30".to_owned())) aria-label="Evening nudge time" style="max-width:120px">
                            </div>
                        </div>
                        <div class="row between"><span class="hint">"Changes apply on the next page load."</span><button class="pf-btn primary" type="submit">"Save preferences"</button></div>
                    </form>
                </section>

                <section class="pf-card" id="editor" style="margin-bottom:18px">
                    <div class="pf-card-head"><span class="pf-card-title">"Editor & shortcuts"</span><span class="tiny muted">"current behaviour"</span></div>
                    <div class="pf-grid-2">
                        <div class="stack" style="gap:6px">
                            <div class="row between small"><span class="muted">"Format"</span><span>"Markdown · TipTap rich text"</span></div>
                            <div class="row between small"><span class="muted">"Saves"</span><span>"Autosave + ⌘S"</span></div>
                            <div class="row between small"><span class="muted">"Math"</span><span>"KaTeX inline and block"</span></div>
                            <div class="row between small"><span class="muted">"Code"</span><span>"Highlighted fenced blocks"</span></div>
                        </div>
                        <div class="stack" style="gap:6px">
                            <form method="post" action="/notes/quick">
                                <input type="hidden" name="kind" value="note">
                                <button class="pf-btn ghost sm" type="submit">"Try the editor"</button>
                            </form>
                            <a class="pf-btn ghost sm" href="/templates">"Manage templates"</a>
                        </div>
                    </div>
                </section>

                <section class="pf-card" id="files" style="margin-bottom:18px">
                    <div class="pf-card-head"><span class="pf-card-title">"Files & links"</span><span class="tiny muted">(format!("{} files", media_count))</span></div>
                    <div class="pf-grid-3">
                        <div class="stack" style="gap:4px">
                            <span class="small muted">"Storage"</span>
                            <span class="row" style="gap:5px"><span class=(if storage_ready { "pf-dot dot-green" } else { "pf-dot dot-amber" })></span>(if storage_ready { "R2 / S3 configured" } else { "Local fallback" })</span>
                            <span class="tiny muted">(format!("upload limit {} MB", max_mb))</span>
                        </div>
                        <div class="stack" style="gap:4px">
                            <span class="small muted">"Link format"</span>
                            <span>(if user.link_format == "wikilink" { "[[Wikilinks]]" } else { "Markdown links" })</span>
                            <span class="tiny muted">(if user.auto_update_links { "rename updates links" } else { "links stay literal" })</span>
                        </div>
                        <div class="stack" style="gap:4px">
                            <span class="small muted">"Library"</span>
                            <a class="pf-btn ghost sm" href="/files">"Open files"</a>
                        </div>
                    </div>
                </section>

                <section class="pf-card" id="journal" style="margin-bottom:18px">
                    <div class="pf-card-head"><span class="pf-card-title">"Journal"</span><span class="tiny muted">(format!("{} journal{}", journals.len(), if journals.len() == 1 { "" } else { "s" }))</span></div>
                    <div class="pf-grid-2">
                        <div class="stack" style="gap:4px">
                            <div class="row between small"><span class="muted">"Encryption key"</span><span class=(if journal_ready { "success" } else { "danger" })>(if journal_ready { "active" } else { "missing" })</span></div>
                            <div class="row between small"><span class="muted">"Cipher"</span><span>"AES-256-GCM"</span></div>
                            <div class="row between small"><span class="muted">"Body indexed"</span><span>"no"</span></div>
                        </div>
                        <div class="stack" style="gap:4px">
                            for journal in &journals {
                                <div class="row between small"><a href=(format!("/journal/{}", journal.id))>(journal.name.as_str())</a><span class="pf-badge">(if journal.is_locked { "passcode" } else { "open" })</span></div>
                            }
                            <a class="pf-btn ghost sm" href="/journal/setup">"Manage journals"</a>
                        </div>
                    </div>
                </section>

                <section class="pf-card" id="reminders" style="margin-bottom:18px">
                    <div class="pf-card-head"><span class="pf-card-title">"Reminders"</span><span class="tiny muted">(if user.reminders_enabled { "on" } else { "off" })</span></div>
                    <div class="pf-grid-2">
                        <div class="stack" style="gap:4px">
                            <div class="row between small"><span class="muted">"Evening nudge"</span><span>(user.evening_nudge.map(|time| time.format("%H:%M").to_string()).unwrap_or_else(|| "21:30".to_owned()))</span></div>
                            <div class="row between small"><span class="muted">"Delivery"</span><span>(if matches!(config(cx).email.transport, crate::config::EmailTransport::Resend) { "Resend email" } else { "log only" })</span></div>
                            <p class="tiny muted">"The worker checks every minute and sends at most one nudge per day when there are unfinished tasks or no journal entry."</p>
                        </div>
                        <div class="stack" style="gap:4px">
                            <a class="pf-btn ghost sm" href="#preferences">"Change time"</a>
                            <a class="pf-btn ghost sm" href="/inbox">"Triage inbox"</a>
                        </div>
                    </div>
                </section>

                <section class="pf-card" id="hotkeys" style="margin-bottom:18px">
                    <div class="pf-card-head"><span class="pf-card-title">"Hotkeys"</span><span class="tiny muted">"global"</span></div>
                    <div class="pf-grid-2">
                        <div class="pf-shortcut-grid">
                            <span>"Command palette"</span><span class="pf-kbd">"⌘K"</span>
                            <span>"Quick add"</span><span class="pf-kbd">"Q"</span>
                            <span>"Search"</span><span class="pf-kbd">"/"</span>
                            <span>"Save note"</span><span class="pf-kbd">"⌘S"</span>
                            <span>"Today"</span><span class="pf-kbd">"G T"</span>
                            <span>"Journal"</span><span class="pf-kbd">"G J"</span>
                        </div>
                        <div class="pf-shortcut-grid">
                            <span>"Triage next"</span><span class="pf-kbd">"J"</span>
                            <span>"Triage prev"</span><span class="pf-kbd">"K"</span>
                            <span>"Delete item"</span><span class="pf-kbd">"X"</span>
                            <span>"Inbox"</span><span class="pf-kbd">"G I"</span>
                            <span>"New note"</span><span class="pf-kbd">"N"</span>
                            <span>"Close overlay"</span><span class="pf-kbd">"Esc"</span>
                        </div>
                    </div>
                </section>

                <section class="pf-card" id="data">
                    <div class="pf-card-head"><span class="pf-card-title">"Data & encryption"</span><span class="tiny muted">(format!("last backup: {last_backup}"))</span></div>
                    <div class="pf-grid-2" style="align-items:start">
                        <div class="stack" style="gap:8px">
                            <div class="row" style="gap:6px"><span class="icon icon-sm success">"verified_user"</span><strong>"Encrypted at rest"</strong></div>
                            <p class="small muted" style="margin:0">"Journal entries are AES-256-GCM encrypted. Session tokens and reset tokens are hashed. All queries are scoped by user id."</p>
                            <div class="row wrap" style="gap:6px">
                                <a class="pf-btn primary" href="/export/all"><span class="icon icon-sm">"download"</span>"Export everything (.zip)"</a>
                                <a class="pf-btn ghost" href="/export/json"><span class="icon icon-sm">"data_object"</span>"JSON only"</a>
                            </div>
                            <span class="tiny muted">(format!("notes: {} · files: {} · journals: {}", note_count, media_count, journals.len()))</span>
                        </div>
                        <div class="stack" style="gap:10px">
                            <div class="pf-card compact">
                                <div class="small"><strong>"Import Obsidian vault"</strong></div>
                                <form method="post" action="/import/obsidian" enctype="multipart/form-data" class="row" style="gap:4px;margin-top:4px">
                                    <input class="pf-input" type="file" name="file" accept=".zip,application/zip" required="true" aria-label="Obsidian zip">
                                    <button class="pf-btn sm" type="submit">"Import"</button>
                                </form>
                            </div>
                            <div class="pf-card compact">
                                <div class="small"><strong>"Import Todoist / TickTick CSV"</strong></div>
                                <form method="post" action="/import/todoist" enctype="multipart/form-data" class="row" style="gap:4px;margin-top:4px">
                                    <input class="pf-input" type="file" name="file" accept=".csv,text/csv" required="true" aria-label="Task CSV">
                                    <button class="pf-btn sm" type="submit">"Import"</button>
                                </form>
                            </div>
                            <div class="pf-card compact">
                                <div class="small"><strong>"Import StoryGraph CSV"</strong></div>
                                <form method="post" action="/import/storygraph" enctype="multipart/form-data" class="row" style="gap:4px;margin-top:4px">
                                    <input class="pf-input" type="file" name="file" accept=".csv,text/csv" required="true" aria-label="StoryGraph CSV">
                                    <button class="pf-btn sm" type="submit">"Import"</button>
                                </form>
                            </div>
                            <div class="pf-card compact">
                                <div class="small"><strong>"Import Day One"</strong></div>
                                <form method="post" action="/import/dayone" enctype="multipart/form-data" class="row" style="gap:4px;margin-top:4px">
                                    <input class="pf-input" type="file" name="file" accept=".zip,.json,application/zip,application/json" required="true" aria-label="Day One export">
                                    <button class="pf-btn sm" type="submit">"Import"</button>
                                </form>
                            </div>
                        </div>
                    </div>
                </section>
            </div>

            <aside class="pf-context" aria-label="Settings context">
                <div class="pf-context-head"><span>"ACCOUNT"</span><span class="tiny muted">"private"</span></div>
                <div class="pf-context-section">
                    <h3>"Profile"</h3>
                    <div class="pf-card compact">
                        <div class="row" style="gap:8px"><span class="pf-avatar">(crate::views::common::initials(&user.email, &user.display_name))</span><div class="stack" style="gap:1px"><strong class="truncate">(user.display_name.as_str())</strong><span class="tiny muted truncate">(user.email.as_str())</span></div></div>
                    </div>
                </div>
                <div class="pf-context-section">
                    <h3>"On this page"</h3>
                    <div class="pf-card compact stack" style="gap:3px">
                        <a href="#account" class="small">"Account"</a>
                        <a href="#preferences" class="small">"Preferences"</a>
                        <a href="#files" class="small">"Files & links"</a>
                        <a href="#data" class="small">"Data & encryption"</a>
                    </div>
                </div>
                <div class="pf-context-section">
                    <h3>"Danger zone"</h3>
                    <div class="pf-card compact">
                        <p class="small muted" style="margin:0">"There is no self-service account deletion in this build. Export your data first; an operator can remove the account."</p>
                    </div>
                </div>
            </aside>
        </div>
    })
}

#[route(POST "/(app)/settings/profile")]
pub async fn save_profile(cx: &Cx, Form(form): Form<ProfileForm>) -> Result<SeeOther> {
    let name = form.display_name.trim();
    if name.is_empty() {
        return Ok(see_other(flash_url(
            "/settings",
            None,
            Some("A display name is required."),
        )));
    }
    let timezone = form.timezone.trim();
    if timezone.parse::<chrono_tz::Tz>().is_err() {
        return Ok(see_other(flash_url(
            "/settings",
            None,
            Some("Choose a valid time zone."),
        )));
    }
    sqlx::query("UPDATE users SET display_name=$2, timezone=$3, updated_at=now() WHERE id=$1")
        .bind(current(cx).id)
        .bind(name.chars().take(120).collect::<String>())
        .bind(timezone)
        .execute(pool(cx))
        .await?;
    Ok(see_other(flash_url(
        "/settings",
        Some("Profile saved"),
        None,
    )))
}

#[route(POST "/(app)/settings/preferences")]
pub async fn save_preferences(cx: &Cx, Form(form): Form<PreferencesForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let week_start = form.week_start.unwrap_or(0).clamp(0, 6);
    let view_mode = match form.default_view_mode.as_deref() {
        Some("source") => "source",
        Some("reading") => "reading",
        _ => "live",
    };
    let link_format = if form.link_format.as_deref() == Some("markdown") {
        "markdown"
    } else {
        "wikilink"
    };
    let journal = parse_uuid(form.default_journal_id.as_deref());
    let journal = if let Some(id) = journal {
        sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM journals WHERE id=$1 AND user_id=$2)",
        )
        .bind(id)
        .bind(user.id)
        .fetch_one(pool)
        .await?
        .then_some(id)
    } else {
        None
    };
    let nudge = form
        .evening_nudge
        .as_deref()
        .and_then(|value| chrono::NaiveTime::parse_from_str(value.trim(), "%H:%M").ok())
        .unwrap_or_else(|| chrono::NaiveTime::from_hms_opt(21, 30, 0).unwrap_or_default());
    sqlx::query(
        "UPDATE users SET week_start=$2, default_view_mode=$3, vim_mode=$4, spellcheck=$5,
            link_format=$6, auto_update_links=$7, reading_goal=$8, default_journal_id=$9,
            reminders_enabled=$10, evening_nudge=$11, updated_at=now() WHERE id=$1",
    )
    .bind(user.id)
    .bind(week_start)
    .bind(view_mode)
    .bind(form.vim_mode.as_deref() == Some("true"))
    .bind(form.spellcheck.as_deref() == Some("true"))
    .bind(link_format)
    .bind(form.auto_update_links.as_deref() == Some("true"))
    .bind(form.reading_goal.unwrap_or(12).clamp(1, 999))
    .bind(journal)
    .bind(form.reminders_enabled.as_deref() == Some("true"))
    .bind(nudge)
    .execute(pool)
    .await?;
    Ok(see_other(flash_url(
        "/settings",
        Some("Preferences saved"),
        None,
    )))
}

#[route(POST "/(app)/settings/password")]
pub async fn change_password(cx: &Cx, Form(form): Form<PasswordForm>) -> Result<SeeOther> {
    let user = current(cx);
    if !verify_password(&user.password_hash, &form.current_password) {
        return Ok(see_other(flash_url(
            "/settings",
            None,
            Some("The current password is not correct."),
        )));
    }
    if form.new_password.chars().count() < 10 {
        return Ok(see_other(flash_url(
            "/settings",
            None,
            Some("New passwords need at least ten characters."),
        )));
    }
    if form.new_password != form.confirm_password {
        return Ok(see_other(flash_url(
            "/settings",
            None,
            Some("The new passwords do not match."),
        )));
    }
    let hash = hash_password(&form.new_password).map_err(|_| {
        topcoat::router::error::internal_server_error(std::io::Error::other(
            "password hashing failed",
        ))
    })?;
    sqlx::query("UPDATE users SET password_hash=$2, updated_at=now() WHERE id=$1")
        .bind(user.id)
        .bind(hash)
        .execute(pool(cx))
        .await?;
    Ok(see_other(flash_url(
        "/settings",
        Some("Password changed"),
        None,
    )))
}

#[route(POST "/(app)/settings/sessions/revoke")]
pub async fn revoke_sessions(cx: &Cx, Form(_form): Form<EmptyForm>) -> Result<SeeOther> {
    let user = current(cx);
    let current_session = crate::auth::session_id(cx);
    sqlx::query("DELETE FROM sessions WHERE user_id=$1 AND id != $2")
        .bind(user.id)
        .bind(current_session)
        .execute(pool(cx))
        .await?;
    Ok(see_other(flash_url(
        "/settings",
        Some("Other sessions signed out"),
        None,
    )))
}
