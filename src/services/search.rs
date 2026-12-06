use serde::Serialize;
use sqlx::PgPool;
use uuid::Uuid;

use crate::views::common::truncate_chars;

#[derive(Debug, Clone, Serialize)]
pub struct SearchHit {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub subtitle: String,
    pub href: String,
}

fn pattern(query: &str) -> String {
    let clean = query
        .chars()
        .take(120)
        .collect::<String>()
        .replace('\\', "")
        .replace('%', "")
        .replace('_', "");
    format!("%{clean}%")
}

fn row(hit: (Uuid, String, String, String)) -> SearchHit {
    SearchHit {
        id: hit.0.to_string(),
        kind: hit.1.clone(),
        title: hit.2,
        subtitle: truncate_chars(hit.3.trim(), 120),
        href: match hit.1.as_str() {
            "note" => format!("/notes/{}", hit.0),
            "board" => format!("/boards/{}", hit.0),
            "journal" => format!("/journal/{}", hit.0),
            "book" => format!("/books/{}", hit.0),
            "project" => format!("/projects/{}", hit.0),
            "idea" => "/ideas".to_owned(),
            "habit" => format!("/habits/{}", hit.0),
            "inbox" => "/inbox".to_owned(),
            _ => "/tasks".to_owned(),
        },
    }
}

pub async fn search(
    pool: &PgPool,
    user_id: Uuid,
    query: &str,
    limit: i64,
) -> Result<Vec<SearchHit>, sqlx::Error> {
    let query = query.trim();
    if query.is_empty() {
        return recent(pool, user_id, limit).await;
    }
    let like = pattern(query);
    let limit = limit.clamp(1, 50);
    let mut hits = Vec::new();

    let notes: Vec<(Uuid, String, String, String, String)> = sqlx::query_as(
        "SELECT id, kind, title, content_md, tags::text FROM notes WHERE user_id=$1
         AND (title ILIKE $2 OR content_md ILIKE $2 OR EXISTS (
             SELECT 1 FROM unnest(tags) tag WHERE tag ILIKE $2))
         ORDER BY is_pinned DESC, updated_at DESC LIMIT $3",
    )
    .bind(user_id)
    .bind(&like)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    for (id, kind, title, body, tags) in notes {
        let subtitle = if title.to_lowercase().contains(&query.to_lowercase()) {
            tags.trim_matches(|c| c == '{' || c == '}').replace('"', "")
        } else {
            truncate_chars(body.trim(), 120)
        };
        hits.push(row((id, kind, title, subtitle)));
    }

    let tasks: Vec<(Uuid, String, String, String, bool)> = sqlx::query_as(
        "SELECT id, title, notes, COALESCE(project_id::text, ''), completed FROM tasks
         WHERE user_id=$1 AND (title ILIKE $2 OR notes ILIKE $2)
         ORDER BY completed, due_date NULLS LAST LIMIT $3",
    )
    .bind(user_id)
    .bind(&like)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    for (id, title, notes, project, completed) in tasks {
        let subtitle = if project.is_empty() {
            if completed {
                "completed task".to_owned()
            } else {
                "task".to_owned()
            }
        } else {
            format!("{} · task", truncate_chars(&notes, 80))
        };
        hits.push(row((id, "task".to_owned(), title, subtitle)));
    }

    let projects: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, name, description FROM projects WHERE user_id=$1
         AND (name ILIKE $2 OR description ILIKE $2) ORDER BY updated_at DESC LIMIT $3",
    )
    .bind(user_id)
    .bind(&like)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    for (id, title, body) in projects {
        hits.push(row((id, "project".to_owned(), title, body)));
    }

    let books: Vec<(Uuid, String, String, String)> = sqlx::query_as(
        "SELECT id, title, author, COALESCE(review, '') FROM books WHERE user_id=$1
         AND (title ILIKE $2 OR author ILIKE $2 OR review ILIKE $2)
         ORDER BY updated_at DESC LIMIT $3",
    )
    .bind(user_id)
    .bind(&like)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    for (id, title, author, review) in books {
        let subtitle = if author.is_empty() { review } else { author };
        hits.push(row((id, "book".to_owned(), title, subtitle)));
    }

    let ideas: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, title, body FROM ideas WHERE user_id=$1 AND status='active'
         AND (title ILIKE $2 OR body ILIKE $2) ORDER BY captured_at DESC LIMIT $3",
    )
    .bind(user_id)
    .bind(&like)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    for (id, title, body) in ideas {
        hits.push(row((id, "idea".to_owned(), title, body)));
    }

    let habits: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, name, description FROM habits WHERE user_id=$1 AND active
         AND (name ILIKE $2 OR description ILIKE $2) LIMIT $3",
    )
    .bind(user_id)
    .bind(&like)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    for (id, title, body) in habits {
        hits.push(row((id, "habit".to_owned(), title, body)));
    }

    let journals: Vec<(Uuid, chrono::NaiveDate, Option<i16>)> = sqlx::query_as(
        "SELECT id, entry_date, mood FROM journal_entries WHERE user_id=$1
         AND entry_date::text ILIKE $2 ORDER BY entry_date DESC LIMIT $3",
    )
    .bind(user_id)
    .bind(&like)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    for (id, date, mood) in journals {
        let subtitle = mood
            .map(|value| format!("journal · {}", crate::views::common::mood_label(value)))
            .unwrap_or_else(|| "journal entry".to_owned());
        hits.push(row((
            id,
            "journal".to_owned(),
            format!("Journal · {}", date.format("%B %-d, %Y")),
            subtitle,
        )));
    }

    let inbox: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, title, note FROM inbox_items WHERE user_id=$1 AND status='open'
         AND (title ILIKE $2 OR note ILIKE $2) LIMIT $3",
    )
    .bind(user_id)
    .bind(&like)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    for (id, title, body) in inbox {
        hits.push(row((id, "inbox".to_owned(), title, body)));
    }

    hits.sort_by(|a, b| {
        let a_exact = a.title.to_lowercase().starts_with(&query.to_lowercase());
        let b_exact = b.title.to_lowercase().starts_with(&query.to_lowercase());
        b_exact.cmp(&a_exact).then_with(|| a.title.cmp(&b.title))
    });
    hits.truncate(limit as usize);
    Ok(hits)
}

pub async fn recent(
    pool: &PgPool,
    user_id: Uuid,
    limit: i64,
) -> Result<Vec<SearchHit>, sqlx::Error> {
    let rows: Vec<(Uuid, String, String, String)> = sqlx::query_as(
        "SELECT id, kind, title, COALESCE(substring(content_md, 1, 120), '') FROM notes
         WHERE user_id=$1 ORDER BY is_pinned DESC, updated_at DESC LIMIT $2",
    )
    .bind(user_id)
    .bind(limit.clamp(1, 50))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(row).collect())
}
