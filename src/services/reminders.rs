use std::time::Duration;

use chrono::{Timelike, Utc};
use uuid::Uuid;

use crate::state::AppState;

pub fn spawn(state: AppState) {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(60));
        loop {
            ticker.tick().await;
            if let Err(error) = run_once(&state).await {
                tracing::warn!("reminder worker tick failed: {error}");
            }
        }
    });
}

async fn run_once(state: &AppState) -> Result<(), sqlx::Error> {
    let users: Vec<(Uuid, String, String, chrono::NaiveTime, String)> = sqlx::query_as(
        "SELECT id, email, display_name, evening_nudge, timezone FROM users
         WHERE reminders_enabled AND evening_nudge IS NOT NULL",
    )
    .fetch_all(&state.pool)
    .await?;
    for (user_id, email, name, nudge, timezone) in users {
        let Ok(tz) = timezone.parse::<chrono_tz::Tz>() else {
            continue;
        };
        let now = Utc::now().with_timezone(&tz);
        let today = now.date_naive();
        let nudge_minutes = i64::from(nudge.hour()) * 60 + i64::from(nudge.minute());
        let now_minutes = i64::from(now.hour()) * 60 + i64::from(now.minute());
        if now_minutes < nudge_minutes || now_minutes > nudge_minutes + 10 {
            continue;
        }
        let already: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM reminder_sends WHERE user_id=$1 AND reminder_date=$2)",
        )
        .bind(user_id)
        .bind(today)
        .fetch_one(&state.pool)
        .await?;
        if already {
            continue;
        }
        let open_tasks: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM tasks WHERE user_id=$1 AND parent_task_id IS NULL AND NOT completed
             AND (due_date IS NULL OR due_date <= $2)",
        )
        .bind(user_id)
        .bind(today)
        .fetch_one(&state.pool)
        .await?;
        let journal_today: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM journal_entries WHERE user_id=$1 AND entry_date=$2)",
        )
        .bind(user_id)
        .bind(today)
        .fetch_one(&state.pool)
        .await?;
        if open_tasks == 0 && journal_today {
            continue;
        }
        let inserted = sqlx::query(
            "INSERT INTO reminder_sends (user_id, reminder_date) VALUES ($1,$2)
             ON CONFLICT DO NOTHING",
        )
        .bind(user_id)
        .bind(today)
        .execute(&state.pool)
        .await?;
        if inserted.rows_affected() == 0 {
            continue;
        }
        let summary = if open_tasks > 0 {
            format!(
                "{open_tasks} open task{} waiting",
                if open_tasks == 1 { "" } else { "s" }
            )
        } else {
            "the journal page is still blank today".to_owned()
        };
        let link = format!("{}/", state.config.base_url);
        if let Err(error) = state
            .mailer
            .send_nudge(&email, &name, &summary, &link, today)
            .await
        {
            tracing::warn!("evening nudge failed for user {user_id}: {error}");
        }
    }
    Ok(())
}
