use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::FromRow;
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
    auth::{current, log_activity},
    state::pool,
    views::{
        common::{flash_url, fmt_day, query_value, today_for},
        widgets::{TaskDisplay, task_row},
    },
    web::quick_add::safe_return,
};

path_param!(task_id: Uuid else not_found);

#[derive(Debug, Deserialize)]
pub struct CreateTaskForm {
    pub title: String,
    pub due_date: Option<String>,
    pub project_id: Option<String>,
    pub section_id: Option<String>,
    pub priority: Option<i16>,
    pub note_id: Option<String>,
    pub is_focus: Option<String>,
    pub redirect: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ToggleTaskForm {
    pub redirect: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateTaskForm {
    pub title: String,
    pub notes: Option<String>,
    pub due_date: Option<String>,
    pub project_id: Option<String>,
    pub section_id: Option<String>,
    pub priority: Option<i16>,
    pub labels: Option<String>,
    pub is_focus: Option<String>,
    pub redirect: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct DeleteTaskForm {
    pub redirect: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct MoveTaskForm {
    pub board_status: Option<String>,
    pub section_id: Option<String>,
    pub redirect: Option<String>,
}

#[derive(Debug, FromRow)]
struct TaskEditRow {
    id: Uuid,
    title: String,
    notes: String,
    priority: i16,
    due_date: Option<NaiveDate>,
    completed: bool,
    is_focus: bool,
    labels: Vec<String>,
    project_id: Option<Uuid>,
    section_id: Option<Uuid>,
}

fn parse_date(value: Option<&str>) -> Option<NaiveDate> {
    value
        .filter(|value| !value.trim().is_empty())
        .and_then(|value| NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d").ok())
}

fn parse_uuid(value: Option<&str>) -> Option<Uuid> {
    value
        .filter(|value| !value.trim().is_empty())
        .and_then(|value| Uuid::parse_str(value.trim()).ok())
}

pub const TASK_SELECT: &str =
    "SELECT t.id, t.title, t.priority, t.due_date, t.completed, t.is_focus,
            t.project_id, p.name AS project_name, p.color AS project_color,
            t.labels, t.note_id, t.section_id
     FROM tasks t
     LEFT JOIN projects p ON p.id = t.project_id";

pub(crate) async fn validate_project(
    pool: &sqlx::PgPool,
    user_id: Uuid,
    project_id: Option<Uuid>,
    section_id: Option<Uuid>,
) -> Result<(Option<Uuid>, Option<Uuid>), sqlx::Error> {
    let project_id = if let Some(project_id) = project_id {
        sqlx::query_scalar::<_, Uuid>("SELECT id FROM projects WHERE id = $1 AND user_id = $2")
            .bind(project_id)
            .bind(user_id)
            .fetch_optional(pool)
            .await?
    } else {
        None
    };
    let section_id = if let Some(project_id) = project_id {
        let selected = if let Some(section_id) = section_id {
            sqlx::query_scalar::<_, Uuid>(
                "SELECT id FROM project_sections WHERE id = $1 AND project_id = $2",
            )
            .bind(section_id)
            .bind(project_id)
            .fetch_optional(pool)
            .await?
        } else {
            None
        };
        match selected {
            Some(section_id) => Some(section_id),
            None => {
                sqlx::query_scalar::<_, Uuid>(
                    "SELECT id FROM project_sections WHERE project_id = $1
                     ORDER BY sort_order, lower(name) LIMIT 1",
                )
                .bind(project_id)
                .fetch_optional(pool)
                .await?
            }
        }
    } else {
        None
    };
    Ok((project_id, section_id))
}

#[route(POST "/(app)/tasks")]
pub async fn create_task(cx: &Cx, Form(form): Form<CreateTaskForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let redirect = safe_return(form.redirect.as_deref(), "/");
    let title: String = form.title.trim().chars().take(500).collect();
    if title.is_empty() {
        return Ok(see_other(flash_url(
            &redirect,
            None,
            Some("Write a task title."),
        )));
    }
    let (project_id, section_id) = validate_project(
        pool,
        user.id,
        parse_uuid(form.project_id.as_deref()),
        parse_uuid(form.section_id.as_deref()),
    )
    .await?;
    let note_id = if let Some(note_id) = parse_uuid(form.note_id.as_deref()) {
        sqlx::query_scalar::<_, Uuid>("SELECT id FROM notes WHERE id = $1 AND user_id = $2")
            .bind(note_id)
            .bind(user.id)
            .fetch_optional(pool)
            .await?
    } else {
        None
    };
    let due = parse_date(form.due_date.as_deref());
    let task_id: Uuid = sqlx::query_scalar(
        "INSERT INTO tasks (user_id, project_id, section_id, note_id, title, priority, due_date, is_focus)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING id",
    )
    .bind(user.id)
    .bind(project_id)
    .bind(section_id)
    .bind(note_id)
    .bind(&title)
    .bind(form.priority.unwrap_or(2).clamp(1, 4))
    .bind(due)
    .bind(form.is_focus.as_deref() == Some("true"))
    .fetch_one(pool)
    .await?;
    log_activity(
        pool,
        user.id,
        "task",
        "Added a task",
        &title,
        Some("task"),
        Some(task_id),
    )
    .await;
    Ok(see_other(flash_url(&redirect, Some("Task added."), None)))
}

#[route(POST "/(app)/tasks/{task_id}/toggle")]
pub async fn toggle_task(cx: &Cx, Form(form): Form<ToggleTaskForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let id = *task_id(cx).map_err(|_| topcoat::router::error::not_found())?;
    let redirect = safe_return(form.redirect.as_deref(), "/");
    let row: Option<(String, bool)> = sqlx::query_as(
        "UPDATE tasks t SET
            completed = NOT t.completed,
            completed_at = CASE WHEN t.completed THEN NULL ELSE now() END,
            pre_completion_section_id = CASE WHEN t.completed THEN NULL ELSE t.section_id END,
            section_id = CASE
                WHEN t.completed THEN COALESCE(
                    t.pre_completion_section_id,
                    (SELECT s.id FROM project_sections s
                     WHERE s.project_id = t.project_id AND NOT s.is_done
                     ORDER BY s.sort_order, lower(s.name) LIMIT 1),
                    t.section_id
                )
                ELSE COALESCE(
                    (SELECT s.id FROM project_sections s
                     WHERE s.project_id = t.project_id AND s.is_done
                     ORDER BY s.sort_order, lower(s.name) LIMIT 1),
                    t.section_id
                )
            END,
            updated_at = now()
         WHERE t.id = $1 AND t.user_id = $2
         RETURNING t.title, t.completed",
    )
    .bind(id)
    .bind(user.id)
    .fetch_optional(pool)
    .await?;
    if let Some((title, completed)) = row {
        log_activity(
            pool,
            user.id,
            if completed { "done" } else { "reopen" },
            if completed {
                "Completed a task"
            } else {
                "Reopened a task"
            },
            &title,
            Some("task"),
            Some(id),
        )
        .await;
    }
    Ok(see_other(redirect))
}

#[route(POST "/(app)/tasks/{task_id}/focus")]
pub async fn toggle_focus(cx: &Cx, Form(form): Form<ToggleTaskForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let id = *task_id(cx).map_err(|_| topcoat::router::error::not_found())?;
    let redirect = safe_return(form.redirect.as_deref(), "/");
    let current_focus: Option<bool> =
        sqlx::query_scalar("SELECT is_focus FROM tasks WHERE id = $1 AND user_id = $2")
            .bind(id)
            .bind(user.id)
            .fetch_optional(pool)
            .await?;
    if current_focus == Some(false) {
        let count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM tasks WHERE user_id = $1 AND is_focus AND NOT completed",
        )
        .bind(user.id)
        .fetch_one(pool)
        .await?;
        if count >= 3 {
            return Ok(see_other(flash_url(
                &redirect,
                None,
                Some("Top 3 is full. Remove a focus task first."),
            )));
        }
    }
    sqlx::query("UPDATE tasks SET is_focus = NOT is_focus, updated_at = now() WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(user.id)
        .execute(pool)
        .await?;
    Ok(see_other(redirect))
}

#[route(POST "/(app)/tasks/{task_id}/update")]
pub async fn update_task(cx: &Cx, Form(form): Form<UpdateTaskForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let id = *task_id(cx).map_err(|_| topcoat::router::error::not_found())?;
    let redirect = safe_return(form.redirect.as_deref(), "/");
    let title: String = form.title.trim().chars().take(500).collect();
    if title.is_empty() {
        return Ok(see_other(flash_url(
            &redirect,
            None,
            Some("Write a task title."),
        )));
    }
    let existing: Option<(bool, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
        "SELECT completed, project_id, pre_completion_section_id
         FROM tasks WHERE id=$1 AND user_id=$2",
    )
    .bind(id)
    .bind(user.id)
    .fetch_optional(pool)
    .await?;
    let Some((completed, old_project_id, old_pre_completion)) = existing else {
        return Ok(see_other(flash_url(
            &redirect,
            None,
            Some("Task not found."),
        )));
    };
    let (project_id, mut section_id) = validate_project(
        pool,
        user.id,
        parse_uuid(form.project_id.as_deref()),
        parse_uuid(form.section_id.as_deref()),
    )
    .await?;
    let mut pre_completion_section_id = if completed { old_pre_completion } else { None };
    if completed {
        if project_id != old_project_id {
            pre_completion_section_id = if let Some(project_id) = project_id {
                sqlx::query_scalar::<_, Uuid>(
                    "SELECT id FROM project_sections
                     WHERE project_id=$1 AND NOT is_done
                     ORDER BY sort_order, lower(name) LIMIT 1",
                )
                .bind(project_id)
                .fetch_optional(pool)
                .await?
            } else {
                None
            };
        }
        if let Some(project_id) = project_id {
            if let Some(done_section) = sqlx::query_scalar::<_, Uuid>(
                "SELECT id FROM project_sections
                 WHERE project_id=$1 AND is_done
                 ORDER BY sort_order, lower(name) LIMIT 1",
            )
            .bind(project_id)
            .fetch_optional(pool)
            .await?
            {
                section_id = Some(done_section);
            }
        } else {
            section_id = None;
        }
    }
    let labels = crate::services::notes::comma_list(form.labels.as_deref().unwrap_or(""));
    sqlx::query(
        "UPDATE tasks SET title=$3, notes=$4, due_date=$5, project_id=$6, section_id=$7,
            priority=$8, labels=$9, is_focus=$10, pre_completion_section_id=$11,
            updated_at=now()
         WHERE id=$1 AND user_id=$2",
    )
    .bind(id)
    .bind(user.id)
    .bind(&title)
    .bind(
        form.notes
            .unwrap_or_default()
            .chars()
            .take(5000)
            .collect::<String>(),
    )
    .bind(parse_date(form.due_date.as_deref()))
    .bind(project_id)
    .bind(section_id)
    .bind(form.priority.unwrap_or(2).clamp(1, 4))
    .bind(&labels)
    .bind(form.is_focus.as_deref() == Some("true"))
    .bind(pre_completion_section_id)
    .execute(pool)
    .await?;
    Ok(see_other(flash_url(&redirect, Some("Task updated."), None)))
}

#[route(POST "/(app)/tasks/{task_id}/delete")]
pub async fn delete_task(cx: &Cx, Form(form): Form<DeleteTaskForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let id = *task_id(cx).map_err(|_| topcoat::router::error::not_found())?;
    let redirect = safe_return(form.redirect.as_deref(), "/");
    let title: Option<String> =
        sqlx::query_scalar("DELETE FROM tasks WHERE id = $1 AND user_id = $2 RETURNING title")
            .bind(id)
            .bind(user.id)
            .fetch_optional(pool)
            .await?;
    let message = title
        .map(|title| format!("Deleted “{title}”."))
        .unwrap_or_else(|| "Task deleted.".into());
    Ok(see_other(flash_url(&redirect, Some(&message), None)))
}

#[page("/(app)/tasks")]
pub async fn tasks_page(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let focus = query_value(cx, "focus").is_some();
    let tasks: Vec<TaskDisplay> = sqlx::query_as(&format!(
        "{TASK_SELECT} WHERE t.user_id=$1 ORDER BY t.completed, t.due_date NULLS LAST, t.priority, t.sort_order"
    ))
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    let projects: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, name FROM projects WHERE user_id=$1 AND status='active' ORDER BY lower(name)",
    )
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    let today = today_for(user);
    let open: Vec<TaskDisplay> = tasks
        .iter()
        .filter(|task| !task.completed)
        .cloned()
        .collect();
    let done: Vec<TaskDisplay> = tasks
        .iter()
        .filter(|task| task.completed)
        .cloned()
        .collect();
    let overdue: Vec<TaskDisplay> = open
        .iter()
        .filter(|task| task.due_date.map(|date| date < today).unwrap_or(false))
        .cloned()
        .collect();
    let due_today: Vec<TaskDisplay> = open
        .iter()
        .filter(|task| task.due_date == Some(today))
        .cloned()
        .collect();
    let focus_tasks: Vec<TaskDisplay> = open.iter().filter(|task| task.is_focus).cloned().collect();
    let later: Vec<TaskDisplay> = open
        .iter()
        .filter(|task| task.due_date.map(|date| date > today).unwrap_or(false))
        .cloned()
        .collect();
    let someday: Vec<TaskDisplay> = open
        .iter()
        .filter(|task| task.due_date.is_none())
        .cloned()
        .collect();

    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div><div class="pf-eyebrow">"Track / Tasks"</div><h1 class="pf-page-title display">"Tasks"</h1><p class="pf-page-sub">"Every open task in one list. Today is the shortlist; this is the whole board."</p></div>
                    <div class="pf-actions"><a class="pf-btn ghost" href="/"><span class="icon icon-sm">"today"</span>"Today"</a><button class="pf-btn primary" type="button" data-open-quick-add="true"><span class="icon icon-sm">"add"</span>"Quick add"</button></div>
                </div>

                <form method="post" action="/tasks" class="pf-create-row" style="max-width:none;margin-bottom:16px">
                    <input type="hidden" name="redirect" value="/tasks">
                    <input name="title" placeholder="Add a task…" required="true" maxlength="500" aria-label="Task title">
                    <select class="pf-select" name="project_id" aria-label="Project" style="width:auto;min-height:28px">
                        <option value="">"No project"</option>
                        for project in &projects {
                            <option value=(project.0.to_string())>(project.1.as_str())</option>
                        }
                    </select>
                    <select class="pf-select" name="priority" aria-label="Priority" style="width:auto;min-height:28px">
                        <option value="2">"P2"</option><option value="1">"P1"</option><option value="3">"P3"</option><option value="4">"P4"</option>
                    </select>
                    <input class="pf-input" type="date" name="due_date" aria-label="Due date" style="width:130px">
                    <label class="pf-checkline"><input type="checkbox" name="is_focus" value="true">" Focus"</label>
                    <button type="submit">"Add"</button>
                </form>

                <div class="pf-grid-4" style="margin-bottom:18px">
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(open.len())</span><span class="label">"Open"</span></div></div>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(overdue.len())</span><span class="label">"Overdue"</span></div></div>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(due_today.len())</span><span class="label">"Due today"</span></div></div>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(done.len())</span><span class="label">"Completed"</span></div></div>
                </div>

                if focus {
                    <section class="pf-section" style="margin-top:0"><div class="pf-section-head"><div class="pf-section-title">"Focus"</div><span class="tiny muted">"starred"</span></div><div class="pf-card flush">
                        if focus_tasks.is_empty() {
                            <div class="pf-empty" style="border:0"><div class="pf-empty-title">"No focus tasks"</div><p class="pf-empty-copy">"Star a task from Today to pin it here."</p></div>
                        } else {
                            for task in &focus_tasks { task_row(task: task.clone(), redirect: "/tasks", show_project: true) }
                        }
                    </div></section>
                }

                <section class="pf-section" style="margin-top:0">
                    <div class="pf-section-head"><div class="pf-section-title">"Overdue" <span class="muted">(overdue.len())</span></div></div>
                    <div class="pf-card flush">
                        if overdue.is_empty() {
                            <div class="pf-empty inline"><span>"Nothing overdue."</span></div>
                        } else {
                            for task in &overdue { task_row(task: task.clone(), redirect: "/tasks", show_project: true) }
                        }
                    </div>
                </section>

                <section class="pf-section">
                    <div class="pf-section-head"><div class="pf-section-title">"Today" <span class="muted">(due_today.len())</span></div><span class="tiny muted">(fmt_day(today))</span></div>
                    <div class="pf-card flush">
                        if due_today.is_empty() {
                            <div class="pf-empty inline"><span>"Nothing due today. Pull something from later or add one above."</span></div>
                        } else {
                            for task in &due_today { task_row(task: task.clone(), redirect: "/tasks", show_project: true) }
                        }
                    </div>
                </section>

                <section class="pf-section">
                    <div class="pf-section-head"><div class="pf-section-title">"Later" <span class="muted">(later.len())</span></div></div>
                    <div class="pf-card flush">
                        if later.is_empty() { <div class="pf-empty inline"><span>"Nothing scheduled ahead."</span></div> } else {
                            for task in &later { task_row(task: task.clone(), redirect: "/tasks", show_project: true) }
                        }
                    </div>
                </section>

                <section class="pf-section">
                    <div class="pf-section-head"><div class="pf-section-title">"No date" <span class="muted">(someday.len())</span></div></div>
                    <div class="pf-card flush">
                        if someday.is_empty() { <div class="pf-empty inline"><span>"Everything has a date."</span></div> } else {
                            for task in &someday { task_row(task: task.clone(), redirect: "/tasks", show_project: true) }
                        }
                    </div>
                </section>

                if !done.is_empty() {
                    <details class="pf-section">
                        <summary class="pf-section-title" style="cursor:pointer">(format!("Completed · {}", done.len()))</summary>
                        <div class="pf-card flush" style="margin-top:8px">
                            for task in &done { task_row(task: task.clone(), redirect: "/tasks", show_project: true) }
                        </div>
                    </details>
                }
            </div>
            <aside class="pf-context">
                <div class="pf-context-head"><span>"TASKS"</span><span class="tiny muted">(format!("{} total", tasks.len()))</span></div>
                <div class="pf-context-section"><h3>"Rule"</h3><div class="pf-card compact small muted">"Today holds a shortlist. This page is the full list. Every task belongs to at most one project."</div></div>
                <div class="pf-context-section"><h3>"Jump"</h3><div class="pf-card compact stack" style="gap:6px"><a href="/inbox" class="row small"><span class="icon icon-sm">"inbox"</span>"Inbox"</a><a href="/projects" class="row small"><span class="icon icon-sm">"folder_open"</span>"Projects"</a><a href="/review" class="row small"><span class="icon icon-sm">"calendar_view_week"</span>"Review"</a></div></div>
            </aside>
        </div>
    })
}

#[route(GET "/(app)/api/tasks/{task_id}")]
pub async fn task_json(cx: &Cx) -> Result<(StatusCode, Json<Value>)> {
    let pool = pool(cx);
    let user = current(cx);
    let row: Option<TaskEditRow> = sqlx::query_as(
        "SELECT id, title, notes, priority, due_date, completed, is_focus, labels,
                project_id, section_id
         FROM tasks WHERE id=$1 AND user_id=$2",
    )
    .bind(task_id(cx)?)
    .bind(user.id)
    .fetch_optional(pool)
    .await?;
    let Some(task) = row else {
        return Ok((
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Task not found." })),
        ));
    };
    let projects: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, name, color FROM projects WHERE user_id=$1 AND status='active'
         ORDER BY sort_order, lower(name)",
    )
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    let sections: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT id, project_id, name FROM project_sections
         WHERE project_id IN (SELECT id FROM projects WHERE user_id=$1)
         ORDER BY sort_order, lower(name)",
    )
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    let projects: Vec<Value> = projects
        .into_iter()
        .map(|(id, name, color)| {
            json!({
                "id": id,
                "name": name,
                "color": color,
                "sections": sections
                    .iter()
                    .filter(|(_, project_id, _)| *project_id == id)
                    .map(|(section_id, _, section_name)| json!({ "id": section_id, "name": section_name }))
                    .collect::<Vec<_>>(),
            })
        })
        .collect();
    Ok((
        StatusCode::OK,
        Json(json!({
            "task": {
                "id": task.id,
                "title": task.title,
                "notes": task.notes,
                "priority": task.priority,
                "due_date": task.due_date.map(|date| date.format("%Y-%m-%d").to_string()),
                "completed": task.completed,
                "is_focus": task.is_focus,
                "labels": task.labels,
                "project_id": task.project_id,
                "section_id": task.section_id,
            },
            "projects": projects,
        })),
    ))
}

#[route(POST "/(app)/tasks/{task_id}/move")]
pub async fn move_task(cx: &Cx, Form(form): Form<MoveTaskForm>) -> Result<SeeOther> {
    let id = *task_id(cx).map_err(|_| topcoat::router::error::not_found())?;
    let redirect = safe_return(form.redirect.as_deref(), "/");
    let user = current(cx);
    if let Some(section_id) = parse_uuid(form.section_id.as_deref()) {
        let project_id: Option<Uuid> =
            sqlx::query_scalar("SELECT project_id FROM tasks WHERE id=$1 AND user_id=$2")
                .bind(id)
                .bind(user.id)
                .fetch_optional(pool(cx))
                .await?
                .flatten();
        if let Some(project_id) = project_id {
            sqlx::query(
                "UPDATE tasks SET section_id=$3, updated_at=now()
                 WHERE id=$1 AND user_id=$2
                   AND EXISTS (SELECT 1 FROM project_sections s WHERE s.id=$3 AND s.project_id=$4)",
            )
            .bind(id)
            .bind(user.id)
            .bind(section_id)
            .bind(project_id)
            .execute(pool(cx))
            .await?;
        }
    } else if let Some(status) = form.board_status.as_deref() {
        let status = match status {
            "ideas" | "drafting" | "ready" | "published" => status,
            _ => "ideas",
        };
        sqlx::query(
            "UPDATE tasks SET board_status = $3, updated_at = now() WHERE id = $1 AND user_id = $2",
        )
        .bind(id)
        .bind(user.id)
        .bind(status)
        .execute(pool(cx))
        .await?;
    }
    Ok(see_other(redirect))
}
