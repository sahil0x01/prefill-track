use crate::{
    auth::{current, log_activity},
    models::WeeklyReview,
    state::pool,
    views::common::{flash_url, fmt_day, fmt_long_date, today_for, week_number, week_start_for},
};
use chrono::{Duration, NaiveDate};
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

#[derive(Debug, Deserialize)]
pub struct ReviewForm {
    pub week_start: String,
    pub wins: Option<String>,
    pub needs_attention: Option<String>,
    pub reflection: Option<String>,
}

fn parse_week(value: Option<&str>, fallback: NaiveDate) -> NaiveDate {
    value
        .filter(|value| !value.trim().is_empty())
        .and_then(|value| NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d").ok())
        .unwrap_or(fallback)
}

#[page("/(app)/review")]
pub async fn review(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let today = today_for(user);
    let this_week = week_start_for(today, user.week_start);
    let week_start = parse_week(
        crate::views::common::query_value(cx, "week").as_deref(),
        this_week,
    );
    let week_end = week_start + Duration::days(6);
    let review: Option<WeeklyReview> =
        sqlx::query_as("SELECT * FROM weekly_reviews WHERE user_id=$1 AND week_start=$2")
            .bind(user.id)
            .bind(week_start)
            .fetch_optional(pool)
            .await?;
    let completed_tasks: Vec<(String, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
        "SELECT title, completed_at FROM tasks
         WHERE user_id=$1 AND parent_task_id IS NULL AND completed
         AND completed_at::date BETWEEN $2 AND $3 ORDER BY completed_at DESC",
    )
    .bind(user.id)
    .bind(week_start)
    .bind(week_end)
    .fetch_all(pool)
    .await?;
    let open_tasks: Vec<(String, Option<NaiveDate>)> = sqlx::query_as(
        "SELECT title, due_date FROM tasks
         WHERE user_id=$1 AND parent_task_id IS NULL AND NOT completed
         ORDER BY due_date NULLS LAST, priority LIMIT 12",
    )
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    let habit_rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT h.name, count(l.id) FROM habits h LEFT JOIN habit_logs l
           ON l.habit_id=h.id AND l.completed AND l.log_date BETWEEN $2 AND $3
         WHERE h.user_id=$1 AND h.active GROUP BY h.id, h.name ORDER BY h.sort_order, lower(h.name)",
    )
    .bind(user.id)
    .bind(week_start)
    .bind(week_end)
    .fetch_all(pool)
    .await?;
    let notes_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM notes WHERE user_id=$1 AND created_at::date BETWEEN $2 AND $3",
    )
    .bind(user.id)
    .bind(week_start)
    .bind(week_end)
    .fetch_one(pool)
    .await?;
    let journal_days: Vec<(NaiveDate, Option<i16>)> = sqlx::query_as(
        "SELECT entry_date, mood FROM journal_entries WHERE user_id=$1
         AND entry_date BETWEEN $2 AND $3 ORDER BY entry_date",
    )
    .bind(user.id)
    .bind(week_start)
    .bind(week_end)
    .fetch_all(pool)
    .await?;
    let pages_read: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(GREATEST(delta,0)),0) FROM book_progress
         WHERE user_id=$1 AND logged_on BETWEEN $2 AND $3",
    )
    .bind(user.id)
    .bind(week_start)
    .bind(week_end)
    .fetch_one(pool)
    .await?;
    let inbox_triaged: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM inbox_items WHERE user_id=$1 AND status='triaged'
         AND triaged_at::date BETWEEN $2 AND $3",
    )
    .bind(user.id)
    .bind(week_start)
    .bind(week_end)
    .fetch_one(pool)
    .await?;
    let past: Vec<WeeklyReview> = sqlx::query_as(
        "SELECT * FROM weekly_reviews WHERE user_id=$1 AND week_start != $2
         ORDER BY week_start DESC LIMIT 8",
    )
    .bind(user.id)
    .bind(week_start)
    .fetch_all(pool)
    .await?;
    let is_current = week_start == this_week;

    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div>
                        <div class="pf-eyebrow">"Track / Review"</div>
                        <h1 class="pf-page-title display">"Weekly Review"</h1>
                        <p class="pf-page-sub">(format!("Week {} · {} – {}", week_number(week_start), fmt_long_date(week_start), fmt_long_date(week_end)))</p>
                    </div>
                    <div class="pf-actions">
                        <div class="pf-segmented">
                            <a href=(format!("/review?week={}", (week_start - Duration::days(7)).format("%Y-%m-%d")))>"←"</a>
                            <a href="/review" class=(if is_current { "active" } else { "" })>"This week"</a>
                            if week_start < this_week {
                                <a href=(format!("/review?week={}", (week_start + Duration::days(7)).format("%Y-%m-%d")))>"→"</a>
                            }
                        </div>
                    </div>
                </div>

                <div class="pf-grid-4" style="margin-bottom:18px">
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(completed_tasks.len())</span><span class="label">"Tasks completed"</span></div></div>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(habit_rows.iter().map(|row| row.1).sum::<i64>())</span><span class="label">"Habit checks"</span></div></div>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(notes_count)</span><span class="label">"Notes created"</span></div></div>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(pages_read)</span><span class="label">"Pages read"</span></div></div>
                </div>

                <div class="pf-grid-2" style="align-items:start;margin-bottom:18px">
                    <section class="pf-card">
                        <div class="pf-card-head"><span class="pf-card-title">"Done"</span><span class="tiny muted">(completed_tasks.len())</span></div>
                        if completed_tasks.is_empty() {
                            <p class="small muted" style="margin:0">"No completed tasks this week. Completed work appears here from the task record."</p>
                        } else {
                            <div class="stack" style="gap:4px">
                                for (title, _) in &completed_tasks {
                                    <div class="row small"><span class="icon icon-sm success">"check_circle"</span><span class="truncate">(title.as_str())</span></div>
                                }
                            </div>
                        }
                    </section>
                    <section class="pf-card">
                        <div class="pf-card-head"><span class="pf-card-title">"Still open"</span><span class="tiny muted">"whole workspace"</span></div>
                        if open_tasks.is_empty() {
                            <p class="small muted" style="margin:0">"No open tasks. The workspace is clear."</p>
                        } else {
                            <div class="stack" style="gap:4px">
                                for (title, due) in &open_tasks {
                                    <div class="row between small">
                                        <span class="truncate">(title.as_str())</span>
                                        if let Some(due) = due {
                                            <span class="tiny muted">(fmt_day(*due))</span>
                                        }
                                    </div>
                                }
                            </div>
                        }
                    </section>
                </div>

                <div class="pf-grid-3" style="align-items:start;margin-bottom:18px">
                    <section class="pf-card">
                        <div class="pf-card-head"><span class="pf-card-title">"Habits"</span></div>
                        if habit_rows.is_empty() {
                            <p class="small muted" style="margin:0">"No active habits."</p>
                        } else {
                            <div class="stack" style="gap:4px">
                                for (name, count) in &habit_rows {
                                    <div class="row between small">
                                        <span class="truncate">(name.as_str())</span>
                                        <span class="pf-badge">(format!("{}/7", count))</span>
                                    </div>
                                }
                            </div>
                        }
                    </section>
                    <section class="pf-card">
                        <div class="pf-card-head"><span class="pf-card-title">"Journal"</span><span class="tiny muted">"metadata only"</span></div>
                        if journal_days.is_empty() {
                            <p class="small muted" style="margin:0">"No journal entries this week."</p>
                        } else {
                            <div class="stack" style="gap:4px">
                                for (date, mood) in &journal_days {
                                    <div class="row between small">
                                        <a href=(format!("/journal?date={}", date.format("%Y-%m-%d")))>(fmt_day(*date))</a>
                                        <span class="tiny muted">(mood.map(crate::views::common::mood_label).unwrap_or("entry"))</span>
                                    </div>
                                }
                            </div>
                        }
                        <div class="pf-divider"></div>
                        <div class="row between small"><span class="muted">"Inbox triaged"</span><span>(inbox_triaged)</span></div>
                    </section>
                    <section class="pf-card">
                        <div class="pf-card-head"><span class="pf-card-title">"Next week"</span></div>
                        <p class="small muted" style="margin:0">"Pick the three things that would make next week feel complete, then put them on Today."</p>
                        <a class="pf-btn sm" href="/" style="margin-top:8px">"Open Today"</a>
                    </section>
                </div>

                <section class="pf-card">
                    <div class="pf-card-head">
                        <span class="pf-card-title">"Review notes"</span>
                        <span class="tiny muted">
                            if review.is_some() { "saved" } else { "not saved yet" }
                        </span>
                    </div>
                    <form method="post" action="/review" class="pf-form">
                        <input type="hidden" name="week_start" value=(week_start.format("%Y-%m-%d").to_string())>
                        <div class="pf-field-row">
                            <label for="review-wins">"Wins"</label>
                            <div class="value"><textarea id="review-wins" class="pf-textarea" name="wins" rows="3" maxlength="10000" placeholder="What moved? What are you glad you did?">(review.as_ref().map(|r| r.wins.as_str()).unwrap_or(""))</textarea></div>
                        </div>
                        <div class="pf-field-row">
                            <label for="review-attention">"Needs attention"</label>
                            <div class="value"><textarea id="review-attention" class="pf-textarea" name="needs_attention" rows="3" maxlength="10000" placeholder="What slipped? What keeps pulling?">(review.as_ref().map(|r| r.needs_attention.as_str()).unwrap_or(""))</textarea></div>
                        </div>
                        <div class="pf-field-row">
                            <label for="review-reflection">"Reflection"</label>
                            <div class="value"><textarea id="review-reflection" class="pf-textarea" name="reflection" rows="4" maxlength="20000" placeholder="A paragraph to your future self.">(review.as_ref().map(|r| r.reflection.as_str()).unwrap_or(""))</textarea></div>
                        </div>
                        <div class="row between">
                            <span class="hint">"Saving is idempotent: one review per week."</span>
                            <button class="pf-btn primary" type="submit">"Save review"</button>
                        </div>
                    </form>
                </section>

                if !past.is_empty() {
                    <section class="pf-section">
                        <div class="pf-section-head"><div class="pf-section-title">"Previous reviews"</div></div>
                        <div class="pf-card flush">
                            for item in &past {
                                <div class="pf-list-row">
                                    <span class="icon icon-sm muted">"calendar_view_week"</span>
                                    <a class="grow" href=(format!("/review?week={}", item.week_start.format("%Y-%m-%d")))>(format!("Week {} · {}", week_number(item.week_start), fmt_day(item.week_start)))</a>
                                    <span class="small muted truncate" style="max-width:300px">(crate::views::common::truncate_chars(&item.reflection, 90))</span>
                                </div>
                            }
                        </div>
                    </section>
                }
            </div>

            <aside class="pf-context" aria-label="Review context">
                <div class="pf-context-head"><span>"REVIEW"</span><span class="tiny muted">(format!("week {}", week_number(week_start)))</span></div>
                <div class="pf-context-section">
                    <h3>"The loop"</h3>
                    <div class="pf-card compact stack" style="gap:5px">
                        <span class="small">"1. Close completed tasks and clear the inbox."</span>
                        <span class="small">"2. Look at habits and reading, not just tasks."</span>
                        <span class="small">"3. Write the wins and the friction."</span>
                        <span class="small">"4. Choose next week's focus."</span>
                    </div>
                </div>
                <div class="pf-context-section">
                    <h3>"Quick links"</h3>
                    <div class="pf-card compact stack" style="gap:6px">
                        <a href="/activity" class="row small"><span class="icon icon-sm">"bolt"</span>"Activity record"</a>
                        <a href="/inbox" class="row small"><span class="icon icon-sm">"inbox"</span>"Inbox triage"</a>
                        <a href="/journal" class="row small"><span class="icon icon-sm">"auto_stories"</span>"Journal"</a>
                    </div>
                </div>
            </aside>
        </div>
    })
}

#[route(POST "/(app)/review")]
pub async fn save(cx: &Cx, Form(form): Form<ReviewForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let today = today_for(user);
    let fallback = week_start_for(today, user.week_start);
    let week_start = parse_week(Some(&form.week_start), fallback);
    sqlx::query(
        "INSERT INTO weekly_reviews (user_id, week_start, wins, needs_attention, reflection)
         VALUES ($1,$2,$3,$4,$5)
         ON CONFLICT (user_id, week_start) DO UPDATE SET
            wins=EXCLUDED.wins, needs_attention=EXCLUDED.needs_attention,
            reflection=EXCLUDED.reflection, updated_at=now()",
    )
    .bind(user.id)
    .bind(week_start)
    .bind(
        form.wins
            .unwrap_or_default()
            .chars()
            .take(10000)
            .collect::<String>(),
    )
    .bind(
        form.needs_attention
            .unwrap_or_default()
            .chars()
            .take(10000)
            .collect::<String>(),
    )
    .bind(
        form.reflection
            .unwrap_or_default()
            .chars()
            .take(20000)
            .collect::<String>(),
    )
    .execute(pool)
    .await?;
    log_activity(
        pool,
        user.id,
        "review.save",
        "Saved a weekly review",
        &format!("Week of {}", fmt_day(week_start)),
        Some("review"),
        None,
    )
    .await;
    Ok(see_other(flash_url(
        &format!("/review?week={}", week_start.format("%Y-%m-%d")),
        Some("Review saved"),
        None,
    )))
}
