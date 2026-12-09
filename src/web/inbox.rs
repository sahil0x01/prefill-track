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
    models::InboxItem,
    services::notes::create_note,
    state::pool,
    views::{
        common::{flash_url, fmt_day_year, relative_time, truncate_chars},
        widgets::{TaskDisplay, task_row},
    },
    web::tasks::TASK_SELECT,
};

path_param!(item_id: Uuid else not_found);

#[derive(Debug, Deserialize)]
pub struct CaptureForm {
    pub title: String,
    pub note: Option<String>,
    pub redirect: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateForm {
    pub title: String,
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct TriageForm {
    pub as_kind: Option<String>,
    pub project_id: Option<String>,
    pub due_date: Option<String>,
    pub section: Option<String>,
    pub priority: Option<i16>,
    pub labels: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct DeleteForm {}

fn return_to(value: Option<&str>) -> String {
    crate::web::quick_add::safe_return(value, "/inbox")
}

fn parse_uuid(value: Option<&str>) -> Option<Uuid> {
    value
        .filter(|value| !value.trim().is_empty())
        .and_then(|value| Uuid::parse_str(value.trim()).ok())
}

#[page("/(app)/inbox")]
pub async fn inbox(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let open: Vec<InboxItem> = sqlx::query_as(
        "SELECT * FROM inbox_items WHERE user_id = $1 AND status = 'open'
         ORDER BY captured_at ASC",
    )
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    let triaged: Vec<InboxItem> = sqlx::query_as(
        "SELECT * FROM inbox_items WHERE user_id = $1 AND status = 'triaged'
         ORDER BY triaged_at DESC NULLS LAST LIMIT 10",
    )
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    let unfiled_tasks: Vec<TaskDisplay> = sqlx::query_as(&format!(
        "{TASK_SELECT} WHERE t.user_id=$1 AND t.parent_task_id IS NULL
         AND t.project_id IS NULL AND NOT t.completed
         ORDER BY t.is_focus DESC, t.priority, t.created_at"
    ))
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    let projects: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, name, color FROM projects WHERE user_id = $1 AND status = 'active'
         ORDER BY sort_order, lower(name)",
    )
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    let today = crate::views::common::today_for(user);
    let now = chrono::Utc::now();
    let triaged_total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM inbox_items WHERE user_id = $1 AND status = 'triaged'",
    )
    .bind(user.id)
    .fetch_one(pool)
    .await?;
    let waiting_total = open.len() + unfiled_tasks.len();

    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div>
                        <div class="pf-eyebrow">"Tasks / Inbox"</div>
                        <h1 class="pf-page-title display">"Inbox Triage"</h1>
                        <p class="pf-page-sub">
                            (format!(
                                "{} item{} waiting. Unfiled tasks stay here until you give them a project.",
                                waiting_total,
                                if waiting_total == 1 { "" } else { "s" }
                            ))
                        </p>
                    </div>
                    <div class="pf-actions">
                        <button class="pf-btn primary" type="button" data-open-task-composer="true">
                            <span class="icon icon-sm">"add"</span>"Add task"
                        </button>
                    </div>
                </div>

                <form method="post" action="/inbox" class="pf-create-row" style="margin-bottom:16px;max-width:none">
                    <input type="hidden" name="redirect" value="/inbox">
                    <input name="title" placeholder="Capture a thought, task or link…" aria-label="Capture an item" required="true" maxlength="500" autofocus="true">
                    <input name="note" placeholder="note (optional)" aria-label="Note" maxlength="4000" style="max-width:220px">
                    <button type="submit">"Capture"</button>
                </form>

                if !unfiled_tasks.is_empty() {
                    <section class="pf-section" style="margin-top:0">
                        <div class="pf-section-head">
                            <div class="pf-section-title">"Unfiled tasks" <span class="muted">(format!("{} in inbox", unfiled_tasks.len()))</span></div>
                            <span class="tiny muted">"quick-added · no project yet"</span>
                        </div>
                        <div class="pf-card flush">
                            for task in &unfiled_tasks {
                                task_row(task: task.clone(), redirect: "/inbox", show_project: false)
                            }
                        </div>
                        <p class="hint" style="margin-top:6px">"Click a task title to edit it, or right-click for project, focus, complete and delete actions."</p>
                    </section>
                }

                <section class="pf-section" style="margin-top:0">
                    <div class="pf-section-head">
                        <div class="pf-section-title">"Waiting" <span class="muted">(format!("{} open", open.len()))</span></div>
                        <div class="row tiny muted">
                            <span class="pf-kbd">"j"</span><span>"next"</span>
                            <span class="pf-kbd">"k"</span><span>"prev"</span>
                            <span class="pf-kbd">"x"</span><span>"delete"</span>
                        </div>
                    </div>
                    if open.is_empty() {
                        <div class="pf-empty page">
                            <span class="icon icon-lg muted">"inbox"</span>
                            <div class="pf-empty-title">"Inbox zero"</div>
                            <p class="pf-empty-copy">"Nothing is waiting. New captures and tasks without a project land here until you file them."</p>
                            <div class="row">
                                <button class="pf-btn" type="button" data-open-task-composer="true">"Add task"</button>
                                <form method="post" action="/notes/quick">
                                    <input type="hidden" name="kind" value="note">
                                    <button class="pf-btn ghost" type="submit">"Write a note"</button>
                                </form>
                            </div>
                        </div>
                    } else {
                        <div class="pf-card flush">
                            for item in &open {
                                <div class="pf-card-row" data-inbox-row=(item.id.to_string()) data-context="inbox" data-inbox-id=(item.id.to_string()) data-inbox-title=(item.title.clone()) style="display:flex;gap:12px;align-items:flex-start">
                                    <div class="stack grow" style="gap:4px;min-width:0">
                                        <form method="post" action=(format!("/inbox/{}/update", item.id)) class="row" style="gap:6px">
                                            <input class="pf-input" name="title" value=(item.title.as_str()) aria-label="Inbox title" maxlength="500" style="border-color:transparent;background:transparent">
                                            <input type="hidden" name="note" value=(item.note.as_str())>
                                            <button class="pf-btn ghost sm" type="submit" title="Save title">"Save"</button>
                                        </form>
                                        <div class="small muted">
                                            (format!("Captured {} · {}", relative_time(item.captured_at, now), item.source.as_str()))
                                            if !item.note.is_empty() {
                                                <span>" · "(truncate_chars(&item.note, 120))</span>
                                            }
                                        </div>
                                    </div>
                                    <form method="post" action=(format!("/inbox/{}/triage", item.id)) class="row wrap" style="gap:4px;justify-content:flex-end">
                                        <select class="pf-select sm" name="as_kind" aria-label="Triage as" style="width:auto;min-height:24px;font-size:10px">
                                            <option value="task">"Task"</option>
                                            <option value="note">"Note"</option>
                                            <option value="idea">"Idea"</option>
                                        </select>
                                        if !projects.is_empty() {
                                            <select class="pf-select sm" name="project_id" aria-label="Project" style="width:auto;min-height:24px;font-size:10px;max-width:130px">
                                                <option value="">"No project"</option>
                                                for project in &projects {
                                                    <option value=(project.0.to_string())>(project.1.as_str())</option>
                                                }
                                            </select>
                                        }
                                        <input class="pf-input" type="date" name="due_date" aria-label="Due date" style="width:118px;min-height:24px;font-size:10px">
                                        <button class="pf-btn sm" type="submit">"Triage"</button>
                                    </form>
                                    <form method="post" action=(format!("/inbox/{}/delete", item.id))>
                                        <input type="hidden" name="redirect" value="/inbox">
                                        <button class="pf-btn ghost icon-only sm" type="submit" data-inbox-delete="true" aria-label="Delete item" title="Delete">
                                            <span class="icon icon-sm danger">"delete"</span>
                                        </button>
                                    </form>
                                </div>
                                <div class="small muted" style="padding:0 12px 8px 12px;display:flex;gap:10px;flex-wrap:wrap">
                                    <span class="tiny">"today "(fmt_day_year(today))</span>
                                    <span>"Plan: task with project and due date, note in your vault, or an idea to explore."</span>
                                </div>
                            }
                        </div>
                    }
                </section>

                if !triaged.is_empty() {
                    <section class="pf-section">
                        <div class="pf-section-head">
                            <div class="pf-section-title">"Recently triaged" <span class="muted">(format!("{} total", triaged_total))</span></div>
                        </div>
                        <div class="pf-card flush">
                            for item in &triaged {
                                <div class="pf-list-row">
                                    <span class="icon icon-sm success">"check_circle"</span>
                                    <span class="grow truncate">(item.title.as_str())</span>
                                    <span class="tiny muted">
                                        if let Some(date) = item.triaged_at {
                                            (fmt_day_year(date.date_naive()))
                                        }
                                    </span>
                                    <form method="post" action=(format!("/inbox/{}/restore", item.id))>
                                        <button class="pf-btn ghost sm" type="submit">"Reopen"</button>
                                    </form>
                                </div>
                            }
                        </div>
                    </section>
                }
            </div>

            <aside class="pf-context" aria-label="Triage help">
                <div class="pf-context-head"><span>"TRIAGE"</span><span class="tiny muted">(format!("{} waiting", open.len()))</span></div>
                <div class="pf-context-section">
                    <h3>"Decide once"</h3>
                    <div class="pf-card compact">
                        <p class="small muted">"Every capture leaves the inbox once. Pick the smallest useful next step. Titles are editable inline; notes keep their full text when converted."</p>
                        <div class="pf-shortcut-grid" style="margin-top:8px">
                            <span>"Task"</span><span class="pf-kbd">"t"</span>
                            <span>"Note"</span><span class="pf-kbd">"n"</span>
                            <span>"Idea"</span><span class="pf-kbd">"i"</span>
                            <span>"Delete"</span><span class="pf-kbd">"x"</span>
                        </div>
                    </div>
                </div>
                <div class="pf-context-section">
                    <h3>"Where it goes"</h3>
                    <div class="pf-card compact stack" style="gap:6px">
                        <a href="/projects" class="row small"><span class="icon icon-sm">"folder_open"</span>"Projects / board"</a>
                        <a href="/notes" class="row small"><span class="icon icon-sm">"description"</span>"Notes vault"</a>
                        <a href="/ideas" class="row small"><span class="icon icon-sm">"lightbulb"</span>"Ideas shelf"</a>
                    </div>
                </div>
                <div class="pf-context-section">
                    <h3>"Sources"</h3>
                    <div class="pf-card compact small muted">
                        "Quick add, the global quick-capture overlay and the API all capture here first. Nothing is auto-filed."
                    </div>
                </div>
            </aside>
        </div>
    })
}

#[route(POST "/(app)/inbox")]
pub async fn capture(cx: &Cx, Form(form): Form<CaptureForm>) -> Result<SeeOther> {
    let title = form.title.trim();
    if title.is_empty() {
        return Ok(see_other(flash_url(
            "/inbox",
            None,
            Some("Write something to capture."),
        )));
    }
    sqlx::query(
        "INSERT INTO inbox_items (user_id, title, note, source) VALUES ($1, $2, $3, 'manual')",
    )
    .bind(current(cx).id)
    .bind(title.chars().take(500).collect::<String>())
    .bind(
        form.note
            .unwrap_or_default()
            .chars()
            .take(4000)
            .collect::<String>(),
    )
    .execute(pool(cx))
    .await?;
    log_activity(
        pool(cx),
        current(cx).id,
        "inbox.capture",
        "Captured to inbox",
        &truncate_chars(title, 100),
        None,
        None,
    )
    .await;
    Ok(see_other(flash_url(
        &return_to(form.redirect.as_deref()),
        Some("Captured to inbox"),
        None,
    )))
}

#[route(POST "/(app)/inbox/{item_id}/update")]
pub async fn update(cx: &Cx, Form(form): Form<UpdateForm>) -> Result<SeeOther> {
    let title = form.title.trim();
    if title.is_empty() {
        return Ok(see_other(flash_url(
            "/inbox",
            None,
            Some("A title is required."),
        )));
    }
    sqlx::query(
        "UPDATE inbox_items SET title = $3, note = $4 WHERE id = $1 AND user_id = $2
         AND status != 'deleted'",
    )
    .bind(item_id(cx)?)
    .bind(current(cx).id)
    .bind(title.chars().take(500).collect::<String>())
    .bind(
        form.note
            .unwrap_or_default()
            .chars()
            .take(4000)
            .collect::<String>(),
    )
    .execute(pool(cx))
    .await?;
    Ok(see_other("/inbox"))
}

#[route(POST "/(app)/inbox/{item_id}/triage")]
pub async fn triage(cx: &Cx, Form(form): Form<TriageForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let item: Option<InboxItem> = sqlx::query_as(
        "SELECT * FROM inbox_items WHERE id = $1 AND user_id = $2 AND status = 'open'",
    )
    .bind(item_id(cx)?)
    .bind(user.id)
    .fetch_optional(pool)
    .await?;
    let Some(item) = item else {
        return Ok(see_other(flash_url(
            "/inbox",
            None,
            Some("That item was already triaged."),
        )));
    };
    let kind = form.as_kind.as_deref().unwrap_or("task");
    match kind {
        "note" => {
            let body = if item.note.trim().is_empty() {
                String::new()
            } else {
                format!("{}\n", item.note)
            };
            match create_note(pool, user.id, &item.title, "note", None, &body, None).await {
                Ok(note) => {
                    mark_triaged(pool, user.id, item.id).await?;
                    log_activity(
                        pool,
                        user.id,
                        "inbox.triage",
                        "Triaged to note",
                        &item.title,
                        Some("note"),
                        Some(note.id),
                    )
                    .await;
                    Ok(see_other(flash_url(
                        &format!("/notes/{}", note.id),
                        Some("Turned into a note"),
                        None,
                    )))
                }
                Err(error) => Ok(see_other(flash_url(
                    "/inbox",
                    None,
                    Some(&format!("Could not make a note: {error}. Rename it first.")),
                ))),
            }
        }
        "idea" => {
            let idea_id: Uuid = sqlx::query_scalar(
                "INSERT INTO ideas (user_id, title, body, section) VALUES ($1,$2,$3,'products') RETURNING id",
            )
            .bind(user.id)
            .bind(item.title.chars().take(300).collect::<String>())
            .bind(item.note.as_str())
            .fetch_one(pool)
            .await?;
            mark_triaged(pool, user.id, item.id).await?;
            log_activity(
                pool,
                user.id,
                "inbox.triage",
                "Triaged to idea",
                &item.title,
                Some("idea"),
                Some(idea_id),
            )
            .await;
            Ok(see_other(flash_url(
                "/ideas",
                Some("Saved as an idea"),
                None,
            )))
        }
        _ => {
            let (project_id, section_id) = crate::web::tasks::validate_project(
                pool,
                user.id,
                parse_uuid(form.project_id.as_deref()),
                parse_uuid(form.section.as_deref()),
            )
            .await?;
            let due_date = form
                .due_date
                .as_deref()
                .filter(|value| !value.trim().is_empty())
                .and_then(|value| chrono::NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d").ok());
            let priority = form.priority.unwrap_or(2).clamp(1, 4);
            let labels: Vec<String> = form
                .labels
                .unwrap_or_default()
                .split(',')
                .map(|label| label.trim().trim_start_matches('#').to_owned())
                .filter(|label| !label.is_empty())
                .take(10)
                .collect();
            let task_id: Uuid = sqlx::query_scalar(
                "INSERT INTO tasks (user_id, project_id, section_id, title, notes, priority, due_date, labels, source)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,'inbox') RETURNING id",
            )
            .bind(user.id)
            .bind(project_id)
            .bind(section_id)
            .bind(item.title.chars().take(500).collect::<String>())
            .bind(item.note.as_str())
            .bind(priority)
            .bind(due_date)
            .bind(&labels)
            .fetch_one(pool)
            .await?;
            mark_triaged(pool, user.id, item.id).await?;
            log_activity(
                pool,
                user.id,
                "inbox.triage",
                "Triaged to task",
                &item.title,
                Some("task"),
                Some(task_id),
            )
            .await;
            let destination = match project_id {
                Some(project) => format!("/projects/{project}"),
                None => "/inbox".to_owned(),
            };
            Ok(see_other(flash_url(
                &destination,
                Some("Turned into a task"),
                None,
            )))
        }
    }
}

async fn mark_triaged(
    pool: &sqlx::PgPool,
    user_id: Uuid,
    item_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE inbox_items SET status = 'triaged', triaged_at = now() WHERE id = $1 AND user_id = $2",
    )
    .bind(item_id)
    .bind(user_id)
    .execute(pool)
    .await?;
    Ok(())
}

#[route(POST "/(app)/inbox/{item_id}/delete")]
pub async fn delete(cx: &Cx, Form(_form): Form<DeleteForm>) -> Result<SeeOther> {
    sqlx::query(
        "UPDATE inbox_items SET status = 'deleted', triaged_at = now() WHERE id = $1 AND user_id = $2",
    )
    .bind(item_id(cx)?)
    .bind(current(cx).id)
    .execute(pool(cx))
    .await?;
    Ok(see_other(flash_url("/inbox", Some("Let it go"), None)))
}

#[route(POST "/(app)/inbox/{item_id}/restore")]
pub async fn restore(cx: &Cx) -> Result<SeeOther> {
    sqlx::query(
        "UPDATE inbox_items SET status = 'open', triaged_at = NULL WHERE id = $1 AND user_id = $2",
    )
    .bind(item_id(cx)?)
    .bind(current(cx).id)
    .execute(pool(cx))
    .await?;
    Ok(see_other(flash_url(
        "/inbox",
        Some("Back in the inbox"),
        None,
    )))
}
