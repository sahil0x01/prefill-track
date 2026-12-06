use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::FromRow;
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct User {
    pub id: Uuid,
    pub email: String,
    pub password_hash: String,
    pub display_name: String,
    pub timezone: String,
    pub week_start: i16,
    pub default_view_mode: String,
    pub vim_mode: bool,
    pub spellcheck: bool,
    pub link_format: String,
    pub auto_update_links: bool,
    pub default_journal_id: Option<Uuid>,
    pub evening_nudge: Option<NaiveTime>,
    pub reminders_enabled: bool,
    pub reading_goal: i32,
    pub last_backup_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct Area {
    pub id: Uuid,
    pub user_id: Uuid,
    pub name: String,
    pub color: String,
    pub sort_order: i32,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct Project {
    pub id: Uuid,
    pub user_id: Uuid,
    pub area_id: Option<Uuid>,
    pub name: String,
    pub description: String,
    pub status: String,
    pub default_view: String,
    pub color: String,
    pub sort_order: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct ProjectSection {
    pub id: Uuid,
    pub project_id: Uuid,
    pub name: String,
    pub sort_order: i32,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct Folder {
    pub id: Uuid,
    pub user_id: Uuid,
    pub parent_id: Option<Uuid>,
    pub name: String,
    pub sort_order: i32,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct Note {
    pub id: Uuid,
    pub user_id: Uuid,
    pub folder_id: Option<Uuid>,
    pub title: String,
    pub kind: String,
    pub content_md: String,
    pub content_html: String,
    pub properties: Value,
    pub property_schema: Value,
    pub tags: Vec<String>,
    pub aliases: Vec<String>,
    pub status: String,
    pub source_url: Option<String>,
    pub board: Option<Value>,
    pub daily_date: Option<NaiveDate>,
    pub is_pinned: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Note {
    pub fn is_board(&self) -> bool {
        self.kind == "board"
    }

    pub fn is_template(&self) -> bool {
        self.kind == "template"
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct Task {
    pub id: Uuid,
    pub user_id: Uuid,
    pub project_id: Option<Uuid>,
    pub section_id: Option<Uuid>,
    pub note_id: Option<Uuid>,
    pub title: String,
    pub notes: String,
    pub priority: i16,
    pub due_date: Option<NaiveDate>,
    pub completed: bool,
    pub completed_at: Option<DateTime<Utc>>,
    pub labels: Vec<String>,
    pub is_focus: bool,
    pub board_status: String,
    pub sort_order: i32,
    pub source: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct InboxItem {
    pub id: Uuid,
    pub user_id: Uuid,
    pub title: String,
    pub note: String,
    pub source: String,
    pub status: String,
    pub captured_at: DateTime<Utc>,
    pub triaged_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, FromRow)]
pub struct Habit {
    pub id: Uuid,
    pub user_id: Uuid,
    pub name: String,
    pub description: String,
    pub protocol: String,
    pub target_minutes: Option<i32>,
    pub unit: String,
    pub active: bool,
    pub sort_order: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct HabitLog {
    pub id: Uuid,
    pub user_id: Uuid,
    pub habit_id: Uuid,
    pub log_date: NaiveDate,
    pub completed: bool,
    pub minutes: Option<i32>,
    pub note: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct Book {
    pub id: Uuid,
    pub user_id: Uuid,
    pub title: String,
    pub author: String,
    pub publisher: String,
    pub total_pages: i32,
    pub status: String,
    pub rating: Option<i16>,
    pub review: String,
    pub note_id: Option<Uuid>,
    pub cover_media_id: Option<Uuid>,
    pub started_on: Option<NaiveDate>,
    pub finished_on: Option<NaiveDate>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Book {
    pub fn current_page(&self) -> i32 {
        0
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct BookProgress {
    pub id: Uuid,
    pub user_id: Uuid,
    pub book_id: Uuid,
    pub logged_on: NaiveDate,
    pub page: i32,
    pub delta: i32,
    pub note: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct Idea {
    pub id: Uuid,
    pub user_id: Uuid,
    pub title: String,
    pub body: String,
    pub section: String,
    pub status: String,
    pub captured_at: DateTime<Utc>,
    pub promoted_task_id: Option<Uuid>,
    pub promoted_project_id: Option<Uuid>,
    pub promoted_note_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct ActivityEvent {
    pub id: Uuid,
    pub user_id: Uuid,
    pub kind: String,
    pub title: String,
    pub detail: String,
    pub occurred_at: DateTime<Utc>,
    pub entity_type: Option<String>,
    pub entity_id: Option<Uuid>,
    pub metadata: Value,
    pub hidden: bool,
}

#[derive(Debug, Clone, FromRow)]
pub struct Journal {
    pub id: Uuid,
    pub user_id: Uuid,
    pub name: String,
    pub description: String,
    pub color: String,
    pub is_locked: bool,
    pub passcode_hash: Option<String>,
    pub sort_order: i32,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct JournalEntry {
    pub id: Uuid,
    pub user_id: Uuid,
    pub journal_id: Uuid,
    pub entry_date: NaiveDate,
    pub title: String,
    #[sqlx(skip)]
    pub body_html: String,
    #[sqlx(skip)]
    pub body_md: String,
    pub mood: Option<i16>,
    pub energy: Option<i16>,
    pub weather: String,
    pub location: String,
    pub prompt: String,
    pub tags: Vec<String>,
    pub photo_media_id: Option<Uuid>,
    pub word_count: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// A journal entry exactly as stored: the body columns stay encrypted.
#[derive(Debug, Clone, FromRow)]
pub struct EncryptedJournalEntry {
    pub id: Uuid,
    pub user_id: Uuid,
    pub journal_id: Uuid,
    pub entry_date: NaiveDate,
    pub title: String,
    pub body_enc: Vec<u8>,
    pub mood: Option<i16>,
    pub energy: Option<i16>,
    pub weather: String,
    pub location: String,
    pub prompt: String,
    pub tags: Vec<String>,
    pub photo_media_id: Option<Uuid>,
    pub word_count: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct WeeklyReview {
    pub id: Uuid,
    pub user_id: Uuid,
    pub week_start: NaiveDate,
    pub wins: String,
    pub needs_attention: String,
    pub reflection: String,
    pub journal_entry_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct Media {
    pub id: Uuid,
    pub user_id: Uuid,
    pub object_key: String,
    pub filename: String,
    pub content_type: String,
    pub size_bytes: i64,
    pub purpose: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct SavedSearch {
    pub id: Uuid,
    pub user_id: Uuid,
    pub name: String,
    pub query: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchHit {
    pub kind: String,
    pub id: String,
    pub title: String,
    pub path: String,
    pub snippet: String,
    pub href: String,
    pub meta: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LinkPreview {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub snippet: String,
    pub backlinks: i64,
    pub tags: Vec<String>,
    pub href: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PickerItem {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub subtitle: String,
    pub href: String,
}

#[derive(Debug, Deserialize)]
pub struct QuickAddForm {
    pub text: String,
    pub target: Option<String>,
}
