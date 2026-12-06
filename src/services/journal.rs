use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    crypto::{decrypt_journal, encrypt_journal},
    models::{EncryptedJournalEntry, JournalEntry},
    services::markdown::{render_markdown, word_count},
};

const PROMPTS: &[&str] = &[
    "Where did your attention go today?",
    "What felt heavy, and what made it lighter?",
    "What is one thing you want to remember about today?",
    "What did you learn that you did not know yesterday?",
    "What would you tell yourself one year ago?",
    "Who or what are you grateful for today?",
    "What are you avoiding, and why?",
    "What small thing went better than expected?",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JournalBody {
    pub html: String,
    pub markdown: String,
}

#[derive(Debug, thiserror::Error)]
pub enum JournalError {
    #[error("journal encryption failed")]
    Crypto,
    #[error("that journal is locked")]
    Locked,
    #[error("journal database operation failed")]
    Database(#[from] sqlx::Error),
    #[error("that entry already exists")]
    Duplicate,
}

pub fn prompt_for(date: NaiveDate) -> &'static str {
    let index = ((i64::from(date.year()) * 400 + i64::from(date.ordinal())).unsigned_abs() as usize) % PROMPTS.len();
    PROMPTS[index]
}

pub fn encrypt_body(
    key: &[u8; 32],
    html: &str,
    markdown: &str,
) -> Result<Vec<u8>, JournalError> {
    let payload = serde_json::to_string(&JournalBody {
        html: html.to_owned(),
        markdown: markdown.to_owned(),
    })
    .map_err(|_| JournalError::Crypto)?;
    let (nonce, ciphertext) = encrypt_journal(key, &payload).map_err(|_| JournalError::Crypto)?;
    let mut out = Vec::with_capacity(nonce.len() + ciphertext.len());
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

pub fn decrypt_body(key: &[u8; 32], stored: &[u8]) -> Result<JournalBody, JournalError> {
    if stored.len() < 13 {
        return Err(JournalError::Crypto);
    }
    let (nonce, ciphertext) = stored.split_at(12);
    let json = decrypt_journal(key, nonce, ciphertext).map_err(|_| JournalError::Crypto)?;
    serde_json::from_str(&json).map_err(|_| JournalError::Crypto)
}

pub fn decrypt_entry(
    key: &[u8; 32],
    encrypted: EncryptedJournalEntry,
) -> Result<JournalEntry, JournalError> {
    let body = decrypt_body(key, &encrypted.body_enc)?;
    Ok(JournalEntry {
        id: encrypted.id,
        user_id: encrypted.user_id,
        journal_id: encrypted.journal_id,
        entry_date: encrypted.entry_date,
        title: encrypted.title,
        body_html: body.html,
        body_md: body.markdown,
        mood: encrypted.mood,
        energy: encrypted.energy,
        weather: encrypted.weather,
        location: encrypted.location,
        prompt: encrypted.prompt,
        tags: encrypted.tags,
        photo_media_id: encrypted.photo_media_id,
        word_count: encrypted.word_count,
        created_at: encrypted.created_at,
        updated_at: encrypted.updated_at,
    })
}

pub struct NewEntry<'a> {
    pub journal_id: Uuid,
    pub date: NaiveDate,
    pub title: &'a str,
    pub markdown: &'a str,
    pub mood: Option<i16>,
    pub energy: Option<i16>,
    pub weather: &'a str,
    pub location: &'a str,
    pub prompt: &'a str,
    pub tags: &'a [String],
    pub photo_media_id: Option<Uuid>,
}

pub async fn create_entry(
    pool: &PgPool,
    key: &[u8; 32],
    user_id: Uuid,
    entry: NewEntry<'_>,
) -> Result<JournalEntry, JournalError> {
    let journal: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM journals WHERE id = $1 AND user_id = $2")
            .bind(entry.journal_id)
            .bind(user_id)
            .fetch_optional(pool)
            .await?;
    if journal.is_none() {
        return Err(JournalError::Database(sqlx::Error::RowNotFound));
    }
    let rendered = render_markdown(pool, user_id, entry.markdown).await?;
    let body_enc = encrypt_body(key, &rendered.html, entry.markdown)?;
    let count = word_count(entry.markdown);
    let inserted: Result<(Uuid,), sqlx::Error> = sqlx::query_as(
        "INSERT INTO journal_entries
          (user_id, journal_id, entry_date, title, body_enc, mood, energy, weather, location, prompt, tags, photo_media_id, word_count)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)
         ON CONFLICT (journal_id, entry_date) DO NOTHING
         RETURNING id",
    )
    .bind(user_id)
    .bind(entry.journal_id)
    .bind(entry.date)
    .bind(entry.title.trim())
    .bind(&body_enc)
    .bind(entry.mood)
    .bind(entry.energy)
    .bind(entry.weather)
    .bind(entry.location)
    .bind(entry.prompt)
    .bind(entry.tags)
    .bind(entry.photo_media_id)
    .bind(count)
    .fetch_one(pool)
    .await;
    let id = match inserted {
        Ok((id,)) => id,
        Err(sqlx::Error::RowNotFound) => return Err(JournalError::Duplicate),
        Err(error) => return Err(JournalError::Database(error)),
    };
    load_entry(pool, key, user_id, id).await
}

pub async fn load_entry(
    pool: &PgPool,
    key: &[u8; 32],
    user_id: Uuid,
    entry_id: Uuid,
) -> Result<JournalEntry, JournalError> {
    let encrypted: EncryptedJournalEntry =
        sqlx::query_as("SELECT * FROM journal_entries WHERE id = $1 AND user_id = $2")
            .bind(entry_id)
            .bind(user_id)
            .fetch_one(pool)
            .await?;
    decrypt_entry(key, encrypted)
}

pub async fn find_entry(
    pool: &PgPool,
    key: &[u8; 32],
    user_id: Uuid,
    journal_id: Uuid,
    date: NaiveDate,
) -> Result<Option<JournalEntry>, JournalError> {
    let encrypted: Option<EncryptedJournalEntry> = sqlx::query_as(
        "SELECT * FROM journal_entries WHERE user_id = $1 AND journal_id = $2 AND entry_date = $3",
    )
    .bind(user_id)
    .bind(journal_id)
    .bind(date)
    .fetch_optional(pool)
    .await?;
    encrypted
        .map(|entry| decrypt_entry(key, entry))
        .transpose()
}

pub async fn save_entry(
    pool: &PgPool,
    key: &[u8; 32],
    user_id: Uuid,
    entry_id: Uuid,
    title: &str,
    markdown: &str,
) -> Result<JournalEntry, JournalError> {
    let rendered = render_markdown(pool, user_id, markdown).await?;
    let body_enc = encrypt_body(key, &rendered.html, markdown)?;
    let count = word_count(markdown);
    let updated = sqlx::query(
        "UPDATE journal_entries SET title = $3, body_enc = $4, word_count = $5, updated_at = now()
         WHERE id = $1 AND user_id = $2",
    )
    .bind(entry_id)
    .bind(user_id)
    .bind(title.trim().chars().take(200).collect::<String>())
    .bind(&body_enc)
    .bind(count)
    .execute(pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(JournalError::Database(sqlx::Error::RowNotFound));
    }
    load_entry(pool, key, user_id, entry_id).await
}

pub async fn list_entries(
    pool: &PgPool,
    key: &[u8; 32],
    user_id: Uuid,
    journal_id: Option<Uuid>,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
    limit: i64,
) -> Result<Vec<JournalEntry>, JournalError> {
    let encrypted: Vec<EncryptedJournalEntry> = sqlx::query_as(
        "SELECT * FROM journal_entries
         WHERE user_id = $1
           AND ($2::uuid IS NULL OR journal_id = $2)
           AND ($3::date IS NULL OR entry_date >= $3)
           AND ($4::date IS NULL OR entry_date <= $4)
         ORDER BY entry_date DESC, updated_at DESC LIMIT $5",
    )
    .bind(user_id)
    .bind(journal_id)
    .bind(from)
    .bind(to)
    .bind(limit.clamp(1, 500))
    .fetch_all(pool)
    .await?;
    encrypted
        .into_iter()
        .map(|entry| decrypt_entry(key, entry))
        .collect()
}

pub async fn search_entries(
    pool: &PgPool,
    key: &[u8; 32],
    user_id: Uuid,
    query: &str,
    limit: i64,
) -> Result<Vec<JournalEntry>, JournalError> {
    let entries = list_entries(pool, key, user_id, None, None, None, 1000).await?;
    let query = query.to_lowercase();
    Ok(entries
        .into_iter()
        .filter(|entry| {
            entry.title.to_lowercase().contains(&query)
                || entry.body_md.to_lowercase().contains(&query)
                || entry.tags.iter().any(|tag| tag.to_lowercase().contains(&query))
        })
        .take(limit.clamp(1, 100) as usize)
        .collect())
}

pub async fn default_journal(pool: &PgPool, user_id: Uuid) -> Result<Option<Uuid>, sqlx::Error> {
    let journal: Option<Option<Uuid>> =
        sqlx::query_scalar("SELECT default_journal_id FROM users WHERE id = $1")
            .bind(user_id)
            .fetch_optional(pool)
            .await?;
    if let Some(Some(id)) = journal {
        return Ok(Some(id));
    }
    sqlx::query_scalar("SELECT id FROM journals WHERE user_id = $1 ORDER BY sort_order, name LIMIT 1")
        .bind(user_id)
        .fetch_optional(pool)
        .await
}

pub async fn is_unlocked(
    pool: &PgPool,
    user_id: Uuid,
    journal_id: Uuid,
    session_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let locked: Option<bool> =
        sqlx::query_scalar("SELECT is_locked FROM journals WHERE id = $1 AND user_id = $2")
            .bind(journal_id)
            .bind(user_id)
            .fetch_optional(pool)
            .await?;
    match locked {
        Some(false) | None => Ok(true),
        Some(true) => {
            let unlocked: Option<i32> = sqlx::query_scalar(
                "SELECT 1 FROM journal_unlocks
                 WHERE journal_id = $1 AND session_id = $2 AND user_id = $3 AND expires_at > now()",
            )
            .bind(journal_id)
            .bind(session_id)
            .bind(user_id)
            .fetch_optional(pool)
            .await?;
            Ok(unlocked.is_some())
        }
    }
}

pub async fn unlock(
    pool: &PgPool,
    user_id: Uuid,
    journal_id: Uuid,
    session_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO journal_unlocks (user_id, journal_id, session_id, expires_at)
         VALUES ($1, $2, $3, now() + interval '12 hours')
         ON CONFLICT (journal_id, session_id)
         DO UPDATE SET expires_at = now() + interval '12 hours', user_id = $1",
    )
    .bind(user_id)
    .bind(journal_id)
    .bind(session_id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn lock(pool: &PgPool, user_id: Uuid, journal_id: Uuid, session_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM journal_unlocks WHERE journal_id = $1 AND session_id = $2 AND user_id = $3")
        .bind(journal_id)
        .bind(session_id)
        .bind(user_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub fn excerpt(entry: &JournalEntry, limit: usize) -> String {
    let text = crate::services::markdown::strip_html(&entry.body_html);
    let cleaned = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if cleaned.chars().count() <= limit {
        cleaned
    } else {
        let mut output: String = cleaned.chars().take(limit.saturating_sub(1)).collect();
        output.push('…');
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypted_bodies_roundtrip() {
        let key = [9u8; 32];
        let stored = encrypt_body(&key, "<p>hello</p>", "hello").unwrap();
        let body = decrypt_body(&key, &stored).unwrap();
        assert_eq!(body.html, "<p>hello</p>");
        assert_eq!(body.markdown, "hello");
    }

    #[test]
    fn prompts_are_stable_per_day() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 6).unwrap();
        assert_eq!(prompt_for(date), prompt_for(date));
        assert!(!prompt_for(date).is_empty());
    }
}
