use std::collections::{HashMap, HashSet};

use chrono::{Datelike, Duration, NaiveDate};
use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{
        content::Form,
        error::{SeeOther, see_other},
        page, path_param, route,
    },
    view::{View, view},
};
use uuid::Uuid;

use crate::{
    auth::{current, log_activity},
    models::{Habit, HabitLog},
    state::pool,
    views::{
        common::{flash_url, fmt_day, protocol_icon, protocol_label, streak_for_dates, today_for},
        widgets::{heatmap, heatmap_cells, protocol_name},
    },
};

path_param!(habit_id: Uuid else not_found);

#[derive(Debug, Deserialize)]
pub struct HabitForm {
    pub name: String,
    pub description: Option<String>,
    pub protocol: Option<String>,
    pub target_minutes: Option<i32>,
    pub unit: Option<String>,
    pub redirect: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct HabitUpdateForm {
    pub name: String,
    pub description: Option<String>,
    pub protocol: Option<String>,
    pub target_minutes: Option<i32>,
    pub unit: Option<String>,
    pub active: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CheckForm {
    pub date: Option<String>,
    pub redirect: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct LogForm {
    pub date: Option<String>,
    pub minutes: Option<i32>,
    pub note: Option<String>,
    pub redirect: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct DeleteForm {}

fn protocol(value: Option<&str>) -> &'static str {
    match value {
        Some("afternoon") => "afternoon",
        Some("night") => "night",
        Some("anytime") => "anytime",
        _ => "morning",
    }
}

fn parse_date(value: Option<&str>) -> Option<NaiveDate> {
    value
        .filter(|value| !value.trim().is_empty())
        .and_then(|value| NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d").ok())
}

pub(crate) fn week_days(today: NaiveDate, week_start: i16) -> Vec<NaiveDate> {
    let offset = (today.weekday().num_days_from_sunday() as i16 - week_start).rem_euclid(7);
    let start = today - Duration::days(i64::from(offset));
    (0..7).map(|day| start + Duration::days(day)).collect()
}

#[page("/(app)/habits")]
pub async fn habits(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let habits: Vec<Habit> = sqlx::query_as(
        "SELECT * FROM habits WHERE user_id = $1 AND active ORDER BY sort_order, lower(name)",
    )
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    let logs: Vec<HabitLog> = sqlx::query_as(
        "SELECT * FROM habit_logs WHERE user_id = $1 AND completed AND log_date >= $2",
    )
    .bind(user.id)
    .bind(today_for(user) - Duration::days(120))
    .fetch_all(pool)
    .await?;
    let today = today_for(user);
    let days = week_days(today, user.week_start);
    let completed: HashSet<(Uuid, NaiveDate)> = logs
        .iter()
        .filter(|log| log.completed)
        .map(|log| (log.habit_id, log.log_date))
        .collect();
    let by_habit: HashMap<Uuid, Vec<NaiveDate>> = {
        let mut map: HashMap<Uuid, Vec<NaiveDate>> = HashMap::new();
        for log in &logs {
            map.entry(log.habit_id).or_default().push(log.log_date);
        }
        map
    };
    let all_counts: HashMap<NaiveDate, i64> = {
        let mut map = HashMap::new();
        for log in &logs {
            *map.entry(log.log_date).or_insert(0) += 1;
        }
        map
    };
    let cells = heatmap_cells(today, &all_counts, 20);
    let done_today = habits
        .iter()
        .filter(|habit| completed.contains(&(habit.id, today)))
        .count();
    let week_done = habits
        .iter()
        .map(|habit| {
            days.iter()
                .filter(|day| completed.contains(&(habit.id, **day)))
                .count()
        })
        .sum::<usize>();
    let created = crate::views::common::query_value(cx, "new").is_some();

    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div>
                        <div class="pf-eyebrow">"Life / Habits"</div>
                        <h1 class="pf-page-title display">"Habits"</h1>
                        <p class="pf-page-sub">"Small protocols, kept daily. The grid is the truth; nothing is pre-filled."</p>
                    </div>
                    <div class="pf-actions">
                        <a class="pf-btn primary" href="/habits?new=1"><span class="icon icon-sm">"add"</span>"New habit"</a>
                    </div>
                </div>

                <div class="pf-grid-4" style="margin-bottom:18px">
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(format!("{done_today}/{}", habits.len()))</span><span class="label">"Done today"</span></div></div>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(week_done)</span><span class="label">"Checks this week"</span></div></div>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(habits.len())</span><span class="label">"Active habits"</span></div></div>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(logs.len())</span><span class="label">"Checks · 17 weeks"</span></div></div>
                </div>

                if created || habits.is_empty() {
                    <section class="pf-card" style="margin-bottom:18px">
                        <div class="pf-card-head"><span class="pf-card-title">"Create a habit"</span><span class="tiny muted">"start empty, tick daily"</span></div>
                        <form method="post" action="/habits" class="pf-form">
                            <div class="pf-field-row"><label for="habit-name">"Name"</label><div class="value"><input id="habit-name" class="pf-input" name="name" placeholder="Deep work, Walk, Read…" required="true" maxlength="120"></div></div>
                            <div class="pf-field-row"><label for="habit-desc">"Why"</label><div class="value"><input id="habit-desc" class="pf-input" name="description" maxlength="1000" placeholder="Optional cue or intention"></div></div>
                            <div class="pf-field-row">
                                <label for="habit-protocol">"Protocol"</label>
                                <div class="value">
                                    <select id="habit-protocol" class="pf-select" name="protocol">
                                        <option value="morning">"Morning"</option>
                                        <option value="afternoon">"Afternoon"</option>
                                        <option value="night">"Night"</option>
                                        <option value="anytime">"Anytime"</option>
                                    </select>
                                    <input class="pf-input" type="number" name="target_minutes" min="1" max="1440" placeholder="Target minutes" style="max-width:150px">
                                    <input class="pf-input" name="unit" value="minutes" maxlength="20" aria-label="Unit" style="max-width:110px">
                                </div>
                            </div>
                            <div class="row between"><span class="hint">"Targets are optional. A check without minutes counts as done."</span><button class="pf-btn primary" type="submit">"Create habit"</button></div>
                        </form>
                    </section>
                }

                <section class="pf-section" style="margin-top:0">
                    <div class="pf-section-head">
                        <div class="pf-section-title">"This week"</div>
                        <span class="tiny muted">(format!("{} – {}", fmt_day(days[0]), fmt_day(days[6])))</span>
                    </div>
                    if habits.is_empty() {
                        <div class="pf-empty page">
                            <span class="icon icon-lg muted">"repeat"</span>
                            <div class="pf-empty-title">"No habits yet"</div>
                            <p class="pf-empty-copy">"Habits are the few things you repeat on purpose. Add one, then start ticking. Every check is a real log row."</p>
                            <a class="pf-btn" href="/habits?new=1">"Create your first habit"</a>
                        </div>
                    } else {
                        <div class="pf-card flush">
                            <div class="pf-habit-head">
                                <span>"Habit"</span>
                                <div class="pf-week-days">
                                    for day in &days {
                                        <span class=(if *day == today { "today" } else { "" })>(day.format("%a").to_string())</span>
                                    }
                                </div>
                                <span>"Streak"</span>
                            </div>
                            for habit in &habits {
                                <div class="pf-habit-row">
                                    <div class="stack" style="gap:2px">
                                        <a href=(format!("/habits/{}", habit.id)) class="row" style="gap:7px">
                                            <span class="icon icon-sm muted">(protocol_icon(&habit.protocol))</span>
                                            <strong>(habit.name.as_str())</strong>
                                        </a>
                                        <span class="tiny muted">
                                            (protocol_label(&habit.protocol))
                                            if let Some(target) = habit.target_minutes {
                                                (format!(" · {} min", target))
                                            }
                                        </span>
                                    </div>
                                    <div class="pf-week-days">
                                        for day in &days {
                                            <form method="post" action=(format!("/habits/{}/check", habit.id))>
                                                <input type="hidden" name="date" value=(day.format("%Y-%m-%d").to_string())>
                                                <input type="hidden" name="redirect" value="/habits">
                                                <button class=(if completed.contains(&(habit.id, *day)) { "pf-week-check done" } else { "pf-week-check" }) type="submit" aria-label=(format!("Toggle {} on {}", habit.name, fmt_day(*day)))>
                                                    if completed.contains(&(habit.id, *day)) {
                                                        <span class="icon icon-xs">"check"</span>
                                                    } else {
                                                        <span class="pf-week-dot"></span>
                                                    }
                                                </button>
                                            </form>
                                        }
                                    </div>
                                    <div class="row" style="gap:4px;justify-content:flex-end">
                                        <span class="pf-badge">
                                            (streak_for_dates(today, by_habit.get(&habit.id).map(|dates| dates.as_slice()).unwrap_or(&[])))
                                        </span>
                                        <span class="tiny muted">"d"</span>
                                    </div>
                                </div>
                            }
                        </div>
                    }
                </section>

                <section class="pf-section">
                    <div class="pf-section-head"><div class="pf-section-title">"Consistency · 20 weeks"</div></div>
                    <div class="pf-card">
                        heatmap(cells: cells, weeks: 20, label: "Habit checks over the last 20 weeks")
                    </div>
                </section>
            </div>

            <aside class="pf-context" aria-label="Habits context">
                <div class="pf-context-head"><span>"PROTOCOLS"</span><span class="tiny muted">(format!("{} active", habits.len()))</span></div>
                <div class="pf-context-section">
                    <h3>"Today"</h3>
                    <div class="pf-card compact">
                        <div class="pf-stat-row">
                            <div class="pf-meta-stat"><span class="value">(done_today)</span><span class="label">"Done"</span></div>
                            <div class="pf-meta-stat"><span class="value">(habits.len().saturating_sub(done_today))</span><span class="label">"Left"</span></div>
                        </div>
                        <div class="pf-divider"></div>
                        <div class="small muted">"A missed day is data, not a verdict. The streak skips today until midnight."</div>
                    </div>
                </div>
                <div class="pf-context-section">
                    <h3>"ById"</h3>
                    <div class="pf-card compact stack" style="gap:4px">
                        for habit in habits.iter().take(8) {
                            <a href=(format!("/habits/{}", habit.id)) class="row between small">
                                <span class="truncate">(habit.name.as_str())</span>
                                <span class="muted">(streak_for_dates(today, by_habit.get(&habit.id).map(|d| d.as_slice()).unwrap_or(&[])))</span>
                            </a>
                        }
                        if habits.is_empty() {
                            <span class="small muted">"No habits yet."</span>
                        }
                    </div>
                </div>
            </aside>
        </div>
    })
}

#[page("/(app)/habits/{habit_id}")]
pub async fn habit_detail(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let habit: Option<Habit> =
        sqlx::query_as("SELECT * FROM habits WHERE id = $1 AND user_id = $2")
            .bind(habit_id(cx)?)
            .bind(user.id)
            .fetch_optional(pool)
            .await?;
    let Some(record) = habit else {
        return Err(topcoat::router::error::not_found().into());
    };
    let logs: Vec<HabitLog> = sqlx::query_as(
        "SELECT * FROM habit_logs WHERE user_id = $1 AND habit_id = $2 ORDER BY log_date DESC LIMIT 120",
    )
    .bind(user.id)
    .bind(record.id)
    .fetch_all(pool)
    .await?;
    let completed_dates: Vec<NaiveDate> = logs
        .iter()
        .filter(|log| log.completed)
        .map(|log| log.log_date)
        .collect();
    let completed_set: HashSet<NaiveDate> = completed_dates.iter().copied().collect();
    let counts: HashMap<NaiveDate, i64> = completed_dates.iter().map(|date| (*date, 1)).collect();
    let today = today_for(user);
    let cells = heatmap_cells(today, &counts, 26);
    let days = week_days(today, user.week_start);
    let streak = streak_for_dates(today, &completed_dates);
    let thirty_ago = today - Duration::days(29);
    let last_30 = completed_dates
        .iter()
        .filter(|date| **date > thirty_ago)
        .count();
    let total_minutes: i64 = logs
        .iter()
        .filter_map(|log| log.minutes)
        .map(i64::from)
        .sum();
    let week_checks = days
        .iter()
        .filter(|day| completed_set.contains(day))
        .count();
    let redirect = format!("/habits/{}", record.id);

    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div>
                        <div class="pf-eyebrow"><a href="/habits">"Habits"</a><span>"/"</span><span>(record.name.as_str())</span></div>
                        <h1 class="pf-page-title display">(record.name.as_str())</h1>
                        <p class="pf-page-sub">
                            (protocol_name(&record))
                            if !record.description.is_empty() {
                                <span>(format!(" · {}", record.description))</span>
                            }
                        </p>
                    </div>
                    <div class="pf-actions">
                        <form method="post" action=(format!("/habits/{}/check", record.id))>
                            <input type="hidden" name="date" value=(today.format("%Y-%m-%d").to_string())>
                            <input type="hidden" name="redirect" value=(redirect.clone())>
                            <button class=(if completed_set.contains(&today) { "pf-btn success" } else { "pf-btn primary" }) type="submit">
                                <span class="icon icon-sm">(if completed_set.contains(&today) { "check_circle" } else { "add_circle" })</span>
                                (if completed_set.contains(&today) { "Done today" } else { "Check today" })
                            </button>
                        </form>
                    </div>
                </div>

                <div class="pf-grid-4" style="margin-bottom:18px">
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(streak)</span><span class="label">"Day streak"</span></div></div>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(last_30)</span><span class="label">"Last 30 days"</span></div></div>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(week_checks)</span><span class="label">"Checks this week"</span></div></div>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(total_minutes)</span><span class="label">"Minutes logged"</span></div></div>
                </div>

                <section class="pf-card" style="margin-bottom:18px">
                    <div class="pf-card-head">
                        <span class="pf-card-title">"Focus timer"</span>
                        <span class="tiny muted">"local timer · save when you stop"</span>
                    </div>
                    <div class="row between wrap" data-timer=(record.id.to_string()) style="gap:12px">
                        <div class="pf-timer-display" data-timer-display="true">"00:00"</div>
                        <div class="row" style="gap:6px">
                            <button class="pf-btn primary" type="button" data-timer-start="true">"Start"</button>
                            <button class="pf-btn" type="button" data-timer-pause="true" hidden="true">"Pause"</button>
                            <button class="pf-btn ghost" type="button" data-timer-reset="true">"Reset"</button>
                        </div>
                        <form method="post" action=(format!("/habits/{}/log", record.id)) class="row" style="gap:6px">
                            <input type="hidden" name="date" value=(today.format("%Y-%m-%d").to_string())>
                            <input type="hidden" name="redirect" value=(redirect.clone())>
                            <input class="pf-input" type="number" name="minutes" min="1" max="1440" placeholder="minutes" data-timer-minutes="true" style="width:100px" required="true">
                            <input class="pf-input" name="note" placeholder="what happened" style="width:170px" maxlength="500">
                            <button class="pf-btn" type="submit">"Log"</button>
                        </form>
                    </div>
                </section>

                <section class="pf-section">
                    <div class="pf-section-head">
                        <div class="pf-section-title">"Consistency"</div>
                        <span class="tiny muted">"26 weeks"</span>
                    </div>
                    <div class="pf-card">
                        heatmap(cells: cells, weeks: 26, label: "Habit history over 26 weeks")
                    </div>
                </section>

                <section class="pf-section">
                    <div class="pf-section-head"><div class="pf-section-title">"Log" <span class="muted">(logs.len())</span></div></div>
                    <div class="pf-card flush">
                        if logs.is_empty() {
                            <div class="pf-empty" style="border:0">
                                <div class="pf-empty-title">"Nothing logged yet"</div>
                                <p class="pf-empty-copy">"Tick today above, or log minutes after a focused session."</p>
                            </div>
                        } else {
                            for log in &logs {
                                <div class="pf-list-row">
                                    <span class=(if log.completed { "icon icon-sm success" } else { "icon icon-sm muted" })>(if log.completed { "check_circle" } else { "remove_circle" })</span>
                                    <span class="grow">(fmt_day(log.log_date))</span>
                                    if let Some(minutes) = log.minutes {
                                        <span class="pf-badge">(format!("{} min", minutes))</span>
                                    }
                                    if !log.note.is_empty() {
                                        <span class="small muted truncate" style="max-width:260px">(log.note.as_str())</span>
                                    }
                                </div>
                            }
                        }
                    </div>
                </section>

                <section class="pf-section">
                    <div class="pf-section-head"><div class="pf-section-title">"Habit settings"</div></div>
                    <div class="pf-card">
                        <form method="post" action=(format!("/habits/{}/update", record.id)) class="pf-form">
                            <div class="pf-field-row"><label for="edit-habit-name">"Name"</label><div class="value"><input id="edit-habit-name" class="pf-input" name="name" value=(record.name.as_str()) required="true" maxlength="120"></div></div>
                            <div class="pf-field-row"><label for="edit-habit-desc">"Why"</label><div class="value"><input id="edit-habit-desc" class="pf-input" name="description" value=(record.description.as_str()) maxlength="1000"></div></div>
                            <div class="pf-field-row">
                                <label for="edit-protocol">"Protocol"</label>
                                <div class="value">
                                    <select id="edit-protocol" class="pf-select" name="protocol">
                                        for option in ["morning", "afternoon", "night", "anytime"] {
                                            <option value=(option) if record.protocol == option { selected="true" }>(protocol_label(option))</option>
                                        }
                                    </select>
                                    <input class="pf-input" type="number" name="target_minutes" min="1" max="1440" value=(record.target_minutes.map(|m| m.to_string()).unwrap_or_default()) placeholder="Target" style="max-width:120px">
                                    <input class="pf-input" name="unit" value=(record.unit.as_str()) maxlength="20" style="max-width:110px" aria-label="Unit">
                                </div>
                            </div>
                            <div class="pf-field-row"><label for="edit-active">"Active"</label><div class="value"><input type="checkbox" id="edit-active" name="active" value="true" checked=(record.active)></div></div>
                            <div class="row between"><a class="small muted" href="/habits">"All habits"</a><button class="pf-btn primary" type="submit">"Save habit"</button></div>
                        </form>
                        <div class="pf-divider"></div>
                        <form method="post" action=(format!("/habits/{}/delete", record.id))>
                            <button class="pf-btn danger sm" type="submit">"Delete habit and its logs"</button>
                        </form>
                    </div>
                </section>
            </div>

            <aside class="pf-context" aria-label="Habit context">
                <div class="pf-context-head"><span>"HABIT"</span><span class="tiny muted">(if record.active { "active" } else { "paused" })</span></div>
                <div class="pf-context-section">
                    <h3>"This week"</h3>
                    <div class="pf-card compact">
                        <div class="row between" style="gap:4px">
                            for day in &days {
                                <form method="post" action=(format!("/habits/{}/check", record.id))>
                                    <input type="hidden" name="date" value=(day.format("%Y-%m-%d").to_string())>
                                    <input type="hidden" name="redirect" value=(redirect.clone())>
                                    <button class=(if completed_set.contains(day) { "pf-week-check done" } else { "pf-week-check" }) type="submit" title=(fmt_day(*day)) aria-label=(format!("Toggle {}", fmt_day(*day)))>
                                        if completed_set.contains(day) { <span class="icon icon-xs">"check"</span> } else { <span class="pf-week-dot"></span> }
                                    </button>
                                </form>
                            }
                        </div>
                    </div>
                </div>
                <div class="pf-context-section">
                    <h3>"Quick log"</h3>
                    <div class="pf-card compact">
                        <form method="post" action=(format!("/habits/{}/log", record.id)) class="stack" style="gap:6px">
                            <input type="hidden" name="redirect" value=(redirect.clone())>
                            <input class="pf-input" type="date" name="date" value=(today.format("%Y-%m-%d").to_string()) aria-label="Log date">
                            <input class="pf-input" type="number" name="minutes" min="1" max="1440" placeholder="Minutes" aria-label="Minutes">
                            <input class="pf-input" name="note" placeholder="Note" maxlength="500" aria-label="Note">
                            <button class="pf-btn sm" type="submit">"Add log"</button>
                        </form>
                    </div>
                </div>
            </aside>
        </div>
    })
}

#[route(POST "/(app)/habits")]
pub async fn create_habit(cx: &Cx, Form(form): Form<HabitForm>) -> Result<SeeOther> {
    let name = form.name.trim();
    if name.is_empty() {
        return Ok(see_other(flash_url(
            "/habits?new=1",
            None,
            Some("Name the habit."),
        )));
    }
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO habits (user_id, name, description, protocol, target_minutes, unit)
         VALUES ($1,$2,$3,$4,$5,$6) RETURNING id",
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
    .bind(protocol(form.protocol.as_deref()))
    .bind(
        form.target_minutes
            .filter(|minutes| *minutes > 0 && *minutes <= 1440),
    )
    .bind(
        form.unit
            .unwrap_or_else(|| "minutes".to_owned())
            .chars()
            .take(20)
            .collect::<String>(),
    )
    .fetch_one(pool(cx))
    .await?;
    log_activity(
        pool(cx),
        current(cx).id,
        "habit.create",
        "Created a habit",
        name,
        Some("habit"),
        Some(id),
    )
    .await;
    let target =
        crate::web::quick_add::safe_return(form.redirect.as_deref(), &format!("/habits/{id}"));
    Ok(see_other(flash_url(&target, Some("Habit created"), None)))
}

#[route(POST "/(app)/habits/{habit_id}/update")]
pub async fn update_habit(cx: &Cx, Form(form): Form<HabitUpdateForm>) -> Result<SeeOther> {
    let active = form.active.as_deref() == Some("true");
    sqlx::query(
        "UPDATE habits SET name=$3, description=$4, protocol=$5, target_minutes=$6, unit=$7,
            active=$8, updated_at=now() WHERE id=$1 AND user_id=$2",
    )
    .bind(habit_id(cx)?)
    .bind(current(cx).id)
    .bind(form.name.trim().chars().take(120).collect::<String>())
    .bind(
        form.description
            .unwrap_or_default()
            .chars()
            .take(1000)
            .collect::<String>(),
    )
    .bind(protocol(form.protocol.as_deref()))
    .bind(
        form.target_minutes
            .filter(|minutes| *minutes > 0 && *minutes <= 1440),
    )
    .bind(
        form.unit
            .unwrap_or_else(|| "minutes".to_owned())
            .chars()
            .take(20)
            .collect::<String>(),
    )
    .bind(active)
    .execute(pool(cx))
    .await?;
    Ok(see_other(flash_url(
        &format!("/habits/{}", habit_id(cx)?),
        Some("Habit saved"),
        None,
    )))
}

#[route(POST "/(app)/habits/{habit_id}/check")]
pub async fn check(cx: &Cx, Form(form): Form<CheckForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let date = parse_date(form.date.as_deref()).unwrap_or_else(|| today_for(user));
    let existing: Option<(Uuid, bool)> = sqlx::query_as(
        "SELECT id, completed FROM habit_logs WHERE habit_id=$1 AND log_date=$2 AND user_id=$3",
    )
    .bind(habit_id(cx)?)
    .bind(date)
    .bind(user.id)
    .fetch_optional(pool)
    .await?;
    match existing {
        Some((id, true)) => {
            sqlx::query("DELETE FROM habit_logs WHERE id = $1 AND user_id = $2")
                .bind(id)
                .bind(user.id)
                .execute(pool)
                .await?;
        }
        Some((id, false)) => {
            sqlx::query("UPDATE habit_logs SET completed = TRUE, updated_at=now() WHERE id=$1 AND user_id=$2")
                .bind(id)
                .bind(user.id)
                .execute(pool)
                .await?;
        }
        None => {
            let owned: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM habits WHERE id=$1 AND user_id=$2)",
            )
            .bind(habit_id(cx)?)
            .bind(user.id)
            .fetch_one(pool)
            .await?;
            if owned {
                sqlx::query("INSERT INTO habit_logs (user_id, habit_id, log_date, completed) VALUES ($1,$2,$3,TRUE)")
                    .bind(user.id)
                    .bind(habit_id(cx)?)
                    .bind(date)
                    .execute(pool)
                    .await?;
            }
        }
    }
    Ok(see_other(crate::web::quick_add::safe_return(
        form.redirect.as_deref(),
        "/habits",
    )))
}

#[route(POST "/(app)/habits/{habit_id}/log")]
pub async fn log_habit(cx: &Cx, Form(form): Form<LogForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let date = parse_date(form.date.as_deref()).unwrap_or_else(|| today_for(user));
    let minutes = form
        .minutes
        .filter(|minutes| *minutes > 0 && *minutes <= 1440);
    let note = form.note.unwrap_or_default();
    let owned: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM habits WHERE id=$1 AND user_id=$2)")
            .bind(habit_id(cx)?)
            .bind(user.id)
            .fetch_one(pool)
            .await?;
    if owned {
        sqlx::query(
            "INSERT INTO habit_logs (user_id, habit_id, log_date, completed, minutes, note)
             VALUES ($1,$2,$3,TRUE,$4,$5)
             ON CONFLICT (habit_id, log_date) DO UPDATE SET
                completed = TRUE,
                minutes = COALESCE(EXCLUDED.minutes, habit_logs.minutes),
                note = CASE WHEN EXCLUDED.note = '' THEN habit_logs.note ELSE EXCLUDED.note END,
                updated_at = now()",
        )
        .bind(user.id)
        .bind(habit_id(cx)?)
        .bind(date)
        .bind(minutes)
        .bind(note.chars().take(500).collect::<String>())
        .execute(pool)
        .await?;
    }
    Ok(see_other(flash_url(
        &crate::web::quick_add::safe_return(form.redirect.as_deref(), "/habits"),
        Some("Logged"),
        None,
    )))
}

#[route(POST "/(app)/habits/{habit_id}/delete")]
pub async fn delete(cx: &Cx, Form(_form): Form<DeleteForm>) -> Result<SeeOther> {
    sqlx::query("DELETE FROM habits WHERE id = $1 AND user_id = $2")
        .bind(habit_id(cx)?)
        .bind(current(cx).id)
        .execute(pool(cx))
        .await?;
    Ok(see_other(flash_url("/habits", Some("Habit deleted"), None)))
}
