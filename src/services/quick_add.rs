use chrono::{Datelike, NaiveDate, Weekday};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    auth::log_activity,
    models::User,
    services::{
        journal::{NewEntry, create_entry, find_entry, prompt_for, save_entry},
        notes::{NoteError, create_note},
    },
    views::common::today_for,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickTarget {
    Task,
    Inbox,
    Note,
    Idea,
    Journal,
    Done,
    Reading,
}

impl QuickTarget {
    pub fn parse(value: Option<&str>) -> Self {
        match value.unwrap_or("task").trim().to_lowercase().as_str() {
            "inbox" => Self::Inbox,
            "note" => Self::Note,
            "idea" => Self::Idea,
            "journal" => Self::Journal,
            "done" => Self::Done,
            "read" | "reading" => Self::Reading,
            _ => Self::Task,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Task => "task",
            Self::Inbox => "inbox",
            Self::Note => "note",
            Self::Idea => "idea",
            Self::Journal => "journal",
            Self::Done => "win",
            Self::Reading => "reading",
        }
    }
}

#[derive(Debug, Clone)]
pub struct QuickResult {
    pub redirect: String,
    pub toast: String,
}

#[derive(Debug, thiserror::Error)]
pub enum QuickError {
    #[error("Write something first.")]
    Empty,
    #[error("A note with that title already exists.")]
    DuplicateNote,
    #[error("That capture couldn't be saved. Try again.")]
    Database(#[from] sqlx::Error),
    #[error("Journal encryption failed.")]
    Crypto,
    #[error("Pick a journal first.")]
    NoJournal,
}

pub async fn execute(
    pool: &PgPool,
    key: &[u8; 32],
    user: &User,
    target: Option<&str>,
    text: &str,
) -> Result<QuickResult, QuickError> {
    let raw = text.trim();
    if raw.is_empty() {
        return Err(QuickError::Empty);
    }
    let (target, body) = split_prefix(raw, QuickTarget::parse(target));
    let body = body.trim().to_owned();
    if body.is_empty() {
        return Err(QuickError::Empty);
    }
    let today = today_for(user);

    match target {
        QuickTarget::Inbox => {
            sqlx::query(
                "INSERT INTO inbox_items (user_id, title, note, source) VALUES ($1, $2, '', 'quick_add')",
            )
            .bind(user.id)
            .bind(body.chars().take(1000).collect::<String>())
            .execute(pool)
            .await?;
            log_activity(
                pool,
                user.id,
                "capture",
                "Captured to Inbox",
                &body,
                None,
                None,
            )
            .await;
            Ok(QuickResult {
                redirect: "/inbox".into(),
                toast: "Captured to Inbox.".into(),
            })
        }
        QuickTarget::Idea => {
            let title: String = body.chars().take(300).collect();
            let id: Uuid = sqlx::query_scalar(
                "INSERT INTO ideas (user_id, title, body) VALUES ($1, $2, '') RETURNING id",
            )
            .bind(user.id)
            .bind(&title)
            .fetch_one(pool)
            .await?;
            log_activity(
                pool,
                user.id,
                "idea",
                "Captured an idea",
                &title,
                Some("idea"),
                Some(id),
            )
            .await;
            Ok(QuickResult {
                redirect: "/ideas".into(),
                toast: "Idea captured.".into(),
            })
        }
        QuickTarget::Done => {
            let title: String = body.chars().take(300).collect();
            sqlx::query(
                "INSERT INTO activity_events (user_id, kind, title) VALUES ($1, 'win', $2)",
            )
            .bind(user.id)
            .bind(&title)
            .execute(pool)
            .await?;
            Ok(QuickResult {
                redirect: "/record".into(),
                toast: "Win recorded.".into(),
            })
        }
        QuickTarget::Note => {
            let (title, markdown) = split_note_text(&body);
            let note = create_note(pool, user.id, &title, "note", None, &markdown, None)
                .await
                .map_err(|error| match error {
                    NoteError::DuplicateTitle => QuickError::DuplicateNote,
                    NoteError::Database(error) => QuickError::Database(error),
                })?;
            log_activity(
                pool,
                user.id,
                "note",
                "Created a note",
                &note.title,
                Some("note"),
                Some(note.id),
            )
            .await;
            Ok(QuickResult {
                redirect: format!("/notes/{}", note.id),
                toast: "Note created.".into(),
            })
        }
        QuickTarget::Journal => {
            let journal_id = crate::services::journal::default_journal(pool, user.id)
                .await?
                .ok_or(QuickError::NoJournal)?;
            if let Some(existing) = find_entry(pool, key, user.id, journal_id, today)
                .await
                .map_err(|_| QuickError::Crypto)?
            {
                let mut markdown = existing.body_md.clone();
                if !markdown.trim().is_empty() {
                    markdown.push_str("\n\n");
                }
                markdown.push_str(&body);
                save_entry(pool, key, user.id, existing.id, &existing.title, &markdown)
                    .await
                    .map_err(|_| QuickError::Crypto)?;
                return Ok(QuickResult {
                    redirect: format!("/journal/entry/{}", existing.id),
                    toast: "Added to today's journal.".into(),
                });
            }
            let title = today.format("%A, %-d %B").to_string();
            let entry = create_entry(
                pool,
                key,
                user.id,
                NewEntry {
                    journal_id,
                    date: today,
                    title: &title,
                    markdown: &body,
                    mood: None,
                    energy: None,
                    weather: "",
                    location: "",
                    prompt: prompt_for(today),
                    tags: &[],
                    photo_media_id: None,
                },
            )
            .await
            .map_err(|error| match error {
                crate::services::journal::JournalError::Duplicate => QuickError::DuplicateNote,
                _ => QuickError::Crypto,
            })?;
            Ok(QuickResult {
                redirect: format!("/journal/entry/{}", entry.id),
                toast: "Journal entry started.".into(),
            })
        }
        QuickTarget::Reading => {
            let (pages, book_title) = parse_reading(&body);
            if pages <= 0 || book_title.is_empty() {
                return Err(QuickError::Empty);
            }
            let book: Option<(Uuid, i32)> = sqlx::query_as(
                "SELECT id, COALESCE((SELECT max(page) FROM book_progress bp WHERE bp.book_id = books.id), 0)
                 FROM books WHERE user_id = $1 AND lower(title) LIKE lower($2)
                 ORDER BY (status = 'reading') DESC, updated_at DESC LIMIT 1",
            )
            .bind(user.id)
            .bind(format!("%{book_title}%"))
            .fetch_optional(pool)
            .await?;
            let (book_id, current) = if let Some((id, current)) = book {
                (id, current)
            } else {
                let id: Uuid = sqlx::query_scalar(
                    "INSERT INTO books (user_id, title, status, started_on) VALUES ($1, $2, 'reading', $3) RETURNING id",
                )
                .bind(user.id)
                .bind(book_title.chars().take(200).collect::<String>())
                .bind(today)
                .fetch_one(pool)
                .await?;
                (id, 0)
            };
            let new_page = current + pages;
            sqlx::query(
                "INSERT INTO book_progress (user_id, book_id, logged_on, page, delta) VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(user.id)
            .bind(book_id)
            .bind(today)
            .bind(new_page)
            .bind(pages)
            .execute(pool)
            .await?;
            sqlx::query("UPDATE books SET status = 'reading', started_on = COALESCE(started_on, $2), updated_at = now() WHERE id = $1")
                .bind(book_id)
                .bind(today)
                .execute(pool)
                .await?;
            log_activity(
                pool,
                user.id,
                "reading",
                "Read pages",
                &format!("{pages} pages · {book_title}"),
                Some("book"),
                Some(book_id),
            )
            .await;
            Ok(QuickResult {
                redirect: format!("/books/{book_id}"),
                toast: format!("Logged {pages} pages."),
            })
        }
        QuickTarget::Task => {
            let parsed = ParsedTask::parse(&body, today);
            let project: Option<(Uuid, Option<Uuid>)> = if let Some(project_name) = &parsed.project
            {
                sqlx::query_as(
                    "SELECT p.id, (SELECT id FROM project_sections s WHERE s.project_id = p.id ORDER BY sort_order, name LIMIT 1)
                     FROM projects p WHERE p.user_id = $1 AND lower(p.name) = lower($2) LIMIT 1",
                )
                .bind(user.id)
                .bind(project_name)
                .fetch_optional(pool)
                .await?
            } else {
                None
            };
            let note_id: Option<Uuid> = if let Some(note_name) = &parsed.note {
                sqlx::query_scalar(
                    "SELECT id FROM notes WHERE user_id = $1 AND (lower(title) = lower($2) OR exists (SELECT 1 FROM unnest(aliases) alias WHERE lower(alias) = lower($2))) LIMIT 1",
                )
                .bind(user.id)
                .bind(note_name)
                .fetch_optional(pool)
                .await?
            } else {
                None
            };
            let title: String = parsed.title.chars().take(500).collect();
            let task_id: Uuid = sqlx::query_scalar(
                "INSERT INTO tasks (user_id, project_id, section_id, note_id, title, priority, due_date, labels, is_focus)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, false) RETURNING id",
            )
            .bind(user.id)
            .bind(project.as_ref().map(|(id, _)| *id))
            .bind(project.as_ref().and_then(|(_, section)| *section))
            .bind(note_id)
            .bind(&title)
            .bind(parsed.priority)
            .bind(parsed.due_date)
            .bind(&parsed.labels)
            .fetch_one(pool)
            .await?;
            log_activity(
                pool,
                user.id,
                "task",
                "Added a task",
                &title,
                Some("task"),
                Some(task_id),
            )
            .await;
            Ok(QuickResult {
                redirect: "/".into(),
                toast: "Task added.".into(),
            })
        }
    }
}

fn split_prefix(text: &str, fallback: QuickTarget) -> (QuickTarget, String) {
    let lower = text.to_lowercase();
    for (prefix, target) in [
        ("idea:", QuickTarget::Idea),
        ("done:", QuickTarget::Done),
        ("note:", QuickTarget::Note),
        ("journal:", QuickTarget::Journal),
        ("task:", QuickTarget::Task),
        ("inbox:", QuickTarget::Inbox),
        ("read:", QuickTarget::Reading),
    ] {
        if lower.starts_with(prefix) {
            return (target, text[prefix.len()..].to_owned());
        }
    }
    (fallback, text.to_owned())
}

fn split_note_text(text: &str) -> (String, String) {
    if let Some((title, body)) = text.split_once('|') {
        (
            title.trim().chars().take(200).collect(),
            body.trim().to_owned(),
        )
    } else if let Some((title, body)) = text.split_once('\n') {
        (
            title.trim().chars().take(200).collect(),
            body.trim().to_owned(),
        )
    } else {
        (text.trim().chars().take(200).collect(), String::new())
    }
}

fn parse_reading(text: &str) -> (i32, String) {
    static READING_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let regex = READING_RE.get_or_init(|| {
        regex::Regex::new(r"(?i)^read(?:ing)?\s+(\d+)\s+pages?(?:\s+of)?\s+(.+)$")
            .expect("reading regex")
    });
    if let Some(caps) = regex.captures(text.trim()) {
        let pages = caps[1].parse::<i32>().unwrap_or(0).clamp(0, 5000);
        let mut title = caps[2].trim().to_owned();
        if title.to_lowercase().starts_with("the book ") {
            title = title[9..].to_owned();
        }
        (pages, title)
    } else {
        let pages_re = regex::Regex::new(r"(?i)(\d+)\s+pages?").expect("pages regex");
        let pages = pages_re
            .captures(text)
            .and_then(|caps| caps.get(1))
            .and_then(|m| m.as_str().parse::<i32>().ok())
            .unwrap_or(0);
        let title = pages_re.replace(text, "").trim().to_owned();
        (pages, title)
    }
}

#[derive(Debug, Default)]
struct ParsedTask {
    title: String,
    priority: i16,
    due_date: Option<NaiveDate>,
    labels: Vec<String>,
    project: Option<String>,
    note: Option<String>,
}

impl ParsedTask {
    fn parse(text: &str, today: NaiveDate) -> Self {
        let mut parsed = Self {
            priority: 2,
            due_date: Some(today),
            ..Default::default()
        };
        let mut remaining = text.to_owned();

        static NOTE_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        let note_re =
            NOTE_RE.get_or_init(|| regex::Regex::new(r"\[\[([^\]]+)\]\]").expect("note regex"));
        if let Some(caps) = note_re.captures(&remaining) {
            parsed.note = Some(caps[1].trim().to_owned());
            remaining = note_re.replace_all(&remaining, " ").into_owned();
        }

        static PROJECT_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        let project_re = PROJECT_RE.get_or_init(|| {
            regex::Regex::new(r"(?:^|\s)/([A-Za-z0-9][A-Za-z0-9_-]*)").expect("project regex")
        });
        if let Some(caps) = project_re.captures(&remaining) {
            parsed.project = Some(caps[1].to_owned());
            remaining = project_re.replace_all(&remaining, " ").into_owned();
        }

        static PRIORITY_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        let priority_re = PRIORITY_RE.get_or_init(|| {
            regex::Regex::new(r"(?i)(?:^|\s)p([1-4])(?:\s|$)").expect("priority regex")
        });
        if let Some(caps) = priority_re.captures(&remaining) {
            parsed.priority = caps[1].parse().unwrap_or(2);
            remaining = priority_re.replace_all(&remaining, " ").into_owned();
        }

        static LABEL_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        let label_re = LABEL_RE.get_or_init(|| {
            regex::Regex::new(r"(?:^|\s)[#@]([A-Za-z0-9][A-Za-z0-9_-]*)").expect("label regex")
        });
        for caps in label_re.captures_iter(&remaining) {
            let label = caps[1].to_lowercase();
            if !parsed.labels.contains(&label) {
                parsed.labels.push(label);
            }
        }
        remaining = label_re.replace_all(&remaining, " ").into_owned();

        static DATE_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        let date_re = DATE_RE.get_or_init(|| {
            regex::Regex::new(r"(?i)(?:^|\s)(today|tomorrow|mon(?:day)?|tue(?:sday)?|wed(?:nesday)?|thu(?:rsday)?|fri(?:day)?|sat(?:urday)?|sun(?:day)?)(?:\s|$)").expect("date regex")
        });
        if let Some(caps) = date_re.captures(&remaining) {
            if let Some(date) = parse_date_word(caps[1].trim(), today) {
                parsed.due_date = Some(date);
            }
            remaining = date_re.replace_all(&remaining, " ").into_owned();
        }

        let title = remaining
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .trim_matches(['-', ':', ' '])
            .to_owned();
        parsed.title = if title.is_empty() {
            text.trim().to_owned()
        } else {
            title
        };
        parsed
    }
}

fn parse_date_word(word: &str, today: NaiveDate) -> Option<NaiveDate> {
    let word = word.to_lowercase();
    match word.as_str() {
        "today" => Some(today),
        "tomorrow" => Some(today + chrono::Duration::days(1)),
        _ => {
            let target = match &word[..3.min(word.len())] {
                "mon" => Weekday::Mon,
                "tue" => Weekday::Tue,
                "wed" => Weekday::Wed,
                "thu" => Weekday::Thu,
                "fri" => Weekday::Fri,
                "sat" => Weekday::Sat,
                "sun" => Weekday::Sun,
                _ => return None,
            };
            let current = i64::from(today.weekday().num_days_from_monday());
            let desired = i64::from(target.num_days_from_monday());
            let days = (desired - current).rem_euclid(7);
            Some(today + chrono::Duration::days(days))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_tokens_are_parsed() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 6).unwrap();
        let parsed = ParsedTask::parse(
            "Review KV cache #systems @research /Build p1 tomorrow",
            today,
        );
        assert_eq!(parsed.title, "Review KV cache");
        assert_eq!(parsed.priority, 1);
        assert_eq!(parsed.labels, vec!["systems", "research"]);
        assert_eq!(parsed.project.as_deref(), Some("Build"));
        assert_eq!(parsed.due_date, Some(today + chrono::Duration::days(1)));
    }

    #[test]
    fn tokens_do_not_run_the_remaining_words_together() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 6).unwrap();
        let parsed = ParsedTask::parse("Draft p2 tomorrow notes", today);
        assert_eq!(parsed.title, "Draft notes");
        assert_eq!(parsed.due_date, Some(today + chrono::Duration::days(1)));
    }

    #[test]
    fn wikilinks_are_lifted_out_of_task_titles() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 6).unwrap();
        let parsed = ParsedTask::parse("Finish [[KV Cache]] notes p2", today);
        assert_eq!(parsed.note.as_deref(), Some("KV Cache"));
        assert_eq!(parsed.title, "Finish notes");
        assert_eq!(parsed.priority, 2);
    }

    #[test]
    fn reading_prefix_is_understood() {
        assert_eq!(parse_reading("read 25 pages of The Mom Test").0, 25);
        assert_eq!(
            parse_reading("read 25 pages of The Mom Test").1,
            "The Mom Test"
        );
    }

    #[test]
    fn weekday_dates_are_upcoming() {
        let sunday = NaiveDate::from_ymd_opt(2026, 12, 6).unwrap();
        assert_eq!(
            parse_date_word("mon", sunday),
            Some(NaiveDate::from_ymd_opt(2026, 12, 7).unwrap())
        );
    }
}
