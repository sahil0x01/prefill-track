use std::collections::HashMap;

use chrono::{NaiveDate, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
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
    models::{Folder, LinkPreview, Note},
    services::{
        markdown::word_count,
        notes::{comma_list, create_note, properties_from_fields, rename_note, save_markdown},
    },
    state::pool,
    views::common::{
        flash_url, fmt_day, fmt_day_year, initials, query_value, relative_time, today_for,
        truncate_chars, trusted,
    },
};

path_param!(note_id: Uuid else not_found);
path_param!(folder_id: Uuid else not_found);
path_param!(template_id: Uuid else not_found);
path_param!(day: String else not_found);

#[derive(Debug, Deserialize)]
pub struct CreateNoteForm {
    pub title: String,
    pub kind: Option<String>,
    pub folder_id: Option<String>,
    pub redirect: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct NoteMetaForm {
    pub tags: Option<String>,
    pub aliases: Option<String>,
    pub status: Option<String>,
    pub folder_id: Option<String>,
    pub source_url: Option<String>,
    pub is_pinned: Option<String>,
    pub properties: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SavePayload {
    pub markdown: String,
    pub title: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct TitlePayload {
    pub title: String,
}

#[derive(Debug, Deserialize)]
pub struct FolderForm {
    pub name: String,
    pub parent_id: Option<String>,
    pub redirect: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct FolderUpdateForm {
    pub name: String,
    pub parent_id: Option<String>,
    pub redirect: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct EmptyForm {}

#[derive(Debug, Deserialize)]
pub struct UseTemplateForm {
    pub title: String,
    pub folder_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct FolderRow {
    pub id: Uuid,
    pub name: String,
    pub depth: i32,
    pub parent_id: Option<Uuid>,
}

fn folder_rows(folders: &[Folder]) -> Vec<FolderRow> {
    fn walk(folders: &[Folder], parent: Option<Uuid>, depth: i32, rows: &mut Vec<FolderRow>) {
        let mut children: Vec<&Folder> = folders
            .iter()
            .filter(|folder| folder.parent_id == parent)
            .collect();
        children.sort_by_key(|folder| (folder.sort_order, folder.name.to_lowercase()));
        for folder in children {
            rows.push(FolderRow {
                id: folder.id,
                name: folder.name.clone(),
                depth,
                parent_id: folder.parent_id,
            });
            walk(folders, Some(folder.id), depth + 1, rows);
        }
    }
    let mut rows = Vec::new();
    walk(folders, None, 0, &mut rows);
    rows
}

fn parse_uuid(value: Option<&str>) -> Option<Uuid> {
    value
        .filter(|value| !value.trim().is_empty())
        .and_then(|value| Uuid::parse_str(value.trim()).ok())
}

fn parse_properties(text: &str) -> Value {
    let mut keys = Vec::new();
    let mut values = Vec::new();
    for line in text.lines().take(60) {
        let Some((key, value)) = line.split_once(':').or_else(|| line.split_once('=')) else {
            continue;
        };
        keys.push(Some(key.trim().to_owned()));
        values.push(Some(value.trim().to_owned()));
    }
    properties_from_fields(&keys, &values, &[])
}

fn properties_text(value: &Value) -> String {
    value
        .as_object()
        .map(|map| {
            map.iter()
                .map(|(key, value)| {
                    let value = match value {
                        Value::String(text) => text.clone(),
                        other => other.to_string(),
                    };
                    format!("{key}: {value}")
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
}

fn note_excerpt(note: &Note) -> String {
    crate::services::markdown::excerpt(&note.content_md, 180)
}

fn kind_icon(kind: &str) -> &'static str {
    match kind {
        "board" => "dashboard",
        "template" => "content_copy",
        "daily" => "calendar_today",
        _ => "description",
    }
}

#[page("/(app)/notes")]
pub async fn notes(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let folders: Vec<Folder> =
        sqlx::query_as("SELECT * FROM folders WHERE user_id=$1 ORDER BY sort_order, lower(name)")
            .bind(user.id)
            .fetch_all(pool)
            .await?;
    let rows = folder_rows(&folders);
    let all_notes: Vec<Note> = sqlx::query_as(
        "SELECT * FROM notes WHERE user_id=$1 AND kind != 'daily' ORDER BY is_pinned DESC, updated_at DESC LIMIT 800",
    )
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    let daily_note_today: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM notes WHERE user_id=$1 AND kind='daily' AND daily_date=$2",
    )
    .bind(user.id)
    .bind(today_for(user))
    .fetch_optional(pool)
    .await?;
    let selected_folder = query_value(cx, "folder").and_then(|value| Uuid::parse_str(&value).ok());
    let selected_tag = query_value(cx, "tag");
    let selected_kind = query_value(cx, "kind");
    let search = query_value(cx, "q").unwrap_or_default();
    let needle = search.to_lowercase();
    let filtered: Vec<Note> = all_notes
        .iter()
        .filter(|entry| {
            selected_folder
                .map(|folder| entry.folder_id == Some(folder))
                .unwrap_or(true)
        })
        .filter(|entry| {
            selected_tag
                .as_ref()
                .map(|tag| entry.tags.iter().any(|value| value == tag))
                .unwrap_or(true)
        })
        .filter(|entry| {
            selected_kind
                .as_deref()
                .map(|kind| entry.kind == kind)
                .unwrap_or(true)
        })
        .filter(|entry| {
            needle.is_empty()
                || entry.title.to_lowercase().contains(&needle)
                || entry.content_md.to_lowercase().contains(&needle)
                || entry
                    .tags
                    .iter()
                    .any(|tag| tag.to_lowercase().contains(&needle))
        })
        .cloned()
        .collect();
    let mut tag_counts: HashMap<String, i64> = HashMap::new();
    for entry in &all_notes {
        for tag in &entry.tags {
            *tag_counts.entry(tag.clone()).or_insert(0) += 1;
        }
    }
    let mut tags: Vec<(String, i64)> = tag_counts.into_iter().collect();
    tags.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let now = Utc::now();
    let boards = all_notes
        .iter()
        .filter(|entry| entry.kind == "board")
        .count();
    let template_count = all_notes
        .iter()
        .filter(|entry| entry.kind == "template")
        .count();

    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div>
                        <div class="pf-eyebrow">"Notes / Vault"</div>
                        <h1 class="pf-page-title display">"Notes"</h1>
                        <p class="pf-page-sub">"Markdown-first, linked by title. Every note is yours alone."</p>
                    </div>
                    <div class="pf-actions">
                        <a class="pf-btn" href="/search"><span class="icon icon-sm">"search"</span>"Search"</a>
                        <a class="pf-btn primary" href="/notes/new"><span class="icon icon-sm">"add"</span>"New note"</a>
                    </div>
                </div>

                <div class="row wrap" style="gap:6px;margin-bottom:14px">
                    <form method="post" action="/notes" class="pf-create-row" style="max-width:none;flex:1;min-width:260px">
                        <input name="title" placeholder="Title a new note…" required="true" maxlength="200" aria-label="Note title">
                        <select class="pf-select" name="folder_id" aria-label="Folder" style="width:auto;min-height:26px">
                            <option value="">"No folder"</option>
                            for row in &rows {
                                <option value=(row.id.to_string())>(format!("{}{}", "  ".repeat(row.depth as usize), row.name))</option>
                            }
                        </select>
                        <select class="pf-select" name="kind" aria-label="Kind" style="width:auto;min-height:26px">
                            <option value="note">"Note"</option>
                            <option value="board">"Whiteboard"</option>
                            <option value="template">"Template"</option>
                        </select>
                        <button type="submit">"Create"</button>
                    </form>
                    <a class="pf-btn ghost" href=(match daily_note_today { Some(id) => format!("/notes/{id}"), None => "/daily".to_owned() })>
                        <span class="icon icon-sm">"today"</span>(if daily_note_today.is_some() { "Today's daily note" } else { "Open daily note" })
                    </a>
                </div>

                <form method="get" action="/notes" class="pf-card compact" style="margin-bottom:14px">
                    <div class="row wrap" style="gap:6px">
                        <span class="icon icon-sm muted">"search"</span>
                        <input class="pf-input" name="q" value=(search.as_str()) placeholder="Search titles, bodies and tags…" aria-label="Search notes" style="flex:1;min-width:200px">
                        if let Some(folder) = selected_folder {
                            <input type="hidden" name="folder" value=(folder.to_string())>
                        }
                        if let Some(tag) = &selected_tag {
                            <input type="hidden" name="tag" value=(tag.as_str())>
                        }
                        <button class="pf-btn sm" type="submit">"Filter"</button>
                        if !search.is_empty() || selected_tag.is_some() || selected_folder.is_some() {
                            <a class="pf-btn ghost sm" href="/notes">"Clear"</a>
                        }
                    </div>
                </form>

                <div class="row wrap between" style="margin-bottom:10px">
                    <div class="row wrap" style="gap:2px">
                        <a class=(if selected_kind.is_none() { "pf-btn ghost sm active" } else { "pf-btn ghost sm" }) href="/notes">"All"</a>
                        for (kind, label) in [("note", "Notes"), ("board", "Boards"), ("template", "Templates")] {
                            <a class=(if selected_kind.as_deref() == Some(kind) { "pf-btn ghost sm active" } else { "pf-btn ghost sm" }) href=(format!("/notes?kind={kind}"))>(label)</a>
                        }
                    </div>
                    <span class="tiny muted">(format!("{} shown · {} total", filtered.len(), all_notes.len()))</span>
                </div>

                if all_notes.is_empty() {
                    <div class="pf-empty page">
                        <span class="icon icon-lg muted">"description"</span>
                        <div class="pf-empty-title">"Your vault is empty"</div>
                        <p class="pf-empty-copy">"Start with a note, a daily entry, or a whiteboard. Link notes by typing [[title]] while you write; backlinks build themselves."</p>
                        <div class="row">
                            <a class="pf-btn" href="/notes/new">"Write a note"</a>
                            <a class="pf-btn ghost" href="/daily">"Open today's daily note"</a>
                        </div>
                    </div>
                } else if filtered.is_empty() {
                    <div class="pf-empty inline">
                        <span>"No notes match this filter."</span>
                        <a class="pf-btn sm" href="/notes">"Clear filters"</a>
                    </div>
                } else {
                    <div class="pf-grid-auto">
                        for entry in &filtered {
                            <a
                                class="pf-card interactive stack"
                                href=(format!("/notes/{}", entry.id))
                                style="gap:6px"
                                data-context="note"
                                data-note-id=(entry.id.to_string())
                                data-note-title=(entry.title.clone())
                                data-note-pinned=(if entry.is_pinned { "true" } else { "false" })
                                data-note-folder=(entry.folder_id.map(|id| id.to_string()).unwrap_or_default())
                            >
                                <div class="row between" style="align-items:flex-start">
                                    <span class="row" style="gap:6px;min-width:0">
                                        <span class="icon icon-sm muted">(kind_icon(&entry.kind))</span>
                                        <strong class="truncate">(entry.title.as_str())</strong>
                                    </span>
                                    if entry.is_pinned {
                                        <span class="icon icon-xs accent">"push_pin"</span>
                                    }
                                </div>
                                <p class="small muted" style="margin:0;min-height:2.4em">(note_excerpt(entry))</p>
                                if !entry.tags.is_empty() {
                                    <div class="row wrap" style="gap:3px">
                                        for tag in entry.tags.iter().take(4) {
                                            <span class="pf-tag">(format!("#{tag}"))</span>
                                        }
                                    </div>
                                }
                                <div class="row between tiny muted">
                                    <span>(fmt_day_year(entry.updated_at.date_naive()))</span>
                                    <span>(relative_time(entry.updated_at, now))</span>
                                </div>
                            </a>
                        }
                    </div>
                }

                <details class="pf-section">
                    <summary class="pf-section-title" style="cursor:pointer">"Folders" <span class="muted">(format!("{} total", rows.len()))</span></summary>
                    <div class="pf-card" style="margin-top:8px">
                        <div class="pf-card-head">
                            <span class="pf-card-title">"Folder tree"</span>
                            <form method="post" action="/folders" class="pf-inline-form" style="gap:4px">
                                <input type="hidden" name="redirect" value="/notes">
                                <input class="pf-input" name="name" placeholder="New folder" aria-label="New folder name" maxlength="100" required="true" style="width:150px">
                                <select class="pf-select" name="parent_id" aria-label="Parent folder" style="width:auto">
                                    <option value="">"No parent"</option>
                                    for row in &rows {
                                        <option value=(row.id.to_string())>(format!("{}{}", "  ".repeat(row.depth as usize), row.name))</option>
                                    }
                                </select>
                                <button class="pf-btn sm" type="submit">"Create"</button>
                            </form>
                        </div>
                        if rows.is_empty() {
                            <p class="small muted" style="margin:0">"No folders yet. Create one above to group notes."</p>
                        } else {
                            <div class="stack" style="gap:5px">
                                for row in &rows {
                                    <div class="row between" style=(format!("padding-left:{}px", row.depth * 12)) data-context="folder" data-folder-id=(row.id.to_string()) data-folder-name=(row.name.clone()) data-folder-parent=(row.parent_id.map(|id| id.to_string()).unwrap_or_default())>
                                        <form method="post" action=(format!("/folders/{}/update", row.id)) class="row grow" style="gap:4px">
                                            <input type="hidden" name="redirect" value="/notes">
                                            <input class="pf-input" name="name" value=(row.name.as_str()) aria-label="Folder name" maxlength="100" style="max-width:200px;min-height:26px">
                                            <select class="pf-select" name="parent_id" aria-label="Parent folder" style="width:auto;min-height:26px">
                                                <option value="">"No parent"</option>
                                                for parent in &rows {
                                                    if parent.id != row.id {
                                                        <option value=(parent.id.to_string()) if row.parent_id == Some(parent.id) { selected="true" }>(parent.name.as_str())</option>
                                                    }
                                                }
                                            </select>
                                            <button class="pf-btn ghost sm" type="submit">"Save"</button>
                                        </form>
                                        <form method="post" action=(format!("/folders/{}/delete", row.id)) data-confirm=(format!("Delete the folder “{}”? Its notes stay in the vault without a folder.", row.name)) data-confirm-label="Delete folder">
                                            <button class="pf-btn ghost icon-only sm" type="submit" aria-label="Delete folder"><span class="icon icon-xs">"delete"</span></button>
                                        </form>
                                    </div>
                                }
                            </div>
                        }
                    </div>
                </details>
            </div>

            <aside class="pf-context" aria-label="Vault context">
                <div class="pf-context-head"><span>"VAULT"</span><span class="tiny muted">(format!("{} notes", all_notes.len()))</span></div>
                <div class="pf-context-section">
                    <h3>"Folders"</h3>
                    <div class="pf-card compact stack" style="gap:2px">
                        <a class="row between small" href="/notes"><span class="row" style="gap:6px"><span class="icon icon-sm muted">"folder_open"</span>"All notes"</span><span class="muted">(all_notes.len())</span></a>
                        for row in &rows {
                            <a class=(if selected_folder == Some(row.id) { "row between small active" } else { "row between small" }) href=(format!("/notes?folder={}", row.id)) data-context="folder" data-folder-id=(row.id.to_string()) data-folder-name=(row.name.clone()) data-folder-parent=(row.parent_id.map(|id| id.to_string()).unwrap_or_default())>
                                <span class="truncate" style=(format!("padding-left:{}px", row.depth * 10))>(row.name.as_str())</span>
                                <span class="muted">(all_notes.iter().filter(|entry| entry.folder_id == Some(row.id)).count())</span>
                            </a>
                        }
                        if rows.is_empty() {
                            <span class="small muted">"No folders yet."</span>
                        }
                    </div>
                    <form method="post" action="/folders" class="row" style="gap:4px;margin-top:6px">
                        <input type="hidden" name="redirect" value="/notes">
                        <input class="pf-input" name="name" placeholder="New folder" maxlength="100" required="true" aria-label="Folder name" style="min-width:0">
                        <button class="pf-btn sm" type="submit" aria-label="Create folder">"+"</button>
                    </form>
                </div>
                <div class="pf-context-section">
                    <h3>"Tags"</h3>
                    <div class="pf-card compact" style="display:flex;flex-wrap:wrap;gap:3px">
                        for (tag, count) in tags.iter().take(18) {
                            <a class=(if selected_tag.as_deref() == Some(tag.as_str()) { "pf-tag active" } else { "pf-tag" }) href=(format!("/notes?tag={}", urlencoded(tag)))>(format!("#{tag} · {count}"))</a>
                        }
                        if tags.is_empty() {
                            <span class="small muted">"Tags appear once you add them to notes."</span>
                        }
                    </div>
                </div>
                <div class="pf-context-section">
                    <h3>"At a glance"</h3>
                    <div class="pf-card compact stack" style="gap:4px">
                        <div class="row between small"><span class="muted">"Boards"</span><span>(boards)</span></div>
                        <div class="row between small"><span class="muted">"Templates"</span><span>(template_count)</span></div>
                        <div class="row between small"><span class="muted">"Daily notes"</span><a href="/daily">"open"</a></div>
                    </div>
                </div>
            </aside>
        </div>
    })
}

fn urlencoded(value: &str) -> String {
    value
        .chars()
        .map(|ch| match ch {
            'A'..='Z' | 'a'..='z' | '0'..='9' | '-' | '_' | '.' | '~' => ch.to_string(),
            ' ' => "+".to_owned(),
            other => other
                .to_string()
                .as_bytes()
                .iter()
                .map(|byte| format!("%{byte:02X}"))
                .collect(),
        })
        .collect()
}

#[route(POST "/(app)/notes")]
pub async fn create(cx: &Cx, Form(form): Form<CreateNoteForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let title = form.title.trim();
    if title.is_empty() {
        return Ok(see_other(flash_url(
            "/notes",
            None,
            Some("The note needs a title."),
        )));
    }
    let kind = match form.kind.as_deref() {
        Some("board") => "board",
        Some("template") => "template",
        _ => "note",
    };
    match create_note(
        pool,
        user.id,
        title,
        kind,
        parse_uuid(form.folder_id.as_deref()),
        "",
        None,
    )
    .await
    {
        Ok(entry) => {
            log_activity(
                pool,
                user.id,
                "note.create",
                "Created a note",
                &entry.title,
                Some(kind),
                Some(entry.id),
            )
            .await;
            let destination = if kind == "board" {
                format!("/boards/{}", entry.id)
            } else {
                format!("/notes/{}", entry.id)
            };
            let destination =
                crate::web::quick_add::safe_return(form.redirect.as_deref(), &destination);
            Ok(see_other(destination))
        }
        Err(error) => Ok(see_other(flash_url(
            "/notes",
            None,
            Some(&format!("Could not create the note: {error}.")),
        ))),
    }
}

#[page("/(app)/notes/new")]
pub async fn new_note(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let folders: Vec<Folder> =
        sqlx::query_as("SELECT * FROM folders WHERE user_id=$1 ORDER BY sort_order, lower(name)")
            .bind(user.id)
            .fetch_all(pool)
            .await?;
    let rows = folder_rows(&folders);
    let folder = query_value(cx, "folder").and_then(|value| Uuid::parse_str(&value).ok());
    let kind = query_value(cx, "kind").unwrap_or_else(|| "note".to_owned());

    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div>
                        <div class="pf-eyebrow"><a href="/notes">"Notes"</a><span>"/"</span><span>"New"</span></div>
                        <h1 class="pf-page-title display">"New note"</h1>
                        <p class="pf-page-sub">"Name it, then write. You can move it and add tags after."</p>
                    </div>
                </div>
                <div class="pf-card" style="max-width:560px">
                    <form method="post" action="/notes" class="pf-form">
                        <div class="pf-field-row"><label for="new-note-title">"Title"</label><div class="value"><input id="new-note-title" class="pf-input" name="title" required="true" maxlength="200" autofocus="true" placeholder="A name you will recognise later"></div></div>
                        <div class="pf-field-row">
                            <label for="new-note-kind">"Kind"</label>
                            <div class="value">
                                <select id="new-note-kind" class="pf-select" name="kind">
                                    <option value="note" if kind == "note" { selected="true" }>"Note"</option>
                                    <option value="board" if kind == "board" { selected="true" }>"Whiteboard"</option>
                                    <option value="template" if kind == "template" { selected="true" }>"Template"</option>
                                </select>
                                <select class="pf-select" name="folder_id" aria-label="Folder">
                                    <option value="">"No folder"</option>
                                    for row in &rows {
                                        <option value=(row.id.to_string()) if folder == Some(row.id) { selected="true" }>(format!("{}{}", "  ".repeat(row.depth as usize), row.name))</option>
                                    }
                                </select>
                            </div>
                        </div>
                        <div class="row between"><a class="small muted" href="/notes">"Cancel"</a><button class="pf-btn primary" type="submit">"Create note"</button></div>
                    </form>
                </div>
                <section class="pf-section">
                    <div class="pf-section-head"><div class="pf-section-title">"Or start from a template"</div></div>
                    <div class="row wrap">
                        <a class="pf-btn ghost sm" href="/templates">"Browse templates"</a>
                        <a class="pf-btn ghost sm" href="/daily">"Daily note"</a>
                        <a class="pf-btn ghost sm" href="/notes?kind=board">"Whiteboards"</a>
                    </div>
                </section>
            </div>
            <aside class="pf-context">
                <div class="pf-context-head"><span>"TIP"</span></div>
                <div class="pf-context-section"><h3>"Linking"</h3><div class="pf-card compact small muted">"Type [[Another note]] anywhere to link it. Links are resolved by title; this note will show up in the other note's backlinks."</div></div>
                <div class="pf-context-section"><h3>"Daily notes"</h3><div class="pf-card compact small muted">"One daily note per date, created on demand. Use it as the day's capture surface."</div></div>
            </aside>
        </div>
    })
}

#[page("/(app)/notes/{note_id}")]
pub async fn note_detail(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let note: Option<Note> = sqlx::query_as("SELECT * FROM notes WHERE id=$1 AND user_id=$2")
        .bind(note_id(cx)?)
        .bind(user.id)
        .fetch_optional(pool)
        .await?;
    let Some(record) = note else {
        return Err(topcoat::router::error::not_found().into());
    };
    let folders: Vec<Folder> =
        sqlx::query_as("SELECT * FROM folders WHERE user_id=$1 ORDER BY sort_order, lower(name)")
            .bind(user.id)
            .fetch_all(pool)
            .await?;
    let rows = folder_rows(&folders);
    let backlinks: Vec<Note> = sqlx::query_as(
        "SELECT n.* FROM notes n JOIN note_links l ON l.source_note_id=n.id
         WHERE l.target_note_id=$1 AND n.user_id=$2 ORDER BY n.updated_at DESC",
    )
    .bind(record.id)
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    let outgoing: Vec<Note> = sqlx::query_as(
        "SELECT n.* FROM notes n JOIN note_links l ON l.target_note_id=n.id
         WHERE l.source_note_id=$1 AND n.user_id=$2 ORDER BY n.title",
    )
    .bind(record.id)
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    let boards: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, title FROM notes WHERE user_id=$1 AND kind='board' ORDER BY updated_at DESC LIMIT 30",
    )
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    let words = word_count(&record.content_md);
    let mode = query_value(cx, "mode").unwrap_or_else(|| user.default_view_mode.clone());
    let today = today_for(user);
    let owner = initials(&user.email, &user.display_name);
    let props = properties_text(&record.properties);

    Ok(view! {
        if record.kind == "board" {
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div><div class="pf-eyebrow"><a href="/notes">"Notes"</a><span>"/"</span><span>"Board"</span></div><h1 class="pf-page-title display">(record.title.as_str())</h1><p class="pf-page-sub">"This is a whiteboard. Open it in the board editor."</p></div>
                    <div class="pf-actions"><a class="pf-btn primary" href=(format!("/boards/{}", record.id))>"Open whiteboard"</a></div>
                </div>
            </div>
        } else {
        <div class="pf-note-shell" data-note-page=(record.id.to_string())>
            <div class="pf-note-main">
                <div class="pf-note-topbar">
                    <a class="pf-btn ghost sm" href="/notes"><span class="icon icon-sm">"arrow_back"</span>"Vault"</a>
                    <div class="pf-segmented">
                        <a href=(format!("/notes/{}?mode=live", record.id)) class=(if mode == "live" { "active" } else { "" })>"Live"</a>
                        <a href=(format!("/notes/{}?mode=source", record.id)) class=(if mode == "source" { "active" } else { "" })>"Source"</a>
                        <a href=(format!("/notes/{}?mode=reading", record.id)) class=(if mode == "reading" { "active" } else { "" })>"Reading"</a>
                    </div>
                    <div class="row" style="gap:6px;margin-left:auto">
                        <span class="pf-save-state" data-save-state="true">"ready"</span>
                        <span class="tiny muted" data-word-count="true">(format!("{} words", words))</span>
                    </div>
                </div>

                <div class="pf-note-wrap" data-editor="note" data-note-id=(record.id.to_string()) data-save-url=(format!("/api/notes/{}", record.id)) data-mode=(mode.as_str()) data-spellcheck=(if user.spellcheck { "true" } else { "false" })>
                    <textarea data-initial-html="true" hidden="true">(record.content_html.as_str())</textarea>
                    <div class="pf-note-headline">
                        <input class="pf-note-title-input" data-note-title="true" value=(record.title.as_str()) maxlength="200" aria-label="Note title">
                        <div class="row wrap" style="gap:6px">
                            <span class="pf-badge">(record.kind.as_str())</span>
                            if record.is_pinned { <span class="pf-badge accent">"pinned"</span> }
                            for tag in &record.tags {
                                <span class="pf-tag">(format!("#{tag}"))</span>
                            }
                        </div>
                    </div>

                    <div class="pf-editor-toolbar" role="toolbar" aria-label="Formatting">
                        <button type="button" data-cmd="bold" title="Bold"><b>"B"</b></button>
                        <button type="button" data-cmd="italic" title="Italic"><i>"I"</i></button>
                        <button type="button" data-cmd="strike" title="Strikethrough">"S"</button>
                        <button type="button" data-cmd="code" title="Inline code"><span class="icon icon-sm">"code"</span></button>
                        <span class="pf-toolbar-sep"></span>
                        <button type="button" data-cmd="h1" title="Heading 1">"H1"</button>
                        <button type="button" data-cmd="h2" title="Heading 2">"H2"</button>
                        <button type="button" data-cmd="h3" title="Heading 3">"H3"</button>
                        <span class="pf-toolbar-sep"></span>
                        <button type="button" data-cmd="bullet" title="Bullet list"><span class="icon icon-sm">"format_list_bulleted"</span></button>
                        <button type="button" data-cmd="ordered" title="Numbered list"><span class="icon icon-sm">"format_list_numbered"</span></button>
                        <button type="button" data-cmd="task" title="Task list"><span class="icon icon-sm">"checklist"</span></button>
                        <button type="button" data-cmd="quote" title="Quote"><span class="icon icon-sm">"format_quote"</span></button>
                        <button type="button" data-cmd="codeblock" title="Code block"><span class="icon icon-sm">"terminal"</span></button>
                        <button type="button" data-cmd="callout" title="Callout"><span class="icon icon-sm">"lightbulb"</span></button>
                        <span class="pf-toolbar-sep"></span>
                        <button type="button" data-cmd="link" title="Link"><span class="icon icon-sm">"link"</span></button>
                        <button type="button" data-cmd="wikilink" title="Link a note"><span class="icon icon-sm">"hub"</span></button>
                        <button type="button" data-cmd="image" title="Upload image"><span class="icon icon-sm">"image"</span></button>
                        <button type="button" data-cmd="math" title="Inline math"><span class="icon icon-sm">"functions"</span></button>
                        <button type="button" data-cmd="mathblock" title="Math block"><span class="icon icon-sm">"data_object"</span></button>
                        <button type="button" data-cmd="board" title="Embed a board"><span class="icon icon-sm">"dashboard"</span></button>
                    </div>

                    if mode == "source" {
                        <div class="pf-source-editor">
                            <div class="pf-line-numbers" data-line-numbers="true">"1"</div>
                            <textarea data-source-editor="true" spellcheck="false" aria-label="Markdown source">(record.content_md.as_str())</textarea>
                            <div class="pf-source-preview" data-source-preview="true"></div>
                        </div>
                        <div class="pf-editor-foot"><span data-editor-count="true">(format!("{words} words"))</span><span class="tiny muted">"Markdown source · saved automatically"</span></div>
                    } else if mode == "reading" {
                        <article class="pf-note-reading" data-note-reading="true">
                            <div class="pf-reading-body">(trusted(record.content_html.clone()))</div>
                            <div class="pf-editor-foot"><span data-editor-count="true">(format!("{words} words"))</span><a href=(format!("/notes/{}?mode=live", record.id))>"Edit"</a></div>
                        </article>
                    } else {
                        <div class="pf-tiptap" data-tiptap="true"></div>
                        <div class="pf-editor-foot"><span data-editor-count="true">(format!("{words} words"))</span><span class="tiny muted">"Autosaves while you type · ⌘S now"</span></div>
                    }
                </div>

                <div class="pf-note-below">
                    <section class="pf-card">
                        <div class="pf-card-head"><span class="pf-card-title">"Properties"</span><span class="tiny muted">(fmt_day_year(record.updated_at.date_naive()))</span></div>
                        <form method="post" action=(format!("/notes/{}/meta", record.id)) class="pf-form">
                            <div class="pf-field-row">
                                <label for="note-tags">"Tags"</label>
                                <div class="value"><input id="note-tags" class="pf-input" name="tags" value=(record.tags.join(", ")) placeholder="comma, separated, tags"></div>
                            </div>
                            <div class="pf-field-row">
                                <label for="note-aliases">"Aliases"</label>
                                <div class="value"><input id="note-aliases" class="pf-input" name="aliases" value=(record.aliases.join(", ")) placeholder="Other names that link here"></div>
                            </div>
                            <div class="pf-field-row">
                                <label for="note-status">"Status"</label>
                                <div class="value">
                                    <select id="note-status" class="pf-select" name="status">
                                        for status in ["note", "in_progress", "done", "archived"] {
                                            <option value=(status) if record.status == status { selected="true" }>(status)</option>
                                        }
                                    </select>
                                    <select class="pf-select" name="folder_id" aria-label="Folder">
                                        <option value="">"No folder"</option>
                                        for row in &rows {
                                            <option value=(row.id.to_string()) if record.folder_id == Some(row.id) { selected="true" }>(format!("{}{}", "  ".repeat(row.depth as usize), row.name))</option>
                                        }
                                    </select>
                                </div>
                            </div>
                            <div class="pf-field-row">
                                <label for="note-props">"Properties"</label>
                                <div class="value"><textarea id="note-props" class="pf-textarea" name="properties" rows="3" placeholder="key: value (one per line)">(props)</textarea></div>
                            </div>
                            <div class="pf-field-row">
                                <label for="note-source">"Source URL"</label>
                                <div class="value"><input id="note-source" class="pf-input" name="source_url" value=(record.source_url.as_deref().unwrap_or("")) type="url" maxlength="2000" placeholder="https://"></div>
                            </div>
                            <div class="row between">
                                <label class="row small" style="gap:5px"><input type="checkbox" name="is_pinned" value="true" if record.is_pinned { checked="true" }>" Pin note"</label>
                                <button class="pf-btn primary sm" type="submit">"Save properties"</button>
                            </div>
                        </form>
                    </section>

                    <section class="pf-card">
                        <div class="pf-card-head"><span class="pf-card-title">"Backlinks"</span><span class="tiny muted">(backlinks.len())</span></div>
                        if backlinks.is_empty() {
                            <p class="small muted" style="margin:0">(format!("No notes link here yet. Mention this title as [[{}]] in another note.", record.title.as_str()))</p>
                        } else {
                            <div class="stack" style="gap:4px">
                                for link in &backlinks {
                                    <a class="row small" href=(format!("/notes/{}", link.id))><span class="icon icon-sm muted">"south_west"</span><span class="truncate">(link.title.as_str())</span></a>
                                }
                            </div>
                        }
                    </section>

                    <section class="pf-card">
                        <div class="pf-card-head"><span class="pf-card-title">"Outgoing links"</span><span class="tiny muted">(outgoing.len())</span></div>
                        if outgoing.is_empty() {
                            <p class="small muted" style="margin:0">"No resolved links. Unresolved [[links]] stay in the text until a matching note exists."</p>
                        } else {
                            <div class="stack" style="gap:4px">
                                for link in &outgoing {
                                    <a class="row small" href=(format!("/notes/{}", link.id))><span class="icon icon-sm muted">"north_east"</span><span class="truncate">(link.title.as_str())</span></a>
                                }
                            </div>
                        }
                    </section>
                </div>
            </div>

            <aside class="pf-note-side" aria-label="Note tools">
                <div class="pf-context-head"><span>"NOTE"</span><span class="tiny muted">(relative_time(record.updated_at, Utc::now()))</span></div>
                <div class="pf-context-section">
                    <h3>"Actions"</h3>
                    <div class="pf-card compact stack" style="gap:4px">
                        <form method="post" action=(format!("/notes/{}/duplicate", record.id))><button class="pf-btn ghost sm wide" type="submit"><span class="icon icon-sm">"content_copy"</span>"Duplicate"</button></form>
                        <form method="post" action=(format!("/notes/{}/template", record.id))><button class="pf-btn ghost sm wide" type="submit"><span class="icon icon-sm">"library_add"</span>"Save as template"</button></form>
                        <a class="pf-btn ghost sm wide" href=(format!("/export/note/{}", record.id))><span class="icon icon-sm">"download"</span>"Export Markdown"</a>
                    </div>
                </div>
                <div class="pf-context-section">
                    <h3>"Details"</h3>
                    <div class="pf-card compact small">
                        <div class="row between"><span class="muted">"Created"</span><span>(fmt_day(record.created_at.date_naive()))</span></div>
                        <div class="row between"><span class="muted">"Updated"</span><span>(fmt_day(record.updated_at.date_naive()))</span></div>
                        <div class="row between"><span class="muted">"Words"</span><span>(words)</span></div>
                        <div class="row between"><span class="muted">"Owner"</span><span>(owner)</span></div>
                        <div class="row between"><span class="muted">"Date"</span><span>(fmt_day(today))</span></div>
                    </div>
                </div>
                <div class="pf-context-section">
                    <h3>"Embed a board"</h3>
                    <div class="pf-card compact stack" style="gap:4px">
                        for board in boards.iter().take(6) {
                            <button class="pf-btn ghost sm wide" type="button" data-board-pick=(board.0.to_string()) data-board-title=(board.1.as_str())><span class="icon icon-sm">"dashboard"</span><span class="truncate">(board.1.as_str())</span></button>
                        }
                        if boards.is_empty() {
                            <span class="small muted">"No boards yet. Create one from the vault."</span>
                        }
                        <a class="pf-btn ghost sm wide" href="/notes/new?kind=board"><span class="icon icon-sm">"add"</span>"New board"</a>
                    </div>
                </div>
                <div class="pf-context-section" style="margin-top:auto">
                    <form method="post" action=(format!("/notes/{}/delete", record.id)) data-confirm=(format!("Delete “{}”?", record.title)) data-confirm-label="Delete note">
                        <button class="pf-btn danger sm wide" type="submit">"Delete note"</button>
                    </form>
                </div>
            </aside>
        </div>
        }
    })
}

#[route(POST "/(app)/api/notes/{note_id}")]
pub async fn save_api(
    cx: &Cx,
    Json(payload): Json<SavePayload>,
) -> Result<(StatusCode, Json<Value>)> {
    let pool = pool(cx);
    let user = current(cx);
    let note: Option<Note> = sqlx::query_as("SELECT * FROM notes WHERE id=$1 AND user_id=$2")
        .bind(note_id(cx)?)
        .bind(user.id)
        .fetch_optional(pool)
        .await?;
    let Some(record) = note else {
        return Ok((
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Note not found." })),
        ));
    };
    if record.kind == "board" {
        return Ok((
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Boards are saved through the board editor." })),
        ));
    }
    let markdown = payload.markdown.chars().take(500_000).collect::<String>();
    let saved = match save_markdown(pool, user.id, record.id, &markdown).await {
        Ok(rendered) => rendered,
        Err(_) => {
            return Ok((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "Could not save the note." })),
            ));
        }
    };
    if let Some(title) = payload
        .title
        .as_deref()
        .map(str::trim)
        .filter(|title| !title.is_empty())
        && title != record.title
    {
        match rename_note(pool, user.id, &record, title, user.auto_update_links).await {
            Ok(_) => {}
            Err(crate::services::notes::NoteError::DuplicateTitle) => {
                return Ok((
                    StatusCode::CONFLICT,
                    Json(json!({ "error": "Another note already uses that title." })),
                ));
            }
            Err(_) => {
                return Ok((
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": "Could not rename the note." })),
                ));
            }
        }
    }
    let words = word_count(&markdown);
    Ok((
        StatusCode::OK,
        Json(json!({
            "saved_at": Utc::now().to_rfc3339(),
            "word_count": words,
            "html": saved.html,
        })),
    ))
}

#[route(POST "/(app)/api/notes/{note_id}/title")]
pub async fn title_api(
    cx: &Cx,
    Json(payload): Json<TitlePayload>,
) -> Result<(StatusCode, Json<Value>)> {
    let pool = pool(cx);
    let user = current(cx);
    let note: Option<Note> = sqlx::query_as("SELECT * FROM notes WHERE id=$1 AND user_id=$2")
        .bind(note_id(cx)?)
        .bind(user.id)
        .fetch_optional(pool)
        .await?;
    let Some(record) = note else {
        return Ok((
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Note not found." })),
        ));
    };
    match rename_note(
        pool,
        user.id,
        &record,
        &payload.title,
        user.auto_update_links,
    )
    .await
    {
        Ok(updated) => Ok((
            StatusCode::OK,
            Json(json!({ "ok": true, "title": updated.title })),
        )),
        Err(crate::services::notes::NoteError::DuplicateTitle) => Ok((
            StatusCode::CONFLICT,
            Json(json!({ "error": "Another note already uses that title." })),
        )),
        Err(_) => Ok((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "Could not rename the note." })),
        )),
    }
}

#[route(POST "/(app)/notes/{note_id}/meta")]
pub async fn save_meta(cx: &Cx, Form(form): Form<NoteMetaForm>) -> Result<SeeOther> {
    let properties = parse_properties(form.properties.as_deref().unwrap_or(""));
    let folder_id = if let Some(folder_id) = parse_uuid(form.folder_id.as_deref()) {
        sqlx::query_scalar::<_, Uuid>("SELECT id FROM folders WHERE id=$1 AND user_id=$2")
            .bind(folder_id)
            .bind(current(cx).id)
            .fetch_optional(pool(cx))
            .await?
    } else {
        None
    };
    let result = sqlx::query(
        "UPDATE notes SET tags=$3, aliases=$4, status=$5, folder_id=$6, source_url=$7,
            is_pinned=$8, properties=$9, updated_at=now()
         WHERE id=$1 AND user_id=$2",
    )
    .bind(note_id(cx)?)
    .bind(current(cx).id)
    .bind(comma_list(form.tags.as_deref().unwrap_or("")))
    .bind(comma_list(form.aliases.as_deref().unwrap_or("")))
    .bind(match form.status.as_deref() {
        Some("in_progress") => "in_progress",
        Some("done") => "done",
        Some("archived") => "archived",
        _ => "note",
    })
    .bind(folder_id)
    .bind(
        form.source_url
            .as_deref()
            .map(str::trim)
            .filter(|value| {
                value.is_empty() || value.starts_with("http://") || value.starts_with("https://")
            })
            .filter(|value| !value.is_empty()),
    )
    .bind(form.is_pinned.as_deref() == Some("true"))
    .bind(properties)
    .execute(pool(cx))
    .await?;
    if result.rows_affected() == 0 {
        return Ok(see_other(flash_url(
            "/notes",
            None,
            Some("Note not found."),
        )));
    }
    Ok(see_other(flash_url(
        &format!("/notes/{}", note_id(cx)?),
        Some("Properties saved"),
        None,
    )))
}

#[route(POST "/(app)/notes/{note_id}/duplicate")]
pub async fn duplicate(cx: &Cx) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let note: Option<Note> = sqlx::query_as("SELECT * FROM notes WHERE id=$1 AND user_id=$2")
        .bind(note_id(cx)?)
        .bind(user.id)
        .fetch_optional(pool)
        .await?;
    let Some(record) = note else {
        return Ok(see_other(flash_url(
            "/notes",
            None,
            Some("Note not found."),
        )));
    };
    let mut suffix = 2;
    loop {
        let title = format!("{} ({suffix})", record.title);
        match create_note(
            pool,
            user.id,
            &title,
            &record.kind,
            record.folder_id,
            &record.content_md,
            record.daily_date,
        )
        .await
        {
            Ok(copy) => {
                sqlx::query("UPDATE notes SET tags=$3, aliases=$4, properties=$5 WHERE id=$1 AND user_id=$2")
                    .bind(copy.id)
                    .bind(user.id)
                    .bind(&record.tags)
                    .bind(&record.aliases)
                    .bind(&record.properties)
                    .execute(pool)
                    .await?;
                return Ok(see_other(format!("/notes/{}", copy.id)));
            }
            Err(crate::services::notes::NoteError::DuplicateTitle) => {
                suffix += 1;
                if suffix > 50 {
                    return Ok(see_other(flash_url(
                        "/notes",
                        None,
                        Some("Could not find a free title."),
                    )));
                }
            }
            Err(_) => {
                return Ok(see_other(flash_url(
                    "/notes",
                    None,
                    Some("Could not duplicate the note."),
                )));
            }
        }
    }
}

#[route(POST "/(app)/notes/{note_id}/template")]
pub async fn save_as_template(cx: &Cx) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let note: Option<Note> = sqlx::query_as("SELECT * FROM notes WHERE id=$1 AND user_id=$2")
        .bind(note_id(cx)?)
        .bind(user.id)
        .fetch_optional(pool)
        .await?;
    let Some(record) = note else {
        return Ok(see_other(flash_url(
            "/notes",
            None,
            Some("Note not found."),
        )));
    };
    let title = format!("{} template", record.title);
    match create_note(
        pool,
        user.id,
        &title,
        "template",
        None,
        &record.content_md,
        None,
    )
    .await
    {
        Ok(template) => Ok(see_other(flash_url(
            &format!("/notes/{}", template.id),
            Some("Saved as a template"),
            None,
        ))),
        Err(_) => Ok(see_other(flash_url(
            &format!("/notes/{}", record.id),
            None,
            Some("A template with that name already exists."),
        ))),
    }
}

#[route(POST "/(app)/notes/{note_id}/delete")]
pub async fn delete(cx: &Cx, Form(_form): Form<EmptyForm>) -> Result<SeeOther> {
    sqlx::query("DELETE FROM notes WHERE id=$1 AND user_id=$2")
        .bind(note_id(cx)?)
        .bind(current(cx).id)
        .execute(pool(cx))
        .await?;
    Ok(see_other(flash_url("/notes", Some("Note deleted"), None)))
}

#[route(POST "/(app)/folders")]
pub async fn create_folder(cx: &Cx, Form(form): Form<FolderForm>) -> Result<SeeOther> {
    let name = form.name.trim();
    if !name.is_empty() {
        let user_id = current(cx).id;
        let parent_id = if let Some(parent_id) = parse_uuid(form.parent_id.as_deref()) {
            sqlx::query_scalar::<_, Uuid>("SELECT id FROM folders WHERE id=$1 AND user_id=$2")
                .bind(parent_id)
                .bind(user_id)
                .fetch_optional(pool(cx))
                .await?
        } else {
            None
        };
        let _ = sqlx::query(
            "INSERT INTO folders (user_id, parent_id, name) VALUES ($1,$2,$3)
             ON CONFLICT DO NOTHING",
        )
        .bind(user_id)
        .bind(parent_id)
        .bind(name.chars().take(100).collect::<String>())
        .execute(pool(cx))
        .await;
    }
    Ok(see_other(flash_url(
        &crate::web::quick_add::safe_return(form.redirect.as_deref(), "/notes"),
        Some("Folder created"),
        None,
    )))
}

#[route(POST "/(app)/folders/{folder_id}/update")]
pub async fn update_folder(cx: &Cx, Form(form): Form<FolderUpdateForm>) -> Result<SeeOther> {
    let name = form.name.trim();
    if !name.is_empty() {
        sqlx::query(
            "WITH RECURSIVE tree AS (
                 SELECT id FROM folders WHERE id=$1 AND user_id=$2
                 UNION ALL
                 SELECT f.id FROM folders f JOIN tree t ON f.parent_id=t.id WHERE f.user_id=$2
             )
             UPDATE folders SET name=$3, parent_id=$4
             WHERE id=$1 AND user_id=$2
               AND ($4 IS NULL OR (
                   EXISTS (SELECT 1 FROM folders parent WHERE parent.id=$4 AND parent.user_id=$2)
                   AND $4 NOT IN (SELECT id FROM tree)
               ))",
        )
        .bind(folder_id(cx)?)
        .bind(current(cx).id)
        .bind(name.chars().take(100).collect::<String>())
        .bind(parse_uuid(form.parent_id.as_deref()))
        .execute(pool(cx))
        .await?;
    }
    Ok(see_other(flash_url(
        &crate::web::quick_add::safe_return(form.redirect.as_deref(), "/notes"),
        Some("Folder saved"),
        None,
    )))
}

#[route(POST "/(app)/notes/{note_id}/pin")]
pub async fn toggle_pin(cx: &Cx, Form(_form): Form<EmptyForm>) -> Result<SeeOther> {
    let pinned: Option<(String, bool)> = sqlx::query_as(
        "UPDATE notes SET is_pinned=NOT is_pinned, updated_at=now()
         WHERE id=$1 AND user_id=$2 RETURNING title, is_pinned",
    )
    .bind(note_id(cx)?)
    .bind(current(cx).id)
    .fetch_optional(pool(cx))
    .await?;
    let message = pinned
        .map(|(_, pinned)| {
            if pinned {
                "Note pinned".to_owned()
            } else {
                "Note unpinned".to_owned()
            }
        })
        .unwrap_or_else(|| "Note not found.".to_owned());
    Ok(see_other(flash_url("/notes", Some(&message), None)))
}

#[route(POST "/(app)/folders/{folder_id}/delete")]
pub async fn delete_folder(cx: &Cx) -> Result<SeeOther> {
    sqlx::query("DELETE FROM folders WHERE id=$1 AND user_id=$2")
        .bind(folder_id(cx)?)
        .bind(current(cx).id)
        .execute(pool(cx))
        .await?;
    Ok(see_other(flash_url("/notes", Some("Folder deleted"), None)))
}

#[page("/(app)/templates")]
pub async fn templates_page(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let template_list: Vec<Note> = sqlx::query_as(
        "SELECT * FROM notes WHERE user_id=$1 AND kind='template' ORDER BY lower(title)",
    )
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    let now = Utc::now();
    let folders: Vec<Folder> =
        sqlx::query_as("SELECT * FROM folders WHERE user_id=$1 ORDER BY sort_order, lower(name)")
            .bind(user.id)
            .fetch_all(pool)
            .await?;
    let rows = folder_rows(&folders);
    let daily: Option<Note> = sqlx::query_as(
        "SELECT * FROM notes WHERE user_id=$1 AND kind='template' AND lower(title)='daily note' LIMIT 1",
    )
    .bind(user.id)
    .fetch_optional(pool)
    .await?;

    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div>
                        <div class="pf-eyebrow"><a href="/notes">"Notes"</a><span>"/"</span><span>"Templates"</span></div>
                        <h1 class="pf-page-title display">"Templates"</h1>
                        <p class="pf-page-sub">"Starting points you control. Create a note from one whenever the same shape repeats."</p>
                    </div>
                    <div class="pf-actions"><a class="pf-btn primary" href="/notes/new?kind=template"><span class="icon icon-sm">"add"</span>"New template"</a></div>
                </div>

                if template_list.is_empty() {
                    <div class="pf-empty page">
                        <span class="icon icon-lg muted">"content_copy"</span>
                        <div class="pf-empty-title">"No templates yet"</div>
                        <p class="pf-empty-copy">"Write a note with the structure you want, then use Save as template. Create a template named “Daily note” to prefill each day's note."</p>
                        <a class="pf-btn" href="/notes/new?kind=template">"Create a template"</a>
                    </div>
                } else {
                    <div class="pf-grid-2">
                        for entry in &template_list {
                            <div class="pf-card stack" style="gap:8px">
                                <div class="row between"><strong>(entry.title.as_str())</strong><span class="pf-badge">"template"</span></div>
                                <p class="small muted" style="margin:0;min-height:2.6em">(note_excerpt(entry))</p>
                                <div class="row between tiny muted"><span>(format!("{} words", word_count(&entry.content_md)))</span><span>(relative_time(entry.updated_at, now))</span></div>
                                <form method="post" action=(format!("/templates/{}/use", entry.id)) class="row wrap" style="gap:4px">
                                    <input class="pf-input" name="title" placeholder="New note title" required="true" maxlength="200" aria-label="New note title" style="min-width:150px">
                                    <select class="pf-select" name="folder_id" aria-label="Folder" style="width:auto">
                                        <option value="">"No folder"</option>
                                        for row in &rows {
                                            <option value=(row.id.to_string())>(row.name.as_str())</option>
                                        }
                                    </select>
                                    <button class="pf-btn sm" type="submit">"Use"</button>
                                </form>
                                <a class="tiny muted" href=(format!("/notes/{}", entry.id))>"Edit template →"</a>
                            </div>
                        }
                    </div>
                }

                <section class="pf-section">
                    <div class="pf-section-head"><div class="pf-section-title">"Daily note template"</div><span class="small muted">(if daily.is_some() { "active" } else { "not set" })</span></div>
                    <div class="pf-card small muted">
                        if daily.is_some() {
                            "Each day without a note creates one from “Daily note”. Placeholders {{date}} and {{title}} are replaced."
                        } else {
                            "No template named “Daily note” exists. Create one to control what appears in each new daily note."
                        }
                    </div>
                </section>
            </div>
            <aside class="pf-context">
                <div class="pf-context-head"><span>"TEMPLATES"</span><span class="tiny muted">(template_list.len())</span></div>
                <div class="pf-context-section"><h3>"Good templates"</h3><div class="pf-card compact small muted">"A daily note with three questions. A meeting note with attendees and decisions. A book note with quotes and takeaways."</div></div>
                <div class="pf-context-section"><h3>"Shortcuts"</h3><div class="pf-card compact stack" style="gap:6px"><a href="/notes" class="row small"><span class="icon icon-sm">"description"</span>"All notes"</a><a href="/daily" class="row small"><span class="icon icon-sm">"today"</span>"Today's daily note"</a></div></div>
            </aside>
        </div>
    })
}

#[route(POST "/(app)/templates/{template_id}/use")]
pub async fn use_template(cx: &Cx, Form(form): Form<UseTemplateForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let template: Option<Note> =
        sqlx::query_as("SELECT * FROM notes WHERE id=$1 AND user_id=$2 AND kind='template'")
            .bind(template_id(cx)?)
            .bind(user.id)
            .fetch_optional(pool)
            .await?;
    let Some(record) = template else {
        return Ok(see_other(flash_url(
            "/templates",
            None,
            Some("Template not found."),
        )));
    };
    let title = form.title.trim();
    if title.is_empty() {
        return Ok(see_other(flash_url(
            "/templates",
            None,
            Some("Name the new note."),
        )));
    }
    let markdown = record
        .content_md
        .replace("{{date}}", &today_for(user).format("%Y-%m-%d").to_string())
        .replace("{{title}}", title);
    match create_note(
        pool,
        user.id,
        title,
        "note",
        parse_uuid(form.folder_id.as_deref()),
        &markdown,
        None,
    )
    .await
    {
        Ok(entry) => Ok(see_other(format!("/notes/{}", entry.id))),
        Err(_) => Ok(see_other(flash_url(
            "/templates",
            None,
            Some("A note with that title already exists."),
        ))),
    }
}

#[route(GET "/(app)/daily")]
pub async fn daily_today(cx: &Cx) -> Result<SeeOther> {
    Ok(see_other(format!(
        "/daily/{}",
        today_for(current(cx)).format("%Y-%m-%d")
    )))
}

#[route(GET "/(app)/daily/{day}")]
pub async fn daily_on(cx: &Cx) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let date = NaiveDate::parse_from_str(day(cx)?.as_str(), "%Y-%m-%d")
        .map_err(|_| topcoat::router::error::not_found())?;
    if let Some(id) = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM notes WHERE user_id=$1 AND kind='daily' AND daily_date=$2",
    )
    .bind(user.id)
    .bind(date)
    .fetch_optional(pool)
    .await?
    {
        return Ok(see_other(format!("/notes/{id}")));
    }
    let template: Option<String> = sqlx::query_scalar(
        "SELECT content_md FROM notes WHERE user_id=$1 AND kind='template' AND lower(title)='daily note' LIMIT 1",
    )
    .bind(user.id)
    .fetch_optional(pool)
    .await?;
    let title = format!("Daily · {}", date.format("%Y-%m-%d"));
    let markdown = template
        .unwrap_or_default()
        .replace("{{date}}", &date.format("%Y-%m-%d").to_string())
        .replace("{{title}}", &title);
    match create_note(pool, user.id, &title, "daily", None, &markdown, Some(date)).await {
        Ok(entry) => Ok(see_other(format!("/notes/{}", entry.id))),
        Err(_) => Ok(see_other(flash_url(
            "/notes",
            None,
            Some("Could not open the daily note."),
        ))),
    }
}

#[route(GET "/(app)/api/wikilinks")]
pub async fn wikilinks(cx: &Cx) -> Result<Json<Vec<LinkPreview>>> {
    let pool = pool(cx);
    let user = current(cx);
    let query = query_value(cx, "q").unwrap_or_default();
    let like = format!("%{}%", query.chars().take(80).collect::<String>());
    let rows: Vec<(Uuid, String, String, String, Vec<String>)> = sqlx::query_as(
        "SELECT id, title, kind, content_md, tags FROM notes WHERE user_id=$1 AND title ILIKE $2
         ORDER BY is_pinned DESC, updated_at DESC LIMIT 12",
    )
    .bind(user.id)
    .bind(like)
    .fetch_all(pool)
    .await?;
    let items = rows
        .into_iter()
        .map(|(id, title, kind, content, tags)| LinkPreview {
            id: id.to_string(),
            title,
            kind,
            snippet: truncate_chars(content.trim(), 100),
            backlinks: 0,
            tags,
            href: format!("/notes/{id}"),
        })
        .collect();
    Ok(Json(items))
}

#[route(GET "/(app)/api/notes/{note_id}/preview")]
pub async fn preview(cx: &Cx) -> Result<(StatusCode, Json<Value>)> {
    let pool = pool(cx);
    let user = current(cx);
    let note: Option<Note> = sqlx::query_as("SELECT * FROM notes WHERE id=$1 AND user_id=$2")
        .bind(note_id(cx)?)
        .bind(user.id)
        .fetch_optional(pool)
        .await?;
    let Some(record) = note else {
        return Ok((
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Note not found." })),
        ));
    };
    let backlinks: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM note_links WHERE target_note_id=$1 AND user_id=$2",
    )
    .bind(record.id)
    .bind(user.id)
    .fetch_one(pool)
    .await?;
    let snippet = crate::views::common::strip_html(&record.content_html);
    Ok((
        StatusCode::OK,
        Json(json!({
            "id": record.id,
            "title": record.title,
            "kind": record.kind,
            "snippet": truncate_chars(snippet.trim(), 180),
            "backlinks": backlinks,
            "tags": record.tags,
            "href": format!("/notes/{}", record.id),
        })),
    ))
}
