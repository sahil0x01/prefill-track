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
    pub notes: Option<String>,
    pub due_date: Option<String>,
    pub project_id: Option<String>,
    pub section_id: Option<String>,
    pub parent_task_id: Option<String>,
    pub priority: Option<i16>,
    pub note_id: Option<String>,
    pub labels: Option<String>,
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
    parent_task_id: Option<Uuid>,
}

#[derive(Debug, FromRow)]
struct TaskEditState {
    completed: bool,
    project_id: Option<Uuid>,
    pre_completion_section_id: Option<Uuid>,
    parent_task_id: Option<Uuid>,
}

#[derive(Debug, FromRow)]
struct ParentTask {
    title: String,
    completed: bool,
    project_id: Option<Uuid>,
    section_id: Option<Uuid>,
    priority: i16,
}

#[derive(Debug, FromRow)]
struct ParentOption {
    id: Uuid,
    title: String,
    project_id: Option<Uuid>,
    project_name: Option<String>,
    section_id: Option<Uuid>,
}

#[derive(Debug, FromRow)]
struct SubtaskRow {
    id: Uuid,
    title: String,
    completed: bool,
    due_date: Option<NaiveDate>,
    priority: i16,
    section_id: Option<Uuid>,
    section_name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SubtaskPayload {
    pub title: String,
    pub due_date: Option<String>,
    pub section_id: Option<String>,
    pub priority: Option<i16>,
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
            t.labels, t.note_id, t.section_id,
            t.parent_task_id, parent.title AS parent_title,
            (SELECT count(*) FROM tasks st
             WHERE st.parent_task_id = t.id AND st.user_id = t.user_id) AS subtask_count,
            (SELECT count(*) FROM tasks st
             WHERE st.parent_task_id = t.id AND st.user_id = t.user_id AND st.completed) AS subtask_done
     FROM tasks t
     LEFT JOIN projects p ON p.id = t.project_id
     LEFT JOIN tasks parent ON parent.id = t.parent_task_id";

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
    let parent_id = parse_uuid(form.parent_task_id.as_deref());
    let parent: Option<ParentTask> = if let Some(parent_id) = parent_id {
        sqlx::query_as(
            "SELECT title, completed, project_id, section_id, priority
             FROM tasks WHERE id=$1 AND user_id=$2",
        )
        .bind(parent_id)
        .bind(user.id)
        .fetch_optional(pool)
        .await?
    } else {
        None
    };
    if parent_id.is_some() && parent.is_none() {
        return Ok(see_other(flash_url(
            &redirect,
            None,
            Some("That parent task no longer exists."),
        )));
    }
    if parent.as_ref().is_some_and(|task| task.completed) {
        return Ok(see_other(flash_url(
            &redirect,
            None,
            Some("Reopen the parent task before adding subtasks."),
        )));
    }
    let (project_id, section_id) = if let Some(parent) = &parent {
        validate_project(
            pool,
            user.id,
            parent.project_id,
            parse_uuid(form.section_id.as_deref()).or(parent.section_id),
        )
        .await?
    } else {
        validate_project(
            pool,
            user.id,
            parse_uuid(form.project_id.as_deref()),
            parse_uuid(form.section_id.as_deref()),
        )
        .await?
    };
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
    let labels = crate::services::notes::comma_list(form.labels.as_deref().unwrap_or(""));
    let notes = form
        .notes
        .unwrap_or_default()
        .chars()
        .take(5000)
        .collect::<String>();
    let is_focus = parent.is_none() && form.is_focus.as_deref() == Some("true");
    let task_id: Uuid = sqlx::query_scalar(
        "INSERT INTO tasks
            (user_id, parent_task_id, project_id, section_id, note_id, title, notes,
             priority, due_date, labels, is_focus)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11) RETURNING id",
    )
    .bind(user.id)
    .bind(parent_id)
    .bind(project_id)
    .bind(section_id)
    .bind(note_id)
    .bind(&title)
    .bind(&notes)
    .bind(form.priority.unwrap_or(2).clamp(1, 4))
    .bind(due)
    .bind(&labels)
    .bind(is_focus)
    .fetch_one(pool)
    .await?;
    let (kind, message) = if parent_id.is_some() {
        ("subtask", "Subtask added.")
    } else {
        ("task", "Task added.")
    };
    log_activity(
        pool,
        user.id,
        "task",
        if parent_id.is_some() {
            "Added a subtask"
        } else {
            "Added a task"
        },
        &title,
        Some(kind),
        Some(task_id),
    )
    .await;
    Ok(see_other(flash_url(&redirect, Some(message), None)))
}

#[route(POST "/(app)/tasks/{task_id}/toggle")]
pub async fn toggle_task(cx: &Cx, Form(form): Form<ToggleTaskForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let id = *task_id(cx).map_err(|_| topcoat::router::error::not_found())?;
    let redirect = safe_return(form.redirect.as_deref(), "/");
    let current: Option<(String, bool)> =
        sqlx::query_as("SELECT title, completed FROM tasks WHERE id=$1 AND user_id=$2")
            .bind(id)
            .bind(user.id)
            .fetch_optional(pool)
            .await?;
    let Some((title, completed)) = current else {
        return Ok(see_other(redirect));
    };
    let next = !completed;
    if next {
        sqlx::query(
            "WITH RECURSIVE subtree AS (
                 SELECT id FROM tasks WHERE id=$1 AND user_id=$2
                 UNION ALL
                 SELECT t.id FROM tasks t
                 JOIN subtree s ON t.parent_task_id = s.id
                 WHERE t.user_id=$2
             )
             UPDATE tasks t SET
                 completed = TRUE,
                 completed_at = COALESCE(t.completed_at, now()),
                 pre_completion_section_id = CASE
                     WHEN t.completed THEN t.pre_completion_section_id ELSE t.section_id
                 END,
                 section_id = COALESCE(
                     (SELECT s.id FROM project_sections s
                      WHERE s.project_id = t.project_id AND s.is_done
                      ORDER BY s.sort_order, lower(s.name) LIMIT 1),
                     t.section_id
                 ),
                 updated_at = now()
             WHERE t.id IN (SELECT id FROM subtree) AND NOT t.completed",
        )
        .bind(id)
        .bind(user.id)
        .execute(pool)
        .await?;
    } else {
        sqlx::query(
            "WITH RECURSIVE subtree AS (
                 SELECT id FROM tasks WHERE id=$1 AND user_id=$2
                 UNION ALL
                 SELECT t.id FROM tasks t
                 JOIN subtree s ON t.parent_task_id = s.id
                 WHERE t.user_id=$2
             )
             UPDATE tasks t SET
                 completed = FALSE,
                 completed_at = NULL,
                 section_id = COALESCE(
                     t.pre_completion_section_id,
                     (SELECT s.id FROM project_sections s
                      WHERE s.project_id = t.project_id AND NOT s.is_done
                      ORDER BY s.sort_order, lower(s.name) LIMIT 1),
                     t.section_id
                 ),
                 pre_completion_section_id = NULL,
                 updated_at = now()
             WHERE t.id IN (SELECT id FROM subtree) AND t.completed",
        )
        .bind(id)
        .bind(user.id)
        .execute(pool)
        .await?;
    }
    log_activity(
        pool,
        user.id,
        if next { "done" } else { "reopen" },
        if next {
            "Completed a task"
        } else {
            "Reopened a task"
        },
        &title,
        Some("task"),
        Some(id),
    )
    .await;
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
            "SELECT count(*) FROM tasks
             WHERE user_id = $1 AND parent_task_id IS NULL AND is_focus AND NOT completed",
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
    let existing: Option<TaskEditState> = sqlx::query_as(
        "SELECT completed, project_id, pre_completion_section_id, parent_task_id
         FROM tasks WHERE id=$1 AND user_id=$2",
    )
    .bind(id)
    .bind(user.id)
    .fetch_optional(pool)
    .await?;
    let Some(existing) = existing else {
        return Ok(see_other(flash_url(
            &redirect,
            None,
            Some("Task not found."),
        )));
    };
    let completed = existing.completed;
    let old_project_id = existing.project_id;
    let old_pre_completion = existing.pre_completion_section_id;
    let parent_task_id = existing.parent_task_id;
    let requested_project = if parent_task_id.is_some() {
        old_project_id
    } else {
        parse_uuid(form.project_id.as_deref())
    };
    let (project_id, mut section_id) = validate_project(
        pool,
        user.id,
        requested_project,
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
    if parent_task_id.is_none() && project_id != old_project_id {
        if let Some(project_id) = project_id {
            sqlx::query(
                "WITH RECURSIVE subtree AS (
                     SELECT id FROM tasks WHERE parent_task_id=$1 AND user_id=$2
                     UNION ALL
                     SELECT t.id FROM tasks t
                     JOIN subtree s ON t.parent_task_id = s.id
                     WHERE t.user_id=$2
                 )
                 UPDATE tasks t SET
                     project_id=$3,
                     section_id = CASE WHEN t.completed THEN
                         (SELECT s.id FROM project_sections s
                          WHERE s.project_id=$3 AND s.is_done
                          ORDER BY s.sort_order, lower(s.name) LIMIT 1)
                     ELSE
                         (SELECT s.id FROM project_sections s
                          WHERE s.project_id=$3 AND NOT s.is_done
                          ORDER BY s.sort_order, lower(s.name) LIMIT 1)
                     END,
                     pre_completion_section_id = CASE WHEN t.completed THEN
                         (SELECT s.id FROM project_sections s
                          WHERE s.project_id=$3 AND NOT s.is_done
                          ORDER BY s.sort_order, lower(s.name) LIMIT 1)
                     ELSE NULL END,
                     updated_at=now()
                 WHERE t.id IN (SELECT id FROM subtree)",
            )
            .bind(id)
            .bind(user.id)
            .bind(project_id)
            .execute(pool)
            .await?;
        } else {
            sqlx::query(
                "WITH RECURSIVE subtree AS (
                     SELECT id FROM tasks WHERE parent_task_id=$1 AND user_id=$2
                     UNION ALL
                     SELECT t.id FROM tasks t
                     JOIN subtree s ON t.parent_task_id = s.id
                     WHERE t.user_id=$2
                 )
                 UPDATE tasks t SET project_id=NULL, section_id=NULL,
                     pre_completion_section_id=NULL, updated_at=now()
                 WHERE t.id IN (SELECT id FROM subtree)",
            )
            .bind(id)
            .bind(user.id)
            .execute(pool)
            .await?;
        }
    }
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
        "{TASK_SELECT} WHERE t.user_id=$1
         ORDER BY t.completed, t.due_date NULLS LAST, t.priority, t.sort_order"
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
                    <div><div class="pf-eyebrow">"Tasks / All tasks"</div><h1 class="pf-page-title display">"Tasks"</h1><p class="pf-page-sub">"Every open task in one list. Today is the shortlist; this is the whole board."</p></div>
                    <div class="pf-actions"><a class="pf-btn ghost" href="/"><span class="icon icon-sm">"today"</span>"Today"</a><button class="pf-btn primary" type="button" data-open-task-composer="true"><span class="icon icon-sm">"add"</span>"Add task"</button></div>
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

#[route(GET "/(app)/api/task-options")]
pub async fn task_options(cx: &Cx) -> Result<Json<Value>> {
    let pool = pool(cx);
    let user = current(cx);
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
    let parents: Vec<ParentOption> = sqlx::query_as(
        "SELECT t.id, t.title, t.project_id, p.name AS project_name, t.section_id
         FROM tasks t LEFT JOIN projects p ON p.id=t.project_id
         WHERE t.user_id=$1 AND NOT t.completed
         ORDER BY p.name NULLS LAST, lower(t.title)
         LIMIT 500",
    )
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    Ok(Json(json!({
        "projects": projects,
        "parents": parents
            .into_iter()
            .map(|parent| json!({
                "id": parent.id,
                "title": parent.title,
                "project_id": parent.project_id,
                "project_name": parent.project_name,
                "section_id": parent.section_id,
            }))
            .collect::<Vec<_>>(),
    })))
}

#[route(GET "/(app)/api/tasks/{task_id}")]
pub async fn task_json(cx: &Cx) -> Result<(StatusCode, Json<Value>)> {
    let pool = pool(cx);
    let user = current(cx);
    let row: Option<TaskEditRow> = sqlx::query_as(
        "SELECT id, title, notes, priority, due_date, completed, is_focus, labels,
                project_id, section_id, parent_task_id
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
    let subtasks: Vec<SubtaskRow> = sqlx::query_as(
        "SELECT t.id, t.title, t.completed, t.due_date, t.priority, t.section_id,
                s.name AS section_name
         FROM tasks t
         LEFT JOIN project_sections s ON s.id = t.section_id
         WHERE t.user_id=$1 AND t.parent_task_id=$2
         ORDER BY t.completed, t.sort_order, t.created_at",
    )
    .bind(user.id)
    .bind(task.id)
    .fetch_all(pool)
    .await?;
    let parent: Option<(Uuid, String)> = if let Some(parent_id) = task.parent_task_id {
        sqlx::query_as("SELECT id, title FROM tasks WHERE id=$1 AND user_id=$2")
            .bind(parent_id)
            .bind(user.id)
            .fetch_optional(pool)
            .await?
    } else {
        None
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
                "parent_task_id": task.parent_task_id,
                "parent_title": parent.as_ref().map(|(_, title)| title.clone()),
            },
            "subtasks": subtasks
                .into_iter()
                .map(|subtask| {
                    json!({
                        "id": subtask.id,
                        "title": subtask.title,
                        "completed": subtask.completed,
                        "due_date": subtask.due_date.map(|date| date.format("%Y-%m-%d").to_string()),
                        "priority": subtask.priority,
                        "section_id": subtask.section_id,
                        "section_name": subtask.section_name,
                    })
                })
                .collect::<Vec<_>>(),
            "projects": projects,
        })),
    ))
}

#[route(POST "/(app)/api/tasks/{task_id}/subtasks")]
pub async fn create_subtask(
    cx: &Cx,
    Json(payload): Json<SubtaskPayload>,
) -> Result<(StatusCode, Json<Value>)> {
    let pool = pool(cx);
    let user = current(cx);
    let parent: Option<ParentTask> = sqlx::query_as(
        "SELECT title, completed, project_id, section_id, priority
         FROM tasks WHERE id=$1 AND user_id=$2",
    )
    .bind(task_id(cx)?)
    .bind(user.id)
    .fetch_optional(pool)
    .await?;
    let Some(parent) = parent else {
        return Ok((
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Parent task not found." })),
        ));
    };
    let ParentTask {
        title: parent_title,
        completed,
        project_id,
        section_id: parent_section,
        priority: parent_priority,
    } = parent;
    if completed {
        return Ok((
            StatusCode::CONFLICT,
            Json(json!({ "error": "Reopen the parent task before adding subtasks." })),
        ));
    }
    let title = payload.title.trim().chars().take(500).collect::<String>();
    if title.is_empty() {
        return Ok((
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Write a subtask title." })),
        ));
    }
    let requested_section = parse_uuid(payload.section_id.as_deref()).or(parent_section);
    let (project_id, section_id) =
        validate_project(pool, user.id, project_id, requested_section).await?;
    let subtask_id: Uuid = sqlx::query_scalar(
        "INSERT INTO tasks
            (user_id, parent_task_id, project_id, section_id, title, priority, due_date)
         VALUES ($1,$2,$3,$4,$5,$6,$7) RETURNING id",
    )
    .bind(user.id)
    .bind(task_id(cx)?)
    .bind(project_id)
    .bind(section_id)
    .bind(&title)
    .bind(payload.priority.unwrap_or(parent_priority).clamp(1, 4))
    .bind(parse_date(payload.due_date.as_deref()))
    .fetch_one(pool)
    .await?;
    log_activity(
        pool,
        user.id,
        "task",
        "Added a subtask",
        &format!("{title} · {parent_title}"),
        Some("task"),
        Some(subtask_id),
    )
    .await;
    Ok((
        StatusCode::CREATED,
        Json(json!({ "ok": true, "id": subtask_id })),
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
