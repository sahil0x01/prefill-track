use std::collections::HashMap;

use serde::Serialize;
use topcoat::{
    Result,
    context::Cx,
    router::{content::Json, page, route},
    view::{View, view},
};
use uuid::Uuid;

use crate::{auth::current, state::pool};

#[derive(Debug, Clone, Serialize)]
pub struct GraphNode {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub links: i64,
    pub href: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct GraphEdge {
    pub source: String,
    pub target: String,
}

async fn build_graph(
    pool: &sqlx::PgPool,
    user_id: Uuid,
) -> Result<(Vec<GraphNode>, Vec<GraphEdge>), sqlx::Error> {
    let notes: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, title, kind FROM notes WHERE user_id=$1 ORDER BY lower(title)",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    let links: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT l.source_note_id, l.target_note_id FROM note_links l
         JOIN notes s ON s.id=l.source_note_id JOIN notes t ON t.id=l.target_note_id
         WHERE l.user_id=$1 AND s.user_id=$1 AND t.user_id=$1",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    let journals: Vec<(Uuid, chrono::NaiveDate, Option<i16>)> = sqlx::query_as(
        "SELECT id, entry_date, mood FROM journal_entries WHERE user_id=$1 ORDER BY entry_date DESC LIMIT 200",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    let books: Vec<(Uuid, String, Option<Uuid>)> = sqlx::query_as(
        "SELECT id, title, note_id FROM books WHERE user_id=$1 ORDER BY updated_at DESC",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    let mut counts: HashMap<Uuid, i64> = HashMap::new();
    let mut edges = Vec::new();
    for (source, target) in &links {
        if source == target {
            continue;
        }
        *counts.entry(*source).or_insert(0) += 1;
        *counts.entry(*target).or_insert(0) += 1;
        edges.push(GraphEdge {
            source: source.to_string(),
            target: target.to_string(),
        });
    }
    let mut nodes: Vec<GraphNode> = notes
        .iter()
        .map(|(id, title, kind)| GraphNode {
            id: id.to_string(),
            title: title.clone(),
            kind: kind.clone(),
            links: counts.get(id).copied().unwrap_or(0),
            href: format!("/notes/{id}"),
        })
        .collect();
    for (id, title, note_id) in &books {
        nodes.push(GraphNode {
            id: format!("book:{id}"),
            title: title.clone(),
            kind: "book".to_owned(),
            links: if note_id.is_some() { 1 } else { 0 },
            href: format!("/books/{id}"),
        });
        if let Some(note_id) = note_id {
            if notes.iter().any(|(id, _, _)| id == note_id) {
                edges.push(GraphEdge {
                    source: format!("book:{id}"),
                    target: note_id.to_string(),
                });
            }
        }
    }
    for (id, date, mood) in &journals {
        nodes.push(GraphNode {
            id: format!("journal:{id}"),
            title: format!(
                "Journal · {} {}",
                date.format("%b"),
                date.format("%-d")
            ),
            kind: "journal".to_owned(),
            links: 0,
            href: format!("/journal/{id}"),
        });
        let _ = mood;
    }
    Ok((nodes, edges))
}

#[page("/(app)/graph")]
pub async fn graph_page(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let (nodes, edges) = build_graph(pool, user.id).await?;
    let notes = nodes.iter().filter(|node| node.kind != "journal" && node.kind != "book").count();
    let boards = nodes.iter().filter(|node| node.kind == "board").count();
    let journals = nodes.iter().filter(|node| node.kind == "journal").count();
    let books = nodes.iter().filter(|node| node.kind == "book").count();
    let orphans = nodes.iter().filter(|node| node.links == 0).count();
    let resolved = edges.len();

    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div>
                        <div class="pf-eyebrow">"Notes / Graph"</div>
                        <h1 class="pf-page-title display">"Graph"</h1>
                        <p class="pf-page-sub">"Every resolved link between your notes, plus journals and books as leaves on the edge."</p>
                    </div>
                    <div class="pf-actions"><a class="pf-btn" href="/notes"><span class="icon icon-sm">"description"</span>"Vault"</a></div>
                </div>

                <div class="pf-graph-toolbar">
                    <label class="pf-graph-search"><span class="icon icon-sm">"search"</span><input placeholder="Filter by title…" data-graph-search="true" aria-label="Filter graph"></label>
                    <label class="pf-checkline"><input type="checkbox" checked="true" data-graph-journal="true">" Journals"</label>
                    <label class="pf-checkline"><input type="checkbox" checked="true" data-graph-books="true">" Books"</label>
                    <label class="pf-checkline"><input type="checkbox" data-graph-orphans="true">" Orphans"</label>
                    <button class="pf-btn sm" type="button" data-graph-reset="true"><span class="icon icon-sm">"center_focus_strong"</span>"Reset view"</button>
                    <span class="tiny muted" style="margin-left:auto">(format!("{} nodes · {} links", nodes.len(), resolved))</span>
                </div>

                <div class="pf-graph" data-graph="true">
                    <svg class="pf-graph-canvas" role="img" aria-label="Note link graph"></svg>
                    <div class="pf-graph-empty pf-empty" data-graph-empty="true">
                        <div class="pf-empty-title">
                            if nodes.is_empty() { "Nothing to graph yet" } else { "No visible nodes" }
                        </div>
                        <p class="pf-empty-copy">"Create notes and link them with [[titles]]. Resolved links become edges here."</p>
                    </div>
                </div>
            </div>

            <aside class="pf-context" aria-label="Graph context">
                <div class="pf-context-head"><span>"GRAPH"</span><span class="tiny muted">(format!("{} nodes", nodes.len()))</span></div>
                <div class="pf-context-section">
                    <h3>"Composition"</h3>
                    <div class="pf-card compact stack" style="gap:4px">
                        <div class="row between small"><span class="muted">"Notes"</span><span>(notes)</span></div>
                        <div class="row between small"><span class="muted">"Boards"</span><span>(boards)</span></div>
                        <div class="row between small"><span class="muted">"Journal entries"</span><span>(journals)</span></div>
                        <div class="row between small"><span class="muted">"Books"</span><span>(books)</span></div>
                        <div class="row between small"><span class="muted">"Orphans"</span><span>(orphans)</span></div>
                    </div>
                </div>
                <div class="pf-context-section">
                    <h3>"How links work"</h3>
                    <div class="pf-card compact small muted">"[[Title]] becomes a link when a note with that title exists. Renaming a note can update links if the preference is on. Journal bodies are never parsed."</div>
                </div>
                <div class="pf-context-section">
                    <h3>"Jump"</h3>
                    <div class="pf-card compact stack" style="gap:6px">
                        <a href="/notes" class="row small"><span class="icon icon-sm">"description"</span>"Notes vault"</a>
                        <a href="/search" class="row small"><span class="icon icon-sm">"search"</span>"Search everything"</a>
                    </div>
                </div>
            </aside>
        </div>
    })
}

#[route(GET "/(app)/api/graph")]
pub async fn api_graph(cx: &Cx) -> Result<Json<serde_json::Value>> {
    let pool = pool(cx);
    let user = current(cx);
    let (nodes, edges) = build_graph(pool, user.id).await?;
    Ok(Json(serde_json::json!({ "nodes": nodes, "edges": edges })))
}
