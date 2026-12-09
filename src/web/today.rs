use chrono::Timelike;
use topcoat::{
    Result,
    context::Cx,
    router::page,
    view::{View, view},
};

use crate::{
    auth::current,
    state::pool,
    views::{
        common::{fmt_day, local_now, today_for, week_number, week_start_for},
        widgets::{TaskDisplay, task_row},
    },
    web::tasks::TASK_SELECT,
};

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
         ORDER BY t.is_focus DESC, t.due_date NULLS LAST, t.priority, t.created_at"
    ))
    .bind(user.id)
    .bind(today)
    .fetch_all(pool)
    .await?;
    let focus_tasks: Vec<TaskDisplay> =
        tasks.iter().filter(|task| task.is_focus).cloned().collect();
    let overdue_total = tasks
        .iter()
        .filter(|task| task.due_date.map(|date| date < today).unwrap_or(false))
        .count();
    let due_today_total = tasks
        .iter()
        .filter(|task| task.due_date == Some(today))
        .count();
    let overdue: Vec<TaskDisplay> = tasks
        .iter()
        .filter(|task| !task.is_focus && task.due_date.map(|date| date < today).unwrap_or(false))
        .cloned()
        .collect();
    let due_today: Vec<TaskDisplay> = tasks
        .iter()
        .filter(|task| !task.is_focus && task.due_date == Some(today))
        .cloned()
        .collect();
    let focus_count = focus_tasks.len();

    let (inbox_count, open_tasks, completed_week): (i64, i64, i64) = sqlx::query_as(
        "SELECT
            (SELECT count(*) FROM inbox_items WHERE user_id=$1 AND status='open')
              + (SELECT count(*) FROM tasks WHERE user_id=$1 AND parent_task_id IS NULL
                 AND project_id IS NULL AND NOT completed),
            (SELECT count(*) FROM tasks WHERE user_id=$1 AND NOT completed),
            (SELECT count(*) FROM tasks WHERE user_id=$1 AND completed AND completed_at >= $2)",
    )
    .bind(user.id)
    .bind(week_start)
    .fetch_one(pool)
    .await?;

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
    let empty = focus_tasks.is_empty() && overdue.is_empty() && due_today.is_empty();

    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div>
                        <div class="pf-eyebrow">
                            (format!("W{} · {}", week_number(today), today.format("%A, %-d %B %Y")))
                        </div>
                        <h1 class="pf-page-title display">"Today"</h1>
                        <p class="pf-page-sub">(format!("{greeting}{display}. Everything due now, in one list."))</p>
                    </div>
                    <div class="pf-actions">
                        <button class="pf-btn primary" type="button" data-open-task-composer="true" data-task-due=(today.format("%Y-%m-%d").to_string())>
                            <span class="icon icon-sm">"add"</span>"Add task"
                            <span class="pf-kbd">"a"</span>
                        </button>
                    </div>
                </div>

                <div class="pf-grid-3" style="margin-bottom:18px">
                    <a class="pf-card compact interactive" href="/tasks"><div class="pf-meta-stat"><span class="value">(open_tasks)</span><span class="label">"Open tasks"</span></div></a>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(overdue_total)</span><span class="label">"Overdue"</span></div></div>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(due_today_total)</span><span class="label">"Due today"</span></div></div>
                </div>

                if empty {
                    <div class="pf-empty page">
                        <span class="icon icon-lg muted">"task_alt"</span>
                        <div class="pf-empty-title">"Nothing due right now"</div>
                        <p class="pf-empty-copy">"Add a task for today, or open the full task list to plan ahead."</p>
                        <div class="row">
                            <button class="pf-btn primary" type="button" data-open-task-composer="true" data-task-due=(today.format("%Y-%m-%d").to_string())>"Add task"</button>
                            <a class="pf-btn ghost" href="/tasks">"All tasks"</a>
                            <a class="pf-btn ghost" href="/inbox">"Inbox "(inbox_count)</a>
                        </div>
                    </div>
                } else {
                    if !focus_tasks.is_empty() {
                        <section class="pf-section" style="margin-top:0">
                            <div class="pf-section-head">
                                <div class="pf-section-title">"Focus" <span class="muted">(format!("{} selected", focus_count))</span></div>
                                <a href="/tasks?focus=1" class="pf-btn ghost sm">"All focus"</a>
                            </div>
                            <div class="pf-card flush">
                                for task in &focus_tasks {
                                    task_row(task: task.clone(), redirect: "/", show_project: true)
                                }
                                if focus_count < 3 {
                                    <div class="pf-card-row">
                                        <button class="pf-btn ghost sm" type="button" data-open-task-composer="true" data-task-due=(today.format("%Y-%m-%d").to_string()) data-task-focus="true">
                                            <span class="icon icon-sm">"add"</span>"Add another focus task"
                                        </button>
                                    </div>
                                }
                            </div>
                        </section>
                    }

                    <section class="pf-section" style=(if focus_tasks.is_empty() { "margin-top:0" } else { "" })>
                        <div class="pf-section-head">
                            <div class="pf-section-title">"Overdue" <span class="muted">(overdue.len())</span></div>
                            <span class="tiny muted">"clear these first"</span>
                        </div>
                        <div class="pf-card flush">
                            if overdue.is_empty() {
                                <div class="pf-empty inline"><span>"Nothing overdue."</span></div>
                            } else {
                                for task in &overdue {
                                    task_row(task: task.clone(), redirect: "/", show_project: true)
                                }
                            }
                        </div>
                    </section>

                    <section class="pf-section">
                        <div class="pf-section-head">
                            <div class="pf-section-title">"Today" <span class="muted">(due_today.len())</span></div>
                            <span class="tiny muted">(fmt_day(today))</span>
                        </div>
                        <div class="pf-card flush">
                            if due_today.is_empty() {
                                <div class="pf-empty inline">
                                    <span>"Nothing else due today."</span>
                                    <button class="pf-btn sm" type="button" data-open-task-composer="true" data-task-due=(today.format("%Y-%m-%d").to_string())>"Add task"</button>
                                </div>
                            } else {
                                for task in &due_today {
                                    task_row(task: task.clone(), redirect: "/", show_project: true)
                                }
                                <div class="pf-card-row">
                                    <button class="pf-btn ghost sm" type="button" data-open-task-composer="true" data-task-due=(today.format("%Y-%m-%d").to_string())>
                                        <span class="icon icon-sm">"add"</span>"Add task for today"
                                    </button>
                                </div>
                            }
                        </div>
                    </section>
                }
            </div>

            <aside class="pf-context" aria-label="Today context">
                <div class="pf-context-head"><span>"TODAY"</span><span class="tiny muted">(fmt_day(today))</span></div>
                <div class="pf-context-section">
                    <h3>"At a glance"</h3>
                    <div class="pf-card compact stack" style="gap:4px">
                        <div class="row between small"><span class="muted">"Focus"</span><span>(focus_count)</span></div>
                        <div class="row between small"><span class="muted">"Overdue"</span><span>(overdue_total)</span></div>
                        <div class="row between small"><span class="muted">"Due today"</span><span>(due_today_total)</span></div>
                        <div class="row between small"><span class="muted">"Done this week"</span><span>(completed_week)</span></div>
                        <div class="row between small"><span class="muted">"Inbox"</span><a href="/inbox">(inbox_count)</a></div>
                    </div>
                </div>
                <div class="pf-context-section">
                    <h3>"Next"</h3>
                    <div class="pf-card compact stack" style="gap:5px">
                        <button class="pf-btn sm primary" type="button" data-open-task-composer="true" data-task-due=(today.format("%Y-%m-%d").to_string())>
                            <span class="icon icon-sm">"add"</span>"Add task for today"
                        </button>
                        <a class="pf-btn ghost sm wide" href="/tasks"><span class="icon icon-sm">"checklist"</span>"All tasks"</a>
                        <a class="pf-btn ghost sm wide" href="/projects"><span class="icon icon-sm">"folder_open"</span>"Projects"</a>
                        <a class="pf-btn ghost sm wide" href="/inbox"><span class="icon icon-sm">"inbox"</span>"Triage inbox"(format!(" · {inbox_count}"))</a>
                    </div>
                </div>
                <div class="pf-context-section">
                    <h3>"Shortcuts"</h3>
                    <div class="pf-shortcut-grid">
                        <span>"Add task"</span><span class="pf-kbd">"a"</span>
                        <span>"Search"</span><span class="pf-kbd">"⌘K"</span>
                        <span>"Quick switcher"</span><span class="pf-kbd">"⌘O"</span>
                    </div>
                </div>
            </aside>
        </div>
    })
}
