use topcoat::{
    Result,
    context::Cx,
    router::{
        HeaderMap, HeaderValue,
        content::multipart::Multipart,
        error::{SeeOther, see_other},
        header, path_param, route,
    },
};
use uuid::Uuid;

use crate::{
    auth::{current, log_activity},
    services::{
        exports::{export_all, export_note},
        imports::{
            ImportReport, import_dayone, import_obsidian, import_storygraph, import_tasks_csv,
        },
    },
    state::{config, pool},
    views::common::{flash_url, fmt_day_year, sanitize_filename},
};

path_param!(note_id: Uuid else not_found);
path_param!(kind: String else not_found);

fn attachment_headers(filename: &str, content_type: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    if let Ok(value) = HeaderValue::from_str(content_type) {
        headers.insert(header::CONTENT_TYPE, value);
    }
    let disposition = format!("attachment; filename=\"{}\"", sanitize_filename(filename));
    if let Ok(value) = HeaderValue::from_str(&disposition) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    headers
}

#[route(GET "/(app)/export/all")]
pub async fn export_all_route(cx: &Cx) -> Result<(HeaderMap, Vec<u8>)> {
    let user = current(cx);
    let bytes = export_all(pool(cx), &config(cx).journal_key, user.id)
        .await
        .map_err(|error| {
            tracing::error!("export failed: {error}");
            topcoat::router::error::internal_server_error(std::io::Error::other(error.to_string()))
        })?;
    sqlx::query("UPDATE users SET last_backup_at=now() WHERE id=$1")
        .bind(user.id)
        .execute(pool(cx))
        .await?;
    log_activity(
        pool(cx),
        user.id,
        "data.export",
        "Exported a full backup",
        &format!("{} bytes", bytes.len()),
        Some("settings"),
        None,
    )
    .await;
    let filename = format!(
        "prefill-backup-{}.zip",
        fmt_day_year(chrono::Utc::now().date_naive()).replace(' ', "-")
    );
    Ok((attachment_headers(&filename, "application/zip"), bytes))
}

#[route(GET "/(app)/export/json")]
pub async fn export_json_route(cx: &Cx) -> Result<(HeaderMap, Vec<u8>)> {
    let user = current(cx);
    let pool = pool(cx);
    let notes: Vec<(Uuid, String, String, String)> = sqlx::query_as(
        "SELECT id, title, kind, content_md FROM notes WHERE user_id=$1 ORDER BY lower(title)",
    )
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    let tasks: Vec<(Uuid, String, bool)> = sqlx::query_as(
        "SELECT id, title, completed FROM tasks WHERE user_id=$1 ORDER BY created_at",
    )
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    let payload = serde_json::json!({
        "exported_at": chrono::Utc::now().to_rfc3339(),
        "user": user.email,
        "notes": notes.iter().map(|(id, title, kind, body)| serde_json::json!({
            "id": id, "title": title, "kind": kind, "markdown": body,
        })).collect::<Vec<_>>(),
        "tasks": tasks.iter().map(|(id, title, completed)| serde_json::json!({
            "id": id, "title": title, "completed": completed,
        })).collect::<Vec<_>>(),
    });
    sqlx::query("UPDATE users SET last_backup_at=now() WHERE id=$1")
        .bind(user.id)
        .execute(pool)
        .await?;
    let bytes = serde_json::to_vec_pretty(&payload).unwrap_or_default();
    Ok((
        attachment_headers("prefill-export.json", "application/json"),
        bytes,
    ))
}

#[route(GET "/(app)/export/note/{note_id}")]
pub async fn export_note_route(cx: &Cx) -> Result<(HeaderMap, Vec<u8>)> {
    let user = current(cx);
    let Some((filename, markdown)) = export_note(pool(cx), user.id, *note_id(cx)?).await? else {
        return Err(topcoat::router::error::not_found().into());
    };
    Ok((
        attachment_headers(&filename, "text/markdown; charset=utf-8"),
        markdown.into_bytes(),
    ))
}

#[route(POST "/(app)/import/{kind}")]
pub async fn import_route(cx: &Cx, mut multipart: Multipart) -> Result<SeeOther> {
    let user = current(cx);
    let kind = kind(cx)?.clone();
    let mut bytes = Vec::new();
    while let Some(field) = multipart.next_field().await? {
        if field.name() == Some("file") {
            let data = field.bytes().await?;
            if data.len() > 60 * 1024 * 1024 {
                return Ok(see_other(flash_url(
                    "/settings#data",
                    None,
                    Some("That import file is larger than 60 MB."),
                )));
            }
            bytes = data.to_vec();
        }
    }
    if bytes.is_empty() {
        return Ok(see_other(flash_url(
            "/settings#data",
            None,
            Some("Choose a file to import."),
        )));
    }
    let result: std::result::Result<ImportReport, crate::services::imports::ImportError> =
        match kind.as_str() {
            "obsidian" => import_obsidian(pool(cx), user.id, &bytes).await,
            "todoist" | "ticktick" => {
                import_tasks_csv(pool(cx), user.id, &bytes, "Todoist / TickTick").await
            }
            "storygraph" => import_storygraph(pool(cx), user.id, &bytes).await,
            "dayone" => import_dayone(pool(cx), &config(cx).journal_key, user.id, &bytes).await,
            _ => {
                return Ok(see_other(flash_url(
                    "/settings#data",
                    None,
                    Some("Unknown import format."),
                )));
            }
        };
    match result {
        Ok(report) => {
            log_activity(
                pool(cx),
                user.id,
                "import.run",
                "Imported data",
                &format!(
                    "{} imported, {} skipped ({})",
                    report.imported, report.skipped, kind
                ),
                Some("settings"),
                None,
            )
            .await;
            Ok(see_other(flash_url(
                "/settings#data",
                Some(&format!(
                    "Imported {} item{} ({} skipped)",
                    report.imported,
                    if report.imported == 1 { "" } else { "s" },
                    report.skipped
                )),
                None,
            )))
        }
        Err(error) => {
            tracing::warn!("import failed: {error}");
            Ok(see_other(flash_url(
                "/settings#data",
                None,
                Some(&format!("Import failed: {error}")),
            )))
        }
    }
}
