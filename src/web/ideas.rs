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
    models::Idea,
    services::notes::create_note,
    state::pool,
    views::common::{flash_url, relative_time, truncate_chars},
};

path_param!(idea_id: Uuid else not_found);

#[derive(Debug, Deserialize)]
pub struct IdeaForm {
    pub title: String,
    pub body: Option<String>,
    pub section: Option<String>,
    pub redirect: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct IdeaUpdateForm {
    pub title: String,
    pub body: Option<String>,
    pub section: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PromoteForm {
    pub to: String,
}

#[derive(Debug, Deserialize)]
pub struct EmptyForm {}

const SECTIONS: [(&str, &str, &str); 4] = [
    ("products", "Products", "inventory_2"),
    ("content", "Content", "movie"),
    ("experiments", "Experiments", "science"),
    ("someday", "Someday", "cloud"),
];

fn section(value: Option<&str>) -> &'static str {
    match value {
        Some("content") => "content",
        Some("experiments") => "experiments",
        Some("someday") => "someday",
        _ => "products",
    }
}

fn section_label(value: &str) -> &'static str {
    SECTIONS
        .iter()
        .find(|(key, _, _)| *key == value)
        .map(|(_, label, _)| *label)
        .unwrap_or("Ideas")
}

#[page("/(app)/ideas")]
pub async fn ideas(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let ideas: Vec<Idea> = sqlx::query_as(
        "SELECT * FROM ideas WHERE user_id = $1 AND status = 'active'
         ORDER BY captured_at DESC LIMIT 300",
    )
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    let promoted_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ideas WHERE user_id = $1 AND status = 'promoted'")
            .bind(user.id)
            .fetch_one(pool)
            .await?;
    let now = chrono::Utc::now();
    let active = ideas.len();
    let section_filter = crate::views::common::query_value(cx, "section");
    let visible: Vec<Idea> = ideas
        .iter()
        .filter(|idea| {
            section_filter
                .as_deref()
                .map(|value| idea.section == value)
                .unwrap_or(true)
        })
        .cloned()
        .collect();

    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div>
                        <div class="pf-eyebrow">"Life / Mind"</div>
                        <h1 class="pf-page-title display">"Ideas"</h1>
                        <p class="pf-page-sub">"A shelf, not a backlog. Capture freely, then promote only what earns a next step."</p>
                    </div>
                    <div class="pf-actions">
                        <span class="pf-badge">(format!("{active} active"))</span>
                        <button class="pf-btn primary" type="button" data-open-quick-add="true"><span class="icon icon-sm">"add"</span>"Quick add"</button>
                    </div>
                </div>

                <form method="post" action="/ideas" class="pf-card" style="margin-bottom:18px">
                    <div class="pf-card-head"><span class="pf-card-title">"Capture an idea"</span><span class="tiny muted">"title + one line is enough"</span></div>
                    <div class="row wrap" style="gap:6px;align-items:flex-start">
                        <input class="pf-input" name="title" placeholder="The idea in one line…" required="true" maxlength="300" aria-label="Idea title" style="flex:1;min-width:220px">
                        <select class="pf-select" name="section" aria-label="Section" style="width:auto">
                            for (key, label, _) in SECTIONS {
                                <option value=(key)>(label)</option>
                            }
                        </select>
                        <button class="pf-btn primary" type="submit">"Capture"</button>
                    </div>
                    <textarea class="pf-textarea" name="body" rows="2" maxlength="20000" placeholder="Optional context, links, a sketch of why…" style="margin-top:8px"></textarea>
                </form>

                <div class="row wrap between" style="margin-bottom:12px">
                    <div class="pf-segmented">
                        <a class=(if section_filter.is_none() { "active" } else { "" }) href="/ideas">"All"</a>
                        for (key, label, _) in SECTIONS {
                            <a class=(if section_filter.as_deref() == Some(key) { "active" } else { "" }) href=(format!("/ideas?section={key}"))>(label)</a>
                        }
                    </div>
                    <span class="tiny muted">(format!("{} promoted all time", promoted_count))</span>
                </div>

                if ideas.is_empty() {
                    <div class="pf-empty page">
                        <span class="icon icon-lg muted">"lightbulb"</span>
                        <div class="pf-empty-title">"No ideas captured yet"</div>
                        <p class="pf-empty-copy">"Write the half-formed thought before it disappears. When one keeps pulling at you, promote it into a task, project or note."</p>
                        <button class="pf-btn" type="button" data-open-quick-add="true">"Capture an idea"</button>
                    </div>
                } else if visible.is_empty() {
                    <div class="pf-empty inline"><span>"No ideas in this section yet."</span><a class="pf-btn sm" href="/ideas">"All ideas"</a></div>
                } else {
                    <div class="pf-grid-2" style="align-items:start">
                        for idea in &visible {
                            <article class="pf-card" style="gap:8px">
                                <div class="row between" style="align-items:flex-start">
                                    <div class="stack" style="gap:3px;min-width:0">
                                        <strong>(idea.title.as_str())</strong>
                                        <span class="tiny muted">(format!("{} · {}", section_label(&idea.section), relative_time(idea.captured_at, now)))</span>
                                    </div>
                                    <span class="pf-badge">(section_label(&idea.section))</span>
                                </div>
                                if !idea.body.is_empty() {
                                    <p class="small muted" style="margin:0;white-space:pre-line">(truncate_chars(&idea.body, 420))</p>
                                }
                                <details>
                                    <summary class="tiny muted" style="cursor:pointer">"Edit"</summary>
                                    <form method="post" action=(format!("/ideas/{}/update", idea.id)) class="stack" style="gap:6px;margin-top:6px">
                                        <input class="pf-input" name="title" value=(idea.title.as_str()) required="true" maxlength="300" aria-label="Idea title">
                                        <textarea class="pf-textarea" name="body" rows="3" maxlength="20000" aria-label="Idea body">(idea.body.as_str())</textarea>
                                        <div class="row">
                                            <select class="pf-select" name="section" aria-label="Section">
                                                for (key, label, _) in SECTIONS {
                                                    <option value=(key) if idea.section == key { selected="true" }>(label)</option>
                                                }
                                            </select>
                                            <button class="pf-btn sm" type="submit">"Save"</button>
                                        </div>
                                    </form>
                                </details>
                                <div class="pf-divider"></div>
                                <div class="row wrap" style="gap:4px">
                                    <form method="post" action=(format!("/ideas/{}/promote", idea.id))>
                                        <input type="hidden" name="to" value="task">
                                        <button class="pf-btn sm" type="submit" title="Create a task from this idea">"→ Task"</button>
                                    </form>
                                    <form method="post" action=(format!("/ideas/{}/promote", idea.id))>
                                        <input type="hidden" name="to" value="project">
                                        <button class="pf-btn ghost sm" type="submit" title="Create a project">"→ Project"</button>
                                    </form>
                                    <form method="post" action=(format!("/ideas/{}/promote", idea.id))>
                                        <input type="hidden" name="to" value="note">
                                        <button class="pf-btn ghost sm" type="submit" title="Create a note">"→ Note"</button>
                                    </form>
                                    <form method="post" action=(format!("/ideas/{}/archive", idea.id)) style="margin-left:auto">
                                        <button class="pf-btn ghost sm" type="submit">"Archive"</button>
                                    </form>
                                    <form method="post" action=(format!("/ideas/{}/delete", idea.id))>
                                        <button class="pf-btn ghost icon-only sm" type="submit" aria-label="Delete idea"><span class="icon icon-xs danger">"delete"</span></button>
                                    </form>
                                </div>
                            </article>
                        }
                    </div>
                }
            </div>

            <aside class="pf-context" aria-label="Ideas context">
                <div class="pf-context-head"><span>"IDEAS"</span><span class="tiny muted">(format!("{} shown", visible.len()))</span></div>
                <div class="pf-context-section">
                    <h3>"Sections"</h3>
                    <div class="pf-card compact stack" style="gap:3px">
                        for (key, label, icon) in SECTIONS {
                            <a href=(format!("/ideas?section={key}")) class="row between small">
                                <span class="row" style="gap:6px"><span class="icon icon-sm muted">(icon)</span>(label)</span>
                                <span class="muted">(ideas.iter().filter(|idea| idea.section == key).count())</span>
                            </a>
                        }
                    </div>
                </div>
                <div class="pf-context-section">
                    <h3>"Promote or park"</h3>
                    <div class="pf-card compact small muted">"Promoting keeps the idea text and links it to what it became. Archiving keeps it out of the way without losing it."</div>
                </div>
            </aside>
        </div>
    })
}

#[route(POST "/(app)/ideas")]
pub async fn capture(cx: &Cx, Form(form): Form<IdeaForm>) -> Result<SeeOther> {
    let title = form.title.trim();
    if title.is_empty() {
        return Ok(see_other(flash_url(
            "/ideas",
            None,
            Some("The idea needs a title."),
        )));
    }
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO ideas (user_id, title, body, section) VALUES ($1,$2,$3,$4) RETURNING id",
    )
    .bind(current(cx).id)
    .bind(title.chars().take(300).collect::<String>())
    .bind(
        form.body
            .unwrap_or_default()
            .chars()
            .take(20000)
            .collect::<String>(),
    )
    .bind(section(form.section.as_deref()))
    .fetch_one(pool(cx))
    .await?;
    log_activity(
        pool(cx),
        current(cx).id,
        "idea.capture",
        "Captured an idea",
        title,
        Some("idea"),
        Some(id),
    )
    .await;
    let target = crate::web::quick_add::safe_return(form.redirect.as_deref(), "/ideas");
    Ok(see_other(flash_url(&target, Some("Idea captured"), None)))
}

#[route(POST "/(app)/ideas/{idea_id}/update")]
pub async fn update(cx: &Cx, Form(form): Form<IdeaUpdateForm>) -> Result<SeeOther> {
    sqlx::query(
        "UPDATE ideas SET title=$3, body=$4, section=$5, updated_at=now() WHERE id=$1 AND user_id=$2",
    )
    .bind(idea_id(cx)?)
    .bind(current(cx).id)
    .bind(form.title.trim().chars().take(300).collect::<String>())
    .bind(form.body.unwrap_or_default().chars().take(20000).collect::<String>())
    .bind(section(form.section.as_deref()))
    .execute(pool(cx))
    .await?;
    Ok(see_other("/ideas"))
}

#[route(POST "/(app)/ideas/{idea_id}/promote")]
pub async fn promote(cx: &Cx, Form(form): Form<PromoteForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let idea: Option<Idea> =
        sqlx::query_as("SELECT * FROM ideas WHERE id=$1 AND user_id=$2 AND status='active'")
            .bind(idea_id(cx)?)
            .bind(user.id)
            .fetch_optional(pool)
            .await?;
    let Some(record) = idea else {
        return Ok(see_other(flash_url(
            "/ideas",
            None,
            Some("That idea is already promoted."),
        )));
    };
    match form.to.as_str() {
        "task" => {
            let task: Uuid = sqlx::query_scalar(
                "INSERT INTO tasks (user_id, title, notes, source) VALUES ($1,$2,$3,'idea') RETURNING id",
            )
            .bind(user.id)
            .bind(record.title.chars().take(500).collect::<String>())
            .bind(record.body.as_str())
            .fetch_one(pool)
            .await?;
            sqlx::query("UPDATE ideas SET status='promoted', promoted_task_id=$3, updated_at=now() WHERE id=$1 AND user_id=$2")
                .bind(record.id)
                .bind(user.id)
                .bind(task)
                .execute(pool)
                .await?;
            log_activity(
                pool,
                user.id,
                "idea.promote",
                "Promoted an idea to a task",
                &record.title,
                Some("task"),
                Some(task),
            )
            .await;
            Ok(see_other(flash_url(
                "/",
                Some("Idea promoted to a task"),
                None,
            )))
        }
        "project" => {
            let project: Uuid = sqlx::query_scalar(
                "INSERT INTO projects (user_id, name, description) VALUES ($1,$2,$3) RETURNING id",
            )
            .bind(user.id)
            .bind(record.title.chars().take(160).collect::<String>())
            .bind(record.body.chars().take(1000).collect::<String>())
            .fetch_one(pool)
            .await?;
            sqlx::query("UPDATE ideas SET status='promoted', promoted_project_id=$3, updated_at=now() WHERE id=$1 AND user_id=$2")
                .bind(record.id)
                .bind(user.id)
                .bind(project)
                .execute(pool)
                .await?;
            log_activity(
                pool,
                user.id,
                "idea.promote",
                "Promoted an idea to a project",
                &record.title,
                Some("project"),
                Some(project),
            )
            .await;
            Ok(see_other(format!("/projects/{project}")))
        }
        _ => {
            let title = record.title.chars().take(180).collect::<String>();
            match create_note(pool, user.id, &title, "note", None, &record.body, None).await {
                Ok(note) => {
                    sqlx::query("UPDATE ideas SET status='promoted', promoted_note_id=$3, updated_at=now() WHERE id=$1 AND user_id=$2")
                        .bind(record.id)
                        .bind(user.id)
                        .bind(note.id)
                        .execute(pool)
                        .await?;
                    log_activity(
                        pool,
                        user.id,
                        "idea.promote",
                        "Promoted an idea to a note",
                        &record.title,
                        Some("note"),
                        Some(note.id),
                    )
                    .await;
                    Ok(see_other(format!("/notes/{}", note.id)))
                }
                Err(_) => Ok(see_other(flash_url(
                    &format!("/ideas"),
                    None,
                    Some(
                        "A note with that title already exists. Edit the idea title and try again.",
                    ),
                ))),
            }
        }
    }
}

#[route(POST "/(app)/ideas/{idea_id}/archive")]
pub async fn archive(cx: &Cx) -> Result<SeeOther> {
    sqlx::query("UPDATE ideas SET status='archived', updated_at=now() WHERE id=$1 AND user_id=$2")
        .bind(idea_id(cx)?)
        .bind(current(cx).id)
        .execute(pool(cx))
        .await?;
    Ok(see_other(flash_url("/ideas", Some("Idea archived"), None)))
}

#[route(POST "/(app)/ideas/{idea_id}/delete")]
pub async fn delete(cx: &Cx, Form(_form): Form<EmptyForm>) -> Result<SeeOther> {
    sqlx::query("DELETE FROM ideas WHERE id=$1 AND user_id=$2")
        .bind(idea_id(cx)?)
        .bind(current(cx).id)
        .execute(pool(cx))
        .await?;
    Ok(see_other(flash_url("/ideas", Some("Idea deleted"), None)))
}
