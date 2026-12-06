use std::collections::HashMap;

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{
        content::{Form, Json},
        error::{SeeOther, see_other},
        page, path_param, route,
    },
    view::{View, view},
};
use uuid::Uuid;

use crate::{
    auth::current,
    models::SavedSearch,
    services::search::{SearchHit, search},
    state::pool,
    views::common::{flash_url, query_value},
};

path_param!(search_id: Uuid else not_found);

#[derive(Debug, Deserialize)]
pub struct SaveSearchForm {
    pub name: String,
    pub query: String,
}

const GROUPS: [(&str, &str); 9] = [
    ("note", "Notes"),
    ("board", "Boards"),
    ("journal", "Journal"),
    ("book", "Books"),
    ("project", "Projects"),
    ("task", "Tasks"),
    ("idea", "Ideas"),
    ("habit", "Habits"),
    ("inbox", "Inbox"),
];

#[page("/(app)/search")]
pub async fn search_page(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let query = query_value(cx, "q").unwrap_or_default();
    let kind = query_value(cx, "kind").unwrap_or_default();
    let hits: Vec<SearchHit> = if query.trim().is_empty() {
        Vec::new()
    } else {
        search(pool, user.id, &query, 60).await?
    };
    let filtered: Vec<SearchHit> = hits
        .iter()
        .filter(|hit| kind.is_empty() || hit.kind == kind)
        .cloned()
        .collect();
    let mut counts: HashMap<String, i64> = HashMap::new();
    for hit in &hits {
        *counts.entry(hit.kind.clone()).or_insert(0) += 1;
    }
    let saved: Vec<SavedSearch> = sqlx::query_as(
        "SELECT * FROM saved_searches WHERE user_id=$1 ORDER BY created_at DESC LIMIT 30",
    )
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    let note_titles: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, title FROM notes WHERE user_id=$1 ORDER BY updated_at DESC LIMIT 6",
    )
    .bind(user.id)
    .fetch_all(pool)
    .await?;

    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div>
                        <div class="pf-eyebrow">"Search / Everything"</div>
                        <h1 class="pf-page-title display">"Search"</h1>
                        <p class="pf-page-sub">"Notes and their full text, tasks, projects, books, ideas, habits and journal dates. Journal bodies stay encrypted and unindexed."</p>
                    </div>
                    <div class="pf-actions"><a class="pf-btn" href="/graph"><span class="icon icon-sm">"hub"</span>"Graph view"</a></div>
                </div>

                <form method="get" action="/search" class="pf-search-big">
                    <span class="icon">"search"</span>
                    <input name="q" value=(query.as_str()) placeholder="Search everything…" aria-label="Search" autofocus="true" maxlength="200">
                    if !kind.is_empty() {
                        <input type="hidden" name="kind" value=(kind.as_str())>
                    }
                    <button class="pf-btn primary" type="submit">"Search"</button>
                </form>

                if query.trim().is_empty() {
                    <section class="pf-card">
                        <div class="pf-card-head"><span class="pf-card-title">"Start with a word"</span></div>
                        <p class="small muted">"Search matches note titles, note bodies and tags; task titles and notes; project names; book titles, authors and reviews; idea text; habit names; inbox captures; and journal dates. Journals are searched by date only."</p>
                        <div class="pf-divider"></div>
                        <h3 class="small">"Saved searches"</h3>
                        if saved.is_empty() {
                            <p class="small muted" style="margin:0">"No saved searches. Run a query, then save it for one-click access."</p>
                        } else {
                            <div class="row wrap" style="gap:4px">
                                for saved_search in &saved {
                                    <a class="pf-tag" href=(format!("/search?q={}", urlencode(&saved_search.query)))>(saved_search.name.as_str())</a>
                                }
                            </div>
                        }
                        <div class="pf-divider"></div>
                        <h3 class="small">"Recently edited notes"</h3>
                        <div class="row wrap" style="gap:4px">
                            for (id, title) in &note_titles {
                                <a class="pf-tag" href=(format!("/notes/{id}"))>(title.as_str())</a>
                            }
                            if note_titles.is_empty() {
                                <span class="small muted">"No notes yet."</span>
                            }
                        </div>
                    </section>
                } else {
                    <div class="row wrap between" style="margin-bottom:10px">
                        <div class="row wrap" style="gap:2px">
                            <a class=(if kind.is_empty() { "pf-btn ghost sm active" } else { "pf-btn ghost sm" }) href=(format!("/search?q={}", urlencode(&query)))>(format!("All · {}", hits.len()))</a>
                            for (key, label) in GROUPS {
                                let count = counts.get(key).copied().unwrap_or(0);
                                if count > 0 {
                                    <a class=(if kind == key { "pf-btn ghost sm active" } else { "pf-btn ghost sm" }) href=(format!("/search?q={}&kind={key}", urlencode(&query)))>(format!("{label} · {count}"))</a>
                                }
                            }
                        </div>
                        <form method="post" action="/searches" class="row" style="gap:4px">
                            <input type="hidden" name="query" value=(query.as_str())>
                            <input class="pf-input" name="name" placeholder="Name this search" maxlength="80" required="true" aria-label="Saved search name" style="width:160px;min-height:26px">
                            <button class="pf-btn sm" type="submit">"Save search"</button>
                        </form>
                    </div>

                    if filtered.is_empty() {
                        <div class="pf-empty page">
                            <span class="icon icon-lg muted">"search_off"</span>
                            <div class="pf-empty-title">"Nothing matched"</div>
                            <p class="pf-empty-copy">(format!("No results for “{}”. Try a shorter word, or search a different kind.", query))</p>
                            <div class="row">
                                <a class="pf-btn" href=(format!("/search?q={}", urlencode(&query)))>"Clear kind filter"</a>
                                <a class="pf-btn ghost" href="/notes">"Browse notes"</a>
                            </div>
                        </div>
                    } else {
                        for (key, label) in GROUPS {
                            let group: Vec<&SearchHit> = filtered.iter().filter(|hit| hit.kind == key).collect();
                            if !group.is_empty() {
                                <section class="pf-section" style="margin-top:0">
                                    <div class="pf-section-head"><div class="pf-section-title">(label) <span class="muted">(group.len())</span></div></div>
                                    <div class="pf-card flush">
                                        for hit in &group {
                                            <a class="pf-list-row" href=(hit.href.as_str())>
                                                <span class="icon icon-sm muted">(kind_icon(&hit.kind))</span>
                                                <div class="stack grow" style="gap:1px;min-width:0">
                                                    <span class="small truncate">(hit.title.as_str())</span>
                                                    if !hit.subtitle.is_empty() {
                                                        <span class="tiny muted truncate">(hit.subtitle.as_str())</span>
                                                    }
                                                </div>
                                                <span class="pf-badge">(hit.kind.as_str())</span>
                                            </a>
                                        }
                                    </div>
                                </section>
                            }
                        }
                    }
                }
            </div>

            <aside class="pf-context" aria-label="Search context">
                <div class="pf-context-head"><span>"SEARCH"</span></div>
                <div class="pf-context-section">
                    <h3>"Saved searches"</h3>
                    <div class="pf-card compact stack" style="gap:2px">
                        for saved_search in &saved {
                            <div class="row between small">
                                <a class="truncate" href=(format!("/search?q={}", urlencode(&saved_search.query)))>(saved_search.name.as_str())</a>
                                <form method="post" action=(format!("/searches/{}/delete", saved_search.id))>
                                    <button class="pf-btn ghost icon-only sm" type="submit" aria-label="Delete saved search"><span class="icon icon-xs">"close"</span></button>
                                </form>
                            </div>
                        }
                        if saved.is_empty() {
                            <span class="small muted">"Save a query from the results header."</span>
                        }
                    </div>
                </div>
                <div class="pf-context-section">
                    <h3>"Shortcuts"</h3>
                    <div class="pf-card compact stack" style="gap:4px">
                        <span class="row between small"><span>"Command palette"</span><span class="pf-kbd">"⌘K"</span></span>
                        <span class="row between small"><span>"Search"</span><span class="pf-kbd">"/"</span></span>
                        <span class="row between small"><span>"Quick add"</span><span class="pf-kbd">"Q"</span></span>
                    </div>
                </div>
                <div class="pf-context-section">
                    <h3>"Privacy"</h3>
                    <div class="pf-card compact small muted">"All searches are scoped to your user id. Journal entry bodies never enter the search index."</div>
                </div>
            </aside>
        </div>
    })
}

fn kind_icon(kind: &str) -> &'static str {
    match kind {
        "note" => "description",
        "board" => "dashboard",
        "journal" => "auto_stories",
        "book" => "book_2",
        "project" => "folder_open",
        "task" => "check_box",
        "idea" => "lightbulb",
        "habit" => "repeat",
        "inbox" => "inbox",
        _ => "search",
    }
}

fn urlencode(value: &str) -> String {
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

#[route(GET "/(app)/api/search")]
pub async fn api_search(cx: &Cx) -> Result<Json<Vec<SearchHit>>> {
    let pool = pool(cx);
    let user = current(cx);
    let query = query_value(cx, "q").unwrap_or_default();
    let hits = search(pool, user.id, &query, 20).await?;
    Ok(Json(hits))
}

#[route(GET "/(app)/api/picker")]
pub async fn api_picker(cx: &Cx) -> Result<Json<Vec<SearchHit>>> {
    let pool = pool(cx);
    let user = current(cx);
    let query = query_value(cx, "q").unwrap_or_default();
    let kind = query_value(cx, "kind");
    if let Some(kind) = kind.as_deref().filter(|kind| *kind == "note" || *kind == "board") {
        let like = format!("%{}%", query.chars().take(80).collect::<String>());
        let rows: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT id, title, kind FROM notes WHERE user_id=$1 AND kind=$2 AND title ILIKE $3
             ORDER BY is_pinned DESC, updated_at DESC LIMIT 20",
        )
        .bind(user.id)
        .bind(kind)
        .bind(like)
        .fetch_all(pool)
        .await?;
        return Ok(Json(
            rows.into_iter()
                .map(|(id, title, note_kind)| SearchHit {
                    id: id.to_string(),
                    kind: note_kind,
                    title,
                    subtitle: String::new(),
                    href: format!("/notes/{id}"),
                })
                .collect(),
        ));
    }
    let hits = search(pool, user.id, &query, 20).await?;
    Ok(Json(hits))
}

#[route(POST "/(app)/searches")]
pub async fn save_search(cx: &Cx, Form(form): Form<SaveSearchForm>) -> Result<SeeOther> {
    let name = form.name.trim();
    let query = form.query.trim();
    if !name.is_empty() && !query.is_empty() {
        sqlx::query("INSERT INTO saved_searches (user_id, name, query) VALUES ($1,$2,$3)")
            .bind(current(cx).id)
            .bind(name.chars().take(80).collect::<String>())
            .bind(query.chars().take(500).collect::<String>())
            .execute(pool(cx))
            .await?;
    }
    Ok(see_other(flash_url(
        &format!("/search?q={}", urlencode(query)),
        Some("Search saved"),
        None,
    )))
}

#[route(POST "/(app)/searches/{search_id}/delete")]
pub async fn delete_search(cx: &Cx) -> Result<SeeOther> {
    sqlx::query("DELETE FROM saved_searches WHERE id=$1 AND user_id=$2")
        .bind(search_id(cx)?)
        .bind(current(cx).id)
        .execute(pool(cx))
        .await?;
    Ok(see_other(flash_url("/search", Some("Saved search removed"), None)))
}
