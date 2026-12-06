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

#[derive(Debug, Deserialize)]
pub struct ProjectForm {
    pub name: String,
    pub description: Option<String>,
    pub area_id: Option<String>,
    pub default_view: Option<String>,
    pub color: Option<String>,
    pub redirect: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ProjectUpdateForm {
    pub name: String,
    pub description: Option<String>,
    pub area_id: Option<String>,
    pub status: Option<String>,
    pub default_view: Option<String>,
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
pub struct DeleteForm {
    pub redirect: Option<String>,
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

const PROJECT_CARD_SELECT: &str = "SELECT p.id, p.name, p.description, p.status, p.default_view, p.color,
        p.area_id, a.name AS area_name,
        (SELECT count(*) FROM tasks t WHERE t.project_id = p.id AND t.user_id = p.user_id AND NOT t.completed) AS open_tasks,
        (SELECT count(*) FROM tasks t WHERE t.project_id = p.id AND t.user_id = p.user_id AND t.completed) AS done_tasks
     FROM projects p LEFT JOIN areas a ON a.id = p.area_id";

fn parse_uuid(value: Option<&str>) -> Option<Uuid> {
    value
        .filter(|value| !value.trim().is_empty())
        .and_then(|value| Uuid::parse_str(value.trim()).ok())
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
                        <div class="pf-eyebrow">"Track / Projects"</div>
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
                                <label for="project-view">"Default view"</label>
                                <div class="value">
                                    <select id="project-view" class="pf-select" name="default_view">
                                        <option value="list">"List"</option>
                                        <option value="board">"Board"</option>
                                    </select>
                                    <select class="pf-select" name="color" aria-label="Color" style="max-width:110px">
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
                                <span class="hint">"Projects start empty. Add tasks from the project page or triage the inbox."</span>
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
                                <a href=(format!("/projects/{}", card.id)) class="pf-card interactive stack" style="gap:8px">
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
                                <div class="pf-list-row">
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
                                        <div class="pf-list-row">
                                            <span class=(format!("pf-dot {}", area.color))></span>
                                            <span class="grow">(area.name.as_str())</span>
                                            <span class="tiny muted">(format!("{} projects", cards.iter().filter(|c| c.area_id == Some(area.id)).count()))</span>
                                            <form method="post" action=(format!("/areas/{}/delete", area.id))>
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
    let view = if form.default_view.as_deref() == Some("board") {
        "board"
    } else {
        "list"
    };
    let created_id: Uuid = sqlx::query_scalar(
        "INSERT INTO projects (user_id, area_id, name, description, default_view, color)
         VALUES ($1,$2,$3,$4,$5,$6) RETURNING id",
    )
    .bind(user.id)
    .bind(parse_uuid(form.area_id.as_deref()))
    .bind(name.chars().take(160).collect::<String>())
    .bind(
        form.description
            .unwrap_or_default()
            .chars()
            .take(1000)
            .collect::<String>(),
    )
    .bind(view)
    .bind(allowed_color(form.color.as_deref()))
    .fetch_one(pool)
    .await?;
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
    let view = if form.default_view.as_deref() == Some("board") {
        "board"
    } else {
        "list"
    };
    let result = sqlx::query(
        "UPDATE projects SET name=$3, description=$4, area_id=$5, status=$6, default_view=$7,
            color=$8, updated_at=now() WHERE id=$1 AND user_id=$2",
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
    .bind(parse_uuid(form.area_id.as_deref()))
    .bind(status)
    .bind(view)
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

#[route(POST "/(app)/projects/{project_id}/sections/{section_id}/delete")]
pub async fn delete_section(cx: &Cx) -> Result<SeeOther> {
    sqlx::query(
        "DELETE FROM project_sections s USING projects p
         WHERE s.id = $2 AND s.project_id = p.id AND p.id = $1 AND p.user_id = $3",
    )
    .bind(project_id(cx)?)
    .bind(section_id(cx)?)
    .bind(current(cx).id)
    .execute(pool(cx))
    .await?;
    Ok(see_other(format!("/projects/{}", project_id(cx)?)))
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

#[route(POST "/(app)/areas/{area_id}/delete")]
pub async fn delete_area(cx: &Cx) -> Result<SeeOther> {
    sqlx::query("DELETE FROM areas WHERE id = $1 AND user_id = $2")
        .bind(area_id(cx)?)
        .bind(current(cx).id)
        .execute(pool(cx))
        .await?;
    Ok(see_other("/projects"))
}

path_param!(area_id: Uuid else not_found);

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
    let view_mode = crate::views::common::query_value(cx, "view")
        .unwrap_or_else(|| record.default_view.clone());
    let board = view_mode == "board";
    let today = today_for(user);
    let redirect = format!("/projects/{}", record.id);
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
                            <a href=(format!("/projects/{}", record.id)) class=(if !board { "active" } else { "" })>"List"</a>
                            <a href=(format!("/projects/{}?view=board", record.id)) class=(if board { "active" } else { "" })>"Board"</a>
                        </div>
                        <button class="pf-btn primary" type="button" data-open-quick-add="true">
                            <span class="icon icon-sm">"add"</span>"Quick add"
                        </button>
                    </div>
                </div>

                <div class="pf-grid-4" style="margin-bottom:16px">
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(open_tasks.len())</span><span class="label">"Open"</span></div></div>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(done_tasks.len())</span><span class="label">"Done"</span></div></div>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(sections.len())</span><span class="label">"Sections"</span></div></div>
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
                            <input type="hidden" name="redirect" value=(format!("/projects/{}", record.id))>
                            <input name="title" placeholder="Add a task to this project…" aria-label="Task title" required="true" maxlength="500">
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
                    <div class="pf-grid-4" style="align-items:start">
                        for (status, label) in [("ideas", "Ideas"), ("drafting", "Drafting"), ("ready", "Ready"), ("published", "Published")] {
                            <div class="pf-card flush" style="min-height:140px">
                                <div class="pf-card-row row between">
                                    <span class="pf-card-label">(label)</span>
                                    <span class="tiny muted">(open_tasks.iter().filter(|t| t.board_status == status).count())</span>
                                </div>
                                <div class="stack" style="gap:0">
                                    for task in open_tasks.iter().filter(|t| t.board_status == status) {
                                        <div class="pf-card-row stack" style="gap:6px">
                                            <div class="row between" style="align-items:flex-start">
                                                <span class="task-title">(task.title.as_str())</span>
                                                <span class=(format!("pf-priority p{}", task.priority))>(format!("P{}", task.priority))</span>
                                            </div>
                                            <div class="pf-task-meta">
                                                if let Some(due) = task.due_date {
                                                    <span>(fmt_day(due))</span>
                                                }
                                                if let Some(note_id) = task.note_id {
                                                    <a href=(format!("/notes/{note_id}"))>"note"</a>
                                                }
                                            </div>
                                            <div class="row" style="gap:2px">
                                                for (move_status, _) in [("ideas", ""), ("drafting", ""), ("ready", ""), ("published", "")] {
                                                    if move_status != status {
                                                        <form method="post" action=(format!("/tasks/{}/move", task.id))>
                                                            <input type="hidden" name="board_status" value=(move_status)>
                                                            <input type="hidden" name="redirect" value=(format!("/projects/{}?view=board", record.id))>
                                                            <button class="pf-btn ghost sm" type="submit" title=(format!("Move to {}", move_status)) aria-label=(format!("Move to {}", move_status))>
                                                                <span class="icon icon-xs">(if move_status == "published" { "last_page" } else { "arrow_forward" })</span>
                                                            </button>
                                                        </form>
                                                    }
                                                }
                                            </div>
                                        </div>
                                    }
                                </div>
                                <form method="post" action="/tasks" class="pf-card-row row" style="gap:4px">
                                    <input type="hidden" name="project_id" value=(record.id.to_string())>
                                    <input type="hidden" name="redirect" value=(format!("/projects/{}?view=board", record.id))>
                                    <input type="hidden" name="priority" value="2">
                                    <input class="pf-input" name="title" placeholder="Add…" aria-label="Add task" required="true" style="min-height:24px;font-size:10px">
                                    <button class="pf-btn sm" type="submit" aria-label="Add task">"+"</button>
                                </form>
                            </div>
                        }
                    </div>
                    if done_tasks.is_empty() {
                        <p class="hint" style="margin-top:10px">"Move cards between columns with the arrow buttons. Completed tasks stay in the list view."</p>
                    }
                } else {
                    <section class="pf-section" style="margin-top:0">
                        <div class="pf-section-head">
                            <div class="pf-section-title">"Open tasks" <span class="muted">(open_tasks.len())</span></div>
                            <span class="tiny muted">(format!("today {}", fmt_day(today)))</span>
                        </div>
                        <div class="pf-card flush">
                            if open_tasks.is_empty() {
                                <div class="pf-empty" style="border:0">
                                    <div class="pf-empty-title">"No open tasks"</div>
                                    <p class="pf-empty-copy">"Add the next physical action above, or capture a few things and triage them into this project."</p>
                                </div>
                            } else {
                                for task in &open_tasks {
                                    task_row(task: task.clone(), redirect: &redirect, show_project: false)
                                }
                            }
                        </div>
                    </section>

                    if true {
                        <section class="pf-section">
                            <div class="pf-section-head">
                                <div class="pf-section-title">"Sections"</div>
                                <form method="post" action=(format!("/projects/{}/sections", record.id)) class="pf-inline-form">
                                    <input class="pf-input" name="name" placeholder="New section…" aria-label="Section name" maxlength="100" style="width:160px">
                                    <button class="pf-btn sm" type="submit">"Add"</button>
                                </form>
                            </div>
                            <div class="pf-card">
                                if sections.is_empty() {
                                    <p class="small muted" style="margin:0">"Sections are optional. Use them when a project has phases or areas of its own."</p>
                                } else {
                                    <div class="stack" style="gap:4px">
                                        for section in &sections {
                                            <div class="row between small">
                                                <span class="row" style="gap:6px"><span class="icon icon-sm muted">"segment"</span>(section.name.as_str())</span>
                                                <form method="post" action=(format!("/projects/{}/sections/{}/delete", record.id, section.id))>
                                                    <button class="pf-btn ghost icon-only sm" type="submit" aria-label="Delete section"><span class="icon icon-xs">"close"</span></button>
                                                </form>
                                            </div>
                                        }
                                    </div>
                                }
                            </div>
                        </section>
                    }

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

                <section class="pf-section">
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
                                    <select class="pf-select" name="default_view" aria-label="Default view">
                                        <option value="list" if record.default_view == "list" { selected="true" }>"List"</option>
                                        <option value="board" if record.default_view == "board" { selected="true" }>"Board"</option>
                                    </select>
                                    <input class="pf-input" name="color" value=(record.color.as_str()) aria-label="Color" style="max-width:110px">
                                </div>
                            </div>
                            <div class="row between">
                                <span class="hint">"Deleting the project keeps its tasks but removes their project link."</span>
                                <button class="pf-btn primary" type="submit">"Save project"</button>
                            </div>
                        </form>
                        <div class="pf-divider"></div>
                        <form method="post" action=(format!("/projects/{}/delete", record.id))>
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
                    <h3>"Board"</h3>
                    <div class="pf-card compact stack" style="gap:4px">
                        for (status, label) in [("ideas", "Ideas"), ("drafting", "Drafting"), ("ready", "Ready"), ("published", "Published")] {
                            <div class="row between small">
                                <span class="row" style="gap:6px"><span class="pf-dot dot-cyan"></span>(label)</span>
                                <span class="muted">(tasks.iter().filter(|t| !t.completed && t.board_status == status).count())</span>
                            </div>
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
