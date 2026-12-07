use std::collections::HashMap;

use chrono::{Duration, Utc};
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
    auth::current,
    models::ActivityEvent,
    state::pool,
    views::{
        common::{flash_url, fmt_day, fmt_day_year, today_for},
        widgets::{heatmap, heatmap_cells},
    },
};

path_param!(event_id: Uuid else not_found);

#[derive(Debug, Deserialize)]
pub struct HideForm {}

pub fn kind_icon(kind: &str) -> &'static str {
    match kind.split('.').next().unwrap_or("") {
        "task" => "check_box",
        "note" => "description",
        "habit" => "repeat",
        "book" => "book_2",
        "idea" => "lightbulb",
        "journal" => "auto_stories",
        "project" => "folder_open",
        "inbox" => "inbox",
        "media" => "image",
        "board" => "dashboard",
        "review" => "calendar_view_week",
        "settings" => "settings",
        _ => "bolt",
    }
}

fn local_date(event: &ActivityEvent, timezone: &str) -> chrono::NaiveDate {
    timezone
        .parse::<chrono_tz::Tz>()
        .map(|tz| event.occurred_at.with_timezone(&tz).date_naive())
        .unwrap_or_else(|_| event.occurred_at.date_naive())
}

#[page("/(app)/activity")]
pub async fn activity(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let kind = crate::views::common::query_value(cx, "kind").unwrap_or_default();
    let range = crate::views::common::query_value(cx, "range")
        .and_then(|value| value.parse::<i64>().ok())
        .unwrap_or(30)
        .clamp(7, 365);
    let cutoff = Utc::now() - Duration::days(range);
    let events: Vec<ActivityEvent> = if kind.is_empty() {
        sqlx::query_as(
            "SELECT * FROM activity_events WHERE user_id=$1 AND NOT hidden
             ORDER BY occurred_at DESC LIMIT 500",
        )
        .bind(user.id)
        .fetch_all(pool)
        .await?
    } else {
        sqlx::query_as(
            "SELECT * FROM activity_events WHERE user_id=$1 AND NOT hidden AND kind LIKE $2
             ORDER BY occurred_at DESC LIMIT 500",
        )
        .bind(user.id)
        .bind(format!("{kind}.%"))
        .fetch_all(pool)
        .await?
    };
    let in_range: Vec<ActivityEvent> = events
        .iter()
        .filter(|event| event.occurred_at >= cutoff)
        .cloned()
        .collect();
    let counts_by_date: HashMap<chrono::NaiveDate, i64> = {
        let mut map = HashMap::new();
        for event in &events {
            *map.entry(local_date(event, &user.timezone)).or_insert(0) += 1;
        }
        map
    };
    let cells = heatmap_cells(today_for(user), &counts_by_date, 26);
    let mut days: Vec<(chrono::NaiveDate, Vec<ActivityEvent>)> = Vec::new();
    for event in &in_range {
        let date = local_date(event, &user.timezone);
        if let Some((last, items)) = days.last_mut()
            && *last == date
        {
            items.push(event.clone());
            continue;
        }
        days.push((date, vec![event.clone()]));
    }
    let kinds: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT split_part(kind, '.', 1) FROM activity_events WHERE user_id=$1 ORDER BY 1",
    )
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    let total_week = events
        .iter()
        .filter(|event| event.occurred_at >= Utc::now() - Duration::days(7))
        .count();
    let total_today = events
        .iter()
        .filter(|event| local_date(event, &user.timezone) == today_for(user))
        .count();
    let busiest = counts_by_date
        .iter()
        .max_by_key(|(_, count)| **count)
        .map(|(date, count)| (*date, *count));

    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div>
                        <div class="pf-eyebrow">"Track / Record"</div>
                        <h1 class="pf-page-title display">"Activity"</h1>
                        <p class="pf-page-sub">"A factual trail of what you actually did. Journal bodies never appear here."</p>
                    </div>
                    <div class="pf-actions">
                        <div class="pf-segmented">
                            for (value, label) in [(7, "7d"), (30, "30d"), (90, "90d"), (365, "1y")] {
                                <a href=(format!("/activity?range={value}{}", if kind.is_empty() { String::new() } else { format!("&kind={kind}") })) class=(if range == value { "active" } else { "" })>(label)</a>
                            }
                        </div>
                    </div>
                </div>

                <div class="pf-grid-4" style="margin-bottom:18px">
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(total_today)</span><span class="label">"Events today"</span></div></div>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(total_week)</span><span class="label">"Last 7 days"</span></div></div>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(in_range.len())</span><span class="label">(format!("In {} days", range))</span></div></div>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">
                        if let Some((date, count)) = busiest { (format!("{} · {}", count, fmt_day(date))) } else { ("—".to_owned()) }
                    </span><span class="label">"Busiest day"</span></div></div>
                </div>

                <section class="pf-card" style="margin-bottom:18px">
                    <div class="pf-card-head"><span class="pf-card-title">"Last 26 weeks"</span><span class="tiny muted">"all visible events"</span></div>
                    heatmap(cells: cells, weeks: 26, label: "Activity over 26 weeks")
                </section>

                <div class="row wrap between" style="margin-bottom:10px">
                    <div class="row wrap" style="gap:2px">
                        <a class=(if kind.is_empty() { "pf-btn ghost sm active" } else { "pf-btn ghost sm" }) href=(format!("/activity?range={range}"))>"All"</a>
                        for value in &kinds {
                            <a class=(if kind == *value { "pf-btn ghost sm active" } else { "pf-btn ghost sm" }) href=(format!("/activity?range={range}&kind={value}"))>
                                <span class="icon icon-xs">(kind_icon(value))</span>(value)
                            </a>
                        }
                    </div>
                    <span class="tiny muted">"newest first"</span>
                </div>

                if days.is_empty() {
                    <div class="pf-empty page">
                        <span class="icon icon-lg muted">"bolt"</span>
                        <div class="pf-empty-title">"No activity recorded yet"</div>
                        <p class="pf-empty-copy">"Create a task, save a note, check a habit or log a reading session. Real events appear here as you work."</p>
                        <div class="row">
                            <a class="pf-btn" href="/">"Go to Today"</a>
                            <form method="post" action="/notes/quick">
                                <input type="hidden" name="kind" value="note">
                                <button class="pf-btn ghost" type="submit">"Write a note"</button>
                            </form>
                        </div>
                    </div>
                } else {
                    for (date, day_events) in &days {
                        <section class="pf-section" style="margin-top:0">
                            <div class="pf-section-head">
                                <div class="pf-section-title">(fmt_day(*date)) <span class="muted">(day_events.len())</span></div>
                                <span class="tiny muted">(if *date == today_for(user) { "today" } else { "" })</span>
                            </div>
                            <div class="pf-card flush">
                                for event in day_events {
                                    <div class="pf-list-row">
                                        <span class="icon icon-sm muted">(kind_icon(&event.kind))</span>
                                        <div class="stack grow" style="gap:1px;min-width:0">
                                            <span class="small">(event.title.as_str())</span>
                                            if !event.detail.is_empty() {
                                                <span class="tiny muted truncate">(event.detail.as_str())</span>
                                            }
                                        </div>
                                        <span class="pf-badge">(event.kind.as_str())</span>
                                        <span class="tiny muted">(fmt_day_year(event.occurred_at.date_naive()))</span>
                                        <form method="post" action=(format!("/activity/{}/hide", event.id))>
                                            <button class="pf-btn ghost icon-only sm" type="submit" aria-label="Hide event" title="Hide from activity"><span class="icon icon-xs">"visibility_off"</span></button>
                                        </form>
                                    </div>
                                }
                            </div>
                        </section>
                    }
                }
            </div>

            <aside class="pf-context" aria-label="Activity context">
                <div class="pf-context-head"><span>"RECORD"</span><span class="tiny muted">(format!("{} visible", events.len()))</span></div>
                <div class="pf-context-section">
                    <h3>"What is logged"</h3>
                    <div class="pf-card compact small muted">"Tasks, notes, habits, reading, ideas, projects, inbox triage, journal entry metadata, boards and settings. Hiding an event removes it from this view only."</div>
                </div>
                <div class="pf-context-section">
                    <h3>"By kind"</h3>
                    <div class="pf-card compact stack" style="gap:4px">
                        for value in &kinds {
                            <a class="row between small" href=(format!("/activity?kind={value}&range={range}"))>
                                <span class="row" style="gap:6px"><span class="icon icon-sm muted">(kind_icon(value))</span>(value)</span>
                                <span class="muted">(events.iter().filter(|event| event.kind.starts_with(value.as_str())).count())</span>
                            </a>
                        }
                        if kinds.is_empty() {
                            <span class="small muted">"Nothing logged yet."</span>
                        }
                    </div>
                </div>
                <div class="pf-context-section">
                    <h3>"Privacy"</h3>
                    <div class="pf-card compact small muted">"Journal entry events store only the date and mood. Encrypted body text stays out of the index."</div>
                </div>
            </aside>
        </div>
    })
}

#[route(GET "/(app)/record")]
pub async fn record_redirect(cx: &Cx) -> Result<SeeOther> {
    let _ = cx;
    Ok(see_other("/activity"))
}

#[route(POST "/(app)/activity/{event_id}/hide")]
pub async fn hide(cx: &Cx, Form(_form): Form<HideForm>) -> Result<SeeOther> {
    sqlx::query("UPDATE activity_events SET hidden = NOT hidden WHERE id=$1 AND user_id=$2")
        .bind(event_id(cx)?)
        .bind(current(cx).id)
        .execute(pool(cx))
        .await?;
    Ok(see_other(flash_url(
        "/activity",
        Some("Activity updated"),
        None,
    )))
}
