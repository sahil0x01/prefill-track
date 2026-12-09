use chrono::Utc;
use sqlx::FromRow;
use topcoat::{
    Result,
    context::Cx,
    router::page,
    view::{View, view},
};
use uuid::Uuid;

use crate::{
    auth::current,
    state::pool,
    views::{
        common::{fmt_day, relative_time, today_for},
        widgets::{BookDisplay, TaskDisplay, book_row, task_row},
    },
    web::tasks::TASK_SELECT,
};

#[derive(Debug, FromRow)]
struct RecentNote {
    id: Uuid,
    title: String,
    kind: String,
    updated_at: chrono::DateTime<Utc>,
}

#[page("/(app)/home")]
pub async fn home(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let today = today_for(user);
    let (
        open_tasks,
        due_tasks,
        inbox_count,
        projects_count,
        notes_count,
        journal_count,
        habits_count,
        habits_done,
        reading_count,
        ideas_count,
    ): (i64, i64, i64, i64, i64, i64, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT
            (SELECT count(*) FROM tasks WHERE user_id=$1 AND NOT completed),
            (SELECT count(*) FROM tasks WHERE user_id=$1 AND NOT completed AND (is_focus OR due_date <= $2)),
            (SELECT count(*) FROM inbox_items WHERE user_id=$1 AND status='open')
              + (SELECT count(*) FROM tasks WHERE user_id=$1 AND parent_task_id IS NULL
                 AND project_id IS NULL AND NOT completed),
            (SELECT count(*) FROM projects WHERE user_id=$1 AND status='active'),
            (SELECT count(*) FROM notes WHERE user_id=$1 AND kind IN ('note','template')),
            (SELECT count(*) FROM journal_entries WHERE user_id=$1),
            (SELECT count(*) FROM habits WHERE user_id=$1 AND active),
            (SELECT count(*) FROM habit_logs WHERE user_id=$1 AND log_date=$2 AND completed),
            (SELECT count(*) FROM books WHERE user_id=$1 AND status='reading'),
            (SELECT count(*) FROM ideas WHERE user_id=$1 AND status='active')",
    )
    .bind(user.id)
    .bind(today)
    .fetch_one(pool)
    .await?;

    let tasks: Vec<TaskDisplay> = sqlx::query_as(&format!(
        "{TASK_SELECT}
         WHERE t.user_id=$1 AND NOT t.completed
           AND (t.is_focus OR t.due_date <= $2)
         ORDER BY t.is_focus DESC, t.due_date NULLS LAST, t.priority, t.created_at
         LIMIT 6"
    ))
    .bind(user.id)
    .bind(today)
    .fetch_all(pool)
    .await?;

    let notes: Vec<RecentNote> = sqlx::query_as(
        "SELECT id, title, kind, updated_at FROM notes
         WHERE user_id=$1 AND kind != 'daily'
         ORDER BY updated_at DESC LIMIT 5",
    )
    .bind(user.id)
    .fetch_all(pool)
    .await?;

    let books: Vec<BookDisplay> = sqlx::query_as(
        "SELECT b.*,
            COALESCE((SELECT max(page) FROM book_progress bp WHERE bp.book_id=b.id), 0) AS current_page
         FROM books b WHERE b.user_id=$1 AND b.status='reading'
         ORDER BY b.updated_at DESC LIMIT 3",
    )
    .bind(user.id)
    .fetch_all(pool)
    .await?;

    let now = Utc::now();

    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div>
                        <div class="pf-eyebrow">(format!("Home · {}", fmt_day(today)))</div>
                        <h1 class="pf-page-title display">"Home"</h1>
                        <p class="pf-page-sub">"Everything in one place. Jump into a module, or keep moving on today's work."</p>
                    </div>
                    <div class="pf-actions">
                        <button class="pf-btn primary" type="button" data-open-task-composer="true">
                            <span class="icon icon-sm">"add"</span>"Add task"
                        </button>
                    </div>
                </div>

                <div class="pf-grid-4" style="margin-bottom:18px">
                    <a class="pf-card compact interactive" href="/tasks"><div class="pf-meta-stat"><span class="value">(open_tasks)</span><span class="label">"Open tasks"</span></div></a>
                    <a class="pf-card compact interactive" href="/"><div class="pf-meta-stat"><span class="value">(due_tasks)</span><span class="label">"Due now"</span></div></a>
                    <a class="pf-card compact interactive" href="/inbox"><div class="pf-meta-stat"><span class="value">(inbox_count)</span><span class="label">"Inbox"</span></div></a>
                    <a class="pf-card compact interactive" href="/projects"><div class="pf-meta-stat"><span class="value">(projects_count)</span><span class="label">"Projects"</span></div></a>
                    <a class="pf-card compact interactive" href="/notes"><div class="pf-meta-stat"><span class="value">(notes_count)</span><span class="label">"Notes"</span></div></a>
                    <a class="pf-card compact interactive" href="/journal/timeline"><div class="pf-meta-stat"><span class="value">(journal_count)</span><span class="label">"Journal entries"</span></div></a>
                    <a class="pf-card compact interactive" href="/library"><div class="pf-meta-stat"><span class="value">(reading_count)</span><span class="label">"Reading now"</span></div></a>
                    <a class="pf-card compact interactive" href="/habits"><div class="pf-meta-stat"><span class="value">(format!("{}/{}", habits_done, habits_count))</span><span class="label">"Habits today"</span></div></a>
                </div>

                <section class="pf-section" style="margin-top:0">
                    <div class="pf-section-head">
                        <div class="pf-section-title">"Today's tasks" <span class="muted">(tasks.len())</span></div>
                        <a class="pf-btn ghost sm" href="/">"Open Tasks"</a>
                    </div>
                    <div class="pf-card flush">
                        if tasks.is_empty() {
                            <div class="pf-empty" style="border:0">
                                <div class="pf-empty-title">"Nothing due right now"</div>
                                <p class="pf-empty-copy">"Add a task for today or open the full task list."</p>
                                <button class="pf-btn" type="button" data-open-task-composer="true" data-task-due=(today.format("%Y-%m-%d").to_string())>"Add task"</button>
                            </div>
                        } else {
                            for task in &tasks {
                                task_row(task: task.clone(), redirect: "/home", show_project: true)
                            }
                            <div class="pf-card-row">
                                <button class="pf-btn ghost sm" type="button" data-open-task-composer="true" data-task-due=(today.format("%Y-%m-%d").to_string())>
                                    <span class="icon icon-sm">"add"</span>"Add task for today"
                                </button>
                            </div>
                        }
                    </div>
                </section>

                <div class="pf-grid-2" style="margin-top:18px;align-items:start">
                    <section class="pf-section" style="margin-top:0">
                        <div class="pf-section-head">
                            <div class="pf-section-title">"Recent notes"</div>
                            <a class="pf-btn ghost sm" href="/notes">"Open vault"</a>
                        </div>
                        <div class="pf-card flush">
                            if notes.is_empty() {
                                <div class="pf-empty inline"><span>"No notes yet."</span><a class="pf-btn sm" href="/notes">"Write one"</a></div>
                            } else {
                                for note in &notes {
                                    <a class="pf-list-row" href=(format!("/notes/{}", note.id))>
                                        <span class="icon icon-sm muted">(if note.kind == "board" { "dashboard" } else if note.kind == "template" { "content_copy" } else { "description" })</span>
                                        <span class="grow truncate">(note.title.as_str())</span>
                                        <span class="tiny muted">(relative_time(note.updated_at, now))</span>
                                    </a>
                                }
                            }
                        </div>
                    </section>

                    <section class="pf-section" style="margin-top:0">
                        <div class="pf-section-head">
                            <div class="pf-section-title">"Reading now"</div>
                            <a class="pf-btn ghost sm" href="/library">"Library"</a>
                        </div>
                        <div class="pf-card">
                            if books.is_empty() {
                                <div class="pf-empty" style="min-height:120px;border:0;padding:0">
                                    <div class="pf-empty-title">"Nothing in progress"</div>
                                    <p class="pf-empty-copy">"Add a book to start a reading log."</p>
                                    <a class="pf-btn sm" href="/library?new=1">"Add a book"</a>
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

            <aside class="pf-context" aria-label="Home context">
                <div class="pf-context-head"><span>"HOME"</span><span class="tiny muted">"all modules"</span></div>
                <div class="pf-context-section">
                    <h3>"Quick actions"</h3>
                    <div class="pf-card compact stack" style="gap:5px">
                        <button class="pf-btn sm primary" type="button" data-open-task-composer="true">
                            <span class="icon icon-sm">"add"</span>"Add task"
                        </button>
                        <form method="post" action="/notes/quick">
                            <input type="hidden" name="kind" value="note">
                            <button class="pf-btn ghost sm wide" type="submit"><span class="icon icon-sm">"description"</span>"New note"</button>
                        </form>
                        <a class="pf-btn ghost sm wide" href="/journal/today"><span class="icon icon-sm">"edit_note"</span>"Write today's journal"</a>
                        <a class="pf-btn ghost sm wide" href="/library?new=1"><span class="icon icon-sm">"book_2"</span>"Add a book"</a>
                        <a class="pf-btn ghost sm wide" href="/projects?new=1"><span class="icon icon-sm">"folder_open"</span>"New project"</a>
                    </div>
                </div>
                <div class="pf-context-section">
                    <h3>"Life"</h3>
                    <div class="pf-card compact stack" style="gap:4px">
                        <a class="row between small" href="/habits"><span>"Habits"</span><span class="muted">(format!("{}/{}", habits_done, habits_count))</span></a>
                        <a class="row between small" href="/library"><span>"Library"</span><span class="muted">(reading_count)</span></a>
                        <a class="row between small" href="/ideas"><span>"Ideas"</span><span class="muted">(ideas_count)</span></a>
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
