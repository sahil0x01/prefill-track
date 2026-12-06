use chrono::NaiveDate;
use serde::Deserialize;
use sqlx::FromRow;
use topcoat::{
    Result,
    context::Cx,
    router::{Slot, layout, request},
    view::{View, component, view},
};
use uuid::Uuid;

use crate::{
    auth::current,
    models::{Area, SavedSearch, User},
    state::pool,
    views::common::{fmt_day, fmt_time, local_now, today_for, week_number},
    views::layout::{command_palette, quick_add_modal, search_palette, switcher_palette},
};

#[derive(Debug, Clone, FromRow)]
pub struct ProjectNav {
    pub id: Uuid,
    pub name: String,
    pub color: String,
    pub area_id: Option<Uuid>,
    pub area_name: Option<String>,
}

#[derive(Debug, Clone, FromRow)]
pub struct NoteNav {
    pub id: Uuid,
    pub title: String,
    pub kind: String,
    pub folder_id: Option<Uuid>,
    pub is_pinned: bool,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, FromRow)]
pub struct JournalNav {
    pub id: Uuid,
    pub name: String,
    pub color: String,
    pub is_locked: bool,
    pub entry_count: i64,
    pub last_entry: Option<NaiveDate>,
}

pub struct ShellData {
    pub inbox_count: i64,
    pub notes_count: i64,
    pub boards_count: i64,
    pub habits_count: i64,
    pub reading_count: i64,
    pub ideas_count: i64,
    pub projects: Vec<ProjectNav>,
    pub areas: Vec<Area>,
    pub folders: Vec<crate::models::Folder>,
    pub notes: Vec<NoteNav>,
    pub tags: Vec<(String, i64)>,
    pub journals: Vec<JournalNav>,
    pub saved_searches: Vec<SavedSearch>,
    pub today: NaiveDate,
}

impl ShellData {
    pub async fn load(cx: &Cx, user: &User) -> Result<Self> {
        let pool = pool(cx);
        let (inbox_count, notes_count, boards_count, habits_count, reading_count, ideas_count): (
            i64,
            i64,
            i64,
            i64,
            i64,
            i64,
        ) = sqlx::query_as(
            "SELECT
                (SELECT count(*) FROM inbox_items WHERE user_id = $1 AND status = 'open'),
                (SELECT count(*) FROM notes WHERE user_id = $1 AND kind IN ('note','daily','template')),
                (SELECT count(*) FROM notes WHERE user_id = $1 AND kind = 'board'),
                (SELECT count(*) FROM habits WHERE user_id = $1 AND active),
                (SELECT count(*) FROM books WHERE user_id = $1 AND status = 'reading'),
                (SELECT count(*) FROM ideas WHERE user_id = $1 AND status = 'active')",
        )
        .bind(user.id)
        .fetch_one(pool)
        .await?;

        let projects: Vec<ProjectNav> = sqlx::query_as(
            "SELECT p.id, p.name, p.color, p.area_id, a.name AS area_name
             FROM projects p LEFT JOIN areas a ON a.id = p.area_id
             WHERE p.user_id = $1 AND p.status = 'active'
             ORDER BY a.sort_order, a.name, p.sort_order, p.name",
        )
        .bind(user.id)
        .fetch_all(pool)
        .await?;

        let areas: Vec<Area> =
            sqlx::query_as("SELECT * FROM areas WHERE user_id = $1 ORDER BY sort_order, name")
                .bind(user.id)
                .fetch_all(pool)
                .await?;

        let folders: Vec<crate::models::Folder> = sqlx::query_as(
            "SELECT * FROM folders WHERE user_id = $1 ORDER BY sort_order, lower(name)",
        )
        .bind(user.id)
        .fetch_all(pool)
        .await?;

        let notes: Vec<NoteNav> = sqlx::query_as(
            "SELECT id, title, kind, folder_id, is_pinned, tags
             FROM notes WHERE user_id = $1 AND kind IN ('note','board','daily','template')
             ORDER BY is_pinned DESC, lower(title) LIMIT 300",
        )
        .bind(user.id)
        .fetch_all(pool)
        .await?;

        let tags: Vec<(String, i64)> = sqlx::query_as(
            "SELECT tag, count(*) FROM notes, unnest(tags) AS tag
             WHERE user_id = $1 GROUP BY tag ORDER BY count(*) DESC, tag LIMIT 10",
        )
        .bind(user.id)
        .fetch_all(pool)
        .await?;

        let journals: Vec<JournalNav> = sqlx::query_as(
            "SELECT j.id, j.name, j.color, j.is_locked,
                    count(e.id)::bigint AS entry_count, max(e.entry_date) AS last_entry
             FROM journals j
             LEFT JOIN journal_entries e ON e.journal_id = j.id AND e.user_id = $1
             WHERE j.user_id = $1
             GROUP BY j.id ORDER BY j.sort_order, lower(j.name)",
        )
        .bind(user.id)
        .fetch_all(pool)
        .await?;

        let saved_searches: Vec<SavedSearch> = sqlx::query_as(
            "SELECT * FROM saved_searches WHERE user_id = $1 ORDER BY created_at DESC LIMIT 12",
        )
        .bind(user.id)
        .fetch_all(pool)
        .await?;

        Ok(Self {
            inbox_count,
            notes_count,
            boards_count,
            habits_count,
            reading_count,
            ideas_count,
            projects,
            areas,
            folders,
            notes,
            tags,
            journals,
            saved_searches,
            today: today_for(user),
        })
    }
}

pub fn path(cx: &Cx) -> &str {
    request::uri(cx).path()
}

pub fn section(path: &str) -> &'static str {
    if path == "/" {
        "home"
    } else if path.starts_with("/inbox")
        || path.starts_with("/projects")
        || path.starts_with("/habits")
        || path.starts_with("/library")
        || path.starts_with("/books")
        || path.starts_with("/ideas")
        || path.starts_with("/record")
        || path.starts_with("/review")
    {
        "track"
    } else if path.starts_with("/notes")
        || path.starts_with("/daily")
        || path.starts_with("/templates")
    {
        "notes"
    } else if path.starts_with("/journal") {
        "journal"
    } else if path.starts_with("/search") {
        "search"
    } else if path.starts_with("/graph") {
        "graph"
    } else if path.starts_with("/settings") {
        "settings"
    } else {
        "home"
    }
}

pub fn breadcrumb(path: &str) -> (&'static str, String) {
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    match parts.as_slice() {
        [] => ("Track", "Today".into()),
        ["inbox", ..] => ("Track", "Inbox".into()),
        ["projects"] => ("Track", "Projects".into()),
        ["projects", _] => ("Track", "Project".into()),
        ["habits"] => ("Track", "Habits".into()),
        ["habits", _] => ("Track", "Habit".into()),
        ["library"] => ("Track", "Library".into()),
        ["books", _] => ("Track", "Book".into()),
        ["ideas"] => ("Track", "Ideas".into()),
        ["record"] => ("Track", "Record".into()),
        ["review"] => ("Track", "Weekly review".into()),
        ["notes"] => ("Notes", "All notes".into()),
        ["notes", "new"] => ("Notes", "New note".into()),
        ["notes", _] => ("Notes", "Note".into()),
        ["daily", ..] => ("Notes", "Daily note".into()),
        ["templates", ..] => ("Notes", "Templates".into()),
        ["search"] => ("Search", "Search".into()),
        ["graph"] => ("Graph", "Graph view".into()),
        ["journal"] => ("Journal", "Journals".into()),
        ["journal", "new"] => ("Journal", "New entry".into()),
        ["journal", "timeline"] => ("Journal", "Timeline".into()),
        ["journal", "entry", ..] => ("Journal", "Entry".into()),
        ["journal", _] => ("Journal", "Journal".into()),
        ["settings"] => ("Settings", "Settings".into()),
        _ => ("prefill", "Not found".into()),
    }
}

pub fn page_meta(cx: &Cx) -> (&'static str, String, &'static str) {
    let current_path = path(cx);
    let (space, title) = breadcrumb(current_path);
    (space, title, section(current_path))
}

pub fn is_active(path: &str, href: &str, exact: bool) -> bool {
    if exact {
        path == href
    } else if href == "/" {
        path == "/"
    } else {
        path == href || path.starts_with(&format!("{href}/"))
    }
}

pub fn query_flash(cx: &Cx) -> (Option<String>, Option<String>) {
    #[derive(Deserialize, Default)]
    struct Flash {
        toast: Option<String>,
        error: Option<String>,
    }
    let flash: Flash = crate::views::common::query(cx);
    (flash.toast, flash.error)
}

#[component]
async fn nav_link(
    cx: &Cx,
    #[into] href: String,
    icon: &str,
    label: &str,
    count: Option<i64>,
    active: bool,
) -> Result<impl View> {
    let class = if active {
        "pf-nav-link active"
    } else {
        "pf-nav-link"
    };
    let count_class = if count.unwrap_or(0) > 0 && label == "Inbox" {
        "count accent"
    } else {
        "count"
    };
    Ok(view! {
        <a href=(href) class=(class) if active { aria-current="page" }>
            <span class="left">
                <span class="icon icon-sm">(icon)</span>
                <span>(label)</span>
            </span>
            if let Some(count) = count {
                <span class=(count_class)>(count)</span>
            }
        </a>
    })
}

#[component]
async fn rail_link(
    cx: &Cx,
    #[into] href: String,
    icon: &str,
    label: &str,
    active: bool,
) -> Result<impl View> {
    let class = if active { "pf-rail-link active" } else { "pf-rail-link" };
    Ok(view! {
        <a href=(href) class=(class) title=(label) aria-label=(label) if active { aria-current="page" }>
            <span class="icon">(icon)</span>
        </a>
    })
}

#[component]
async fn sidebar_note_row(
    cx: &Cx,
    note: &NoteNav,
    path: &str,
) -> Result<impl View> {
    let href = if note.kind == "board" {
        format!("/notes/{}", note.id)
    } else {
        format!("/notes/{}", note.id)
    };
    let class = if path == href {
        "pf-tree-row active"
    } else {
        "pf-tree-row"
    };
    let icon = match note.kind.as_str() {
        "board" => "dashboard",
        "template" => "content_copy",
        "daily" => "today",
        _ => "description",
    };
    Ok(view! {
        <a href=(href) class=(class) title=(note.title.to_owned())>
            <span class="icon">(icon)</span>
            <span class="truncate">(note.title.to_owned())</span>
            if note.is_pinned {
                <span class="icon" style="font-size:12px;margin-left:auto">"push_pin"</span>
            }
        </a>
    })
}

#[component]
async fn track_sidebar(cx: &Cx, data: &ShellData, path: &str) -> Result<impl View> {
    Ok(view! {
        <div class="pf-sidebar-group">
            <div class="pf-sidebar-head">
                <span>"TRACK"</span>
                <span class="sub">(format!("W{} · {}", week_number(data.today), data.today.format("%Y")))</span>
            </div>
            <nav class="pf-nav" aria-label="Track">
                nav_link(href: "/", icon: "today", label: "Today", count: None, active: path == "/")
                nav_link(href: "/inbox", icon: "inbox", label: "Inbox", count: Some(data.inbox_count), active: path.starts_with("/inbox"))
                nav_link(href: "/activity", icon: "history", label: "Record", count: None, active: path.starts_with("/activity"))
                nav_link(href: "/review", icon: "calendar_view_week", label: "Weekly review", count: None, active: path.starts_with("/review"))
            </nav>
        </div>
        <div class="pf-sidebar-group">
            <div class="pf-sidebar-label">"Projects"</div>
            <nav class="pf-nav" aria-label="Projects">
                nav_link(href: "/projects", icon: "folder_open", label: "All projects", count: Some(data.projects.len() as i64), active: path == "/projects")
                if data.areas.is_empty() && data.projects.is_empty() {
                    <div class="pf-empty-mini">"No areas yet. Create an area on the Projects page."</div>
                }
                for area in &data.areas {
                    <div class="pf-nav-link" style="min-height:24px;color:#a3a3a3">
                        <span class="left">
                            <span class=(format!("pf-dot {}", area.color))></span>
                            <span>(area.name.to_owned())</span>
                        </span>
                    </div>
                    for project in data.projects.iter().filter(|p| p.area_id == Some(area.id)) {
                        <a
                            href=(format!("/projects/{}", project.id))
                            class=(if path == format!("/projects/{}", project.id) {"pf-nav-link pf-nav-sub active"} else {"pf-nav-link pf-nav-sub"})
                        >
                            <span class="left">
                                <span class=(format!("pf-dot {}", project.color))></span>
                                <span class="truncate">(project.name.to_owned())</span>
                            </span>
                        </a>
                    }
                }
                for project in data.projects.iter().filter(|p| p.area_id.is_none()) {
                    <a
                        href=(format!("/projects/{}", project.id))
                        class=(if path == format!("/projects/{}", project.id) {"pf-nav-link pf-nav-sub active"} else {"pf-nav-link pf-nav-sub"})
                    >
                        <span class="left">
                            <span class=(format!("pf-dot {}", project.color))></span>
                            <span class="truncate">(project.name.to_owned())</span>
                        </span>
                    </a>
                }
                <a href="/projects?new=1" class="pf-nav-link pf-nav-sub">
                    <span class="left"><span class="icon icon-sm">"add"</span><span>"New project"</span></span>
                </a>
            </nav>
        </div>
        <div class="pf-sidebar-group">
            <div class="pf-sidebar-label">"Life"</div>
            <nav class="pf-nav" aria-label="Life">
                nav_link(href: "/habits", icon: "check_box", label: "Habits", count: Some(data.habits_count), active: path.starts_with("/habits"))
                nav_link(href: "/library", icon: "book_2", label: "Library", count: Some(data.reading_count), active: path.starts_with("/library") || path.starts_with("/books"))
                nav_link(href: "/ideas", icon: "lightbulb", label: "Ideas", count: Some(data.ideas_count), active: path.starts_with("/ideas"))
            </nav>
        </div>
        <div class="pf-sidebar-group">
            <div class="pf-sidebar-label">"Shortcuts"</div>
            <div class="pf-shortcut-grid">
                <span>"Search"</span><span class="pf-kbd">"⌘K"</span>
                <span>"Quick switcher"</span><span class="pf-kbd">"⌘O"</span>
                <span>"Quick add"</span><span class="pf-kbd">"q"</span>
            </div>
        </div>
    })
}

#[component]
async fn notes_sidebar(cx: &Cx, data: &ShellData, path: &str) -> Result<impl View> {
    let root_notes: Vec<&NoteNav> = data
        .notes
        .iter()
        .filter(|n| n.folder_id.is_none() && n.kind != "daily")
        .collect();
    Ok(view! {
        <div class="pf-sidebar-group">
            <div class="pf-sidebar-head">
                <span>"VAULT"</span>
                <a href="/notes/new" class="pf-btn ghost icon-only sm" title="New note" aria-label="New note">
                    <span class="icon icon-sm">"edit_square"</span>
                </a>
            </div>
            <nav class="pf-nav" aria-label="Vault">
                nav_link(href: "/notes", icon: "description", label: "All notes", count: Some(data.notes_count), active: path == "/notes" || (path.starts_with("/notes/") && path != "/notes/new"))
                nav_link(href: "/daily", icon: "today", label: "Daily note", count: None, active: path.starts_with("/daily"))
                nav_link(href: "/templates", icon: "content_copy", label: "Templates", count: None, active: path.starts_with("/templates"))
                nav_link(href: "/notes?kind=board", icon: "dashboard", label: "Whiteboards", count: Some(data.boards_count), active: false)
            </nav>
        </div>
        <div class="pf-sidebar-group">
            <div class="pf-sidebar-label">"Folders"</div>
            <div class="pf-tree">
                for folder in &data.folders {
                    <details class="pf-tree-folder" open="true">
                        <summary class="pf-tree-row folder">
                            <span class="icon">"folder"</span>
                            <span class="truncate">(folder.name.to_owned())</span>
                            <span class="count right">(data.notes.iter().filter(|n| n.folder_id == Some(folder.id)).count())</span>
                        </summary>
                        for note in data.notes.iter().filter(|n| n.folder_id == Some(folder.id)) {
                            <div class="pf-tree-indent">
                                sidebar_note_row(note: note, path: path)
                            </div>
                        }
                    </details>
                }
                if root_notes.is_empty() && data.folders.is_empty() {
                    <div class="pf-empty-mini">"This vault is empty. Start a note."</div>
                }
                for note in root_notes {
                    sidebar_note_row(note: note, path: path)
                }
            </div>
        </div>
        if !data.tags.is_empty() {
            <div class="pf-sidebar-group">
                <div class="pf-sidebar-label">"Tags"</div>
                <div class="row wrap">
                    for (tag, count) in &data.tags {
                        <a href=(format!("/notes?tag={}", urlencoding::encode(tag))) class="pf-chip">
                            <span>"#"</span>(tag)<span class="muted">(count)</span>
                        </a>
                    }
                </div>
            </div>
        }
        <div class="pf-sidebar-group">
            <div class="pf-sidebar-label">"New"</div>
            <nav class="pf-nav">
                <a href="/notes/new" class="pf-nav-link"><span class="left"><span class="icon icon-sm">"description"</span>"New note"</span></a>
                <a href="/notes/new?kind=board" class="pf-nav-link"><span class="left"><span class="icon icon-sm">"dashboard"</span>"New whiteboard"</span></a>
                <a href="/templates" class="pf-nav-link"><span class="left"><span class="icon icon-sm">"content_copy"</span>"From template"</span></a>
            </nav>
        </div>
    })
}

#[component]
async fn journal_sidebar(cx: &Cx, data: &ShellData, path: &str) -> Result<impl View> {
    Ok(view! {
        <div class="pf-sidebar-group">
            <div class="pf-sidebar-head">
                <span>"JOURNALS"</span>
                <span class="sub">(data.journals.len())</span>
            </div>
            <nav class="pf-nav" aria-label="Journals">
                nav_link(href: "/journal", icon: "menu_book", label: "All journals", count: None, active: path == "/journal")
                nav_link(href: "/journal/timeline", icon: "calendar_month", label: "Timeline", count: None, active: path.starts_with("/journal/timeline"))
                <a href="/journal/new" class="pf-nav-link">
                    <span class="left"><span class="icon icon-sm">"add"</span>"New entry"</span>
                </a>
            </nav>
        </div>
        <div class="pf-sidebar-group">
            <div class="pf-sidebar-label">"Private journals"</div>
            for journal in &data.journals {
                <a href=(format!("/journal/{}", journal.id)) class=(if path == format!("/journal/{}", journal.id) {"pf-nav-link active"} else {"pf-nav-link"})>
                    <span class="left">
                        <span class=(format!("pf-dot {}", journal.color))></span>
                        <span class="truncate">(journal.name.to_owned())</span>
                    </span>
                    <span class="row" style="gap:4px">
                        if journal.is_locked {
                            <span class="icon" style="font-size:12px">"lock"</span>
                        }
                        <span class="count">(journal.entry_count)</span>
                    </span>
                </a>
            }
            if data.journals.is_empty() {
                <div class="pf-empty-mini">"No journals yet. Create one from Journal."</div>
            }
        </div>
        <div class="pf-sidebar-group">
            <div class="pf-sidebar-label">"Today"</div>
            <div class="pf-card compact">
                <div class="row between">
                    <span class="small">(fmt_day(data.today))</span>
                    <span class="tiny muted">(format!("W{}", week_number(data.today)))</span>
                </div>
                <div class="muted small" style="margin-top:6px">"A private page for the day. Encrypted at rest."</div>
                <a href="/journal/new" class="pf-btn sm" style="margin-top:8px;width:100%">
                    <span class="icon icon-sm">"edit"</span>"Write today's entry"
                </a>
            </div>
        </div>
        <div class="pf-sidebar-group">
            <div class="pf-sidebar-label">"Encryption"</div>
            <div class="row small muted"><span class="pf-dot dot-green"></span>"AES-256-GCM at rest"</div>
            <div class="hint">"Journal bodies are encrypted in PostgreSQL. Server-side keys are used for search and export."</div>
        </div>
    })
}

#[component]
async fn search_sidebar(cx: &Cx, data: &ShellData, path: &str) -> Result<impl View> {
    Ok(view! {
        <div class="pf-sidebar-group">
            <div class="pf-sidebar-head"><span>"SEARCH"</span></div>
            <nav class="pf-nav">
                nav_link(href: "/search", icon: "search", label: "Full-text search", count: None, active: path == "/search")
                nav_link(href: "/graph", icon: "hub", label: "Graph view", count: None, active: false)
            </nav>
        </div>
        <div class="pf-sidebar-group">
            <div class="pf-sidebar-label">"Saved searches"</div>
            for saved in &data.saved_searches {
                <a href=(format!("/search?q={}", urlencoding::encode(&saved.query))) class="pf-nav-link">
                    <span class="left"><span class="icon icon-sm">"bookmark"</span><span class="truncate">(saved.name.clone())</span></span>
                </a>
            }
            if data.saved_searches.is_empty() {
                <div class="pf-empty-mini">"No saved searches. Save one from the results page."</div>
            }
        </div>
        <div class="pf-sidebar-group">
            <div class="pf-sidebar-label">"Operators"</div>
            <div class="stack small muted">
                <div><span class="pf-code">"tag:rust"</span>" notes tagged rust"</div>
                <div><span class="pf-code">"path:Learning"</span>" restrict to a folder"</div>
                <div><span class="pf-code">"kind:board"</span>" whiteboards only"</div>
                <div><span class="pf-code">"\"quoted phrase\""</span>" exact words"</div>
                <div><span class="pf-code">"/(memory|kv) cache/"</span>" regex"</div>
            </div>
        </div>
        <div class="pf-sidebar-group">
            <div class="pf-sidebar-label">"Shortcuts"</div>
            <div class="pf-shortcut-grid">
                <span>"Search"</span><span class="pf-kbd">"⌘K"</span>
                <span>"Quick switcher"</span><span class="pf-kbd">"⌘O"</span>
            </div>
        </div>
    })
}

#[component]
async fn graph_sidebar(cx: &Cx, data: &ShellData, path: &str) -> Result<impl View> {
    let _ = path;
    Ok(view! {
        <div class="pf-sidebar-group">
            <div class="pf-sidebar-head"><span>"GRAPH"</span></div>
            <div class="stack small muted">
                <div class="row"><span class="pf-dot dot-blue"></span>"Notes"(data.notes_count)</div>
                <div class="row"><span class="pf-dot dot-amber"></span>"Whiteboards"(data.boards_count)</div>
                <div class="row"><span class="pf-dot dot-purple"></span>"Journal entries"</div>
                <div class="row"><span class="pf-dot dot-cyan"></span>"Books"</div>
            </div>
        </div>
        <div class="pf-sidebar-group">
            <div class="pf-sidebar-label">"How it works"</div>
            <div class="small muted">"Every [[wikilink]] becomes an edge. The layout is drawn in your browser; no graph data leaves the server."</div>
        </div>
        <div class="pf-sidebar-group">
            <div class="pf-sidebar-label">"Jump to"</div>
            <nav class="pf-nav">
                <a href="/notes" class="pf-nav-link"><span class="left"><span class="icon icon-sm">"description"</span>"All notes"</span></a>
                <a href="/search" class="pf-nav-link"><span class="left"><span class="icon icon-sm">"search"</span>"Search"</span></a>
            </nav>
        </div>
    })
}

#[component]
async fn settings_sidebar(cx: &Cx, _data: &ShellData, path: &str) -> Result<impl View> {
    let _ = path;
    Ok(view! {
        <div class="pf-sidebar-group">
            <div class="pf-sidebar-head"><span>"SETTINGS"</span><span class="sub">"v1.4.0"</span></div>
            <div class="pf-settings-nav">
                <a href="/settings#account">"Account"</a>
                <a href="/settings#preferences">"Preferences"</a>
                <a href="/settings#editor">"Editor"</a>
                <a href="/settings#files">"Files & links"</a>
                <a href="/settings#journal">"Journal"</a>
                <a href="/settings#reminders">"Reminders"</a>
                <a href="/settings#hotkeys">"Hotkeys"</a>
                <a href="/settings#data">"Data & encryption"</a>
            </div>
        </div>
        <div class="pf-sidebar-group">
            <div class="pf-sidebar-label">"Account"</div>
            <div class="small muted">(current(cx).email.to_owned())</div>
            <form method="post" action="/logout">
                <button class="pf-btn sm" type="submit" style="margin-top:6px">"Sign out"</button>
            </form>
        </div>
    })
}

#[component]
pub async fn sidebar(cx: &Cx, data: &ShellData) -> Result<impl View> {
    let path = path(cx);
    let section = section(path);
    Ok(view! {
        <aside class="pf-sidebar" id="pf-sidebar" aria-label="Workspace sidebar">
            match section {
                "notes" => notes_sidebar(data: data, path: path),
                "journal" => journal_sidebar(data: data, path: path),
                "search" => search_sidebar(data: data, path: path),
                "graph" => graph_sidebar(data: data, path: path),
                "settings" => settings_sidebar(_data: data, path: path),
                _ => track_sidebar(data: data, path: path),
            }
        </aside>
    })
}

fn nav_icon_for(path: &str) -> &'static str {
    if path.starts_with("/notes") || path.starts_with("/daily") || path.starts_with("/templates") {
        "description"
    } else if path.starts_with("/journal") {
        "menu_book"
    } else if path.starts_with("/search") {
        "search"
    } else if path.starts_with("/graph") {
        "hub"
    } else if path.starts_with("/settings") {
        "settings"
    } else if path.starts_with("/habits") {
        "check_box"
    } else if path.starts_with("/library") || path.starts_with("/books") {
        "book_2"
    } else if path.starts_with("/ideas") {
        "lightbulb"
    } else if path.starts_with("/record") {
        "history"
    } else if path.starts_with("/review") {
        "calendar_view_week"
    } else if path.starts_with("/inbox") {
        "inbox"
    } else if path.starts_with("/projects") {
        "folder_open"
    } else {
        "today"
    }
}

#[layout("/(app)")]
pub async fn app_layout(cx: &Cx, slot: Slot<'_>) -> Result<impl View> {
    let user = current(cx);
    let data = ShellData::load(cx, user).await?;
    let current_path = path(cx);
    let (space, title) = breadcrumb(current_path);
    let (toast, error) = query_flash(cx);
    Ok(view! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                (crate::views::layout::document_head(&format!("{space} / {title}")))
            </head>
            <body class="pf-app" data-page-title=(title) data-page-space=(space)>
                <a href="#main" class="skip-link">"Skip to content"</a>
                <div class="pf-workspace">
                    ribbon(data: &data)
                    sidebar(data: &data)
                    <div class="pf-main-col">
                        topbar(data: &data)
                        <main id="main" class="pf-main-scroll" tabindex="-1">
                            (slot)
                        </main>
                    </div>
                </div>
                footer()
                if toast.is_some() || error.is_some() {
                    <div class="pf-toast-stack" id="pf-toasts" aria-live="polite">
                        if let Some(error) = &error {
                            <div class="pf-toast" role="alert" data-auto-dismiss="5000">
                                <span class="icon icon-sm danger">"error"</span>
                                <span class="grow">(error)</span>
                                <button class="pf-btn ghost icon-only sm" type="button" data-dismiss-toast="true" aria-label="Dismiss">
                                    <span class="icon icon-xs">"close"</span>
                                </button>
                            </div>
                        }
                        if let Some(toast) = &toast {
                            <div class="pf-toast" role="status" data-auto-dismiss="4000">
                                <span class="icon icon-sm success">"check_circle"</span>
                                <span class="grow">(toast)</span>
                                <button class="pf-btn ghost icon-only sm" type="button" data-dismiss-toast="true" aria-label="Dismiss">
                                    <span class="icon icon-xs">"close"</span>
                                </button>
                            </div>
                        }
                    </div>
                }
                quick_add_modal()
                command_palette()
                search_palette()
                switcher_palette()
                <div id="pf-preview" class="pf-preview-card" hidden="true"></div>
                <div id="pf-confirm-root"></div>
                <form id="pf-logout-form" method="post" action="/logout" hidden="true"></form>
            </body>
        </html>
    })
}

#[component]
pub async fn ribbon(cx: &Cx, data: &ShellData) -> Result<impl View> {
    let _ = data;
    let path = path(cx);
    let section = section(path);
    let user = current(cx);
    let initials = crate::views::common::initials(&user.email, &user.display_name);
    Ok(view! {
        <nav class="pf-ribbon" aria-label="Workspace">
            <div class="pf-rail">
                <a href="/" class="pf-rail-logo" title="prefill" aria-label="prefill home">"p_"</a>
                rail_link(href: "/", icon: "home", label: "Home", active: path == "/")
                rail_link(href: "/inbox", icon: "checklist", label: "Track", active: section == "track")
                rail_link(href: "/notes", icon: "description", label: "Notes", active: section == "notes")
                rail_link(href: "/journal", icon: "menu_book", label: "Journal", active: section == "journal")
                rail_link(href: "/search", icon: "search", label: "Search", active: section == "search")
                rail_link(href: "/graph", icon: "hub", label: "Graph", active: section == "graph")
            </div>
            <div class="pf-rail-bottom">
                <div class="pf-rail-sep"></div>
                rail_link(href: "/settings", icon: "settings", label: "Settings", active: section == "settings")
                <details class="pf-dropdown">
                    <summary class="pf-rail-link" title="Account" aria-label="Account">
                        <span class="icon">"person"</span>
                    </summary>
                    <div class="pf-menu" style="right:auto;left:40px;bottom:0;top:auto">
                        <div class="pf-palette-group" style="padding:6px 8px">
                            <div style="color:#f5f5f5;text-transform:none;letter-spacing:0">(user.display_name.to_owned())</div>
                            <div style="text-transform:none;letter-spacing:0;color:#a3a3a3">(user.email.to_owned())</div>
                        </div>
                        <div class="sep"></div>
                        <a href="/settings"><span class="icon icon-sm">"settings"</span>"Account settings"</a>
                        <a href="/settings#hotkeys"><span class="icon icon-sm">"keyboard"</span>"Keyboard shortcuts"</a>
                        <div class="sep"></div>
                        <form method="post" action="/logout">
                            <button type="submit" class="danger"><span class="icon icon-sm">"logout"</span>"Sign out"</button>
                        </form>
                        <div class="pf-palette-group" style="text-transform:none;letter-spacing:0;color:#525252">(initials)</div>
                    </div>
                </details>
            </div>
        </nav>
    })
}

#[component]
pub async fn topbar(cx: &Cx, data: &ShellData) -> Result<impl View> {
    let path = path(cx);
    let (space, title) = breadcrumb(path);
    let user = current(cx);
    let local = local_now(user);
    Ok(view! {
        <header class="pf-topbar">
            <div class="row" style="gap:8px;min-width:0">
                <button class="pf-btn ghost icon-only sm pf-sidebar-toggle" type="button" data-toggle-sidebar="true" title="Toggle sidebar" aria-label="Toggle sidebar" style="display:none">
                    <span class="icon">"menu"</span>
                </button>
                <div class="pf-breadcrumb" id="pf-breadcrumb" data-space=(space)>
                    <span>"prefill"</span>
                    <span class="dim">"/"</span>
                    <span>(space)</span>
                    <span class="dim">"/"</span>
                    <strong data-crumb-title="true">(title.clone())</strong>
                </div>
            </div>
            <div class="pf-topbar-actions">
                <button class="pf-btn ghost sm pf-search" type="button" data-open-search="true" title="Search · ⌘K">
                    <span class="icon icon-sm">"search"</span>
                    <span>"Search…"</span>
                    <span class="pf-kbd">"⌘K"</span>
                </button>
                <button class="pf-btn sm" type="button" data-open-quick-add="true" title="Quick add · q">
                    <span class="icon icon-sm">"add"</span>
                    <span class="pf-quick-label">"Quick add"</span>
                    <span class="pf-kbd">"q"</span>
                </button>
                <button class="pf-btn ghost icon-only sm" type="button" data-toggle-context="true" title="Show details · [" aria-label="Toggle details">
                    <span class="icon">"right_panel_open"</span>
                </button>
                <span class="tiny muted nowrap" title="Server time">(fmt_time(local.time()))</span>
            </div>
        </header>
        <div class="pf-tabbar" id="pf-tabs" data-current-path=(path) data-current-title=(title.clone()) data-current-icon=(nav_icon_for(path))>
            <div class="pf-tab active" data-tab-current="true">
                <a class="pf-tab-link" href=(path)>
                    <span class="icon icon-xs">(nav_icon_for(path))</span>
                    <span class="tab-label truncate">(title)</span>
                </a>
                <button type="button" class="tab-close" aria-label="Close tab">
                    <span class="icon icon-xs">"close"</span>
                </button>
            </div>
            <button class="pf-tab-new" type="button" data-open-switcher="true" title="Open a tab · ⌘O" aria-label="Open a tab">
                <span class="icon icon-xs">"add"</span>
            </button>
            <span class="pf-muted small tab-inbox" style="margin-left:auto;padding:0 10px;display:flex;align-items:center">
                (data.inbox_count) " in inbox"
            </span>
        </div>
    })
}

#[component]
pub async fn footer(cx: &Cx) -> Result<impl View> {
    let user = current(cx);
    let today = today_for(user);
    Ok(view! {
        <footer class="pf-status">
            <div class="left">
                <span id="pf-connectivity" class="success">"● connected"</span>
                <span class="pf-save-state" id="pf-save-state" aria-live="polite">"ready"</span>
                <span id="pf-word-count" class="muted"></span>
            </div>
            <div class="right">
                <span class="muted">"PostgreSQL · encrypted journal at rest"</span>
                <span class="muted">"prefill v1.4.0"</span>
                <span class="muted">(fmt_day(today))</span>
            </div>
        </footer>
    })
}
