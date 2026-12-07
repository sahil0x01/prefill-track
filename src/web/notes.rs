use chrono::Utc;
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
    views::{
        common::{
            flash_url, fmt_day, fmt_day_year, initials, query_value, relative_time, today_for,
            truncate_chars, trusted,
        },
        widgets::editor_toolbar,
    },
};

path_param!(note_id: Uuid else not_found);
path_param!(folder_id: Uuid else not_found);
path_param!(template_id: Uuid else not_found);

#[derive(Debug, Deserialize)]
pub struct CreateNoteForm {
    pub title: String,
    pub kind: Option<String>,
    pub folder_id: Option<String>,
    pub redirect: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct QuickNoteForm {
    pub kind: Option<String>,
    pub folder_id: Option<String>,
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

#[page("/(app)/notes")]
pub async fn notes(cx: &Cx) -> Result<impl View> {
    let _ = cx;
    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div>
                        <div class="pf-eyebrow">"Notes / Vault"</div>
                        <h1 class="pf-page-title display">"Notes"</h1>
                        <p class="pf-page-sub">"Select a note in the sidebar, or start a new one."</p>
                    </div>
                    <div class="pf-actions">
                        <form method="post" action="/notes/quick">
                            <input type="hidden" name="kind" value="note">
                            <button class="pf-btn primary" type="submit"><span class="icon icon-sm">"add"</span>"New note"</button>
                        </form>
                    </div>
                </div>

                <div class="pf-card pf-vault-empty">
                    <span class="icon icon-lg muted">"description"</span>
                    <div class="pf-vault-empty-title">"No note selected"</div>
                    <p class="pf-vault-empty-copy">"Open a note from the sidebar, create a blank note, or search the vault. Folders collapse in place, and right-clicking one lets you add a note or subfolder."</p>
                    <div class="row wrap" style="gap:6px">
                        <form method="post" action="/notes/quick">
                            <input type="hidden" name="kind" value="note">
                            <button class="pf-btn primary" type="submit"><span class="icon icon-sm">"edit_square"</span>"New note"</button>
                        </form>
                        <button class="pf-btn" type="button" data-create-folder="true"><span class="icon icon-sm">"create_new_folder"</span>"New folder"</button>
                        <a class="pf-btn ghost" href="/search"><span class="icon icon-sm">"search"</span>"Search notes"</a>
                    </div>
                    <div class="pf-vault-hints">
                        <span><span class="pf-kbd">"⌘K"</span>" search"</span>
                        <span><span class="pf-kbd">"⌘O"</span>" quick switcher"</span>
                        <span><span class="pf-kbd">"right-click"</span>" folder actions"</span>
                    </div>
                </div>
            </div>

            <aside class="pf-context" aria-label="Notes help">
                <div class="pf-context-head"><span>"VAULT"</span><span class="tiny muted">"one click away"</span></div>
                <div class="pf-context-section">
                    <h3>"How it works"</h3>
                    <div class="pf-card compact small muted">"The sidebar is the vault. Click a file to open it, click a folder to collapse it, use + to create a note, and right-click a folder for notes, subfolders, rename and delete."</div>
                </div>
                <div class="pf-context-section">
                    <h3>"Linking"</h3>
                    <div class="pf-card compact small muted">"Type [[Another note]] anywhere to link it. Links resolve by title and appear as backlinks in the other note."</div>
                </div>
                <div class="pf-context-section">
                    <h3>"Shortcuts"</h3>
                    <div class="pf-shortcut-grid">
                        <span>"Search"</span><span class="pf-kbd">"⌘K"</span>
                        <span>"Quick switcher"</span><span class="pf-kbd">"⌘O"</span>
                        <span>"New note"</span><span class="pf-kbd">"+"</span>
                    </div>
                </div>
            </aside>
        </div>
    })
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

#[route(POST "/(app)/notes/quick")]
pub async fn quick_create(cx: &Cx, Form(form): Form<QuickNoteForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let kind = match form.kind.as_deref() {
        Some("board") => "board",
        Some("template") => "template",
        _ => "note",
    };
    let base = match kind {
        "board" => "Untitled whiteboard",
        "template" => "Untitled template",
        _ => "Untitled note",
    };
    let folder_id = parse_uuid(form.folder_id.as_deref());
    let mut suffix = 1;
    loop {
        let title = if suffix == 1 {
            base.to_owned()
        } else {
            format!("{base} {suffix}")
        };
        match create_note(pool, user.id, &title, kind, folder_id, "", None).await {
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
                    format!("/boards/{}?new=1", entry.id)
                } else {
                    format!("/notes/{}?new=1", entry.id)
                };
                return Ok(see_other(destination));
            }
            Err(crate::services::notes::NoteError::DuplicateTitle) => {
                suffix += 1;
                if suffix > 100 {
                    return Ok(see_other(flash_url(
                        "/notes",
                        None,
                        Some("Could not find a free note title."),
                    )));
                }
            }
            Err(_) => {
                return Ok(see_other(flash_url(
                    "/notes",
                    None,
                    Some("Could not create the note."),
                )));
            }
        }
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
                        <a class="pf-btn ghost sm" href="/notes?kind=board">"Whiteboards"</a>
                    </div>
                </section>
            </div>
            <aside class="pf-context">
                <div class="pf-context-head"><span>"TIP"</span></div>
                <div class="pf-context-section"><h3>"Linking"</h3><div class="pf-card compact small muted">"Type [[Another note]] anywhere to link it. Links are resolved by title; this note will show up in the other note's backlinks."</div></div>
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
    let is_new = query_value(cx, "new").is_some();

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
                        <input class="pf-note-title-input" data-note-title="true" value=(record.title.as_str()) maxlength="200" aria-label="Note title" if is_new { data-select-title="true" }>
                        <div class="row wrap" style="gap:6px">
                            <span class="pf-badge">(record.kind.as_str())</span>
                            if record.is_pinned { <span class="pf-badge accent">"pinned"</span> }
                            for tag in &record.tags {
                                <span class="pf-tag">(format!("#{tag}"))</span>
                            }
                        </div>
                    </div>

                    editor_toolbar()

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
                        <form method="post" action="/notes/quick">
                            <input type="hidden" name="kind" value="board">
                            <button class="pf-btn ghost sm wide" type="submit"><span class="icon icon-sm">"add"</span>"New board"</button>
                        </form>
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

    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div>
                        <div class="pf-eyebrow"><a href="/notes">"Notes"</a><span>"/"</span><span>"Templates"</span></div>
                        <h1 class="pf-page-title display">"Templates"</h1>
                        <p class="pf-page-sub">"Starting points you control. Create a note from one whenever the same shape repeats."</p>
                    </div>
                    <div class="pf-actions">
                        <form method="post" action="/notes/quick">
                            <input type="hidden" name="kind" value="template">
                            <button class="pf-btn primary" type="submit"><span class="icon icon-sm">"add"</span>"New template"</button>
                        </form>
                    </div>
                </div>

                if template_list.is_empty() {
                    <div class="pf-empty page">
                        <span class="icon icon-lg muted">"content_copy"</span>
                        <div class="pf-empty-title">"No templates yet"</div>
                        <p class="pf-empty-copy">"Write a note with the structure you want, then use Save as template. Templates are ordinary notes you can reuse."</p>
                        <form method="post" action="/notes/quick">
                            <input type="hidden" name="kind" value="template">
                            <button class="pf-btn" type="submit">"Create a template"</button>
                        </form>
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

            </div>
            <aside class="pf-context">
                <div class="pf-context-head"><span>"TEMPLATES"</span><span class="tiny muted">(template_list.len())</span></div>
                <div class="pf-context-section"><h3>"Good templates"</h3><div class="pf-card compact small muted">"A meeting note with attendees and decisions. A book note with quotes and takeaways. A weekly review with three questions."</div></div>
                <div class="pf-context-section"><h3>"Shortcuts"</h3><div class="pf-card compact stack" style="gap:6px"><a href="/notes" class="row small"><span class="icon icon-sm">"description"</span>"Vault"</a><a href="/templates" class="row small"><span class="icon icon-sm">"content_copy"</span>"Templates"</a></div></div>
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
