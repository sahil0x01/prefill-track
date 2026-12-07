use std::collections::HashMap;

use chrono::{Datelike, Duration, NaiveDate, Utc};
use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{
        StatusCode,
        content::{Form, Json},
        error::{SeeOther, see_other},
        page, path_param, route,
    },
    view::{View, view},
};
use uuid::Uuid;

use crate::{
    auth::{current, hash_password, record_failure, session_id, throttle_lock, verify_password},
    models::{Journal, JournalEntry, Media},
    services::journal::{
        NewEntry, create_entry, default_journal, is_unlocked, list_entries, load_entry, lock,
        prompt_for, save_entry, unlock,
    },
    state::{config, pool},
    views::common::{
        energy_label, flash_url, fmt_day, fmt_day_year, fmt_long_date, mood_label, query_value,
        relative_time, streak_for_dates, today_for, truncate_chars,
    },
};

path_param!(journal_id: Uuid else not_found);
path_param!(entry_id: Uuid else not_found);

#[derive(Debug, Deserialize)]
pub struct JournalForm {
    pub name: String,
    pub description: Option<String>,
    pub color: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct JournalSettingsForm {
    pub name: String,
    pub description: Option<String>,
    pub color: Option<String>,
    pub passcode: Option<String>,
    pub remove_lock: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UnlockForm {
    pub passcode: String,
}

#[derive(Debug, Deserialize)]
pub struct NewEntryForm {
    pub date: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SavePayload {
    pub markdown: String,
    pub title: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct EntryMetaForm {
    pub title: Option<String>,
    pub mood: Option<i16>,
    pub energy: Option<i16>,
    pub weather: Option<String>,
    pub location: Option<String>,
    pub tags: Option<String>,
    pub photo_media_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct MoodForm {
    pub mood: Option<i16>,
    pub redirect: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct EmptyForm {}

#[derive(Debug, Clone)]
struct DayCell {
    date: NaiveDate,
    entry: Option<Uuid>,
    mood: Option<i16>,
}

fn parse_uuid(value: Option<&str>) -> Option<Uuid> {
    value
        .filter(|value| !value.trim().is_empty())
        .and_then(|value| Uuid::parse_str(value.trim()).ok())
}

fn parse_month(value: Option<&str>, fallback: NaiveDate) -> NaiveDate {
    value
        .filter(|value| !value.trim().is_empty())
        .and_then(|value| NaiveDate::parse_from_str(&format!("{value}-01"), "%Y-%m-%d").ok())
        .unwrap_or_else(|| {
            NaiveDate::from_ymd_opt(fallback.year(), fallback.month(), 1).unwrap_or(fallback)
        })
}

fn month_grid(
    month: NaiveDate,
    week_start: i16,
    today: NaiveDate,
    entries: &[(NaiveDate, Uuid, Option<i16>)],
) -> Vec<Option<DayCell>> {
    let first = NaiveDate::from_ymd_opt(month.year(), month.month(), 1).unwrap_or(month);
    let offset = (first.weekday().num_days_from_sunday() as i16 - week_start).rem_euclid(7);
    let mut cells: Vec<Option<DayCell>> = vec![None; offset as usize];
    let next = if month.month() == 12 {
        NaiveDate::from_ymd_opt(month.year() + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(month.year(), month.month() + 1, 1)
    }
    .unwrap_or(first);
    let mut date = first;
    while date < next {
        let found = entries
            .iter()
            .find(|(entry_date, _, _)| *entry_date == date);
        cells.push(Some(DayCell {
            date,
            entry: found.map(|(_, id, _)| *id),
            mood: found.and_then(|(_, _, mood)| *mood),
        }));
        let _ = today;
        date += Duration::days(1);
    }
    while !cells.len().is_multiple_of(7) || cells.len() < 35 {
        cells.push(None);
    }
    cells
}

fn journal_key(cx: &Cx) -> [u8; 32] {
    config(cx).journal_key
}

async fn owned_journal(cx: &Cx, id: Uuid) -> Result<Option<Journal>> {
    Ok(
        sqlx::query_as("SELECT * FROM journals WHERE id=$1 AND user_id=$2")
            .bind(id)
            .bind(current(cx).id)
            .fetch_optional(pool(cx))
            .await?,
    )
}

async fn unlock_state(cx: &Cx, journal: &Journal) -> Result<bool> {
    if !journal.is_locked {
        return Ok(true);
    }
    Ok(is_unlocked(pool(cx), current(cx).id, journal.id, session_id(cx)).await?)
}

#[route(GET "/(app)/journal")]
pub async fn journal_home(cx: &Cx) -> Result<SeeOther> {
    let user = current(cx);
    match default_journal(pool(cx), user.id).await? {
        Some(id) => Ok(see_other(format!("/journal/{id}"))),
        None => Ok(see_other(flash_url("/journal/setup", None, None))),
    }
}

#[page("/(app)/journal/setup")]
pub async fn journal_setup(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let journals: Vec<Journal> =
        sqlx::query_as("SELECT * FROM journals WHERE user_id=$1 ORDER BY sort_order, name")
            .bind(user.id)
            .fetch_all(pool)
            .await?;

    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div><div class="pf-eyebrow">"Life / Journal"</div><h1 class="pf-page-title display">"Journals"</h1><p class="pf-page-sub">"A private, encrypted place for the day. One journal is enough for most; keep more if the contexts differ."</p></div>
                </div>
                if journals.is_empty() {
                    <div class="pf-empty page">
                        <span class="icon icon-lg muted">"auto_stories"</span>
                        <div class="pf-empty-title">"No journal yet"</div>
                        <p class="pf-empty-copy">"Create a journal. Entry bodies are encrypted with a key the database never sees in plaintext metadata."</p>
                    </div>
                }
                <section class="pf-card">
                    <div class="pf-card-head"><span class="pf-card-title">"Create a journal"</span></div>
                    <form method="post" action="/journals" class="pf-form">
                        <div class="pf-field-row"><label for="journal-name">"Name"</label><div class="value"><input id="journal-name" class="pf-input" name="name" required="true" maxlength="120" placeholder="Journal"></div></div>
                        <div class="pf-field-row"><label for="journal-desc">"Description"</label><div class="value"><input id="journal-desc" class="pf-input" name="description" maxlength="1000" placeholder="Optional"></div></div>
                        <div class="pf-field-row"><label for="journal-color">"Color"</label><div class="value"><select id="journal-color" class="pf-select" name="color"><option value="dot-cyan">"Cyan"</option><option value="dot-purple">"Purple"</option><option value="dot-amber">"Amber"</option><option value="dot-green">"Green"</option></select></div></div>
                        <button class="pf-btn primary" type="submit">"Create journal"</button>
                    </form>
                </section>
                if !journals.is_empty() {
                    <section class="pf-section"><div class="pf-section-head"><div class="pf-section-title">"Existing journals"</div></div><div class="pf-card flush">
                        for journal in &journals {
                            <div class="pf-list-row"><span class=(format!("pf-dot {}", journal.color))></span><a class="grow" href=(format!("/journal/{}", journal.id))>(journal.name.as_str())</a><span class="pf-badge">(if journal.is_locked { "locked" } else { "open" })</span></div>
                        }
                    </div></section>
                }
            </div>
        </div>
    })
}

#[page("/(app)/journal/{journal_id}")]
pub async fn journal_page(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let journal = owned_journal(cx, *journal_id(cx)?).await?;
    let Some(record) = journal else {
        return Err(topcoat::router::error::not_found().into());
    };
    let unlocked = unlock_state(cx, &record).await?;
    let all_journals: Vec<Journal> =
        sqlx::query_as("SELECT * FROM journals WHERE user_id=$1 ORDER BY sort_order, name")
            .bind(user.id)
            .fetch_all(pool)
            .await?;
    let today = today_for(user);
    let key = journal_key(cx);
    let entries: Vec<JournalEntry> = if unlocked {
        list_entries(pool, &key, user.id, Some(record.id), None, None, 200).await?
    } else {
        Vec::new()
    };
    let todays_entry = entries
        .iter()
        .find(|entry| entry.entry_date == today)
        .cloned();
    let dates: Vec<NaiveDate> = entries.iter().map(|entry| entry.entry_date).collect();
    let streak = streak_for_dates(today, &dates);
    let total_words: i64 = entries
        .iter()
        .map(|entry| i64::from(entry.word_count))
        .sum();
    let month = parse_month(query_value(cx, "month").as_deref(), today);
    let month_entries: Vec<(NaiveDate, Uuid, Option<i16>)> = entries
        .iter()
        .map(|entry| (entry.entry_date, entry.id, entry.mood))
        .collect();
    let calendar = month_grid(month, user.week_start, today, &month_entries);
    let month_count = entries
        .iter()
        .filter(|entry| {
            entry.entry_date.year() == month.year() && entry.entry_date.month() == month.month()
        })
        .count();
    let prev = if month.month() == 1 {
        NaiveDate::from_ymd_opt(month.year() - 1, 12, 1)
    } else {
        NaiveDate::from_ymd_opt(month.year(), month.month() - 1, 1)
    }
    .unwrap_or(month);
    let next = if month.month() == 12 {
        NaiveDate::from_ymd_opt(month.year() + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(month.year(), month.month() + 1, 1)
    }
    .unwrap_or(month);
    let on_this_day: Vec<JournalEntry> = entries
        .iter()
        .filter(|entry| {
            entry.entry_date.month() == today.month()
                && entry.entry_date.day() == today.day()
                && entry.entry_date != today
        })
        .take(5)
        .cloned()
        .collect();
    let now = Utc::now();
    let mood_counts: HashMap<i16, i64> = {
        let mut map = HashMap::new();
        for entry in &entries {
            if let Some(mood) = entry.mood {
                *map.entry(mood).or_insert(0) += 1;
            }
        }
        map
    };
    let week_days = crate::web::habits::week_days(today, user.week_start);

    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div>
                        <div class="pf-eyebrow">"Life / Journal"</div>
                        <h1 class="pf-page-title display">(record.name.as_str())</h1>
                        <p class="pf-page-sub">
                            if record.description.is_empty() { "Private by default. Encrypted at rest." } else { (record.description.as_str()) }
                        </p>
                    </div>
                    <div class="pf-actions">
                        if !record.is_locked {
                            <form method="post" action=(format!("/journal/{}/lock", record.id))><button class="pf-btn" type="submit"><span class="icon icon-sm">"lock"</span>"Lock"</button></form>
                        }
                        <a class="pf-btn ghost" href=(format!("/journal/{}/calendar", record.id))><span class="icon icon-sm">"calendar_month"</span>"Calendar"</a>
                        <a class="pf-btn ghost" href=(format!("/journal/{}/settings", record.id))><span class="icon icon-sm">"settings"</span>"Settings"</a>
                    </div>
                </div>

                if !unlocked {
                    <div class="pf-lock-screen pf-card">
                        <div class="pf-lock-icon"><span class="icon icon-lg">"lock"</span></div>
                        <div class="pf-empty-title">"This journal is locked"</div>
                        <p class="pf-empty-copy">"Unlocking lasts for this browser session. The passcode hash is verified server-side and attempts are rate-limited."</p>
                        <form method="post" action=(format!("/journal/{}/unlock", record.id)) class="row" style="gap:6px;justify-content:center">
                            <input class="pf-input" type="password" name="passcode" placeholder="Passcode" required="true" maxlength="100" aria-label="Journal passcode" autofocus="true">
                            <button class="pf-btn primary" type="submit">"Unlock"</button>
                        </form>
                    </div>
                } else {
                    if let Some(entry) = &todays_entry {
                        <section class="pf-card today" style="margin-bottom:18px">
                            <div class="pf-card-head">
                                <span class="pf-card-title">"Today · "(fmt_long_date(today))</span>
                                <span class="row" style="gap:6px">
                                    if let Some(mood) = entry.mood { <span class="pf-mood-pill">(mood_label(mood))</span> }
                                    <a class="pf-btn sm" href=(format!("/journal/entry/{}", entry.id))>"Open entry"</a>
                                </span>
                            </div>
                            <div class="pf-journal-excerpt">(truncate_chars(&entry.body_md, 500))</div>
                            <div class="row between tiny muted"><span>(format!("{} words", entry.word_count))</span><span>(relative_time(entry.updated_at, now))</span></div>
                        </section>
                    } else {
                        <section class="pf-card today" style="margin-bottom:18px">
                            <div class="pf-card-head"><span class="pf-card-title">"Today · "(fmt_long_date(today))</span><span class="pf-badge">"not written"</span></div>
                            <p class="pf-journal-prompt">(prompt_for(today))</p>
                            <form method="post" action=(format!("/journal/{}/today", record.id))>
                                <button class="pf-btn primary" type="submit"><span class="icon icon-sm">"edit_note"</span>"Write today's entry"</button>
                            </form>
                        </section>
                    }

                    <div class="pf-grid-4" style="margin-bottom:18px">
                        <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(streak)</span><span class="label">"Day streak"</span></div></div>
                        <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(entries.len())</span><span class="label">"Entries"</span></div></div>
                        <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(total_words)</span><span class="label">"Words written"</span></div></div>
                        <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(month_count)</span><span class="label">(month.format("%B").to_string())</span></div></div>
                    </div>

                    <section class="pf-card" style="margin-bottom:18px">
                        <div class="pf-card-head">
                            <span class="pf-card-title">(month.format("%B %Y").to_string())</span>
                            <div class="row" style="gap:2px">
                                <a class="pf-btn ghost icon-only sm" href=(format!("/journal/{}?month={}", record.id, prev.format("%Y-%m"))) aria-label="Previous month"><span class="icon icon-sm">"chevron_left"</span></a>
                                <a class="pf-btn ghost sm" href=(format!("/journal/{}/calendar", record.id))>"Full calendar"</a>
                                <a class="pf-btn ghost icon-only sm" href=(format!("/journal/{}?month={}", record.id, next.format("%Y-%m"))) aria-label="Next month"><span class="icon icon-sm">"chevron_right"</span></a>
                            </div>
                        </div>
                        <div class="pf-mini-cal">
                            for day in week_days {
                                <span class="pf-mini-cal-head">(day.format("%a").to_string())</span>
                            }
                            for cell in &calendar {
                                if let Some(cell) = cell {
                                    if let Some(entry_id) = cell.entry {
                                        <a class=(if cell.date == today { "pf-mini-cal-day has-entry today" } else { "pf-mini-cal-day has-entry" }) href=(format!("/journal/entry/{entry_id}")) title=(fmt_day(cell.date))>
                                            <span>(cell.date.day())</span>
                                            if let Some(mood) = cell.mood { <span class="pf-mini-cal-mood">(mood_label(mood))</span> }
                                        </a>
                                    } else {
                                        <a class=(if cell.date == today { "pf-mini-cal-day today" } else { "pf-mini-cal-day" }) href=(format!("/journal/entry/new?journal={}&date={}", record.id, cell.date.format("%Y-%m-%d"))) title=(fmt_day(cell.date))>
                                            <span>(cell.date.day())</span>
                                        </a>
                                    }
                                } else {
                                    <span class="pf-mini-cal-day empty"></span>
                                }
                            }
                        </div>
                    </section>

                    if !on_this_day.is_empty() {
                        <section class="pf-section">
                            <div class="pf-section-head"><div class="pf-section-title">"On this day"</div><span class="tiny muted">"earlier years"</span></div>
                            <div class="pf-card flush">
                                for entry in &on_this_day {
                                    <a class="pf-list-row" href=(format!("/journal/entry/{}", entry.id))>
                                        <span class="tiny muted" style="width:70px">(entry.entry_date.format("%Y").to_string())</span>
                                        <span class="grow truncate">(entry.title.as_str())</span>
                                        if let Some(mood) = entry.mood { <span class="pf-mood-pill">(mood_label(mood))</span> }
                                    </a>
                                }
                            </div>
                        </section>
                    }

                    <section class="pf-section">
                        <div class="pf-section-head"><div class="pf-section-title">"Recent entries"</div><span class="tiny muted">(entries.len())</span></div>
                        if entries.is_empty() {
                            <div class="pf-empty page">
                                <span class="icon icon-lg muted">"auto_stories"</span>
                                <div class="pf-empty-title">"The first page is blank"</div>
                                <p class="pf-empty-copy">"Start with today. A single honest paragraph is a complete entry; the prompt is only a starting point."</p>
                                <form method="post" action=(format!("/journal/{}/today", record.id))><button class="pf-btn" type="submit">"Write the first entry"</button></form>
                            </div>
                        } else {
                            <div class="pf-grid-2">
                                for entry in entries.iter().take(20) {
                                    <a class="pf-card interactive stack" href=(format!("/journal/entry/{}", entry.id)) style="gap:6px">
                                        <div class="row between"><strong>(entry.title.as_str())</strong><span class="tiny muted">(fmt_day(entry.entry_date))</span></div>
                                        <p class="small muted" style="margin:0;min-height:2.5em">(truncate_chars(&entry.body_md, 180))</p>
                                        <div class="row between tiny muted">
                                            <span>
                                                if let Some(mood) = entry.mood { <span class="pf-mood-pill">(mood_label(mood))</span> }
                                                if let Some(energy) = entry.energy { <span>(format!(" · {}", energy_label(energy)))</span> }
                                            </span>
                                            <span>(format!("{} words", entry.word_count))</span>
                                        </div>
                                    </a>
                                }
                            </div>
                        }
                    </section>
                }
            </div>

            <aside class="pf-context" aria-label="Journal context">
                <div class="pf-context-head"><span>"JOURNAL"</span><span class="tiny muted">(if record.is_locked { "locked" } else { "open" })</span></div>
                <div class="pf-context-section">
                    <h3>"Journals"</h3>
                    <div class="pf-card compact stack" style="gap:3px">
                        for item in &all_journals {
                            <a class=(if item.id == record.id { "row between small active" } else { "row between small" }) href=(format!("/journal/{}", item.id))>
                                <span class="row" style="gap:6px"><span class=(format!("pf-dot {}", item.color))></span><span class="truncate">(item.name.as_str())</span></span>
                                if item.is_locked { <span class="icon icon-xs muted">"lock"</span> }
                            </a>
                        }
                        <a class="pf-btn ghost sm" href="/journal/setup" style="margin-top:4px">"Manage journals"</a>
                    </div>
                </div>
                <div class="pf-context-section">
                    <h3>"Mood"</h3>
                    <div class="pf-card compact stack" style="gap:3px">
                        for mood in [5, 4, 3, 2, 1] {
                            <div class="row between small">
                                <span>(mood_label(mood))</span>
                                <span class="muted">(mood_counts.get(&mood).copied().unwrap_or(0))</span>
                            </div>
                        }
                        if entries.is_empty() { <span class="small muted">"No moods recorded yet."</span> }
                    </div>
                </div>
                <div class="pf-context-section">
                    <h3>"Private by design"</h3>
                    <div class="pf-card compact small muted">"Entry HTML and Markdown are encrypted with AES-256-GCM before they reach Postgres. Search and activity see only the date and mood."</div>
                </div>
            </aside>
        </div>
    })
}

#[page("/(app)/journal/{journal_id}/calendar")]
pub async fn journal_calendar(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let journal = owned_journal(cx, *journal_id(cx)?).await?;
    let Some(record) = journal else {
        return Err(topcoat::router::error::not_found().into());
    };
    let unlocked = unlock_state(cx, &record).await?;
    let key = journal_key(cx);
    let entries: Vec<JournalEntry> = if unlocked {
        list_entries(pool, &key, user.id, Some(record.id), None, None, 400).await?
    } else {
        Vec::new()
    };
    let today = today_for(user);
    let month = parse_month(query_value(cx, "month").as_deref(), today);
    let month_entries: Vec<(NaiveDate, Uuid, Option<i16>)> = entries
        .iter()
        .map(|entry| (entry.entry_date, entry.id, entry.mood))
        .collect();
    let calendar = month_grid(month, user.week_start, today, &month_entries);
    let prev = if month.month() == 1 {
        NaiveDate::from_ymd_opt(month.year() - 1, 12, 1)
    } else {
        NaiveDate::from_ymd_opt(month.year(), month.month() - 1, 1)
    }
    .unwrap_or(month);
    let next = if month.month() == 12 {
        NaiveDate::from_ymd_opt(month.year() + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(month.year(), month.month() + 1, 1)
    }
    .unwrap_or(month);
    let month_entries_count = entries
        .iter()
        .filter(|entry| {
            entry.entry_date.year() == month.year() && entry.entry_date.month() == month.month()
        })
        .count();
    let month_words: i64 = entries
        .iter()
        .filter(|entry| {
            entry.entry_date.year() == month.year() && entry.entry_date.month() == month.month()
        })
        .map(|entry| i64::from(entry.word_count))
        .sum();
    let week_days = crate::web::habits::week_days(today, user.week_start);

    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div>
                        <div class="pf-eyebrow"><a href=(format!("/journal/{}", record.id))>(record.name.as_str())</a><span>"/"</span><span>"Calendar"</span></div>
                        <h1 class="pf-page-title display">(month.format("%B %Y").to_string())</h1>
                        <p class="pf-page-sub">(format!("{} entries · {} words this month", month_entries_count, month_words))</p>
                    </div>
                    <div class="pf-actions">
                        <div class="pf-segmented">
                            <a href=(format!("/journal/{}/calendar?month={}", record.id, prev.format("%Y-%m")))>"←"</a>
                            <a href=(format!("/journal/{}/calendar", record.id))>"This month"</a>
                            <a href=(format!("/journal/{}/calendar?month={}", record.id, next.format("%Y-%m")))>"→"</a>
                        </div>
                    </div>
                </div>

                if !unlocked {
                    <div class="pf-empty page"><span class="icon icon-lg muted">"lock"</span><div class="pf-empty-title">"Calendar hidden"</div><p class="pf-empty-copy">"Unlock the journal from its home page to browse the calendar."</p><a class="pf-btn" href=(format!("/journal/{}", record.id))>"Unlock journal"</a></div>
                } else {
                    <div class="pf-calendar">
                        for day in week_days {
                            <div class="pf-calendar-head">(day.format("%A").to_string())</div>
                        }
                        for cell in &calendar {
                            if let Some(cell) = cell {
                                if let Some(entry_id) = cell.entry {
                                    <a class=(if cell.date == today { "pf-calendar-day has-entry today" } else { "pf-calendar-day has-entry" }) href=(format!("/journal/entry/{entry_id}"))>
                                        <span class="pf-calendar-date">(cell.date.day())</span>
                                        if let Some(mood) = cell.mood { <span class="pf-mood-pill">(mood_label(mood))</span> }
                                    </a>
                                } else {
                                    <a class=(if cell.date == today { "pf-calendar-day today" } else { "pf-calendar-day" }) href=(format!("/journal/entry/new?journal={}&date={}", record.id, cell.date.format("%Y-%m-%d")))>
                                        <span class="pf-calendar-date">(cell.date.day())</span>
                                        <span class="tiny muted">"+"</span>
                                    </a>
                                }
                            } else {
                                <span class="pf-calendar-day empty"></span>
                            }
                        }
                    </div>
                    <p class="hint" style="margin-top:10px">"Click a day to open its entry, or add one where the page is blank. Dates are stored without a timezone; the entry belongs to the day you wrote it."</p>
                }
            </div>
            <aside class="pf-context">
                <div class="pf-context-head"><span>"CALENDAR"</span><span class="tiny muted">(format!("{} entries", entries.len()))</span></div>
                <div class="pf-context-section"><h3>"Rhythm"</h3><div class="pf-card compact small muted">"A calendar of days, not a streak to protect. Gaps are allowed and nothing is auto-filled."</div></div>
                <div class="pf-context-section"><h3>"Jump"</h3><div class="pf-card compact stack" style="gap:6px"><a href=(format!("/journal/{}", record.id)) class="row small"><span class="icon icon-sm">"auto_stories"</span>"Journal home"</a><a href=(format!("/journal/{}/settings", record.id)) class="row small"><span class="icon icon-sm">"settings"</span>"Journal settings"</a></div></div>
            </aside>
        </div>
    })
}

#[route(GET "/(app)/journal/entry/new")]
pub async fn new_entry_page(cx: &Cx) -> Result<SeeOther> {
    let Some(journal_id) =
        query_value(cx, "journal").and_then(|value| Uuid::parse_str(&value).ok())
    else {
        return Ok(see_other("/journal"));
    };
    let date = query_value(cx, "date")
        .and_then(|value| NaiveDate::parse_from_str(&value, "%Y-%m-%d").ok())
        .unwrap_or_else(|| today_for(current(cx)));
    create_and_redirect(cx, journal_id, date).await
}

#[route(POST "/(app)/journal/{journal_id}/today")]
pub async fn today_entry(cx: &Cx) -> Result<SeeOther> {
    create_and_redirect(cx, *journal_id(cx)?, today_for(current(cx))).await
}

#[route(POST "/(app)/journal/{journal_id}/new")]
pub async fn new_entry(cx: &Cx, Form(form): Form<NewEntryForm>) -> Result<SeeOther> {
    let date = form
        .date
        .as_deref()
        .and_then(|value| NaiveDate::parse_from_str(value, "%Y-%m-%d").ok())
        .unwrap_or_else(|| today_for(current(cx)));
    create_and_redirect(cx, *journal_id(cx)?, date).await
}

async fn create_and_redirect(cx: &Cx, journal: Uuid, date: NaiveDate) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let Some(record) = owned_journal(cx, journal).await? else {
        return Ok(see_other(flash_url(
            "/journal",
            None,
            Some("Journal not found."),
        )));
    };
    if !unlock_state(cx, &record).await? {
        return Ok(see_other(flash_url(
            &format!("/journal/{}", record.id),
            None,
            Some("Unlock the journal first."),
        )));
    }
    if let Some(existing) = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM journal_entries WHERE journal_id=$1 AND entry_date=$2 AND user_id=$3 LIMIT 1",
    )
    .bind(record.id)
    .bind(date)
    .bind(user.id)
    .fetch_optional(pool)
    .await?
    {
        return Ok(see_other(format!("/journal/entry/{existing}")));
    }
    let prompt = prompt_for(date);
    let title = date.format("%A, %B %-d").to_string();
    let entry = create_entry(
        pool,
        &journal_key(cx),
        user.id,
        NewEntry {
            journal_id: record.id,
            date,
            title: &title,
            markdown: "",
            mood: None,
            energy: None,
            weather: "",
            location: "",
            prompt,
            tags: &[],
            photo_media_id: None,
        },
    )
    .await?;
    Ok(see_other(format!("/journal/entry/{}", entry.id)))
}

#[page("/(app)/journal/entry/{entry_id}")]
pub async fn entry_page(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let key = journal_key(cx);
    let entry: Option<JournalEntry> = load_entry(pool, &key, user.id, *entry_id(cx)?).await.ok();
    let Some(record) = entry else {
        return Err(topcoat::router::error::not_found().into());
    };
    let journal = owned_journal(cx, record.journal_id).await?;
    let Some(journal) = journal else {
        return Err(topcoat::router::error::not_found().into());
    };
    let unlocked = unlock_state(cx, &journal).await?;
    let media: Vec<Media> = sqlx::query_as(
        "SELECT * FROM media WHERE user_id=$1 AND content_type LIKE 'image/%' ORDER BY created_at DESC LIMIT 60",
    )
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    let prev: Option<(Uuid, NaiveDate)> = sqlx::query_as(
        "SELECT id, entry_date FROM journal_entries WHERE user_id=$1 AND journal_id=$2 AND entry_date < $3
         ORDER BY entry_date DESC LIMIT 1",
    )
    .bind(user.id)
    .bind(journal.id)
    .bind(record.entry_date)
    .fetch_optional(pool)
    .await?;
    let next: Option<(Uuid, NaiveDate)> = sqlx::query_as(
        "SELECT id, entry_date FROM journal_entries WHERE user_id=$1 AND journal_id=$2 AND entry_date > $3
         ORDER BY entry_date ASC LIMIT 1",
    )
    .bind(user.id)
    .bind(journal.id)
    .bind(record.entry_date)
    .fetch_optional(pool)
    .await?;
    let title = record.title.clone();
    let date = record.entry_date;

    Ok(view! {
        <div class="pf-note-shell">
            <div class="pf-note-main">
                <div class="pf-note-topbar">
                    <a class="pf-btn ghost sm" href=(format!("/journal/{}", journal.id))><span class="icon icon-sm">"arrow_back"</span>(journal.name.as_str())</a>
                    <div class="row" style="gap:6px">
                        if let Some((prev_id, prev_date)) = prev {
                            <a class="pf-btn ghost icon-only sm" href=(format!("/journal/entry/{prev_id}")) title=(fmt_day(prev_date)) aria-label="Previous entry"><span class="icon icon-sm">"chevron_left"</span></a>
                        }
                        <span class="pf-badge">(fmt_long_date(date))</span>
                        if let Some((next_id, next_date)) = next {
                            <a class="pf-btn ghost icon-only sm" href=(format!("/journal/entry/{next_id}")) title=(fmt_day(next_date)) aria-label="Next entry"><span class="icon icon-sm">"chevron_right"</span></a>
                        }
                    </div>
                    <div class="row" style="gap:6px;margin-left:auto"><span class="pf-save-state" data-save-state="true">"ready"</span><span class="tiny muted" data-word-count="true">(format!("{} words", record.word_count))</span></div>
                </div>

                if !unlocked {
                    <div class="pf-lock-screen pf-card" style="margin:18px">
                        <div class="pf-lock-icon"><span class="icon icon-lg">"lock"</span></div>
                        <div class="pf-empty-title">"Locked"</div>
                        <p class="pf-empty-copy">"Unlock this journal from its home page before opening the entry."</p>
                        <a class="pf-btn" href=(format!("/journal/{}", journal.id))>"Go to journal"</a>
                    </div>
                } else {
                    <div class="pf-note-wrap" data-editor="journal" data-note-id=(record.id.to_string()) data-save-url=(format!("/api/journal/{}", record.id)) data-mode="live" data-spellcheck=(if user.spellcheck { "true" } else { "false" })>
                        <textarea data-initial-html="true" hidden="true">(record.body_html.as_str())</textarea>
                        <div class="pf-note-headline">
                            <input class="pf-note-title-input" data-note-title="true" value=(title.as_str()) maxlength="200" aria-label="Entry title">
                            <div class="row wrap" style="gap:6px">
                                <span class="pf-badge">(date.format("%A").to_string())</span>
                                if let Some(mood) = record.mood { <span class="pf-mood-pill">(mood_label(mood))</span> }
                                for tag in &record.tags { <span class="pf-tag">(format!("#{tag}"))</span> }
                            </div>
                        </div>
                        <div class="pf-editor-toolbar" role="toolbar" aria-label="Formatting">
                            <button type="button" data-cmd="bold" title="Bold"><b>"B"</b></button>
                            <button type="button" data-cmd="italic" title="Italic"><i>"I"</i></button>
                            <button type="button" data-cmd="strike" title="Strikethrough">"S"</button>
                            <span class="pf-toolbar-sep"></span>
                            <button type="button" data-cmd="h1" title="Heading 1">"H1"</button>
                            <button type="button" data-cmd="h2" title="Heading 2">"H2"</button>
                            <button type="button" data-cmd="bullet" title="Bullet list"><span class="icon icon-sm">"format_list_bulleted"</span></button>
                            <button type="button" data-cmd="ordered" title="Numbered list"><span class="icon icon-sm">"format_list_numbered"</span></button>
                            <button type="button" data-cmd="quote" title="Quote"><span class="icon icon-sm">"format_quote"</span></button>
                            <button type="button" data-cmd="codeblock" title="Code block"><span class="icon icon-sm">"terminal"</span></button>
                            <button type="button" data-cmd="callout" title="Callout"><span class="icon icon-sm">"lightbulb"</span></button>
                            <button type="button" data-cmd="link" title="Link"><span class="icon icon-sm">"link"</span></button>
                            <button type="button" data-cmd="wikilink" title="Link a note"><span class="icon icon-sm">"hub"</span></button>
                            <button type="button" data-cmd="image" title="Upload image"><span class="icon icon-sm">"image"</span></button>
                            <button type="button" data-cmd="math" title="Inline math"><span class="icon icon-sm">"functions"</span></button>
                            <button type="button" data-cmd="mathblock" title="Math block"><span class="icon icon-sm">"data_object"</span></button>
                        </div>
                        <div class="pf-tiptap" data-tiptap="true"></div>
                        <div class="pf-editor-foot"><span data-editor-count="true">(format!("{} words", record.word_count))</span><span class="tiny muted">"Encrypted on every save · ⌘S now"</span></div>
                    </div>
                }
            </div>

            <aside class="pf-note-side" aria-label="Journal entry tools">
                <div class="pf-context-head"><span>"ENTRY"</span><span class="tiny muted">(fmt_day_year(date))</span></div>
                <div class="pf-context-section">
                    <h3>"Prompt"</h3>
                    <div class="pf-card compact small muted">(record.prompt.as_str())</div>
                </div>
                if unlocked {
                    <div class="pf-context-section">
                        <h3>"Mood"</h3>
                        <div class="pf-card compact">
                            <form method="post" action=(format!("/journal/entry/{}/meta", record.id)) class="stack" style="gap:6px">
                                <input type="hidden" name="title" value=(title.as_str())>
                                <div class="pf-mood-row">
                                    for mood in [5, 4, 3, 2, 1] {
                                        <button class=(if record.mood == Some(mood) { "pf-mood-btn active" } else { "pf-mood-btn" }) type="submit" name="mood" value=(mood.to_string()) title=(mood_label(mood)) aria-label=(mood_label(mood))>
                                            <span>(crate::views::common::mood_face(mood))</span>
                                        </button>
                                    }
                                </div>
                                <div class="row between small"><span class="muted">"Energy"</span><span>
                                    if let Some(energy) = record.energy { (energy_label(energy)) } else { ("—") }
                                </span></div>
                                <input class="pf-input" name="energy" type="number" min="1" max="5" value=(record.energy.map(|v| v.to_string()).unwrap_or_default()) placeholder="Energy 1–5" aria-label="Energy">
                            </form>
                        </div>
                    </div>
                    <div class="pf-context-section">
                        <h3>"Context"</h3>
                        <div class="pf-card compact">
                            <form method="post" action=(format!("/journal/entry/{}/meta", record.id)) class="stack" style="gap:5px">
                                <input type="hidden" name="title" value=(title.as_str())>
                                if let Some(mood) = record.mood { <input type="hidden" name="mood" value=(mood.to_string())> }
                                <input class="pf-input" name="weather" value=(record.weather.as_str()) placeholder="Weather" maxlength="100" aria-label="Weather">
                                <input class="pf-input" name="location" value=(record.location.as_str()) placeholder="Place" maxlength="200" aria-label="Location">
                                <input class="pf-input" name="tags" value=(record.tags.join(", ")) placeholder="tags, comma separated" maxlength="400" aria-label="Tags">
                                <select class="pf-select" name="photo_media_id" aria-label="Photo">
                                    <option value="">"No photo"</option>
                                    for item in &media {
                                        <option value=(item.id.to_string()) if record.photo_media_id == Some(item.id) { selected="true" }>(truncate_chars(&item.filename, 34))</option>
                                    }
                                </select>
                                <button class="pf-btn sm" type="submit">"Save context"</button>
                            </form>
                        </div>
                    </div>
                    if let Some(photo) = record.photo_media_id {
                        <div class="pf-context-section">
                            <h3>"Photo"</h3>
                            <div class="pf-card compact"><img class="pf-journal-photo" src=(format!("/media/{photo}")) alt="Entry photo" loading="lazy"></div>
                        </div>
                    }
                }
                <div class="pf-context-section" style="margin-top:auto">
                    <div class="row between small"><span class="muted">"Words"</span><span>(record.word_count)</span></div>
                    <div class="row between small"><span class="muted">"Updated"</span><span>(relative_time(record.updated_at, Utc::now()))</span></div>
                    <form method="post" action=(format!("/journal/entry/{}/delete", record.id)) style="margin-top:6px">
                        <button class="pf-btn danger sm wide" type="submit">"Delete entry"</button>
                    </form>
                </div>
            </aside>
        </div>
    })
}

#[route(POST "/(app)/api/journal/{entry_id}")]
pub async fn save_api(
    cx: &Cx,
    Json(payload): Json<SavePayload>,
) -> Result<(StatusCode, Json<serde_json::Value>)> {
    let pool = pool(cx);
    let user = current(cx);
    let key = journal_key(cx);
    let existing = load_entry(pool, &key, user.id, *entry_id(cx)?).await.ok();
    let Some(record) = existing else {
        return Ok((
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Entry not found." })),
        ));
    };
    let Some(journal) = owned_journal(cx, record.journal_id).await? else {
        return Ok((
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Journal not found." })),
        ));
    };
    if !unlock_state(cx, &journal).await? {
        return Ok((
            StatusCode::LOCKED,
            Json(serde_json::json!({ "error": "Journal is locked." })),
        ));
    }
    let markdown = payload.markdown.chars().take(500_000).collect::<String>();
    let title = payload
        .title
        .filter(|title| !title.trim().is_empty())
        .unwrap_or(record.title);
    match save_entry(pool, &key, user.id, record.id, &title, &markdown).await {
        Ok(entry) => Ok((
            StatusCode::OK,
            Json(serde_json::json!({
                "saved_at": Utc::now().to_rfc3339(),
                "word_count": entry.word_count,
                "title": entry.title,
            })),
        )),
        Err(error) => {
            tracing::error!("journal save failed: {error}");
            Ok((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": "Could not save the entry." })),
            ))
        }
    }
}

#[route(POST "/(app)/journal/entry/{entry_id}/meta")]
pub async fn entry_meta(cx: &Cx, Form(form): Form<EntryMetaForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let entry: Option<(Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT id, journal_id, title FROM journal_entries WHERE id=$1 AND user_id=$2",
    )
    .bind(entry_id(cx)?)
    .bind(user.id)
    .fetch_optional(pool)
    .await?;
    let Some((id, journal_id, current_title)) = entry else {
        return Ok(see_other(flash_url(
            "/journal",
            None,
            Some("Entry not found."),
        )));
    };
    let tags: Vec<String> = form
        .tags
        .unwrap_or_default()
        .split(',')
        .map(|tag| tag.trim().trim_start_matches('#').to_owned())
        .filter(|tag| !tag.is_empty())
        .take(20)
        .collect();
    let title = form.title.unwrap_or(current_title);
    sqlx::query(
        "UPDATE journal_entries SET title=$3, mood=$4, energy=$5, weather=$6, location=$7,
            tags=$8, photo_media_id=$9, updated_at=now()
         WHERE id=$1 AND user_id=$2",
    )
    .bind(id)
    .bind(user.id)
    .bind(title.chars().take(200).collect::<String>())
    .bind(form.mood.filter(|mood| (1..=5).contains(mood)))
    .bind(form.energy.filter(|energy| (1..=5).contains(energy)))
    .bind(
        form.weather
            .unwrap_or_default()
            .chars()
            .take(100)
            .collect::<String>(),
    )
    .bind(
        form.location
            .unwrap_or_default()
            .chars()
            .take(200)
            .collect::<String>(),
    )
    .bind(&tags)
    .bind(parse_uuid(form.photo_media_id.as_deref()))
    .execute(pool)
    .await?;
    let _ = journal_id;
    Ok(see_other(flash_url(
        &format!("/journal/entry/{id}"),
        Some("Entry details saved"),
        None,
    )))
}

#[route(POST "/(app)/journal/entries/{entry_id}/mood")]
pub async fn entry_mood(cx: &Cx, Form(form): Form<MoodForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let fallback = format!("/journal/entry/{}", entry_id(cx)?);
    let redirect = form
        .redirect
        .as_deref()
        .filter(|value| value.starts_with('/') && !value.starts_with("//"))
        .unwrap_or(&fallback)
        .to_owned();
    let entry: Option<(Uuid, Uuid)> =
        sqlx::query_as("SELECT id, journal_id FROM journal_entries WHERE id=$1 AND user_id=$2")
            .bind(entry_id(cx)?)
            .bind(user.id)
            .fetch_optional(pool)
            .await?;
    let Some((id, journal_id)) = entry else {
        return Ok(see_other(flash_url(
            "/journal",
            None,
            Some("Entry not found."),
        )));
    };
    let Some(journal) = owned_journal(cx, journal_id).await? else {
        return Ok(see_other(flash_url(
            "/journal",
            None,
            Some("Journal not found."),
        )));
    };
    if !unlock_state(cx, &journal).await? {
        return Ok(see_other(flash_url(
            &redirect,
            None,
            Some("Unlock the journal first."),
        )));
    }
    let Some(mood) = form.mood.filter(|mood| (1..=5).contains(mood)) else {
        return Ok(see_other(flash_url(
            &redirect,
            None,
            Some("Choose a mood between 1 and 5."),
        )));
    };
    sqlx::query("UPDATE journal_entries SET mood=$3, updated_at=now() WHERE id=$1 AND user_id=$2")
        .bind(id)
        .bind(user.id)
        .bind(mood)
        .execute(pool)
        .await?;
    Ok(see_other(redirect))
}

#[route(POST "/(app)/journal/entry/{entry_id}/delete")]
pub async fn delete_entry(cx: &Cx, Form(_form): Form<EmptyForm>) -> Result<SeeOther> {
    let entry: Option<Uuid> = sqlx::query_scalar(
        "DELETE FROM journal_entries WHERE id=$1 AND user_id=$2 RETURNING journal_id",
    )
    .bind(entry_id(cx)?)
    .bind(current(cx).id)
    .fetch_optional(pool(cx))
    .await?;
    match entry {
        Some(journal) => Ok(see_other(flash_url(
            &format!("/journal/{journal}"),
            Some("Entry deleted"),
            None,
        ))),
        None => Ok(see_other(flash_url(
            "/journal",
            None,
            Some("Entry not found."),
        ))),
    }
}

#[route(POST "/(app)/journals")]
pub async fn create_journal(cx: &Cx, Form(form): Form<JournalForm>) -> Result<SeeOther> {
    let name = form.name.trim();
    if name.is_empty() {
        return Ok(see_other(flash_url(
            "/journal/setup",
            None,
            Some("Name the journal."),
        )));
    }
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO journals (user_id, name, description, color) VALUES ($1,$2,$3,$4)
         ON CONFLICT (user_id, name) DO UPDATE SET name = EXCLUDED.name RETURNING id",
    )
    .bind(current(cx).id)
    .bind(name.chars().take(120).collect::<String>())
    .bind(
        form.description
            .unwrap_or_default()
            .chars()
            .take(1000)
            .collect::<String>(),
    )
    .bind(match form.color.as_deref() {
        Some("dot-purple") => "dot-purple",
        Some("dot-amber") => "dot-amber",
        Some("dot-green") => "dot-green",
        _ => "dot-cyan",
    })
    .fetch_one(pool(cx))
    .await?;
    Ok(see_other(flash_url(
        &format!("/journal/{id}"),
        Some("Journal created"),
        None,
    )))
}

#[page("/(app)/journal/{journal_id}/settings")]
pub async fn journal_settings(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let journal = owned_journal(cx, *journal_id(cx)?).await?;
    let Some(record) = journal else {
        return Err(topcoat::router::error::not_found().into());
    };
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM journals WHERE user_id=$1")
        .bind(user.id)
        .fetch_one(pool)
        .await?;

    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div><div class="pf-eyebrow"><a href=(format!("/journal/{}", record.id))>(record.name.as_str())</a><span>"/"</span><span>"Settings"</span></div><h1 class="pf-page-title display">"Journal settings"</h1><p class="pf-page-sub">"Identity, color and the optional passcode lock."</p></div>
                </div>
                <section class="pf-card" style="max-width:640px">
                    <form method="post" action=(format!("/journal/{}/settings", record.id)) class="pf-form">
                        <div class="pf-field-row"><label for="js-name">"Name"</label><div class="value"><input id="js-name" class="pf-input" name="name" value=(record.name.as_str()) required="true" maxlength="120"></div></div>
                        <div class="pf-field-row"><label for="js-desc">"Description"</label><div class="value"><input id="js-desc" class="pf-input" name="description" value=(record.description.as_str()) maxlength="1000"></div></div>
                        <div class="pf-field-row"><label for="js-color">"Color"</label><div class="value"><select id="js-color" class="pf-select" name="color">
                            for color in ["dot-cyan", "dot-purple", "dot-amber", "dot-green"] {
                                <option value=(color) if record.color == color { selected="true" }>(color.trim_start_matches("dot-"))</option>
                            }
                        </select></div></div>
                        <div class="pf-field-row">
                            <label for="js-pass">"Passcode"</label>
                            <div class="value"><input id="js-pass" class="pf-input" type="password" name="passcode" minlength="4" maxlength="100" placeholder=(if record.is_locked { "Change passcode" } else { "Set a passcode (4+ chars)" }) autocomplete="new-password"></div>
                        </div>
                        if record.is_locked {
                            <label class="row small" style="gap:6px"><input type="checkbox" name="remove_lock" value="true">" Remove the passcode lock and unlock this journal"</label>
                        }
                        <div class="row between"><a class="small muted" href=(format!("/journal/{}", record.id))>"Back to journal"</a><button class="pf-btn primary" type="submit">"Save settings"</button></div>
                    </form>
                </section>
                <section class="pf-section">
                    <div class="pf-section-head"><div class="pf-section-title">"Delete journal"</div><span class="tiny muted">"irreversible"</span></div>
                    <div class="pf-card">
                        <p class="small muted">"Deleting removes every entry in this journal. Keep at least one journal."</p>
                        if count > 1 {
                            <form method="post" action=(format!("/journal/{}/delete", record.id))>
                                <button class="pf-btn danger sm" type="submit">"Delete journal and all entries"</button>
                            </form>
                        } else {
                            <span class="pf-badge">"The last journal cannot be deleted"</span>
                        }
                    </div>
                </section>
            </div>
            <aside class="pf-context">
                <div class="pf-context-head"><span>"ENCRYPTION"</span></div>
                <div class="pf-context-section"><h3>"Passcode"</h3><div class="pf-card compact small muted">"The passcode gates the UI for this browser session. The entry bodies themselves are encrypted with the app's journal key, so a database dump does not reveal them."</div></div>
                <div class="pf-context-section"><h3>"Status"</h3><div class="pf-card compact small"><div class="row between"><span class="muted">"Lock"</span><span>(if record.is_locked { "on" } else { "off" })</span></div><div class="row between"><span class="muted">"Entries"</span><span>(count)</span></div></div></div>
            </aside>
        </div>
    })
}

#[route(POST "/(app)/journal/{journal_id}/settings")]
pub async fn update_journal(cx: &Cx, Form(form): Form<JournalSettingsForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let journal = owned_journal(cx, *journal_id(cx)?).await?;
    let Some(record) = journal else {
        return Ok(see_other(flash_url(
            "/journal",
            None,
            Some("Journal not found."),
        )));
    };
    let remove_lock = form.remove_lock.as_deref() == Some("true");
    let passcode = form.passcode.unwrap_or_default();
    let mut new_hash: Option<Option<String>> = None;
    if remove_lock {
        new_hash = Some(None);
    } else if !passcode.trim().is_empty() {
        if passcode.trim().chars().count() < 4 {
            return Ok(see_other(flash_url(
                &format!("/journal/{}/settings", record.id),
                None,
                Some("Passcodes need at least four characters."),
            )));
        }
        match hash_password(passcode.trim()) {
            Ok(hash) => new_hash = Some(Some(hash)),
            Err(_) => {
                return Ok(see_other(flash_url(
                    &format!("/journal/{}/settings", record.id),
                    None,
                    Some("Could not set the passcode."),
                )));
            }
        }
    }
    let color = match form.color.as_deref() {
        Some("dot-purple") => "dot-purple",
        Some("dot-amber") => "dot-amber",
        Some("dot-green") => "dot-green",
        _ => "dot-cyan",
    };
    sqlx::query(
        "UPDATE journals SET name=$3, description=$4, color=$5,
            passcode_hash = COALESCE($6, passcode_hash),
            is_locked = CASE WHEN $7 THEN FALSE WHEN $6 IS NOT NULL THEN TRUE ELSE is_locked END
         WHERE id=$1 AND user_id=$2",
    )
    .bind(record.id)
    .bind(user.id)
    .bind(form.name.trim().chars().take(120).collect::<String>())
    .bind(
        form.description
            .unwrap_or_default()
            .chars()
            .take(1000)
            .collect::<String>(),
    )
    .bind(color)
    .bind(new_hash.flatten())
    .bind(remove_lock)
    .execute(pool)
    .await?;
    if remove_lock {
        sqlx::query("DELETE FROM journal_unlocks WHERE journal_id=$1 AND user_id=$2")
            .bind(record.id)
            .bind(user.id)
            .execute(pool)
            .await?;
    }
    Ok(see_other(flash_url(
        &format!("/journal/{}", record.id),
        Some("Journal settings saved"),
        None,
    )))
}

#[route(POST "/(app)/journal/{journal_id}/unlock")]
pub async fn unlock_journal(cx: &Cx, Form(form): Form<UnlockForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let journal = owned_journal(cx, *journal_id(cx)?).await?;
    let Some(record) = journal else {
        return Ok(see_other(flash_url(
            "/journal",
            None,
            Some("Journal not found."),
        )));
    };
    let throttle_key = format!("journal:{}:{}", user.id, record.id);
    if throttle_lock(pool, &throttle_key).await?.is_some() {
        return Ok(see_other(flash_url(
            &format!("/journal/{}", record.id),
            None,
            Some("Too many attempts. Try again in a few minutes."),
        )));
    }
    let valid = record
        .passcode_hash
        .as_deref()
        .map(|hash| verify_password(hash, form.passcode.trim()))
        .unwrap_or(false);
    if !valid {
        record_failure(pool, &throttle_key).await?;
        return Ok(see_other(flash_url(
            &format!("/journal/{}", record.id),
            None,
            Some("That passcode is not correct."),
        )));
    }
    sqlx::query("DELETE FROM auth_throttle WHERE id=$1")
        .bind(&throttle_key)
        .execute(pool)
        .await?;
    unlock(pool, user.id, record.id, session_id(cx)).await?;
    Ok(see_other(flash_url(
        &format!("/journal/{}", record.id),
        Some("Journal unlocked for this session"),
        None,
    )))
}

#[route(POST "/(app)/journal/{journal_id}/lock")]
pub async fn lock_journal(cx: &Cx) -> Result<SeeOther> {
    let user = current(cx);
    lock(pool(cx), user.id, *journal_id(cx)?, session_id(cx)).await?;
    Ok(see_other(flash_url(
        &format!("/journal/{}", journal_id(cx)?),
        Some("Journal locked"),
        None,
    )))
}

#[route(POST "/(app)/journal/{journal_id}/delete")]
pub async fn delete_journal(cx: &Cx, Form(_form): Form<EmptyForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM journals WHERE user_id=$1")
        .bind(user.id)
        .fetch_one(pool)
        .await?;
    if count <= 1 {
        return Ok(see_other(flash_url(
            &format!("/journal/{}", journal_id(cx)?),
            None,
            Some("Keep at least one journal."),
        )));
    }
    sqlx::query("DELETE FROM journals WHERE id=$1 AND user_id=$2")
        .bind(journal_id(cx)?)
        .bind(user.id)
        .execute(pool)
        .await?;
    Ok(see_other(flash_url(
        "/journal/setup",
        Some("Journal deleted"),
        None,
    )))
}

#[page("/(app)/journal/new")]
pub async fn new_entry_chooser(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let journals: Vec<Journal> =
        sqlx::query_as("SELECT * FROM journals WHERE user_id=$1 ORDER BY sort_order, name")
            .bind(user.id)
            .fetch_all(pool)
            .await?;
    let date = query_value(cx, "date")
        .and_then(|value| NaiveDate::parse_from_str(&value, "%Y-%m-%d").ok())
        .unwrap_or_else(|| today_for(user));
    let today = today_for(user);

    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div><div class="pf-eyebrow"><a href="/journal">"Journal"</a><span>"/"</span><span>"New entry"</span></div><h1 class="pf-page-title display">"Write an entry"</h1><p class="pf-page-sub">(format!("Choose a journal for {}. One entry per date.", fmt_long_date(date)))</p></div>
                    <div class="pf-actions"><a class="pf-btn ghost" href="/journal">"All journals"</a></div>
                </div>
                if journals.is_empty() {
                    <div class="pf-empty page"><span class="icon icon-lg muted">"auto_stories"</span><div class="pf-empty-title">"No journals yet"</div><p class="pf-empty-copy">"Create a journal first; then entries have a private home."</p><a class="pf-btn" href="/journal/setup">"Create a journal"</a></div>
                } else {
                    <div class="pf-grid-2">
                        for journal in &journals {
                            <div class="pf-card stack" style="gap:8px">
                                <div class="row between"><span class="row" style="gap:6px"><span class=(format!("pf-dot {}", journal.color))></span><strong>(journal.name.as_str())</strong></span><span class="pf-badge">(if journal.is_locked { "locked" } else { "open" })</span></div>
                                if !journal.description.is_empty() { <p class="small muted" style="margin:0">(journal.description.as_str())</p> }
                                <form method="post" action=(format!("/journal/{}/new", journal.id)) class="row wrap" style="gap:6px">
                                    <input class="pf-input" type="date" name="date" value=(date.format("%Y-%m-%d").to_string()) max=(today.format("%Y-%m-%d").to_string()) aria-label="Entry date">
                                    <button class="pf-btn primary sm" type="submit">"Open entry"</button>
                                </form>
                                <a class="tiny muted" href=(format!("/journal/{}", journal.id))>"Journal home →"</a>
                            </div>
                        }
                    </div>
                }
            </div>
            <aside class="pf-context">
                <div class="pf-context-head"><span>"NEW ENTRY"</span></div>
                <div class="pf-context-section"><h3>"One per day"</h3><div class="pf-card compact small muted">"Opening an existing date takes you to that entry instead of creating a duplicate."</div></div>
                <div class="pf-context-section"><h3>"Prompt"</h3><div class="pf-card compact small">(prompt_for(date))</div></div>
            </aside>
        </div>
    })
}

#[page("/(app)/journal/timeline")]
pub async fn journal_timeline(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let journals: Vec<Journal> =
        sqlx::query_as("SELECT * FROM journals WHERE user_id=$1 ORDER BY sort_order, name")
            .bind(user.id)
            .fetch_all(pool)
            .await?;
    let key = journal_key(cx);
    let mut timeline: Vec<(Journal, JournalEntry)> = Vec::new();
    for journal in &journals {
        if journal.is_locked && !is_unlocked(pool, user.id, journal.id, session_id(cx)).await? {
            continue;
        }
        let entries = list_entries(pool, &key, user.id, Some(journal.id), None, None, 200).await?;
        for entry in entries {
            timeline.push((journal.clone(), entry));
        }
    }
    timeline.sort_by(|a, b| {
        b.1.entry_date
            .cmp(&a.1.entry_date)
            .then_with(|| b.1.updated_at.cmp(&a.1.updated_at))
    });
    let today = today_for(user);
    let total = timeline.len();
    let on_this_day: Vec<(Journal, JournalEntry)> = timeline
        .iter()
        .filter(|(_, entry)| {
            entry.entry_date.month() == today.month()
                && entry.entry_date.day() == today.day()
                && entry.entry_date != today
        })
        .take(6)
        .cloned()
        .collect();
    let mut months: Vec<(String, usize)> = Vec::new();
    for (_, entry) in &timeline {
        let label = entry.entry_date.format("%B %Y").to_string();
        if let Some((_, count)) = months.iter_mut().find(|(month, _)| month == &label) {
            *count += 1;
        } else {
            months.push((label, 1));
        }
    }
    let locked_journals = journals.iter().filter(|journal| journal.is_locked).count();

    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div><div class="pf-eyebrow"><a href="/journal">"Journal"</a><span>"/"</span><span>"Timeline"</span></div><h1 class="pf-page-title display">"Timeline"</h1><p class="pf-page-sub">(format!("{} entries across {} journals. Locked journals stay out until unlocked.", total, journals.len()))</p></div>
                    <div class="pf-actions"><a class="pf-btn primary" href="/journal/new"><span class="icon icon-sm">"add"</span>"New entry"</a></div>
                </div>
                if !on_this_day.is_empty() {
                    <section class="pf-section" style="margin-top:0"><div class="pf-section-head"><div class="pf-section-title">"On this day"</div></div><div class="pf-card flush">
                        for (journal, entry) in &on_this_day {
                            <a class="pf-list-row" href=(format!("/journal/entry/{}", entry.id))><span class="tiny muted" style="width:56px">(entry.entry_date.format("%Y").to_string())</span><span class="pf-dot dot-cyan"></span><span class="grow truncate">(entry.title.as_str())</span><span class="tiny muted">(journal.name.as_str())</span></a>
                        }
                    </div></section>
                }
                if timeline.is_empty() {
                    <div class="pf-empty page"><span class="icon icon-lg muted">"calendar_month"</span><div class="pf-empty-title">"No entries to show"</div><p class="pf-empty-copy">"Write an entry, or unlock a locked journal to include it in the timeline."</p><a class="pf-btn" href="/journal/new">"Write an entry"</a></div>
                } else {
                    for (journal, entry) in &timeline {
                        <a class="pf-list-row" href=(format!("/journal/entry/{}", entry.id)) style="border-bottom:1px solid #1f1f1f">
                            <span class="tiny muted" style="width:76px">(entry.entry_date.format("%b %-d").to_string())</span>
                            <span class=(format!("pf-dot {}", journal.color))></span>
                            <div class="stack grow" style="gap:1px;min-width:0"><span class="small truncate">(entry.title.as_str())</span><span class="tiny muted truncate">(truncate_chars(&entry.body_md, 100))</span></div>
                            if let Some(mood) = entry.mood { <span class="pf-mood-pill">(mood_label(mood))</span> }
                            <span class="pf-badge">(journal.name.as_str())</span>
                        </a>
                    }
                }
            </div>
            <aside class="pf-context">
                <div class="pf-context-head"><span>"TIMELINE"</span><span class="tiny muted">(format!("{} entries", total))</span></div>
                <div class="pf-context-section"><h3>"Months"</h3><div class="pf-card compact stack" style="gap:3px">
                    for (month, count) in &months {
                        <div class="row between small"><span>(month.as_str())</span><span class="muted">(count)</span></div>
                    }
                </div></div>
                <div class="pf-context-section"><h3>"Journals"</h3><div class="pf-card compact stack" style="gap:3px">
                    for journal in &journals {
                        <a class="row between small" href=(format!("/journal/{}", journal.id))><span class="row" style="gap:6px"><span class=(format!("pf-dot {}", journal.color))></span><span class="truncate">(journal.name.as_str())</span></span>if journal.is_locked { <span class="icon icon-xs muted">"lock"</span> }</a>
                    }
                    if locked_journals > 0 { <span class="tiny muted">(format!("{} locked journal(s) hidden", locked_journals))</span> }
                </div></div>
                <div class="pf-context-section"><h3>"Calendar"</h3><div class="pf-card compact small muted">"Open a journal's calendar for a month grid with moods and one-click entry creation."</div></div>
            </aside>
        </div>
    })
}
