use std::io::{Cursor, Write};

use chrono::Utc;
use sqlx::PgPool;
use uuid::Uuid;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use crate::{
    models::{Book, Idea, Journal, Media, Note, Project, Task},
    services::journal::list_entries,
    views::common::truncate_chars,
};

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("database error")]
    Database(#[from] sqlx::Error),
    #[error("journal error")]
    Journal(#[from] crate::services::journal::JournalError),
    #[error("zip error")]
    Zip(#[from] zip::result::ZipError),
    #[error("io error")]
    Io(#[from] std::io::Error),
}

fn filename(value: &str) -> String {
    let name = value
        .chars()
        .map(|ch| match ch {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            ch if ch.is_control() => ' ',
            ch => ch,
        })
        .collect::<String>();
    let name = name.trim().trim_matches('.').to_owned();
    if name.is_empty() {
        "untitled".to_owned()
    } else {
        truncate_chars(&name, 90)
    }
}

fn csv_bytes(headers: &[&str], rows: &[Vec<String>]) -> Result<Vec<u8>, ExportError> {
    let mut writer = csv::Writer::from_writer(Vec::new());
    writer
        .write_record(headers)
        .map_err(|_| ExportError::Io(std::io::Error::other("csv")))?;
    for row in rows {
        writer
            .write_record(row)
            .map_err(|_| ExportError::Io(std::io::Error::other("csv")))?;
    }
    writer
        .into_inner()
        .map_err(|_| ExportError::Io(std::io::Error::other("csv")))
}

pub async fn export_all(
    pool: &PgPool,
    journal_key: &[u8; 32],
    user_id: Uuid,
) -> Result<Vec<u8>, ExportError> {
    let notes: Vec<Note> =
        sqlx::query_as("SELECT * FROM notes WHERE user_id=$1 ORDER BY lower(title)")
            .bind(user_id)
            .fetch_all(pool)
            .await?;
    let projects: Vec<Project> =
        sqlx::query_as("SELECT * FROM projects WHERE user_id=$1 ORDER BY lower(name)")
            .bind(user_id)
            .fetch_all(pool)
            .await?;
    let tasks: Vec<Task> =
        sqlx::query_as("SELECT * FROM tasks WHERE user_id=$1 ORDER BY created_at")
            .bind(user_id)
            .fetch_all(pool)
            .await?;
    let books: Vec<Book> =
        sqlx::query_as("SELECT * FROM books WHERE user_id=$1 ORDER BY lower(title)")
            .bind(user_id)
            .fetch_all(pool)
            .await?;
    let ideas: Vec<Idea> =
        sqlx::query_as("SELECT * FROM ideas WHERE user_id=$1 ORDER BY captured_at")
            .bind(user_id)
            .fetch_all(pool)
            .await?;
    let journals: Vec<Journal> =
        sqlx::query_as("SELECT * FROM journals WHERE user_id=$1 ORDER BY name")
            .bind(user_id)
            .fetch_all(pool)
            .await?;
    let media: Vec<Media> =
        sqlx::query_as("SELECT * FROM media WHERE user_id=$1 ORDER BY created_at")
            .bind(user_id)
            .fetch_all(pool)
            .await?;
    let project_names: std::collections::HashMap<Uuid, String> = projects
        .iter()
        .map(|project| (project.id, project.name.clone()))
        .collect();

    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    for note in &notes {
        let folder = match note.kind.as_str() {
            "board" => "boards",
            "template" => "templates",
            "daily" => "daily",
            _ => "notes",
        };
        let path = format!("{folder}/{}.md", filename(&note.title));
        zip.start_file(path, options)?;
        let meta = format!(
            "---\ntitle: {}\nkind: {}\ntags: [{}]\nupdated: {}\n---\n\n",
            note.title.replace('\n', " "),
            note.kind,
            note.tags.join(", "),
            note.updated_at.to_rfc3339()
        );
        zip.write_all(meta.as_bytes())?;
        zip.write_all(note.content_md.as_bytes())?;
    }
    for note in notes.iter().filter(|note| note.kind == "board") {
        let path = format!("boards/{}.board", filename(&note.title));
        zip.start_file(path, options)?;
        zip.write_all(
            serde_json::to_string_pretty(&note.board)
                .unwrap_or_default()
                .as_bytes(),
        )?;
    }

    let project_rows: Vec<Vec<String>> = projects
        .iter()
        .map(|project| {
            vec![
                project.name.clone(),
                project.description.clone(),
                project.status.clone(),
                project.default_view.clone(),
                project.updated_at.to_rfc3339(),
            ]
        })
        .collect();
    zip.start_file("projects.csv", options)?;
    zip.write_all(&csv_bytes(
        &["name", "description", "status", "view", "updated"],
        &project_rows,
    )?)?;

    let task_rows: Vec<Vec<String>> = tasks
        .iter()
        .map(|task| {
            vec![
                task.title.clone(),
                task.notes.clone(),
                task.completed.to_string(),
                task.due_date
                    .map(|date| date.to_string())
                    .unwrap_or_default(),
                format!("P{}", task.priority),
                task.project_id
                    .and_then(|id| project_names.get(&id).cloned())
                    .unwrap_or_default(),
                task.parent_task_id
                    .map(|id| id.to_string())
                    .unwrap_or_default(),
                task.labels.join(", "),
                task.board_status.clone(),
                task.created_at.to_rfc3339(),
            ]
        })
        .collect();
    zip.start_file("tasks.csv", options)?;
    zip.write_all(&csv_bytes(
        &[
            "title",
            "notes",
            "completed",
            "due",
            "priority",
            "project",
            "parent_task_id",
            "labels",
            "board",
            "created",
        ],
        &task_rows,
    )?)?;

    let book_rows: Vec<Vec<String>> = books
        .iter()
        .map(|book| {
            vec![
                book.title.clone(),
                book.author.clone(),
                book.status.clone(),
                book.total_pages.to_string(),
                book.rating
                    .map(|rating| rating.to_string())
                    .unwrap_or_default(),
                book.review.clone(),
                book.started_on
                    .map(|date| date.to_string())
                    .unwrap_or_default(),
                book.finished_on
                    .map(|date| date.to_string())
                    .unwrap_or_default(),
            ]
        })
        .collect();
    zip.start_file("library.csv", options)?;
    zip.write_all(&csv_bytes(
        &[
            "title", "author", "status", "pages", "rating", "review", "started", "finished",
        ],
        &book_rows,
    )?)?;

    zip.start_file("ideas.json", options)?;
    zip.write_all(
        serde_json::to_string_pretty(
            &ideas
                .iter()
                .map(|idea| {
                    serde_json::json!({
                        "title": idea.title,
                        "body": idea.body,
                        "section": idea.section,
                        "status": idea.status,
                        "captured_at": idea.captured_at,
                    })
                })
                .collect::<Vec<_>>(),
        )
        .unwrap_or_default()
        .as_bytes(),
    )?;

    let mut journal_manifest = Vec::new();
    for journal in &journals {
        let entries = list_entries(
            pool,
            journal_key,
            user_id,
            Some(journal.id),
            None,
            None,
            10_000,
        )
        .await?;
        for entry in &entries {
            let path = format!(
                "journal/{}/{}-{}.md",
                filename(&journal.name),
                entry.entry_date.format("%Y-%m-%d"),
                filename(&entry.title)
            );
            zip.start_file(path, options)?;
            let meta = format!(
                "---\ntitle: {}\ndate: {}\nmood: {}\nenergy: {}\ntags: [{}]\n---\n\n",
                entry.title.replace('\n', " "),
                entry.entry_date,
                entry.mood.map(|mood| mood.to_string()).unwrap_or_default(),
                entry
                    .energy
                    .map(|energy| energy.to_string())
                    .unwrap_or_default(),
                entry.tags.join(", ")
            );
            zip.write_all(meta.as_bytes())?;
            zip.write_all(entry.body_md.as_bytes())?;
            journal_manifest.push(serde_json::json!({
                "journal": journal.name,
                "title": entry.title,
                "date": entry.entry_date,
                "mood": entry.mood,
                "energy": entry.energy,
                "weather": entry.weather,
                "location": entry.location,
                "tags": entry.tags,
                "word_count": entry.word_count,
                "body_markdown": entry.body_md,
            }));
        }
    }
    zip.start_file("journal.json", options)?;
    zip.write_all(
        serde_json::to_string_pretty(&journal_manifest)
            .unwrap_or_default()
            .as_bytes(),
    )?;

    zip.start_file("media.json", options)?;
    zip.write_all(
        serde_json::to_string_pretty(
            &media
                .iter()
                .map(|item| {
                    serde_json::json!({
                        "filename": item.filename,
                        "content_type": item.content_type,
                        "size_bytes": item.size_bytes,
                        "purpose": item.purpose,
                        "url": format!("/media/{}", item.id),
                    })
                })
                .collect::<Vec<_>>(),
        )
        .unwrap_or_default()
        .as_bytes(),
    )?;

    zip.start_file("prefill.json", options)?;
    zip.write_all(
        serde_json::to_string_pretty(&serde_json::json!({
            "exported_at": Utc::now().to_rfc3339(),
            "format": "prefill-backup-v1",
            "counts": {
                "notes": notes.len(),
                "projects": projects.len(),
                "tasks": tasks.len(),
                "books": books.len(),
                "ideas": ideas.len(),
                "journals": journals.len(),
                "media": media.len(),
            }
        }))
        .unwrap_or_default()
        .as_bytes(),
    )?;

    let cursor = zip.finish()?;
    Ok(cursor.into_inner())
}

pub async fn export_note(
    pool: &PgPool,
    user_id: Uuid,
    note_id: Uuid,
) -> Result<Option<(String, String)>, sqlx::Error> {
    let note: Option<Note> = sqlx::query_as("SELECT * FROM notes WHERE id=$1 AND user_id=$2")
        .bind(note_id)
        .bind(user_id)
        .fetch_optional(pool)
        .await?;
    Ok(note.map(|note| {
        let text = format!(
            "---\ntitle: {}\nkind: {}\ntags: [{}]\n---\n\n{}",
            note.title.replace('\n', " "),
            note.kind,
            note.tags.join(", "),
            note.content_md
        );
        (format!("{}.md", filename(&note.title)), text)
    }))
}
