use serde::Deserialize;
use sqlx::FromRow;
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
    models::{Area, Project, ProjectSection},
    state::pool,
    views::{
        common::{flash_url, fmt_day, progress, today_for},
        widgets::{TaskDisplay, task_row},
    },
    web::{quick_add::safe_return, tasks::TASK_SELECT},
};

path_param!(project_id: Uuid else not_found);
path_param!(section_id: Uuid else not_found);
path_param!(area_id: Uuid else not_found);

#[derive(Debug, Deserialize)]
pub struct ProjectForm {
    pub name: String,
    pub description: Option<String>,
    pub area_id: Option<String>,
    pub color: Option<String>,
    pub redirect: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ProjectUpdateForm {
    pub name: String,
    pub description: Option<String>,
    pub area_id: Option<String>,
    pub status: Option<String>,
    pub color: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AreaForm {
    pub name: String,
    pub color: Option<String>,
    pub redirect: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SectionForm {
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct SectionUpdateForm {
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct SectionDoneForm {
    pub done: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AreaUpdateForm {
    pub name: String,
    pub color: Option<String>,
    pub redirect: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct StatusForm {
    pub status: String,
    pub redirect: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct DeleteForm {
    pub redirect: Option<String>,
}

const DEFAULT_SECTIONS: [(&str, i32); 4] = [
    ("Ideas", 0),
    ("Drafting", 1),
    ("Ready", 2),
    ("Published", 3),
];

async fn create_default_sections(pool: &sqlx::PgPool, project_id: Uuid) -> Result<(), sqlx::Error> {
    for (name, sort_order) in DEFAULT_SECTIONS {
        sqlx::query(
            "INSERT INTO project_sections (project_id, name, sort_order, is_done)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(project_id)
        .bind(name)
        .bind(sort_order)
        .bind(name == "Published")
        .execute(pool)
        .await?;
    }
    Ok(())
}

#[derive(Debug, Clone, FromRow)]
pub struct ProjectCard {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub status: String,
    pub default_view: String,
    pub color: String,
    pub area_id: Option<Uuid>,
    pub area_name: Option<String>,
    pub open_tasks: i64,
    pub done_tasks: i64,
}

const PROJECT_CARD_SELECT: &str = "SELECT p.id, p.name, p.description, p.status,
        COALESCE(p.last_view, 'board') AS default_view, p.color,
        p.area_id, a.name AS area_name,
        (SELECT count(*) FROM tasks t WHERE t.project_id = p.id AND t.user_id = p.user_id
            AND NOT t.completed) AS open_tasks,
        (SELECT count(*) FROM tasks t WHERE t.project_id = p.id AND t.user_id = p.user_id
            AND t.completed) AS done_tasks
     FROM projects p LEFT JOIN areas a ON a.id = p.area_id";

fn parse_uuid(value: Option<&str>) -> Option<Uuid> {
    value
        .filter(|value| !value.trim().is_empty())
        .and_then(|value| Uuid::parse_str(value.trim()).ok())
}

async fn valid_area(
    pool: &sqlx::PgPool,
    user_id: Uuid,
    value: Option<&str>,
) -> Result<Option<Uuid>, sqlx::Error> {
    if let Some(area_id) = parse_uuid(value) {
        sqlx::query_scalar::<_, Uuid>("SELECT id FROM areas WHERE id=$1 AND user_id=$2")
            .bind(area_id)
            .bind(user_id)
            .fetch_optional(pool)
            .await
    } else {
        Ok(None)
    }
}

fn allowed_color(value: Option<&str>) -> String {
    match value.unwrap_or("") {
        "dot-blue" | "dot-purple" | "dot-cyan" | "dot-pink" | "dot-amber" | "dot-green"
        | "dot-red" => value.unwrap_or("dot-cyan").to_owned(),
        _ => "dot-cyan".to_owned(),
    }
}

#[page("/(app)/projects")]
pub async fn projects(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let cards: Vec<ProjectCard> = sqlx::query_as(&format!(
        "{PROJECT_CARD_SELECT} WHERE p.user_id = $1 ORDER BY p.status, p.sort_order, lower(p.name)"
    ))
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    let areas: Vec<Area> =
        sqlx::query_as("SELECT * FROM areas WHERE user_id = $1 ORDER BY sort_order, lower(name)")
            .bind(user.id)
            .fetch_all(pool)
            .await?;
    let new_open = crate::views::common::query_value(cx, "new").is_some();
    let today = today_for(user);

    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div>
                        <div class="pf-eyebrow">"Tasks / Projects"</div>
                        <h1 class="pf-page-title display">"Projects"</h1>
                        <p class="pf-page-sub">"Every project keeps its own list and board. Areas group the work without hiding it."</p>
                    </div>
                    <div class="pf-actions">
                        <a class="pf-btn primary" href="/projects?new=1"><span class="icon icon-sm">"add"</span>"New project"</a>
                    </div>
                </div>

                if new_open || cards.is_empty() {
                    <section class="pf-card" style="margin-bottom:20px">
                        <div class="pf-card-head"><span class="pf-card-title">"Create a project"</span><span class="tiny muted">"private to you"</span></div>
                        <form method="post" action="/projects" class="pf-form">
                            <div class="pf-field-row">
                                <label for="project-name">"Name"</label>
                                <div class="value"><input id="project-name" class="pf-input" name="name" required="true" maxlength="160" placeholder="What are you building or learning?"></div>
                            </div>
                            <div class="pf-field-row">
                                <label for="project-description">"Description"</label>
                                <div class="value"><input id="project-description" class="pf-input" name="description" maxlength="1000" placeholder="One line of context"></div>
                            </div>
                            <div class="pf-field-row">
                                <label for="project-area">"Area"</label>
                                <div class="value">
                                    <select id="project-area" class="pf-select" name="area_id">
                                        <option value="">"No area"</option>
                                        for area in &areas {
                                            <option value=(area.id.to_string())>(area.name.as_str())</option>
                                        }
                                    </select>
                                </div>
                            </div>
                            <div class="pf-field-row">
                                <label for="project-color">"Color"</label>
                                <div class="value">
                                    <select id="project-color" class="pf-select" name="color" aria-label="Color" style="max-width:110px">
                                        <option value="dot-cyan">"Cyan"</option>
                                        <option value="dot-blue">"Blue"</option>
                                        <option value="dot-purple">"Purple"</option>
                                        <option value="dot-amber">"Amber"</option>
                                        <option value="dot-green">"Green"</option>
                                        <option value="dot-pink">"Pink"</option>
                                    </select>
                                </div>
                            </div>
                            <div class="row between">
                                <span class="hint">"Starts on the board. The app remembers whichever view you used last."</span>
                                <button class="pf-btn primary" type="submit">"Create project"</button>
                            </div>
                        </form>
                    </section>
                }

                <section class="pf-section" style="margin-top:0">
                    <div class="pf-section-head">
                        <div class="pf-section-title">"Active" <span class="muted">(format!("{} projects", cards.iter().filter(|c| c.status == "active").count()))</span></div>
                    </div>
                    if cards.is_empty() {
                        <div class="pf-empty page">
                            <span class="icon icon-lg muted">"folder_open"</span>
                            <div class="pf-empty-title">"No projects yet"</div>
                            <p class="pf-empty-copy">"A project is a container for a clear outcome: a course, a launch, a reading sprint. Create one and add the first task."</p>
                            <a class="pf-btn" href="/projects?new=1">"Create your first project"</a>
                        </div>
                    } else if cards.iter().all(|c| c.status != "active") {
                        <div class="pf-empty inline">
                            <span>"No active projects. Paused and completed projects are kept below."</span>
                            <a class="pf-btn sm" href="/projects?new=1">"New project"</a>
                        </div>
                    } else {
                        <div class="pf-grid-auto">
                            for card in cards.iter().filter(|c| c.status == "active") {
                                <a
                                    href=(format!("/projects/{}", card.id))
                                    class="pf-card interactive stack"
                                    style="gap:8px"
                                    data-context="project"
                                    data-project-id=(card.id.to_string())
                                    data-project-name=(card.name.clone())
                                    data-project-status=(card.status.clone())
                                >
                                    <div class="row between">
                                        <span class="row" style="gap:6px"><span class=(format!("pf-dot {}", card.color))></span><strong class="truncate">(card.name.as_str())</strong></span>
                                        <span class="pf-badge">(if card.default_view == "board" { "board" } else { "list" })</span>
                                    </div>
                                    if !card.description.is_empty() {
                                        <p class="small muted" style="margin:0">(crate::views::common::truncate_chars(&card.description, 110))</p>
                                    }
                                    <div class="row between small muted">
                                        <span>(format!("{} open · {} done", card.open_tasks, card.done_tasks))</span>
                                        if let Some(area) = &card.area_name {
                                            <span class="truncate">(area.as_str())</span>
                                        }
                                    </div>
                                    <span class="pf-progress">
                                        let (bar, percent) = progress(card.done_tasks, card.done_tasks + card.open_tasks);
                                        <span class="bar">(bar)</span><span>(format!("{percent}%"))</span>
                                    </span>
                                </a>
                            }
                        </div>
                    }
                </section>

                if cards.iter().any(|c| c.status != "active") {
                    <section class="pf-section">
                        <div class="pf-section-head"><div class="pf-section-title">"Archived projects"</div></div>
                        <div class="pf-card flush">
                            for card in cards.iter().filter(|c| c.status != "active") {
                                <div class="pf-list-row" data-context="project" data-project-id=(card.id.to_string()) data-project-name=(card.name.clone()) data-project-status=(card.status.clone())>
                                    <span class=(format!("pf-dot {}", card.color))></span>
                                    <a class="grow truncate" href=(format!("/projects/{}", card.id))>(card.name.as_str())</a>
                                    <span class="pf-badge">(card.status.as_str())</span>
                                    <span class="tiny muted">(format!("{} open", card.open_tasks))</span>
                                </div>
                            }
                        </div>
                    </section>
                }

                <section class="pf-section">
                    <div class="pf-section-head">
                        <div class="pf-section-title">"Areas"</div>
                        <span class="tiny muted">"optional grouping"</span>
                    </div>
                    <div class="pf-grid-3" style="align-items:start">
                        <div class="pf-card">
                            <div class="pf-card-head"><span class="pf-card-title">"Areas"</span></div>
                            if areas.is_empty() {
                                <p class="small muted">"No areas yet. Group projects by life domain if it helps."</p>
                            } else {
                                <div class="pf-list">
                                    for area in &areas {
                                        <div class="pf-list-row" data-context="area" data-area-id=(area.id.to_string()) data-area-name=(area.name.clone()) data-area-color=(area.color.clone())>
                                            <span class=(format!("pf-dot {}", area.color))></span>
                                            <span class="grow">(area.name.as_str())</span>
                                            <span class="tiny muted">(format!("{} projects", cards.iter().filter(|c| c.area_id == Some(area.id)).count()))</span>
                                            <button class="pf-btn ghost icon-only sm" type="button" data-context-trigger="true" aria-label="Area actions" title="Area actions"><span class="icon icon-xs">"more_horiz"</span></button>
                                            <form method="post" action=(format!("/areas/{}/delete", area.id)) data-confirm=(format!("Delete the area “{}”? Projects stay, but lose this grouping.", area.name)) data-confirm-label="Delete area">
                                                <button class="pf-btn ghost icon-only sm" type="submit" aria-label="Delete area" title="Delete area"><span class="icon icon-xs">"close"</span></button>
                                            </form>
                                        </div>
                                    }
                                </div>
                            }
                        </div>
                        <div class="pf-card">
                            <div class="pf-card-head"><span class="pf-card-title">"New area"</span></div>
                            <form method="post" action="/areas" class="stack">
                                <input type="hidden" name="redirect" value="/projects">
                                <input class="pf-input" name="name" placeholder="Learning, Content, Health…" required="true" maxlength="80" aria-label="Area name">
                                <div class="row">
                                    <select class="pf-select" name="color" aria-label="Area color">
                                        <option value="dot-cyan">"Cyan"</option>
                                        <option value="dot-blue">"Blue"</option>
                                        <option value="dot-purple">"Purple"</option>
                                        <option value="dot-amber">"Amber"</option>
                                        <option value="dot-green">"Green"</option>
                                    </select>
                                    <button class="pf-btn" type="submit">"Add area"</button>
                                </div>
                            </form>
                        </div>
                        <div class="pf-card">
                            <div class="pf-card-head"><span class="pf-card-title">"Today"</span></div>
                            <div class="small muted">"Focus first. Projects are containers; the task list decides what actually happens today."</div>
                            <div class="pf-divider"></div>
                            <div class="row between small"><span class="muted">"Date"</span><span>(fmt_day(today))</span></div>
                            <a class="pf-btn sm" href="/" style="margin-top:8px">"Open Today"</a>
                        </div>
                    </div>
                </section>
            </div>

            <aside class="pf-context" aria-label="Projects context">
                <div class="pf-context-head"><span>"PROJECTS"</span><span class="tiny muted">(format!("{} total", cards.len()))</span></div>
                <div class="pf-context-section">
                    <h3>"By area"</h3>
                    <div class="pf-card compact">
                        if areas.is_empty() {
                            <div class="small muted">"No areas. Everything lives at the top level."</div>
                        } else {
                            for area in &areas {
                                <div class="row between small" style="padding:3px 0">
                                    <span class="row" style="gap:6px"><span class=(format!("pf-dot {}", area.color))></span>(area.name.as_str())</span>
                                    <span class="muted">(cards.iter().filter(|c| c.area_id == Some(area.id)).count())</span>
                                </div>
                            }
                        }
                    </div>
                </div>
                <div class="pf-context-section">
                    <h3>"Next"</h3>
                    <div class="pf-card compact stack" style="gap:6px">
                        <a href="/inbox" class="row small"><span class="icon icon-sm">"inbox"</span>"Triage the inbox"</a>
                        <a href="/tasks?focus=1" class="row small"><span class="icon icon-sm">"star"</span>"Review the top 3"</a>
                        <a href="/review" class="row small"><span class="icon icon-sm">"calendar_view_week"</span>"Weekly review"</a>
                    </div>
                </div>
            </aside>
        </div>
    })
}

#[route(POST "/(app)/projects")]
pub async fn create_project(cx: &Cx, Form(form): Form<ProjectForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let name = form.name.trim();
    if name.is_empty() {
        return Ok(see_other(flash_url(
            "/projects?new=1",
            None,
            Some("Give the project a name."),
        )));
    }
    let area_id = valid_area(pool, user.id, form.area_id.as_deref()).await?;
    let created_id: Uuid = sqlx::query_scalar(
        "INSERT INTO projects (user_id, area_id, name, description, default_view, color)
         VALUES ($1,$2,$3,$4,'board',$5) RETURNING id",
    )
    .bind(user.id)
    .bind(area_id)
    .bind(name.chars().take(160).collect::<String>())
    .bind(
        form.description
            .unwrap_or_default()
            .chars()
            .take(1000)
            .collect::<String>(),
    )
    .bind(allowed_color(form.color.as_deref()))
    .fetch_one(pool)
    .await?;
    if let Err(error) = create_default_sections(pool, created_id).await {
        tracing::warn!("could not create default project sections: {error}");
    }
    log_activity(
        pool,
        user.id,
        "project.create",
        "Created a project",
        name,
        Some("project"),
        Some(created_id),
    )
    .await;
    let target = safe_return(form.redirect.as_deref(), &format!("/projects/{created_id}"));
    Ok(see_other(flash_url(&target, Some("Project created"), None)))
}

#[route(POST "/(app)/projects/{project_id}/update")]
pub async fn update_project(cx: &Cx, Form(form): Form<ProjectUpdateForm>) -> Result<SeeOther> {
    let status = match form.status.as_deref() {
        Some("paused") => "paused",
        Some("completed") => "completed",
        _ => "active",
    };
    let area_id = valid_area(pool(cx), current(cx).id, form.area_id.as_deref()).await?;
    let result = sqlx::query(
        "UPDATE projects SET name=$3, description=$4, area_id=$5, status=$6,
            color=$7, updated_at=now() WHERE id=$1 AND user_id=$2",
    )
    .bind(project_id(cx)?)
    .bind(current(cx).id)
    .bind(form.name.trim().chars().take(160).collect::<String>())
    .bind(
        form.description
            .unwrap_or_default()
            .chars()
            .take(1000)
            .collect::<String>(),
    )
    .bind(area_id)
    .bind(status)
    .bind(allowed_color(form.color.as_deref()))
    .execute(pool(cx))
    .await?;
    if result.rows_affected() == 0 {
        return Ok(see_other(flash_url(
            "/projects",
            None,
            Some("Project not found."),
        )));
    }
    Ok(see_other(flash_url(
        &format!("/projects/{}", project_id(cx)?),
        Some("Project saved"),
        None,
    )))
}

#[route(POST "/(app)/projects/{project_id}/status")]
pub async fn set_project_status(cx: &Cx, Form(form): Form<StatusForm>) -> Result<SeeOther> {
    let status = match form.status.as_str() {
        "paused" => "paused",
        "completed" => "completed",
        _ => "active",
    };
    sqlx::query("UPDATE projects SET status=$3, updated_at=now() WHERE id=$1 AND user_id=$2")
        .bind(project_id(cx)?)
        .bind(current(cx).id)
        .bind(status)
        .execute(pool(cx))
        .await?;
    Ok(see_other(flash_url(
        &safe_return(form.redirect.as_deref(), "/projects"),
        Some("Project status updated"),
        None,
    )))
}

#[route(POST "/(app)/projects/{project_id}/delete")]
pub async fn delete_project(cx: &Cx, Form(form): Form<DeleteForm>) -> Result<SeeOther> {
    sqlx::query("DELETE FROM projects WHERE id = $1 AND user_id = $2")
        .bind(project_id(cx)?)
        .bind(current(cx).id)
        .execute(pool(cx))
        .await?;
    Ok(see_other(flash_url(
        &safe_return(form.redirect.as_deref(), "/projects"),
        Some("Project deleted"),
        None,
    )))
}

#[route(POST "/(app)/projects/{project_id}/sections")]
pub async fn create_section(cx: &Cx, Form(form): Form<SectionForm>) -> Result<SeeOther> {
    let name = form.name.trim();
    if !name.is_empty() {
        sqlx::query(
            "INSERT INTO project_sections (project_id, name)
             SELECT id, $3 FROM projects WHERE id = $1 AND user_id = $2",
        )
        .bind(project_id(cx)?)
        .bind(current(cx).id)
        .bind(name.chars().take(100).collect::<String>())
        .execute(pool(cx))
        .await?;
    }
    Ok(see_other(flash_url(
        &format!("/projects/{}", project_id(cx)?),
        None,
        None,
    )))
}

#[route(POST "/(app)/projects/{project_id}/sections/{section_id}/update")]
pub async fn update_section(cx: &Cx, Form(form): Form<SectionUpdateForm>) -> Result<SeeOther> {
    let name = form.name.trim();
    if !name.is_empty() {
        sqlx::query(
            "UPDATE project_sections s SET name=$3 FROM projects p
             WHERE s.id=$2 AND s.project_id=p.id AND p.id=$1 AND p.user_id=$4",
        )
        .bind(project_id(cx)?)
        .bind(section_id(cx)?)
        .bind(name.chars().take(100).collect::<String>())
        .bind(current(cx).id)
        .execute(pool(cx))
        .await?;
    }
    Ok(see_other(flash_url(
        &format!("/projects/{}?view=board", project_id(cx)?),
        Some("Column renamed"),
        None,
    )))
}

#[route(POST "/(app)/projects/{project_id}/sections/{section_id}/done")]
pub async fn set_done_section(cx: &Cx, Form(form): Form<SectionDoneForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let project_id = project_id(cx)?;
    let section_id = section_id(cx)?;
    let owned: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.id FROM project_sections s JOIN projects p ON p.id=s.project_id
         WHERE s.id=$1 AND s.project_id=$2 AND p.user_id=$3",
    )
    .bind(section_id)
    .bind(project_id)
    .bind(user.id)
    .fetch_optional(pool)
    .await?;
    if owned.is_none() {
        return Ok(see_other(flash_url(
            &format!("/projects/{project_id}?view=board"),
            None,
            Some("Column not found."),
        )));
    }
    let done = form.done.as_deref() == Some("true");
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE project_sections SET is_done=FALSE WHERE project_id=$1")
        .bind(project_id)
        .execute(&mut *tx)
        .await?;
    if done {
        sqlx::query("UPDATE project_sections SET is_done=TRUE WHERE id=$1 AND project_id=$2")
            .bind(section_id)
            .bind(project_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "UPDATE tasks SET
                pre_completion_section_id = COALESCE(
                    pre_completion_section_id,
                    (SELECT id FROM project_sections
                     WHERE project_id=$1 AND NOT is_done
                     ORDER BY sort_order, lower(name) LIMIT 1)
                ),
                section_id = $3,
                updated_at = now()
             WHERE project_id=$1 AND user_id=$2 AND completed
               AND section_id IS DISTINCT FROM $3",
        )
        .bind(project_id)
        .bind(user.id)
        .bind(section_id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(see_other(flash_url(
        &format!("/projects/{project_id}?view=board"),
        Some(if done {
            "Done column updated"
        } else {
            "Done column removed"
        }),
        None,
    )))
}

#[route(POST "/(app)/projects/{project_id}/sections/{section_id}/delete")]
pub async fn delete_section(cx: &Cx) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let project_id = project_id(cx)?;
    let section_id = section_id(cx)?;
    let deleting_done: Option<bool> = sqlx::query_scalar(
        "SELECT s.is_done FROM project_sections s JOIN projects p ON p.id=s.project_id
         WHERE s.id=$1 AND s.project_id=$2 AND p.user_id=$3",
    )
    .bind(section_id)
    .bind(project_id)
    .bind(user.id)
    .fetch_optional(pool)
    .await?;
    let Some(deleting_done) = deleting_done else {
        return Ok(see_other(flash_url(
            &format!("/projects/{project_id}?view=board"),
            None,
            Some("Column not found."),
        )));
    };
    // Move cards to another non-done column where possible. Deleting the done
    // column transfers the done role to its replacement.
    let replacement: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.id FROM project_sections s
         JOIN projects p ON p.id=s.project_id
         WHERE s.project_id=$1 AND s.id<>$2 AND p.user_id=$3 AND NOT s.is_done
         ORDER BY s.sort_order, lower(s.name) LIMIT 1",
    )
    .bind(project_id)
    .bind(section_id)
    .bind(user.id)
    .fetch_optional(pool)
    .await?;
    let replacement: Option<Uuid> = if replacement.is_some() {
        replacement
    } else {
        sqlx::query_scalar(
            "SELECT s.id FROM project_sections s
             JOIN projects p ON p.id=s.project_id
             WHERE s.project_id=$1 AND s.id<>$2 AND p.user_id=$3
             ORDER BY s.sort_order, lower(s.name) LIMIT 1",
        )
        .bind(project_id)
        .bind(section_id)
        .bind(user.id)
        .fetch_optional(pool)
        .await?
    };
    let Some(replacement) = replacement else {
        return Ok(see_other(flash_url(
            &format!("/projects/{project_id}?view=board"),
            None,
            Some("A board needs at least one column."),
        )));
    };
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE tasks SET section_id=$3 WHERE section_id=$1 AND user_id=$2")
        .bind(section_id)
        .bind(user.id)
        .bind(replacement)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "DELETE FROM project_sections s USING projects p
         WHERE s.id = $2 AND s.project_id = p.id AND p.id = $1 AND p.user_id = $3",
    )
    .bind(project_id)
    .bind(section_id)
    .bind(user.id)
    .execute(&mut *tx)
    .await?;
    if deleting_done {
        sqlx::query("UPDATE project_sections SET is_done=TRUE WHERE id=$1 AND project_id=$2")
            .bind(replacement)
            .bind(project_id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(see_other(flash_url(
        &format!("/projects/{}?view=board", project_id),
        Some("Column removed"),
        None,
    )))
}

#[route(POST "/(app)/areas")]
pub async fn create_area(cx: &Cx, Form(form): Form<AreaForm>) -> Result<SeeOther> {
    let name = form.name.trim();
    if !name.is_empty() {
        sqlx::query("INSERT INTO areas (user_id, name, color) VALUES ($1,$2,$3)")
            .bind(current(cx).id)
            .bind(name.chars().take(80).collect::<String>())
            .bind(allowed_color(form.color.as_deref()))
            .execute(pool(cx))
            .await?;
    }
    Ok(see_other(flash_url(
        &safe_return(form.redirect.as_deref(), "/projects"),
        Some("Area added"),
        None,
    )))
}

#[route(POST "/(app)/areas/{area_id}/update")]
pub async fn update_area(cx: &Cx, Form(form): Form<AreaUpdateForm>) -> Result<SeeOther> {
    let name = form.name.trim();
    if !name.is_empty() {
        sqlx::query("UPDATE areas SET name=$3, color=$4 WHERE id=$1 AND user_id=$2")
            .bind(area_id(cx)?)
            .bind(current(cx).id)
            .bind(name.chars().take(80).collect::<String>())
            .bind(allowed_color(form.color.as_deref()))
            .execute(pool(cx))
            .await?;
    }
    Ok(see_other(flash_url(
        &safe_return(form.redirect.as_deref(), "/projects"),
        Some("Area saved"),
        None,
    )))
}

#[route(POST "/(app)/areas/{area_id}/delete")]
pub async fn delete_area(cx: &Cx) -> Result<SeeOther> {
    sqlx::query("DELETE FROM areas WHERE id = $1 AND user_id = $2")
        .bind(area_id(cx)?)
        .bind(current(cx).id)
        .execute(pool(cx))
        .await?;
    Ok(see_other("/projects"))
}

#[page("/(app)/projects/{project_id}")]
pub async fn project(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let project: Option<Project> =
        sqlx::query_as("SELECT * FROM projects WHERE id = $1 AND user_id = $2")
            .bind(project_id(cx)?)
            .bind(user.id)
            .fetch_optional(pool)
            .await?;
    let Some(record) = project else {
        return Err(topcoat::router::error::not_found().into());
    };
    let areas: Vec<Area> =
        sqlx::query_as("SELECT * FROM areas WHERE user_id = $1 ORDER BY sort_order, lower(name)")
            .bind(user.id)
            .fetch_all(pool)
            .await?;
    let sections: Vec<ProjectSection> = sqlx::query_as(
        "SELECT * FROM project_sections WHERE project_id = $1 ORDER BY sort_order, name",
    )
    .bind(record.id)
    .fetch_all(pool)
    .await?;
    let tasks: Vec<TaskDisplay> = sqlx::query_as(&format!(
        "{TASK_SELECT} WHERE t.user_id = $1 AND t.project_id = $2
         ORDER BY t.completed, t.board_status, t.sort_order, t.priority, t.created_at"
    ))
    .bind(user.id)
    .bind(record.id)
    .fetch_all(pool)
    .await?;
    let open_tasks: Vec<TaskDisplay> = tasks.iter().filter(|t| !t.completed).cloned().collect();
    let done_tasks: Vec<TaskDisplay> = tasks.iter().filter(|t| t.completed).cloned().collect();
    let board_columns: Vec<(ProjectSection, Vec<TaskDisplay>)> = sections
        .iter()
        .map(|section| {
            let column_tasks = tasks
                .iter()
                .filter(|task| {
                    task.section_id == Some(section.id) && (section.is_done || !task.completed)
                })
                .cloned()
                .collect::<Vec<_>>();
            (section.clone(), column_tasks)
        })
        .collect();
    let explicit_view = crate::views::common::query_value(cx, "view")
        .filter(|view| matches!(view.as_str(), "list" | "board"));
    let view_mode = explicit_view
        .clone()
        .or_else(|| record.last_view.clone())
        .unwrap_or_else(|| "board".to_owned());
    let board = view_mode == "board";
    if let Some(explicit) = &explicit_view
        && record.last_view.as_deref() != Some(explicit.as_str())
    {
        sqlx::query("UPDATE projects SET last_view=$3 WHERE id=$1 AND user_id=$2")
            .bind(record.id)
            .bind(user.id)
            .bind(explicit)
            .execute(pool)
            .await?;
    }
    let today = today_for(user);
    let redirect = format!("/projects/{}", record.id);
    let task_redirect = if board {
        format!("/projects/{}?view=board", record.id)
    } else {
        redirect.clone()
    };
    let (bar, percent) = progress(done_tasks.len() as i64, tasks.len() as i64);

    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div>
                        <div class="pf-eyebrow">
                            <a href="/projects">"Projects"</a><span>"/"</span>
                            if let Some(area) = areas.iter().find(|a| Some(a.id) == record.area_id) {
                                <span>(area.name.as_str())</span><span>"/"</span>
                            }
                            <span>(record.name.as_str())</span>
                        </div>
                        <h1 class="pf-page-title display">(record.name.as_str())</h1>
                        if !record.description.is_empty() {
                            <p class="pf-page-sub">(record.description.as_str())</p>
                        }
                    </div>
                    <div class="pf-actions">
                        <div class="pf-segmented">
                            <a href=(format!("/projects/{}?view=list", record.id)) class=(if !board { "active" } else { "" })>"List"</a>
                            <a href=(format!("/projects/{}?view=board", record.id)) class=(if board { "active" } else { "" })>"Board"</a>
                        </div>
                        <button class="pf-btn primary" type="button" data-open-task-composer="true" data-task-project=(record.id.to_string())>
                            <span class="icon icon-sm">"add"</span>"Add task"
                        </button>
                    </div>
                </div>

                <div class="pf-grid-4" style="margin-bottom:16px">
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(open_tasks.len())</span><span class="label">"Open"</span></div></div>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(done_tasks.len())</span><span class="label">"Done"</span></div></div>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(sections.len())</span><span class="label">"Columns"</span></div></div>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(format!("{percent}%"))</span><span class="label">"Complete"</span></div></div>
                </div>

                <div class="row between small muted" style="margin-bottom:10px">
                    <span class="pf-progress"><span class="bar">(bar.clone())</span><span>(format!("{} of {} tasks done", done_tasks.len(), tasks.len()))</span></span>
                    <span class="pf-badge">(record.status.as_str())</span>
                </div>

                <div class="pf-card flush" style="margin-bottom:16px">
                    <div class="pf-card-row">
                        <form method="post" action="/tasks" class="pf-create-row" style="max-width:none">
                            <input type="hidden" name="project_id" value=(record.id.to_string())>
                            <input type="hidden" name="redirect" value=(task_redirect.clone())>
                            <input name="title" placeholder="Add a task to this project…" aria-label="Task title" required="true" maxlength="500">
                            if !sections.is_empty() {
                                <select name="section_id" class="pf-select" aria-label="Column" style="width:auto;min-height:28px">
                                    for section in &sections {
                                        <option value=(section.id.to_string())>(section.name.as_str())</option>
                                    }
                                </select>
                            }
                            <select name="priority" class="pf-select" aria-label="Priority" style="width:auto;min-height:28px">
                                <option value="2">"P2"</option>
                                <option value="1">"P1"</option>
                                <option value="3">"P3"</option>
                                <option value="4">"P4"</option>
                            </select>
                            <input type="date" name="due_date" class="pf-input" aria-label="Due date" style="width:130px">
                            <button type="submit">"Add"</button>
                        </form>
                    </div>
                </div>

                if board {
                    if sections.is_empty() {
                        <div class="pf-empty page">
                            <span class="icon icon-lg muted">"view_kanban"</span>
                            <div class="pf-empty-title">"No board columns yet"</div>
                            <p class="pf-empty-copy">"Create the first column, then drag cards between columns. Columns are yours: rename, add or remove them at any time."</p>
                            <form method="post" action=(format!("/projects/{}/sections", record.id)) class="pf-inline-form">
                                <input class="pf-input" name="name" placeholder="Column name" aria-label="Column name" maxlength="100" required="true" style="width:180px">
                                <button class="pf-btn primary" type="submit">"Add column"</button>
                            </form>
                        </div>
                    } else {
                        <div class="pf-board-columns">
                            for (section, column_tasks) in &board_columns {
                                <div
                                    class="pf-board-column"
                                    data-board-column=(section.id.to_string())
                                    data-context="column"
                                    data-section-id=(section.id.to_string())
                                    data-section-name=(section.name.clone())
                                    data-section-done=(if section.is_done { "true" } else { "false" })
                                    data-project-id=(record.id.to_string())
                                >
                                    <div class="pf-board-column-head">
                                        <div class="stack" style="gap:2px;min-width:0">
                                            <span class="row" style="gap:5px;min-width:0">
                                                <span class="pf-board-column-name truncate">(section.name.as_str())</span>
                                                if section.is_done {
                                                    <span class="pf-badge success">"done"</span>
                                                }
                                            </span>
                                            <span class="pf-board-column-meta">(format!(
                                                "{} open · {} done",
                                                column_tasks.iter().filter(|task| !task.completed).count(),
                                                column_tasks.iter().filter(|task| task.completed).count()
                                            ))</span>
                                        </div>
                                        <button class="pf-btn ghost icon-only sm" type="button" data-context-trigger="true" title="Column actions" aria-label="Column actions">
                                            <span class="icon icon-sm">"more_horiz"</span>
                                        </button>
                                    </div>
                                    <div class="pf-board-column-list" data-board-drop=(section.id.to_string())>
                                        for task in column_tasks {
                                            <div
                                                class=(if task.completed { "pf-board-card completed" } else { "pf-board-card" })
                                                draggable=(if task.completed { "false" } else { "true" })
                                                data-board-card=(task.id.to_string())
                                                data-context="task"
                                                data-task-id=(task.id.to_string())
                                                data-task-title=(task.title.clone())
                                                data-task-completed=(if task.completed { "true" } else { "false" })
                                                data-task-focus=(if task.is_focus { "true" } else { "false" })
                                                data-task-project=(record.id.to_string())
                                                data-task-parent=(task.parent_task_id.map(|id| id.to_string()).unwrap_or_default())
                                                data-task-redirect=(task_redirect.clone())
                                            >
                                                <div class="pf-board-card-head">
                                                    <form method="post" action=(format!("/tasks/{}/toggle", task.id)) style="line-height:0">
                                                        <input type="hidden" name="redirect" value=(task_redirect.clone())>
                                                        <button class=(if task.completed { "pf-check done" } else { "pf-check" }) type="submit" aria-label=(if task.completed { "Reopen task" } else { "Complete task" }) title="Toggle complete">
                                                            <span class="icon icon-xs">"check"</span>
                                                        </button>
                                                    </form>
                                                    <button class="task-title task-open grow" type="button" data-edit-task=(task.id.to_string())>(task.title.as_str())</button>
                                                    <span class=(format!("pf-priority p{}", task.priority))>(format!("P{}", task.priority))</span>
                                                    <button class="pf-btn ghost icon-only sm pf-board-card-menu" type="button" data-context-trigger="true" title="Card actions" aria-label="Card actions">
                                                        <span class="icon icon-xs">"more_horiz"</span>
                                                    </button>
                                                </div>
                                                <div class="pf-task-meta">
                                                    if let Some(due) = task.due_date {
                                                        <span>(fmt_day(due))</span>
                                                    }
                                                    if task.is_focus && !task.completed {
                                                        <span class="pf-badge accent">"focus"</span>
                                                    }
                                                    if task.subtask_count > 0 {
                                                        <span class="pf-badge" title="Subtasks completed">(format!("{}/{}", task.subtask_done, task.subtask_count))</span>
                                                    }
                                                    if task.parent_task_id.is_some() {
                                                        <span class="pf-badge" title=(task.parent_title.clone().unwrap_or_else(|| "Parent task".to_owned()))>"subtask"</span>
                                                    }
                                                    if task.completed {
                                                        <span class="pf-badge success">"completed"</span>
                                                    }
                                                    for label in task.labels.iter().take(2) {
                                                        <span class="pf-tag">(label.as_str())</span>
                                                    }
                                                    if let Some(note_id) = task.note_id {
                                                        <a href=(format!("/notes/{note_id}"))>"note"</a>
                                                    }
                                                </div>
                                            </div>
                                        }
                                        if column_tasks.is_empty() {
                                            <div class="pf-board-column-empty">(if section.is_done { "Completed tasks land here." } else { "Drop a card here" })</div>
                                        }
                                    </div>
                                    if !section.is_done {
                                        <form method="post" action="/tasks" class="pf-board-add-card">
                                            <input type="hidden" name="project_id" value=(record.id.to_string())>
                                            <input type="hidden" name="section_id" value=(section.id.to_string())>
                                            <input type="hidden" name="redirect" value=(task_redirect.clone())>
                                            <input type="hidden" name="priority" value="2">
                                            <input class="pf-input" name="title" placeholder="Add a card…" aria-label="Add task" required="true" maxlength="500">
                                            <button class="pf-btn ghost icon-only sm" type="submit" aria-label="Add task"><span class="icon icon-sm">"add"</span></button>
                                        </form>
                                    }
                                </div>
                            }
                            <div class="pf-board-column pf-board-add-column">
                                <div class="pf-board-column-head"><span class="pf-card-label">"New column"</span></div>
                                <form method="post" action=(format!("/projects/{}/sections", record.id)) class="stack" style="gap:6px">
                                    <input class="pf-input" name="name" placeholder="Column name" aria-label="New column name" maxlength="100" required="true">
                                    <button class="pf-btn sm" type="submit"><span class="icon icon-sm">"add"</span>"Add column"</button>
                                </form>
                            </div>
                        </div>
                        <p class="hint" style="margin-top:10px">"Drag cards between columns, or click a card to edit it. Right-click a column to rename or remove it."</p>
                    }
                } else {
                    <section class="pf-section" style="margin-top:0">
                        <div class="pf-section-head">
                            <div class="pf-section-title">"Open tasks" <span class="muted">(open_tasks.len())</span></div>
                            <span class="tiny muted">(format!("today {}", fmt_day(today)))</span>
                        </div>
                        if open_tasks.is_empty() {
                            <div class="pf-card">
                                <div class="pf-empty" style="border:0">
                                    <div class="pf-empty-title">"No open tasks"</div>
                                    <p class="pf-empty-copy">"Add the next physical action above, or capture a few things and triage them into this project."</p>
                                </div>
                            </div>
                        } else {
                            for section in &sections {
                                let section_tasks: Vec<&TaskDisplay> = open_tasks.iter().filter(|task| task.section_id == Some(section.id)).collect();
                                <div class="pf-card flush" style="margin-bottom:10px" data-context="column" data-section-id=(section.id.to_string()) data-section-name=(section.name.clone()) data-project-id=(record.id.to_string())>
                                    <div class="pf-card-row row between" style="background:var(--pf-bg-chrome)">
                                        <span class="row" style="gap:6px"><span class="icon icon-sm muted">"view_kanban"</span><span class="pf-card-label">(section.name.as_str())</span><span class="tiny muted">(section_tasks.len())</span>
                                            if section.is_done { <span class="pf-badge success">"done"</span> }
                                        </span>
                                        <button class="pf-btn ghost icon-only sm" type="button" data-context-trigger="true" title="Column actions" aria-label="Column actions"><span class="icon icon-sm">"more_horiz"</span></button>
                                    </div>
                                    if section_tasks.is_empty() {
                                        <div class="pf-card-row"><span class="small muted">"No tasks in this column."</span></div>
                                    } else {
                                        for task in section_tasks {
                                            task_row(task: task.clone(), redirect: &redirect, show_project: false)
                                        }
                                    }
                                </div>
                            }
                        }
                    </section>

                    <section class="pf-section">
                        <div class="pf-section-head">
                            <div class="pf-section-title">"Columns"</div>
                            <form method="post" action=(format!("/projects/{}/sections", record.id)) class="pf-inline-form">
                                <input class="pf-input" name="name" placeholder="New column…" aria-label="Column name" maxlength="100" style="width:160px">
                                <button class="pf-btn sm" type="submit">"Add"</button>
                            </form>
                        </div>
                        <div class="pf-card">
                            if sections.is_empty() {
                                <p class="small muted" style="margin:0">"No columns yet. Add one to group the project's tasks."</p>
                            } else {
                                <div class="stack" style="gap:6px">
                                    for section in &sections {
                                        <div class="row between small" data-context="column" data-section-id=(section.id.to_string()) data-section-name=(section.name.clone()) data-project-id=(record.id.to_string())>
                                            <form method="post" action=(format!("/projects/{}/sections/{}/update", record.id, section.id)) class="row grow" style="gap:4px">
                                                <input class="pf-input" name="name" value=(section.name.as_str()) aria-label="Column name" maxlength="100" style="max-width:220px">
                                                <button class="pf-btn ghost sm" type="submit">"Rename"</button>
                                            </form>
                                            <form method="post" action=(format!("/projects/{}/sections/{}/delete", record.id, section.id)) data-confirm=(format!("Delete the column “{}”? Its cards move to another column.", section.name)) data-confirm-label="Delete column">
                                                <button class="pf-btn ghost icon-only sm" type="submit" aria-label="Delete column"><span class="icon icon-xs">"close"</span></button>
                                            </form>
                                        </div>
                                    }
                                </div>
                            }
                        </div>
                    </section>

                    if !done_tasks.is_empty() {
                        <details class="pf-section">
                            <summary class="pf-section-title" style="cursor:pointer">(format!("Done · {}", done_tasks.len()))</summary>
                            <div class="pf-card flush" style="margin-top:8px">
                                for task in &done_tasks {
                                    task_row(task: task.clone(), redirect: &redirect, show_project: false)
                                }
                            </div>
                        </details>
                    }
                }

                <section class="pf-section" id="project-settings">
                    <div class="pf-section-head"><div class="pf-section-title">"Project settings"</div></div>
                    <div class="pf-card">
                        <form method="post" action=(format!("/projects/{}/update", record.id)) class="pf-form">
                            <div class="pf-field-row">
                                <label for="edit-name">"Name"</label>
                                <div class="value"><input id="edit-name" class="pf-input" name="name" value=(record.name.as_str()) required="true" maxlength="160"></div>
                            </div>
                            <div class="pf-field-row">
                                <label for="edit-desc">"Description"</label>
                                <div class="value"><input id="edit-desc" class="pf-input" name="description" value=(record.description.as_str()) maxlength="1000"></div>
                            </div>
                            <div class="pf-field-row">
                                <label for="edit-area">"Area"</label>
                                <div class="value">
                                    <select id="edit-area" class="pf-select" name="area_id">
                                        <option value="">"No area"</option>
                                        for area in &areas {
                                            <option value=(area.id.to_string()) if record.area_id == Some(area.id) { selected="true" }>(area.name.as_str())</option>
                                        }
                                    </select>
                                </div>
                            </div>
                            <div class="pf-field-row">
                                <label for="edit-status">"Status"</label>
                                <div class="value">
                                    <select id="edit-status" class="pf-select" name="status">
                                        <option value="active" if record.status == "active" { selected="true" }>"Active"</option>
                                        <option value="paused" if record.status == "paused" { selected="true" }>"Paused"</option>
                                        <option value="completed" if record.status == "completed" { selected="true" }>"Completed"</option>
                                    </select>
                                    <input class="pf-input" name="color" value=(record.color.as_str()) aria-label="Color" style="max-width:110px">
                                </div>
                            </div>
                            <div class="row between">
                                <span class="hint">"The last view you used is remembered. Deleting keeps its tasks without the project link."</span>
                                <button class="pf-btn primary" type="submit">"Save project"</button>
                            </div>
                        </form>
                        <div class="pf-divider"></div>
                        <form method="post" action=(format!("/projects/{}/delete", record.id)) data-confirm="Delete this project? Its tasks stay in the workspace without a project." data-confirm-label="Delete project">
                            <button class="pf-btn danger sm" type="submit">"Delete project"</button>
                        </form>
                    </div>
                </section>
            </div>

            <aside class="pf-context" aria-label="Project context">
                <div class="pf-context-head"><span>"PROJECT"</span><span class="tiny muted">(record.status.as_str())</span></div>
                <div class="pf-context-section">
                    <h3>"Progress"</h3>
                    <div class="pf-card compact">
                        <div class="pf-stat-row">
                            <div class="pf-meta-stat"><span class="value">(open_tasks.len())</span><span class="label">"Open"</span></div>
                            <div class="pf-meta-stat"><span class="value">(done_tasks.len())</span><span class="label">"Done"</span></div>
                            <div class="pf-meta-stat"><span class="value">(format!("{percent}%"))</span><span class="label">"Complete"</span></div>
                        </div>
                        <div class="pf-divider"></div>
                        <div class="pf-progress"><span class="bar">(bar.clone())</span></div>
                    </div>
                </div>
                <div class="pf-context-section">
                    <h3>"Columns"</h3>
                    <div class="pf-card compact stack" style="gap:4px">
                        for section in &sections {
                            <div class="row between small" data-context="column" data-section-id=(section.id.to_string()) data-section-name=(section.name.clone()) data-section-done=(if section.is_done { "true" } else { "false" }) data-project-id=(record.id.to_string())>
                                <span class="row" style="gap:6px"><span class="pf-dot dot-cyan"></span>(section.name.as_str())
                                    if section.is_done { <span class="pf-badge success">"done"</span> }
                                </span>
                                <span class="muted">(format!(
                                    "{} / {}",
                                    tasks.iter().filter(|t| t.section_id == Some(section.id) && !t.completed).count(),
                                    tasks.iter().filter(|t| t.section_id == Some(section.id) && t.completed).count()
                                ))</span>
                            </div>
                        }
                        if sections.is_empty() {
                            <span class="small muted">"No columns yet."</span>
                        }
                    </div>
                </div>
                <div class="pf-context-section">
                    <h3>"Jump"</h3>
                    <div class="pf-card compact stack" style="gap:6px">
                        <a href="/notes/new" class="row small"><span class="icon icon-sm">"description"</span>"New linked note"</a>
                        <a href="/inbox" class="row small"><span class="icon icon-sm">"inbox"</span>"Triage inbox"</a>
                        <a href="/projects" class="row small"><span class="icon icon-sm">"folder_open"</span>"All projects"</a>
                    </div>
                </div>
            </aside>
        </div>
    })
}
