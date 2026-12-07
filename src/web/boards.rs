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
    models::Note,
    services::{
        board::{render_preview, validate_board},
        notes::{create_note, save_board as save_board_note},
    },
    state::pool,
    views::common::{flash_url, query_value, relative_time, today_for, trusted},
};

path_param!(board_id: Uuid else not_found);

#[derive(Debug, Deserialize)]
pub struct BoardPayload {
    pub board: Value,
}

#[derive(Debug, Deserialize)]
pub struct BoardForm {
    pub title: String,
    pub redirect: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RenameForm {
    pub title: String,
}

#[page("/(app)/boards")]
pub async fn boards(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let boards: Vec<Note> = sqlx::query_as(
        "SELECT * FROM notes WHERE user_id=$1 AND kind='board' ORDER BY updated_at DESC",
    )
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    let now = chrono::Utc::now();
    let created = query_value(cx, "new").is_some();
    let total_objects: i64 = boards
        .iter()
        .map(|board| {
            board
                .board
                .as_ref()
                .and_then(|value| value.get("objects"))
                .and_then(Value::as_array)
                .map(|objects| objects.len() as i64)
                .unwrap_or(0)
        })
        .sum();

    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div>
                        <div class="pf-eyebrow">"Notes / Whiteboards"</div>
                        <h1 class="pf-page-title display">"Whiteboards"</h1>
                        <p class="pf-page-sub">"Spatial thinking that lives beside your notes. Embed a board in any note; edits save as you work."</p>
                    </div>
                    <div class="pf-actions"><a class="pf-btn primary" href="/boards?new=1"><span class="icon icon-sm">"add"</span>"New board"</a></div>
                </div>

                if created || boards.is_empty() {
                    <section class="pf-card" style="margin-bottom:18px">
                        <div class="pf-card-head"><span class="pf-card-title">"Create a whiteboard"</span><span class="tiny muted">"starts empty"</span></div>
                        <form method="post" action="/boards" class="row wrap" style="gap:6px">
                            <input class="pf-input" name="title" placeholder="Board title" required="true" maxlength="200" aria-label="Board title" style="flex:1;min-width:220px">
                            <button class="pf-btn primary" type="submit">"Create board"</button>
                        </form>
                    </section>
                }

                <div class="pf-grid-4" style="margin-bottom:18px">
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(boards.len())</span><span class="label">"Boards"</span></div></div>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(total_objects)</span><span class="label">"Objects"</span></div></div>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(boards.iter().filter(|board| board.board.as_ref().and_then(|value| value.get("objects")).and_then(Value::as_array).map(|objects| !objects.is_empty()).unwrap_or(false)).count())</span><span class="label">"With content"</span></div></div>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(today_for(user).format("%b %-d").to_string())</span><span class="label">"Today"</span></div></div>
                </div>

                if boards.is_empty() {
                    <div class="pf-empty page">
                        <span class="icon icon-lg muted">"dashboard"</span>
                        <div class="pf-empty-title">"No whiteboards yet"</div>
                        <p class="pf-empty-copy">"Sketch architecture, map an argument, or place ideas before they become notes. Boards can be embedded with [[Board title]]."</p>
                        <a class="pf-btn" href="/boards?new=1">"Create your first board"</a>
                    </div>
                } else {
                    <div class="pf-grid-2">
                        for board in &boards {
                            <a class="pf-card interactive stack" href=(format!("/boards/{}", board.id)) style="gap:8px">
                                <div class="row between"><strong class="truncate">(board.title.as_str())</strong><span class="pf-badge">"board"</span></div>
                                <div class="pf-board-card-preview">
                                    if let Some(value) = &board.board {
                                        (trusted(render_preview(Some(value))))
                                    } else {
                                        (trusted(render_preview(None)))
                                    }
                                </div>
                                <div class="row between tiny muted"><span>(format!("{} objects", board.board.as_ref().and_then(|value| value.get("objects")).and_then(Value::as_array).map(|objects| objects.len()).unwrap_or(0)))</span><span>(relative_time(board.updated_at, now))</span></div>
                            </a>
                        }
                    </div>
                }
            </div>
            <aside class="pf-context" aria-label="Whiteboard context">
                <div class="pf-context-head"><span>"BOARDS"</span><span class="tiny muted">(boards.len())</span></div>
                <div class="pf-context-section"><h3>"Tools"</h3><div class="pf-card compact small muted">"Select, pan, shapes, arrows, text, sticky notes, frames, linked notes, images, pencil, pen and highlighter. Space+drag pans, Ctrl/⌘+wheel zooms, and every object can be moved. Export SVG or PNG."</div></div>
                <div class="pf-context-section"><h3>"Embed"</h3><div class="pf-card compact small muted">"Use ![[Board title]] in a note to embed a live preview with an edit-in-place overlay."</div></div>
                <div class="pf-context-section"><h3>"Related"</h3><div class="pf-card compact stack" style="gap:6px"><a href="/notes" class="row small"><span class="icon icon-sm">"description"</span>"Notes vault"</a><a href="/graph" class="row small"><span class="icon icon-sm">"hub"</span>"Graph view"</a></div></div>
            </aside>
        </div>
    })
}

#[route(POST "/(app)/boards")]
pub async fn create_board(cx: &Cx, Form(form): Form<BoardForm>) -> Result<SeeOther> {
    let title = form.title.trim();
    if title.is_empty() {
        return Ok(see_other(flash_url(
            "/boards?new=1",
            None,
            Some("Name the board."),
        )));
    }
    match create_note(pool(cx), current(cx).id, title, "board", None, "", None).await {
        Ok(note) => {
            log_activity(
                pool(cx),
                current(cx).id,
                "board.create",
                "Created a whiteboard",
                &note.title,
                Some("board"),
                Some(note.id),
            )
            .await;
            let target = crate::web::quick_add::safe_return(
                form.redirect.as_deref(),
                &format!("/boards/{}", note.id),
            );
            Ok(see_other(flash_url(&target, Some("Board created"), None)))
        }
        Err(error) => Ok(see_other(flash_url(
            "/boards",
            None,
            Some(&format!("Could not create the board: {error}.")),
        ))),
    }
}

#[page("/(app)/boards/{board_id}")]
pub async fn board_page(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let board: Option<Note> =
        sqlx::query_as("SELECT * FROM notes WHERE id=$1 AND user_id=$2 AND kind='board'")
            .bind(board_id(cx)?)
            .bind(user.id)
            .fetch_optional(pool)
            .await?;
    let Some(record) = board else {
        return Err(topcoat::router::error::not_found().into());
    };
    let objects = record
        .board
        .as_ref()
        .and_then(|value| value.get("objects"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let linked_notes: Vec<(Uuid, String)> = objects
        .iter()
        .filter(|object| object.get("type").and_then(Value::as_str) == Some("note"))
        .filter_map(|object| object.get("note_id").and_then(Value::as_str))
        .filter_map(|id| Uuid::parse_str(id).ok())
        .take(50)
        .collect::<Vec<_>>()
        .into_iter()
        .map(|id| (id, String::new()))
        .collect();
    let is_new = query_value(cx, "new").is_some();
    let mut linked: Vec<(Uuid, String)> = Vec::new();
    for (id, _) in linked_notes {
        if let Some(title) =
            sqlx::query_scalar::<_, String>("SELECT title FROM notes WHERE id=$1 AND user_id=$2")
                .bind(id)
                .bind(user.id)
                .fetch_optional(pool)
                .await?
        {
            linked.push((id, title));
        }
    }

    Ok(view! {
        <div class="pf-board-shell">
            <div class="pf-page-head" style="padding:14px 18px 10px">
                <div>
                    <div class="pf-eyebrow"><a href="/boards">"Whiteboards"</a><span>"/"</span><span>"Board"</span></div>
                    <h1 class="pf-page-title display" style="font-size:26px">(record.title.as_str())</h1>
                </div>
                <div class="pf-actions">
                    <span class="pf-save-state" data-save-state="true">"ready"</span>
                    <span class="pf-badge">(format!("{} objects", objects.len()))</span>
                    <form method="post" action=(format!("/boards/{}/rename", record.id)) class="row" style="gap:4px">
                        <input class="pf-input" name="title" value=(record.title.as_str()) maxlength="200" required="true" aria-label="Board title" style="width:170px;min-height:26px" if is_new { data-select-title="true" }>
                        <button class="pf-btn sm" type="submit">"Rename"</button>
                    </form>
                </div>
            </div>
            <div class="pf-board-page" data-board-root=(record.id.to_string()) data-note-id=(record.id.to_string())></div>
            <div class="pf-board-below">
                <section class="pf-card">
                    <div class="pf-card-head"><span class="pf-card-title">"Linked notes"</span><span class="tiny muted">(linked.len())</span></div>
                    if linked.is_empty() {
                        <p class="small muted" style="margin:0">"Use the note tool to place a note on the canvas. Linked notes appear here and in the graph."</p>
                    } else {
                        <div class="row wrap" style="gap:4px">
                            for (id, title) in &linked {
                                <a class="pf-tag" href=(format!("/notes/{id}"))>(title.as_str())</a>
                            }
                        </div>
                    }
                </section>
                <section class="pf-card">
                    <div class="pf-card-head"><span class="pf-card-title">"Board details"</span></div>
                    <div class="small muted">"Saved automatically after every change. The server validates each object type, size and color, then stores the board JSON on the note."</div>
                    <div class="pf-divider"></div>
                    <div class="row between small"><span class="muted">"Updated"</span><span>(relative_time(record.updated_at, chrono::Utc::now()))</span></div>
                    <div class="row between small"><span class="muted">"Today"</span><span>(today_for(user).format("%Y-%m-%d").to_string())</span></div>
                    <div class="row between small"><span class="muted">"Note"</span><a href=(format!("/notes/{}", record.id))>"Open as note"</a></div>
                </section>
            </div>
        </div>
    })
}

#[route(GET "/(app)/api/boards/{board_id}")]
pub async fn get_board(cx: &Cx) -> Result<(StatusCode, Json<Value>)> {
    let pool = pool(cx);
    let user = current(cx);
    let record: Option<(String, Option<Value>)> = sqlx::query_as(
        "SELECT title, board FROM notes WHERE id=$1 AND user_id=$2 AND kind='board'",
    )
    .bind(board_id(cx)?)
    .bind(user.id)
    .fetch_optional(pool)
    .await?;
    let Some((title, board)) = record else {
        return Ok((
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Board not found." })),
        ));
    };
    Ok((
        StatusCode::OK,
        Json(json!({
            "title": title,
            "board": board.unwrap_or_else(|| json!({ "version": 1, "objects": [] })),
        })),
    ))
}

#[route(PUT "/(app)/api/boards/{board_id}")]
pub async fn save_board(
    cx: &Cx,
    Json(payload): Json<BoardPayload>,
) -> Result<(StatusCode, Json<Value>)> {
    let board = validate_board(payload.board);
    let note = match save_board_note(pool(cx), current(cx).id, *board_id(cx)?, board).await {
        Ok(note) => note,
        Err(sqlx::Error::RowNotFound) => {
            return Ok((
                StatusCode::NOT_FOUND,
                Json(json!({ "error": "Board not found." })),
            ));
        }
        Err(error) => return Err(error.into()),
    };
    let objects = note
        .board
        .as_ref()
        .and_then(|board| board.get("objects"))
        .and_then(Value::as_array)
        .map(|objects| objects.len())
        .unwrap_or(0);
    Ok((
        StatusCode::OK,
        Json(
            json!({ "ok": true, "objects": objects, "saved_at": chrono::Utc::now().to_rfc3339() }),
        ),
    ))
}

#[route(POST "/(app)/boards/{board_id}/rename")]
pub async fn rename_board(cx: &Cx, Form(form): Form<RenameForm>) -> Result<SeeOther> {
    let title = form.title.trim();
    if title.is_empty() {
        return Ok(see_other(flash_url(
            &format!("/boards/{}", board_id(cx)?),
            None,
            Some("The board needs a title."),
        )));
    }
    let result = sqlx::query(
        "UPDATE notes SET title=$3, updated_at=now() WHERE id=$1 AND user_id=$2 AND kind='board'",
    )
    .bind(board_id(cx)?)
    .bind(current(cx).id)
    .bind(title.chars().take(200).collect::<String>())
    .execute(pool(cx))
    .await;
    match result {
        Ok(result) if result.rows_affected() > 0 => Ok(see_other(flash_url(
            &format!("/boards/{}", board_id(cx)?),
            Some("Board renamed"),
            None,
        ))),
        _ => Ok(see_other(flash_url(
            &format!("/boards/{}", board_id(cx)?),
            None,
            Some("That title is already used by another note."),
        ))),
    }
}
