use chrono::NaiveDate;
use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{
        content::Form,
        error::{SeeOther, see_other},
        path_param, route,
    },
};
use uuid::Uuid;

use crate::{
    auth::{current, log_activity},
    state::pool,
    views::{
        common::flash_url,
        widgets::TaskDisplay,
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
    pub board_status: Option<String>,
    pub redirect: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct DeleteTaskForm {
    pub redirect: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct MoveTaskForm {
    pub board_status: String,
    pub redirect: Option<String>,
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
            t.labels, t.note_id, t.board_status
     FROM tasks t LEFT JOIN projects p ON p.id = t.project_id";

pub async fn load_task_display(
    pool: &sqlx::PgPool,
    user_id: Uuid,
    task_id: Uuid,
) -> Result<Option<TaskDisplay>, sqlx::Error> {
    sqlx::query_as(&format!(
        "{TASK_SELECT} WHERE t.id = $1 AND t.user_id = $2"
    ))
    .bind(task_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await
}

async fn validate_project(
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
    let section_id = if let (Some(section_id), Some(project_id)) = (section_id, project_id) {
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
    Ok((project_id, section_id))
}

#[route(POST "/(app)/tasks")]
pub async fn create_task(cx: &Cx, Form(form): Form<CreateTaskForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let redirect = safe_return(form.redirect.as_deref(), "/");
    let title: String = form.title.trim().chars().take(500).collect();
    if title.is_empty() {
        return Ok(see_other(flash_url(&redirect, None, Some("Write a task title."))));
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
    log_activity(pool, user.id, "task", "Added a task", &title, Some("task"), Some(task_id)).await;
    Ok(see_other(flash_url(&redirect, Some("Task added."), None)))
}

#[route(POST "/(app)/tasks/{task_id}/toggle")]
pub async fn toggle_task(cx: &Cx, Form(form): Form<ToggleTaskForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let id = *task_id(cx).map_err(|_| topcoat::router::error::not_found())?;
    let redirect = safe_return(form.redirect.as_deref(), "/");
    let row: Option<(String, bool)> = sqlx::query_as(
        "UPDATE tasks SET completed = NOT completed,
            completed_at = CASE WHEN completed THEN NULL ELSE now() END,
            updated_at = now()
         WHERE id = $1 AND user_id = $2 RETURNING title, completed",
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
            if completed { "Completed a task" } else { "Reopened a task" },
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
        return Ok(see_other(flash_url(&redirect, None, Some("Write a task title."))));
    }
    let (project_id, section_id) = validate_project(
        pool,
        user.id,
        parse_uuid(form.project_id.as_deref()),
        parse_uuid(form.section_id.as_deref()),
    )
    .await?;
    let labels = crate::services::notes::comma_list(form.labels.as_deref().unwrap_or(""));
    let board_status = match form.board_status.as_deref() {
        Some("ideas") => "ideas".to_owned(),
        Some("drafting") => "drafting".to_owned(),
        Some("ready") => "ready".to_owned(),
        Some("published") => "published".to_owned(),
        _ => "ideas".to_owned(),
    };
    sqlx::query(
        "UPDATE tasks SET title=$3, notes=$4, due_date=$5, project_id=$6, section_id=$7,
            priority=$8, labels=$9, board_status=$10, updated_at=now()
         WHERE id=$1 AND user_id=$2",
    )
    .bind(id)
    .bind(user.id)
    .bind(&title)
    .bind(form.notes.unwrap_or_default().chars().take(5000).collect::<String>())
    .bind(parse_date(form.due_date.as_deref()))
    .bind(project_id)
    .bind(section_id)
    .bind(form.priority.unwrap_or(2).clamp(1, 4))
    .bind(&labels)
    .bind(board_status)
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

#[route(POST "/(app)/tasks/{task_id}/move")]
pub async fn move_task(cx: &Cx, Form(form): Form<MoveTaskForm>) -> Result<SeeOther> {
    let status = match form.board_status.as_str() {
        "ideas" | "drafting" | "ready" | "published" => form.board_status.as_str(),
        _ => "ideas",
    };
    let id = *task_id(cx).map_err(|_| topcoat::router::error::not_found())?;
    let redirect = safe_return(form.redirect.as_deref(), "/");
    sqlx::query("UPDATE tasks SET board_status = $3, updated_at = now() WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(current(cx).id)
        .bind(status)
        .execute(pool(cx))
        .await?;
    Ok(see_other(redirect))
}
