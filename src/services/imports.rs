use std::collections::HashMap;
use std::io::{Cursor, Read};

use chrono::{DateTime, NaiveDate, Utc};
use sqlx::PgPool;
use uuid::Uuid;

use crate::services::{
    journal::{NewEntry, create_entry, default_journal},
    notes::create_note,
};

#[derive(Debug, Default, serde::Serialize)]
pub struct ImportReport {
    pub imported: i64,
    pub skipped: i64,
    pub notes: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("that file could not be read")]
    BadFile,
    #[error("database error")]
    Database(#[from] sqlx::Error),
    #[error("note error")]
    Note(#[from] crate::services::notes::NoteError),
    #[error("journal error")]
    Journal(#[from] crate::services::journal::JournalError),
    #[error("zip error")]
    Zip(#[from] zip::result::ZipError),
    #[error("csv error")]
    Csv(#[from] csv::Error),
    #[error("json error")]
    Json(#[from] serde_json::Error),
}

fn clean_name(value: &str) -> String {
    value.trim().trim_matches('#').trim().to_owned()
}

fn split_tags(value: &str) -> Vec<String> {
    value
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split([',', ';'])
        .map(clean_name)
        .filter(|tag| !tag.is_empty() && tag.len() <= 40)
        .take(30)
        .collect()
}

fn frontmatter(text: &str) -> (HashMap<String, String>, &str) {
    let mut map = HashMap::new();
    if let Some(rest) = text.strip_prefix("---\n") {
        if let Some(end) = rest.find("\n---") {
            let header = &rest[..end];
            for line in header.lines() {
                if let Some((key, value)) = line.split_once(':') {
                    map.insert(key.trim().to_lowercase(), value.trim().to_owned());
                }
            }
            let body = &rest[end + 4..];
            return (map, body.trim_start_matches(['\n', '\r']));
        }
    }
    (map, text)
}

pub async fn import_obsidian(
    pool: &PgPool,
    user_id: Uuid,
    bytes: &[u8],
) -> Result<ImportReport, ImportError> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| ImportError::BadFile)?;
    if archive.len() > 4000 {
        return Err(ImportError::BadFile);
    }
    let mut total = 0usize;
    let mut entries: Vec<(String, String)> = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_owned();
        if !name.to_lowercase().ends_with(".md") || name.contains("/.") || name.starts_with('.') {
            continue;
        }
        total += entry.size() as usize;
        if total > 60 * 1024 * 1024 || entry.size() > 8 * 1024 * 1024 {
            return Err(ImportError::BadFile);
        }
        let mut text = String::new();
        entry
            .read_to_string(&mut text)
            .map_err(|_| ImportError::BadFile)?;
        entries.push((name, text));
    }
    let mut report = ImportReport::default();
    let mut created: Vec<Uuid> = Vec::new();
    let mut folder_cache: HashMap<String, Uuid> = HashMap::new();
    for (path, text) in entries.iter().take(1500) {
        let (meta, body) = frontmatter(text);
        let stem = path
            .rsplit('/')
            .next()
            .unwrap_or(path)
            .trim_end_matches(".md")
            .trim_end_matches(".MD");
        let title = meta
            .get("title")
            .map(|value| value.trim_matches(['"', '\'']).to_owned())
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| stem.to_owned());
        let folder_id = if let Some((folder, _)) = path.rsplit_once('/') {
            let mut current = String::new();
            let mut parent: Option<Uuid> = None;
            let mut id = None;
            for segment in folder
                .split('/')
                .filter(|segment| !segment.is_empty() && !segment.starts_with('.'))
            {
                if !current.is_empty() {
                    current.push('/');
                }
                current.push_str(segment);
                if let Some(existing) = folder_cache.get(&current) {
                    parent = Some(*existing);
                    id = Some(*existing);
                    continue;
                }
                let folder_name = segment.chars().take(100).collect::<String>();
                let inserted: Uuid = sqlx::query_scalar(
                    "INSERT INTO folders (user_id, parent_id, name) VALUES ($1,$2,$3) RETURNING id",
                )
                .bind(user_id)
                .bind(parent)
                .bind(&folder_name)
                .fetch_one(pool)
                .await?;
                folder_cache.insert(current.clone(), inserted);
                parent = Some(inserted);
                id = Some(inserted);
            }
            id
        } else {
            None
        };
        let mut title = title.chars().take(180).collect::<String>();
        let mut attempt = 0;
        loop {
            match create_note(pool, user_id, &title, "note", folder_id, body, None).await {
                Ok(note) => {
                    let tags = meta
                        .get("tags")
                        .map(|value| split_tags(value))
                        .unwrap_or_default();
                    if !tags.is_empty() {
                        sqlx::query("UPDATE notes SET tags=$3 WHERE id=$1 AND user_id=$2")
                            .bind(note.id)
                            .bind(user_id)
                            .bind(&tags)
                            .execute(pool)
                            .await?;
                    }
                    created.push(note.id);
                    report.imported += 1;
                    if report.notes.len() < 8 {
                        report.notes.push(note.title.clone());
                    }
                    break;
                }
                Err(crate::services::notes::NoteError::DuplicateTitle) => {
                    attempt += 1;
                    if attempt > 20 {
                        report.skipped += 1;
                        break;
                    }
                    title = format!("{} (imported {})", stem, attempt);
                }
                Err(error) => return Err(ImportError::Note(error)),
            }
        }
    }
    for note_id in created {
        let markdown: Option<String> =
            sqlx::query_scalar("SELECT content_md FROM notes WHERE id=$1 AND user_id=$2")
                .bind(note_id)
                .bind(user_id)
                .fetch_optional(pool)
                .await?;
        if let Some(markdown) = markdown {
            crate::services::notes::save_markdown(pool, user_id, note_id, &markdown)
                .await
                .ok();
        }
    }
    Ok(report)
}

fn header_index(record: &csv::StringRecord, names: &[&str]) -> Option<usize> {
    record.iter().position(|header| {
        let header = header.trim().to_lowercase().replace([' ', '-'], "_");
        names.iter().any(|name| header == *name)
    })
}

pub async fn import_tasks_csv(
    pool: &PgPool,
    user_id: Uuid,
    bytes: &[u8],
    source: &str,
) -> Result<ImportReport, ImportError> {
    let text = String::from_utf8_lossy(bytes);
    let mut reader = csv::ReaderBuilder::new()
        .flexible(true)
        .trim(csv::Trim::All)
        .from_reader(text.as_bytes());
    let headers = reader.headers()?.clone();
    let title_idx = header_index(&headers, &["content", "title", "task", "name"])
        .ok_or(ImportError::BadFile)?;
    let due_idx = header_index(&headers, &["due_date", "due", "date"]);
    let priority_idx = header_index(&headers, &["priority"]);
    let completed_idx = header_index(&headers, &["completed", "completed_at", "done"]);
    let project_idx = header_index(&headers, &["project", "project_name", "list"]);
    let labels_idx = header_index(&headers, &["labels", "label", "tags"]);
    let notes_idx = header_index(&headers, &["description", "notes", "note"]);
    let mut report = ImportReport::default();
    let mut project_cache: HashMap<String, Uuid> = HashMap::new();
    let fallback_project: Uuid = sqlx::query_scalar(
        "INSERT INTO projects (user_id, name, description)
         SELECT $1, $2, $3 WHERE NOT EXISTS (
            SELECT 1 FROM projects WHERE user_id=$1 AND lower(name)=lower($2)
         ) RETURNING id",
    )
    .bind(user_id)
    .bind(format!("Imported from {source}"))
    .bind("Created by the importer")
    .fetch_optional(pool)
    .await?
    .or_else(|| None)
    .unwrap_or_else(Uuid::nil);
    let fallback_project = if fallback_project.is_nil() {
        sqlx::query_scalar(
            "SELECT id FROM projects WHERE user_id=$1 AND lower(name)=lower($2) LIMIT 1",
        )
        .bind(user_id)
        .bind(format!("Imported from {source}"))
        .fetch_one(pool)
        .await?
    } else {
        fallback_project
    };
    for record in reader.records().take(5000) {
        let record = record?;
        let Some(title) = record
            .get(title_idx)
            .map(str::trim)
            .filter(|title| !title.is_empty())
        else {
            report.skipped += 1;
            continue;
        };
        let project_name = project_idx
            .and_then(|index| record.get(index))
            .map(str::trim)
            .filter(|name| !name.is_empty());
        let project_id = if let Some(name) = project_name {
            if let Some(id) = project_cache.get(name) {
                *id
            } else {
                let id = sqlx::query_scalar::<_, Uuid>(
                    "INSERT INTO projects (user_id, name) VALUES ($1,$2) RETURNING id",
                )
                .bind(user_id)
                .bind(name.chars().take(160).collect::<String>())
                .fetch_one(pool)
                .await?;
                project_cache.insert(name.to_owned(), id);
                id
            }
        } else {
            fallback_project
        };
        let due = due_idx
            .and_then(|index| record.get(index))
            .and_then(|value| {
                NaiveDate::parse_from_str(value.trim().get(..10).unwrap_or(""), "%Y-%m-%d").ok()
            });
        let priority = priority_idx
            .and_then(|index| record.get(index))
            .map(|value| value.trim().to_lowercase())
            .map(|value| match value.as_str() {
                "p1" | "1" | "urgent" | "high" => 1,
                "p3" | "3" | "low" => 3,
                "p4" | "4" | "none" => 4,
                _ => 2,
            })
            .unwrap_or(2);
        let completed = completed_idx
            .and_then(|index| record.get(index))
            .map(|value| {
                let value = value.trim().to_lowercase();
                !value.is_empty() && value != "false" && value != "0" && value != "no"
            })
            .unwrap_or(false);
        let labels = labels_idx
            .and_then(|index| record.get(index))
            .map(split_tags)
            .unwrap_or_default();
        let notes = notes_idx
            .and_then(|index| record.get(index))
            .unwrap_or("")
            .chars()
            .take(4000)
            .collect::<String>();
        sqlx::query(
            "INSERT INTO tasks (user_id, project_id, title, notes, priority, due_date, labels, completed, completed_at, source)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,CASE WHEN $8 THEN now() ELSE NULL END,$9)",
        )
        .bind(user_id)
        .bind(project_id)
        .bind(title.chars().take(500).collect::<String>())
        .bind(notes)
        .bind(priority)
        .bind(due)
        .bind(&labels)
        .bind(completed)
        .bind(source)
        .execute(pool)
        .await?;
        report.imported += 1;
        if report.notes.len() < 8 {
            report.notes.push(title.chars().take(80).collect());
        }
    }
    Ok(report)
}

pub async fn import_storygraph(
    pool: &PgPool,
    user_id: Uuid,
    bytes: &[u8],
) -> Result<ImportReport, ImportError> {
    let text = String::from_utf8_lossy(bytes);
    let mut reader = csv::ReaderBuilder::new()
        .flexible(true)
        .trim(csv::Trim::All)
        .from_reader(text.as_bytes());
    let headers = reader.headers()?.clone();
    let title_idx = header_index(&headers, &["title", "book_title"]).ok_or(ImportError::BadFile)?;
    let author_idx = header_index(&headers, &["author", "authors"]);
    let status_idx = header_index(&headers, &["read_status", "readstatus", "status", "shelf"]);
    let pages_idx = header_index(&headers, &["number_of_pages", "pages", "page_count"]);
    let rating_idx = header_index(&headers, &["star_rating", "rating", "my_rating"]);
    let review_idx = header_index(&headers, &["review", "my_review", "review_text"]);
    let finished_idx = header_index(&headers, &["date_read", "last_date_read", "finished"]);
    let mut report = ImportReport::default();
    for record in reader.records().take(5000) {
        let record = record?;
        let Some(title) = record
            .get(title_idx)
            .map(str::trim)
            .filter(|title| !title.is_empty())
        else {
            report.skipped += 1;
            continue;
        };
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM books WHERE user_id=$1 AND lower(title)=lower($2))",
        )
        .bind(user_id)
        .bind(title)
        .fetch_one(pool)
        .await?;
        if exists {
            report.skipped += 1;
            continue;
        }
        let author = author_idx
            .and_then(|index| record.get(index))
            .unwrap_or("")
            .chars()
            .take(200)
            .collect::<String>();
        let status = status_idx
            .and_then(|index| record.get(index))
            .unwrap_or("")
            .to_lowercase();
        let status = if status.contains("read")
            && !status.contains("currently")
            && !status.contains("to-")
        {
            "done"
        } else if status.contains("currently") || status.contains("reading") {
            "reading"
        } else {
            "to_read"
        };
        let pages = pages_idx
            .and_then(|index| record.get(index))
            .and_then(|value| value.parse::<i32>().ok())
            .unwrap_or(0)
            .clamp(0, 20_000);
        let rating = rating_idx
            .and_then(|index| record.get(index))
            .and_then(|value| value.parse::<f64>().ok())
            .map(|value| value.round().clamp(0.0, 5.0) as i16);
        let review = review_idx
            .and_then(|index| record.get(index))
            .unwrap_or("")
            .chars()
            .take(20_000)
            .collect::<String>();
        let finished = finished_idx
            .and_then(|index| record.get(index))
            .and_then(|value| {
                NaiveDate::parse_from_str(value.trim().get(..10).unwrap_or(""), "%Y-%m-%d").ok()
            });
        sqlx::query(
            "INSERT INTO books (user_id, title, author, status, total_pages, rating, review, finished_on, started_on)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,CASE WHEN $4='reading' THEN CURRENT_DATE ELSE NULL END)",
        )
        .bind(user_id)
        .bind(title.chars().take(300).collect::<String>())
        .bind(author)
        .bind(status)
        .bind(pages)
        .bind(rating)
        .bind(review)
        .bind(finished)
        .execute(pool)
        .await?;
        report.imported += 1;
    }
    Ok(report)
}

pub async fn import_dayone(
    pool: &PgPool,
    journal_key: &[u8; 32],
    user_id: Uuid,
    bytes: &[u8],
) -> Result<ImportReport, ImportError> {
    let mut json_bytes = bytes.to_vec();
    if bytes.starts_with(b"PK") {
        let mut archive =
            zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| ImportError::BadFile)?;
        let mut found = None;
        for index in 0..archive.len().min(50) {
            let name = archive.by_index(index)?.name().to_lowercase();
            if name.ends_with(".json") {
                let mut file = archive.by_index(index)?;
                let mut data = Vec::new();
                file.read_to_end(&mut data)
                    .map_err(|_| ImportError::BadFile)?;
                if data.len() < 80 * 1024 * 1024 {
                    found = Some(data);
                    break;
                }
            }
        }
        json_bytes = found.ok_or(ImportError::BadFile)?;
    }
    let value: serde_json::Value = serde_json::from_slice(&json_bytes)?;
    let entries = value
        .get("entries")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_default();
    let journal_id = if let Some(id) = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM journals WHERE user_id=$1 AND lower(name)='day one import' LIMIT 1",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await?
    {
        id
    } else {
        sqlx::query_scalar(
            "INSERT INTO journals (user_id, name, description, color)
             VALUES ($1,'Day One import','Imported from Day One','dot-purple') RETURNING id",
        )
        .bind(user_id)
        .fetch_one(pool)
        .await?
    };
    let mut report = ImportReport::default();
    for entry in entries.iter().take(3000) {
        let text = entry
            .get("text")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let created = entry
            .get("creationDate")
            .and_then(serde_json::Value::as_str)
            .and_then(|value| DateTime::parse_from_rfc3339(value).ok())
            .map(|value| value.with_timezone(&Utc).date_naive())
            .unwrap_or_else(|| Utc::now().date_naive());
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM journal_entries WHERE journal_id=$1 AND entry_date=$2)",
        )
        .bind(journal_id)
        .bind(created)
        .fetch_one(pool)
        .await?;
        if exists {
            report.skipped += 1;
            continue;
        }
        let title = entry
            .get("title")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| created.format("%A, %B %-d").to_string());
        let tags: Vec<String> = entry
            .get("tags")
            .and_then(serde_json::Value::as_array)
            .map(|tags| {
                tags.iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(str::to_owned)
                    .take(20)
                    .collect()
            })
            .unwrap_or_default();
        let clean = text.replace('\u{fffc}', "").replace("\r\n", "\n");
        match create_entry(
            pool,
            journal_key,
            user_id,
            NewEntry {
                journal_id,
                date: created,
                title: &title,
                markdown: &clean,
                mood: None,
                energy: None,
                weather: "",
                location: entry
                    .get("location")
                    .and_then(|location| location.get("placeName"))
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or(""),
                prompt: "",
                tags: &tags,
                photo_media_id: None,
            },
        )
        .await
        {
            Ok(_) => report.imported += 1,
            Err(_) => report.skipped += 1,
        }
    }
    let _ = default_journal(pool, user_id).await;
    Ok(report)
}
