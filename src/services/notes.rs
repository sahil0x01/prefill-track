use chrono::NaiveDate;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    models::{Note, SavedSearch},
    services::{
        board::{empty_board, render_preview, validate_board},
        markdown::{RenderedMarkdown, render_markdown},
    },
};

#[derive(Debug, thiserror::Error)]
pub enum NoteError {
    #[error("a note with that title already exists")]
    DuplicateTitle,
    #[error("the note could not be saved")]
    Database(#[from] sqlx::Error),
}

fn is_unique_violation(error: &sqlx::Error) -> bool {
    matches!(error, sqlx::Error::Database(db) if db.code().as_deref() == Some("23505"))
}

pub fn clean_title(title: &str) -> String {
    title.trim().chars().take(200).collect()
}

pub async fn create_note(
    pool: &PgPool,
    user_id: Uuid,
    title: &str,
    kind: &str,
    folder_id: Option<Uuid>,
    markdown: &str,
    daily_date: Option<NaiveDate>,
) -> Result<Note, NoteError> {
    let title = clean_title(title);
    let folder_id = if let Some(folder_id) = folder_id {
        sqlx::query_scalar::<_, Uuid>("SELECT id FROM folders WHERE id=$1 AND user_id=$2")
            .bind(folder_id)
            .bind(user_id)
            .fetch_optional(pool)
            .await
            .map_err(NoteError::Database)?
    } else {
        None
    };
    let kind = match kind {
        "board" | "template" | "daily" => kind,
        _ => "note",
    };
    let rendered = render_markdown(pool, user_id, markdown)
        .await
        .map_err(NoteError::Database)?;
    let board = if kind == "board" {
        Some(empty_board())
    } else {
        None
    };
    let inserted: Result<Note, sqlx::Error> = sqlx::query_as(
        "INSERT INTO notes
            (user_id, folder_id, title, kind, content_md, content_html, board, daily_date)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         RETURNING *",
    )
    .bind(user_id)
    .bind(folder_id)
    .bind(&title)
    .bind(kind)
    .bind(markdown)
    .bind(&rendered.html)
    .bind(&board)
    .bind(daily_date)
    .fetch_one(pool)
    .await;
    let note = match inserted {
        Ok(note) => note,
        Err(error) if is_unique_violation(&error) => return Err(NoteError::DuplicateTitle),
        Err(error) => return Err(NoteError::Database(error)),
    };
    save_links(pool, user_id, note.id, &rendered).await?;
    Ok(note)
}

pub async fn save_markdown(
    pool: &PgPool,
    user_id: Uuid,
    note_id: Uuid,
    markdown: &str,
) -> Result<RenderedMarkdown, NoteError> {
    let rendered = render_markdown(pool, user_id, markdown).await?;
    let mut tx = pool.begin().await?;
    let updated = sqlx::query(
        "UPDATE notes SET content_md = $3, content_html = $4, updated_at = now()
         WHERE id = $1 AND user_id = $2",
    )
    .bind(note_id)
    .bind(user_id)
    .bind(markdown)
    .bind(&rendered.html)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        tx.rollback().await.ok();
        return Err(NoteError::Database(sqlx::Error::RowNotFound));
    }
    sqlx::query("DELETE FROM note_links WHERE source_note_id = $1")
        .bind(note_id)
        .execute(&mut *tx)
        .await?;
    for target_id in &rendered.linked_note_ids {
        if *target_id == note_id {
            continue;
        }
        sqlx::query(
            "INSERT INTO note_links (user_id, source_note_id, target_note_id)
             VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
        )
        .bind(user_id)
        .bind(note_id)
        .bind(target_id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(rendered)
}

async fn save_links(
    pool: &PgPool,
    user_id: Uuid,
    note_id: Uuid,
    rendered: &RenderedMarkdown,
) -> Result<(), sqlx::Error> {
    for target_id in &rendered.linked_note_ids {
        if *target_id == note_id {
            continue;
        }
        sqlx::query(
            "INSERT INTO note_links (user_id, source_note_id, target_note_id)
             VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
        )
        .bind(user_id)
        .bind(note_id)
        .bind(target_id)
        .execute(pool)
        .await?;
    }
    Ok(())
}

pub async fn save_board(
    pool: &PgPool,
    user_id: Uuid,
    note_id: Uuid,
    board: Value,
) -> Result<Note, sqlx::Error> {
    let board = validate_board(board);
    let text = flatten_board_text(&board);
    let preview = render_preview(Some(&board));
    let note: Note = sqlx::query_as(
        "UPDATE notes SET board = $3, content_md = $4, content_html = $5, updated_at = now()
         WHERE id = $1 AND user_id = $2 AND kind = 'board'
         RETURNING *",
    )
    .bind(note_id)
    .bind(user_id)
    .bind(&board)
    .bind(&text)
    .bind(&preview)
    .fetch_one(pool)
    .await?;
    sqlx::query("DELETE FROM note_links WHERE source_note_id = $1")
        .bind(note_id)
        .execute(pool)
        .await?;
    for related in board_note_ids(&board) {
        if related == note_id {
            continue;
        }
        sqlx::query(
            "INSERT INTO note_links (user_id, source_note_id, target_note_id)
             SELECT $1, $2, id FROM notes WHERE id = $3 AND user_id = $1
             ON CONFLICT DO NOTHING",
        )
        .bind(user_id)
        .bind(note_id)
        .bind(related)
        .execute(pool)
        .await?;
    }
    Ok(note)
}

pub fn flatten_board_text(board: &Value) -> String {
    board
        .get("objects")
        .and_then(Value::as_array)
        .map(|objects| {
            objects
                .iter()
                .filter_map(|object| object.get("text").and_then(Value::as_str))
                .chain(
                    objects
                        .iter()
                        .filter_map(|object| object.get("type").and_then(Value::as_str)),
                )
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default()
}

pub fn board_note_ids(board: &Value) -> Vec<Uuid> {
    board
        .get("objects")
        .and_then(Value::as_array)
        .map(|objects| {
            objects
                .iter()
                .filter_map(|object| object.get("note_id").and_then(Value::as_str))
                .filter_map(|id| Uuid::parse_str(id).ok())
                .collect()
        })
        .unwrap_or_default()
}

pub async fn rename_note(
    pool: &PgPool,
    user_id: Uuid,
    note: &Note,
    new_title: &str,
    auto_update_links: bool,
) -> Result<Note, NoteError> {
    let title = clean_title(new_title);
    if title.is_empty() || title == note.title {
        return Ok(note.clone());
    }
    let updated: Result<Note, sqlx::Error> = sqlx::query_as(
        "UPDATE notes SET title = $3, updated_at = now() WHERE id = $1 AND user_id = $2 RETURNING *",
    )
    .bind(note.id)
    .bind(user_id)
    .bind(&title)
    .fetch_one(pool)
    .await;
    let updated = match updated {
        Ok(note) => note,
        Err(error) if is_unique_violation(&error) => return Err(NoteError::DuplicateTitle),
        Err(error) => return Err(NoteError::Database(error)),
    };
    if auto_update_links && note.kind != "board" {
        update_links_after_rename(pool, user_id, &note.title, &title).await?;
    }
    Ok(updated)
}

async fn update_links_after_rename(
    pool: &PgPool,
    user_id: Uuid,
    old_title: &str,
    new_title: &str,
) -> Result<(), sqlx::Error> {
    let pattern = format!(
        r"\[\[\s*{}\s*(#[^\]\|]+)?(\|[^\]]+)?\]\]",
        regex::escape(old_title)
    );
    let regex = regex::Regex::new(&pattern).expect("rename regex");
    let rows: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, content_md FROM notes WHERE user_id = $1 AND kind != 'board' AND content_md LIKE $2",
    )
    .bind(user_id)
    .bind(format!("%[[%{old_title}%"))
    .fetch_all(pool)
    .await?;
    for (id, markdown) in rows {
        if !regex.is_match(&markdown) {
            continue;
        }
        let replaced = regex
            .replace_all(&markdown, |caps: &regex::Captures<'_>| {
                format!(
                    "[[{}{}{}]]",
                    new_title,
                    caps.get(1).map(|m| m.as_str()).unwrap_or(""),
                    caps.get(2).map(|m| m.as_str()).unwrap_or("")
                )
            })
            .into_owned();
        let _ = save_markdown(pool, user_id, id, &replaced).await;
    }
    Ok(())
}

pub async fn save_search(
    pool: &PgPool,
    user_id: Uuid,
    name: &str,
    query: &str,
) -> Result<SavedSearch, sqlx::Error> {
    sqlx::query_as(
        "INSERT INTO saved_searches (user_id, name, query) VALUES ($1, $2, $3) RETURNING *",
    )
    .bind(user_id)
    .bind(name.trim().chars().take(80).collect::<String>())
    .bind(query.chars().take(500).collect::<String>())
    .fetch_one(pool)
    .await
}

pub fn parse_property_value(raw: &str) -> Value {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("true") {
        json!(true)
    } else if trimmed.eq_ignore_ascii_case("false") {
        json!(false)
    } else if let Ok(number) = trimmed.parse::<i64>() {
        json!(number)
    } else if let Ok(number) = trimmed.parse::<f64>() {
        json!(number)
    } else {
        json!(trimmed)
    }
}

pub fn properties_from_fields(
    keys: &[Option<String>],
    values: &[Option<String>],
    allowed: &[String],
) -> Value {
    let mut map = serde_json::Map::new();
    for (key, value) in keys.iter().zip(values.iter()) {
        let Some(key) = key.as_deref().map(str::trim).filter(|k| !k.is_empty()) else {
            continue;
        };
        if key.len() > 60 || (!allowed.is_empty() && !allowed.iter().any(|a| a == key)) {
            continue;
        }
        let Some(value) = value.as_deref().map(str::trim).filter(|v| !v.is_empty()) else {
            continue;
        };
        map.insert(key.to_owned(), parse_property_value(value));
    }
    Value::Object(map)
}

pub fn comma_list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .map(|item| item.trim_start_matches('#'))
        .filter(|item| !item.is_empty() && item.len() <= 60)
        .map(str::to_owned)
        .take(30)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn properties_keep_simple_types() {
        let properties = properties_from_fields(
            &[
                Some("pages".into()),
                Some("done".into()),
                Some("owner".into()),
            ],
            &[
                Some("320".into()),
                Some("true".into()),
                Some("Sahil".into()),
            ],
            &[],
        );
        assert_eq!(properties["pages"], 320);
        assert_eq!(properties["done"], true);
        assert_eq!(properties["owner"], "Sahil");
    }

    #[test]
    fn commas_make_clean_tags() {
        assert_eq!(
            comma_list("#rust, memory ,, kv-cache,#systems"),
            vec!["rust", "memory", "kv-cache", "systems"]
        );
    }
}
