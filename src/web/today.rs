use chrono::{DateTime, NaiveDate, Timelike, Utc};
use sqlx::FromRow;
use topcoat::{
    Result,
    context::Cx,
    router::page,
    view::{View, view},
};

use crate::{
    auth::current,
    models::{HabitLog, Journal, JournalEntry},
    services::journal::{default_journal, find_entry, is_unlocked, prompt_for},
    state::{config, pool},
    views::{
        common::{
            fmt_day, local_now, progress, streak_for_dates, today_for, truncate_chars, week_number,
            week_start_for,
        },
        widgets::{
            BookDisplay, HabitDisplay, HeatCell, TaskDisplay, book_row, counts_by_local_day,
            habit_row, heatmap, heatmap_cells, mood_buttons, task_row,
        },
    },
    web::tasks::TASK_SELECT,
};

#[derive(Debug, FromRow)]
struct DailyNote {
    title: String,
}

#[page("/(app)")]
pub async fn today(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let today = today_for(user);
    let week_start = week_start_for(today, user.week_start);
    let local_hour = local_now(user).time().hour();

    let tasks: Vec<TaskDisplay> = sqlx::query_as(&format!(
        "{TASK_SELECT}
         WHERE t.user_id = $1 AND NOT t.completed AND (t.is_focus OR t.due_date <= $2)
         ORDER BY t.is_focus DESC, t.due_date NULLS LAST, t.priority, t.created_at
         LIMIT 12"
    ))
    .bind(user.id)
    .bind(today)
    .fetch_all(pool)
    .await?;
    let top: Vec<TaskDisplay> = tasks.iter().take(3).cloned().collect();
    let more: Vec<TaskDisplay> = tasks.iter().skip(3).take(6).cloned().collect();
    let focus_count = tasks.iter().filter(|task| task.is_focus).count();

    let (inbox_count, open_tasks, completed_week, pages_week, notes_week): (i64, i64, i64, i64, i64) =
        sqlx::query_as(
            "SELECT
               (SELECT count(*) FROM inbox_items WHERE user_id=$1 AND status='open')
                 + (SELECT count(*) FROM tasks WHERE user_id=$1 AND project_id IS NULL AND NOT completed),
               (SELECT count(*) FROM tasks WHERE user_id=$1 AND NOT completed),
               (SELECT count(*) FROM tasks WHERE user_id=$1 AND completed AND completed_at >= $2),
               (SELECT COALESCE(sum(delta),0)::bigint FROM book_progress WHERE user_id=$1 AND logged_on >= $2),
               (SELECT count(*) FROM notes WHERE user_id=$1 AND updated_at::date >= $2 AND kind != 'board')",
        )
        .bind(user.id)
        .bind(week_start)
        .fetch_one(pool)
        .await?;

    let habits: Vec<crate::models::Habit> = sqlx::query_as(
        "SELECT * FROM habits WHERE user_id = $1 AND active ORDER BY sort_order, lower(name)",
    )
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    let habit_logs: Vec<HabitLog> =
        sqlx::query_as("SELECT * FROM habit_logs WHERE user_id = $1 AND log_date >= $2")
            .bind(user.id)
            .bind(today - chrono::Duration::days(400))
            .fetch_all(pool)
            .await?;
    let mut habit_display = Vec::new();
    for habit in habits {
        let logs: Vec<&HabitLog> = habit_logs
            .iter()
            .filter(|log| log.habit_id == habit.id && log.completed)
            .collect();
        let today_log = logs.iter().find(|log| log.log_date == today).copied();
        let dates: Vec<NaiveDate> = logs.iter().map(|log| log.log_date).collect();
        habit_display.push(HabitDisplay {
            streak: streak_for_dates(today, &dates),
            done_today: today_log.is_some(),
            minutes_today: today_log.and_then(|log| log.minutes),
            habit,
        });
    }
    let habits_done = habit_display
        .iter()
        .filter(|habit| habit.done_today)
        .count();
    let habit_progress = progress(habits_done as i64, habit_display.len() as i64);

    let books: Vec<BookDisplay> = sqlx::query_as(
        "SELECT b.*,
            COALESCE((SELECT max(page) FROM book_progress bp WHERE bp.book_id=b.id), 0) AS current_page
         FROM books b WHERE b.user_id=$1 AND b.status='reading'
         ORDER BY b.updated_at DESC LIMIT 4",
    )
    .bind(user.id)
    .fetch_all(pool)
    .await?;

    let default_journal_id = default_journal(pool, user.id).await?;
    let journal: Option<Journal> = if let Some(id) = default_journal_id {
        sqlx::query_as("SELECT * FROM journals WHERE id=$1 AND user_id=$2")
            .bind(id)
            .bind(user.id)
            .fetch_optional(pool)
            .await?
    } else {
        None
    };
    let journal_unlocked = if let Some(journal) = &journal {
        is_unlocked(pool, user.id, journal.id, crate::auth::session_id(cx)).await?
    } else {
        false
    };
    let entry: Option<JournalEntry> = if journal_unlocked {
        if let Some(journal) = &journal {
            find_entry(pool, &config(cx).journal_key, user.id, journal.id, today)
                .await
                .ok()
                .flatten()
        } else {
            None
        }
    } else {
        None
    };
    let prompt = prompt_for(today);

    let daily_note: Option<DailyNote> = sqlx::query_as(
        "SELECT title FROM notes WHERE user_id=$1 AND kind='daily' AND daily_date=$2 LIMIT 1",
    )
    .bind(user.id)
    .bind(today)
    .fetch_optional(pool)
    .await?;

    let events: Vec<DateTime<Utc>> = sqlx::query_scalar(
        "SELECT occurred_at FROM activity_events WHERE user_id=$1 AND occurred_at >= now() - interval '370 days'",
    )
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    let counts = counts_by_local_day(&events, &user.timezone);
    let cells: Vec<HeatCell> = heatmap_cells(today, &counts, 20);
    let greeting = match local_hour {
        0..=11 => "Good morning",
        12..=17 => "Good afternoon",
        _ => "Good evening",
    };
    let display = if user.display_name.trim().is_empty() {
        String::new()
    } else {
        format!(", {}", user.display_name)
    };

    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div>
                        <div class="pf-eyebrow">
                            (format!("W{} · {}", week_number(today), today.format("%A, %-d %B %Y")))
                        </div>
                        <h1 class="pf-page-title display">"Today"</h1>
                        <p class="pf-page-sub">
                            (format!("{greeting}{display}. A clear place for the day."))
                        </p>
                    </div>
                    <div class="pf-actions">
                        <button class="pf-btn primary" type="button" data-open-quick-add="true">
                            <span class="icon icon-sm">"add"</span>"Quick add"
                            <span class="pf-kbd">"q"</span>
                        </button>
                    </div>
                </div>

                <div class="pf-grid-3" style="margin-bottom:16px">
                    <div class="pf-card compact">
                        <div class="pf-meta-stat"><span class="value">(open_tasks)</span><span class="label">"Open tasks"</span></div>
                    </div>
                    <div class="pf-card compact">
                        <div class="pf-meta-stat"><span class="value">(format!("{}/{}", habits_done, habit_display.len()))</span><span class="label">"Habits today"</span></div>
                    </div>
                    <div class="pf-card compact">
                        <div class="pf-meta-stat"><span class="value">(inbox_count)</span><span class="label">"Waiting in inbox"</span></div>
                    </div>
                </div>

                <section class="pf-section">
                    <div class="pf-section-head">
                        <div class="pf-section-title">"Top 3" <span class="muted">(format!("{} selected · {} open", focus_count, open_tasks))</span></div>
                        <a href="/inbox" class="pf-btn ghost sm">"Inbox "(inbox_count)</a>
                    </div>
                    <div class="pf-card flush">
                        if top.is_empty() {
                            <div class="pf-empty" style="min-height:120px;border:0;padding:16px">
                                <div class="pf-empty-title">"No top 3 yet"</div>
                                <p class="pf-empty-copy">"Pick up to three tasks to focus on today. Anything captured lands in Inbox first."</p>
                                <form class="pf-create-row" method="post" action="/tasks">
                                    <input type="hidden" name="redirect" value="/">
                                    <input type="hidden" name="due_date" value=(today.format("%Y-%m-%d").to_string())>
                                    <input type="hidden" name="is_focus" value="true">
                                    <input name="title" placeholder="Add a task for today…" aria-label="Add a task for today" required="true" maxlength="500">
                                    <button type="submit">"Add"</button>
                                </form>
                                <a href="/inbox" class="small muted">"Open Inbox"</a>
                            </div>
                        } else {
                            for task in &top {
                                task_row(task: task.clone(), redirect: "/", show_project: true)
                            }
                            <div class="pf-card-row">
                                <form class="pf-create-row" method="post" action="/tasks">
                                    <input type="hidden" name="redirect" value="/">
                                    <input type="hidden" name="due_date" value=(today.format("%Y-%m-%d").to_string())>
                                    if focus_count < 3 {
                                        <input type="hidden" name="is_focus" value="true">
                                    }
                                    <input name="title" placeholder="Add another task…" aria-label="Add another task" required="true" maxlength="500">
                                    <button type="submit">"Add"</button>
                                </form>
                            </div>
                        }
                    </div>
                    if !more.is_empty() {
                        <div class="pf-card flush" style="margin-top:8px">
                            <div class="pf-card-row"><span class="pf-card-label">"Also due"</span></div>
                            for task in &more {
                                task_row(task: task.clone(), redirect: "/", show_project: true)
                            }
                        </div>
                    }
                </section>

                <div class="pf-grid-2" style="margin-top:20px;align-items:start">
                    <section class="pf-section" style="margin-top:0">
                        <div class="pf-section-head">
                            <div class="pf-section-title">"Habits" <span class="muted">(format!("{} of {}", habits_done, habit_display.len()))</span></div>
                            <a href="/habits" class="pf-btn ghost sm">"All habits"</a>
                        </div>
                        <div class="pf-card">
                            if habit_display.is_empty() {
                                <div class="pf-empty" style="min-height:120px;border:0;padding:0">
                                    <div class="pf-empty-title">"No habits yet"</div>
                                    <p class="pf-empty-copy">"Start with one habit you can do daily."</p>
                                    <form class="pf-create-row" method="post" action="/habits">
                                        <input type="hidden" name="redirect" value="/">
                                        <input type="hidden" name="protocol" value="morning">
                                        <input name="name" placeholder="Name a habit…" aria-label="Name a habit" required="true" maxlength="120">
                                        <button type="submit">"Add"</button>
                                    </form>
                                    <a href="/habits" class="small muted">"See habit examples"</a>
                                </div>
                            } else {
                                for (protocol, label) in [("morning", "Morning"), ("afternoon", "Afternoon"), ("night", "Night"), ("anytime", "Anytime")] {
                                    let group: Vec<HabitDisplay> = habit_display.iter().filter(|h| h.habit.protocol == protocol).cloned().collect();
                                    if !group.is_empty() {
                                        <div class="pf-habit-group">
                                            <div class="pf-habit-group-label">(label)</div>
                                            for habit in group {
                                                habit_row(habit: habit.clone(), date: today, redirect: "/", show_timer: false)
                                            }
                                        </div>
                                    }
                                }
                            }
                        </div>
                    </section>

                    <section class="pf-section" style="margin-top:0">
                        <div class="pf-section-head">
                            <div class="pf-section-title">"Reading now"</div>
                            <a href="/library" class="pf-btn ghost sm">"Library"</a>
                        </div>
                        <div class="pf-card">
                            if books.is_empty() {
                                <div class="pf-empty" style="min-height:120px;border:0;padding:0">
                                    <div class="pf-empty-title">"Nothing in progress"</div>
                                    <p class="pf-empty-copy">"Add a book to track pages and notes."</p>
                                    <form class="pf-create-row" method="post" action="/books">
                                        <input type="hidden" name="redirect" value="/">
                                        <input name="title" placeholder="Book title…" aria-label="Book title" required="true" maxlength="200">
                                        <button type="submit">"Add"</button>
                                    </form>
                                    <a href="/library" class="small muted">"Open Library"</a>
                                </div>
                            } else {
                                for book in &books {
                                    book_row(book: book.clone())
                                }
                            }
                        </div>
                    </section>
                </div>
            </div>

            <aside class="pf-context" aria-label="Context">
                <div class="pf-context-head"><span>"CONTEXT / TODAY"</span><span class="tiny muted">(fmt_day(today))</span></div>

                <div class="pf-context-section">
                    <h3>"Week so far"</h3>
                    <div class="pf-card compact">
                        <div class="pf-stat-row">
                            <div class="pf-meta-stat"><span class="value">(completed_week)</span><span class="label">"Tasks done"</span></div>
                            <div class="pf-meta-stat"><span class="value">(pages_week)</span><span class="label">"Pages"</span></div>
                            <div class="pf-meta-stat"><span class="value">(notes_week)</span><span class="label">"Notes"</span></div>
                        </div>
                        <div class="hairline" style="margin:10px 0"></div>
                        <div class="row between small">
                            <span class="muted">"Habits"</span>
                            <span class="pf-progress"><span class="bar">(habit_progress.0)</span><span>(format!("{}%", habit_progress.1))</span></span>
                        </div>
                    </div>
                </div>

                <div class="pf-context-section">
                    <h3>"Journal"</h3>
                    <div class="pf-card compact pf-journal-card">
                        if let Some(journal) = &journal {
                            <div class="row between">
                                <span class="small"><span class=(format!("pf-dot {}", journal.color))></span>" "(journal.name.clone())</span>
                                if journal.is_locked {
                                    <span class="icon icon-sm muted">"lock"</span>
                                }
                            </div>
                            if !journal_unlocked {
                                <div class="small muted" style="margin-top:6px">"This journal is locked. Unlock it to read or write today's entry."</div>
                                <a class="pf-btn sm" href=(format!("/journal/{}", journal.id)) style="margin-top:8px">"Unlock journal"</a>
                            } else if let Some(entry) = &entry {
                                <a href=(format!("/journal/entry/{}", entry.id)) class="small" style="display:block;margin-top:6px;font-weight:600">(truncate_chars(&entry.title, 60))</a>
                                <p class="small muted" style="margin:4px 0 8px">(truncate_chars(&crate::services::journal::excerpt(entry, 120), 120))</p>
                                mood_buttons(entry_id: Some(entry.id), current: entry.mood, journal_id: journal.id, date: today, redirect: "/")
                                <a href=(format!("/journal/entry/{}", entry.id)) class="pf-btn sm" style="margin-top:8px;width:100%">"Open entry"</a>
                            } else {
                                <div class="small muted" style="margin-top:6px">(prompt)</div>
                                <a class="pf-btn sm primary" href=(format!("/journal/new?journal={}&date={}", journal.id, today.format("%Y-%m-%d"))) style="margin-top:8px;width:100%">
                                    <span class="icon icon-sm">"edit"</span>"Write today's entry"
                                </a>
                            }
                        } else {
                            <div class="small muted">"No journal yet."</div>
                            <a class="pf-btn sm" href="/journal" style="margin-top:8px">"Create a journal"</a>
                        }
                    </div>
                </div>

                <div class="pf-context-section">
                    <h3>"Daily note"</h3>
                    <div class="pf-card compact">
                        if let Some(note) = &daily_note {
                            <a href=(format!("/daily/{}", today.format("%Y-%m-%d"))) class="small" style="font-weight:600">(note.title.as_str())</a>
                            <div class="muted small" style="margin-top:3px">"Plan, log and freeform notes for today."</div>
                            <a class="pf-btn sm" href=(format!("/daily/{}", today.format("%Y-%m-%d"))) style="margin-top:8px">"Open daily note"</a>
                        } else {
                            <div class="small muted">"No daily note for today. It starts from your template and pulls in the day's plan."</div>
                            <a class="pf-btn sm" href=(format!("/daily/{}", today.format("%Y-%m-%d"))) style="margin-top:8px">"Create daily note"</a>
                        }
                    </div>
                </div>

                <div class="pf-context-section">
                    <h3>"Life · last 20 weeks"</h3>
                    heatmap(cells: cells.clone(), weeks: 20, label: "Activity over the last 20 weeks")
                </div>

                <div class="pf-context-section">
                    <h3>"Shortcuts"</h3>
                    <div class="pf-shortcut-grid">
                        <span>"Quick switcher"</span><span class="pf-kbd">"⌘O"</span>
                        <span>"Search"</span><span class="pf-kbd">"⌘K"</span>
                        <span>"Inbox"</span><span class="pf-kbd">"g i"</span>
                        <span>"Quick add"</span><span class="pf-kbd">"q"</span>
                    </div>
                </div>
            </aside>
        </div>
    })
}
