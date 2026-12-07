use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{
        HeaderMap, HeaderValue, StatusCode,
        content::Json,
        content::multipart::Multipart,
        error::{SeeOther, see_other},
        header, page, path_param, route,
    },
    view::{View, view},
};
use uuid::Uuid;

use crate::{
    auth::{current, log_activity},
    models::Media,
    state::{config, pool, state},
    views::common::{flash_url, fmt_day_year, query_value, truncate_chars},
};

path_param!(media_id: Uuid else not_found);

#[derive(Debug, Deserialize)]
pub struct DeleteForm {}

#[derive(Debug, Deserialize)]
pub struct RenameForm {
    pub filename: String,
    pub redirect: Option<String>,
}

pub(crate) fn sniff_content_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some("image/png");
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("image/gif");
    }
    if bytes.len() > 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    if bytes.len() > 12 && &bytes[4..8] == b"ftyp" {
        let brand = &bytes[8..12];
        if brand == b"avif" || brand == b"avis" {
            return Some("image/avif");
        }
        if brand == b"isom" || brand == b"mp42" || brand == b"iso2" {
            return Some("video/mp4");
        }
    }
    if bytes.starts_with(b"%PDF-") {
        return Some("application/pdf");
    }
    if bytes.starts_with(b"ID3") || bytes.starts_with(&[0xFF, 0xFB]) {
        return Some("audio/mpeg");
    }
    if !bytes.is_empty()
        && bytes.len() < 1024 * 1024
        && !bytes.contains(&0)
        && std::str::from_utf8(bytes).is_ok()
    {
        return Some("text/plain; charset=utf-8");
    }
    None
}

pub(crate) fn safe_filename(value: Option<&str>) -> String {
    let name = value
        .unwrap_or("file")
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("file")
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_' | ' '))
        .take(120)
        .collect::<String>();
    if name.trim_matches('.').is_empty() {
        "file".to_owned()
    } else {
        name
    }
}

fn header_map(content_type: &str, filename: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    if let Ok(value) = HeaderValue::from_str(content_type) {
        headers.insert(header::CONTENT_TYPE, value);
    }
    let disposition = format!("inline; filename=\"{}\"", filename.replace('"', ""));
    if let Ok(value) = HeaderValue::from_str(&disposition) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=86400"),
    );
    if !content_type.starts_with("image/") {
        headers.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("sandbox"),
        );
    }
    headers
}

#[route(POST "/(app)/media")]
pub async fn upload(
    cx: &Cx,
    mut multipart: Multipart,
) -> Result<(StatusCode, Json<serde_json::Value>)> {
    let user = current(cx);
    let max = config(cx).upload_max_bytes;
    let mut file_name = None;
    let mut purpose = "attachment".to_owned();
    let mut bytes = Vec::new();
    while let Some(field) = multipart.next_field().await? {
        let name = field.name().map(str::to_owned);
        let file = field.file_name().map(str::to_owned);
        if name.as_deref() == Some("purpose") {
            let value = field.text().await?;
            if matches!(
                value.as_str(),
                "avatar" | "note" | "board" | "attachment" | "journal"
            ) {
                purpose = value;
            }
            continue;
        }
        if name.as_deref() == Some("file") {
            file_name = file;
            let data = field.bytes().await?;
            if data.len() > max {
                return Ok((
                    StatusCode::PAYLOAD_TOO_LARGE,
                    Json(
                        serde_json::json!({ "error": "That file is larger than the upload limit." }),
                    ),
                ));
            }
            bytes = data.to_vec();
        }
    }
    if bytes.is_empty() {
        return Ok((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Choose a file to upload." })),
        ));
    }
    let Some(content_type) = sniff_content_type(&bytes) else {
        return Ok((
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Json(serde_json::json!({
                "error": "Only PNG, JPEG, GIF, WebP, AVIF, MP4, PDF, MP3 and small text files are supported."
            })),
        ));
    };
    let filename = safe_filename(file_name.as_deref());
    let id = Uuid::new_v4();
    let key = format!("{}/{}/{}", user.id, id, filename);
    if let Err(error) = state(cx)
        .storage
        .put(&key, content_type, bytes.clone())
        .await
    {
        tracing::error!("upload failed: {error}");
        return Ok((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": "Could not store the file." })),
        ));
    }
    let result: std::result::Result<(), sqlx::Error> = sqlx::query(
        "INSERT INTO media (id, user_id, object_key, filename, content_type, size_bytes, purpose)
         VALUES ($1,$2,$3,$4,$5,$6,$7)",
    )
    .bind(id)
    .bind(user.id)
    .bind(&key)
    .bind(&filename)
    .bind(content_type)
    .bind(bytes.len() as i64)
    .bind(&purpose)
    .execute(pool(cx))
    .await
    .map(|_| ());
    if let Err(error) = result {
        state(cx).storage.delete(&key).await;
        return Ok((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": format!("Could not record the file: {error}") })),
        ));
    }
    log_activity(
        pool(cx),
        user.id,
        "media.upload",
        "Uploaded a file",
        &filename,
        Some("media"),
        Some(id),
    )
    .await;
    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({
            "id": id,
            "url": format!("/media/{id}"),
            "filename": filename,
            "content_type": content_type,
            "size": bytes.len(),
        })),
    ))
}

#[route(GET "/(app)/media/{media_id}")]
pub async fn serve(cx: &Cx) -> Result<(HeaderMap, Vec<u8>)> {
    let user = current(cx);
    let item: Option<Media> = sqlx::query_as("SELECT * FROM media WHERE id=$1 AND user_id=$2")
        .bind(media_id(cx)?)
        .bind(user.id)
        .fetch_optional(pool(cx))
        .await?;
    let Some(item) = item else {
        return Err(topcoat::router::error::not_found().into());
    };
    let bytes = state(cx)
        .storage
        .get(&item.object_key)
        .await
        .map_err(|error| {
            tracing::error!("media read failed: {error}");
            topcoat::router::error::not_found()
        })?;
    Ok((header_map(&item.content_type, &item.filename), bytes))
}

#[route(POST "/(app)/media/{media_id}/delete")]
pub async fn delete(
    cx: &Cx,
    _form: topcoat::router::content::Form<DeleteForm>,
) -> Result<SeeOther> {
    let user = current(cx);
    let item: Option<Media> = sqlx::query_as("SELECT * FROM media WHERE id=$1 AND user_id=$2")
        .bind(media_id(cx)?)
        .bind(user.id)
        .fetch_optional(pool(cx))
        .await?;
    if let Some(item) = item {
        state(cx).storage.delete(&item.object_key).await;
        sqlx::query("UPDATE books SET cover_media_id=NULL WHERE cover_media_id=$1 AND user_id=$2")
            .bind(item.id)
            .bind(user.id)
            .execute(pool(cx))
            .await?;
        sqlx::query("DELETE FROM media WHERE id=$1 AND user_id=$2")
            .bind(item.id)
            .bind(user.id)
            .execute(pool(cx))
            .await?;
    }
    Ok(see_other(flash_url("/files", Some("File deleted"), None)))
}

#[route(POST "/(app)/media/{media_id}/rename")]
pub async fn rename(
    cx: &Cx,
    topcoat::router::content::Form(form): topcoat::router::content::Form<RenameForm>,
) -> Result<SeeOther> {
    let filename = safe_filename(Some(form.filename.trim()));
    sqlx::query("UPDATE media SET filename=$3 WHERE id=$1 AND user_id=$2")
        .bind(media_id(cx)?)
        .bind(current(cx).id)
        .bind(filename)
        .execute(pool(cx))
        .await?;
    Ok(see_other(flash_url(
        &crate::web::quick_add::safe_return(form.redirect.as_deref(), "/files"),
        Some("File renamed"),
        None,
    )))
}

#[page("/(app)/files")]
pub async fn files(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let purpose_filter = query_value(cx, "purpose").unwrap_or_default();
    let files: Vec<Media> =
        sqlx::query_as("SELECT * FROM media WHERE user_id=$1 ORDER BY created_at DESC LIMIT 400")
            .bind(user.id)
            .fetch_all(pool)
            .await?;
    let visible: Vec<Media> = files
        .iter()
        .filter(|item| purpose_filter.is_empty() || item.purpose == purpose_filter)
        .cloned()
        .collect();
    let total_bytes: i64 = files.iter().map(|item| item.size_bytes).sum();
    let images = files
        .iter()
        .filter(|item| item.content_type.starts_with("image/"))
        .count();
    let documents = files
        .iter()
        .filter(|item| {
            !item.content_type.starts_with("image/") && !item.content_type.starts_with("video/")
        })
        .count();
    let max_mb = config(cx).upload_max_bytes / (1024 * 1024);

    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div>
                        <div class="pf-eyebrow">"Settings / Files"</div>
                        <h1 class="pf-page-title display">"Files"</h1>
                        <p class="pf-page-sub">"Images and attachments used by notes, boards and your avatar. Private to your account."</p>
                    </div>
                    <div class="pf-actions"><a class="pf-btn" href="/settings">"Settings"</a></div>
                </div>

                <form method="post" action="/media" enctype="multipart/form-data" class="pf-card" style="margin-bottom:18px">
                    <div class="pf-card-head"><span class="pf-card-title">"Upload a file"</span><span class="tiny muted">(format!("up to {max_mb} MB"))</span></div>
                    <div class="row wrap" style="gap:6px">
                        <input class="pf-input" type="file" name="file" required="true" aria-label="File" accept="image/*,application/pdf,audio/mpeg,video/mp4,text/plain">
                        <select class="pf-select" name="purpose" aria-label="Purpose" style="width:auto">
                            <option value="attachment">"Attachment"</option>
                            <option value="note">"Note image"</option>
                            <option value="board">"Board image"</option>
                            <option value="avatar">"Avatar"</option>
                            <option value="journal">"Journal"</option>
                        </select>
                        <button class="pf-btn primary" type="submit">"Upload"</button>
                    </div>
                    <p class="hint" style="margin:6px 0 0">"Allowed: PNG, JPEG, GIF, WebP, AVIF, MP4, PDF, MP3 and small UTF-8 text files. Content is sniffed server-side."</p>
                </form>

                <div class="pf-grid-3" style="margin-bottom:16px">
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(files.len())</span><span class="label">"Files"</span></div></div>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(format!("{:.1} MB", total_bytes as f64 / 1048576.0))</span><span class="label">"Stored"</span></div></div>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(format!("{} / {}", images, documents))</span><span class="label">"Images / docs"</span></div></div>
                </div>

                <div class="row wrap" style="gap:2px;margin-bottom:10px">
                    <a class=(if purpose_filter.is_empty() { "pf-btn ghost sm active" } else { "pf-btn ghost sm" }) href="/files">"All"</a>
                    for (key, label) in [("note", "Notes"), ("board", "Boards"), ("avatar", "Avatars"), ("journal", "Journal"), ("attachment", "Attachments")] {
                        <a class=(if purpose_filter == key { "pf-btn ghost sm active" } else { "pf-btn ghost sm" }) href=(format!("/files?purpose={key}"))>(label)</a>
                    }
                </div>

                if visible.is_empty() {
                    <div class="pf-empty page">
                        <span class="icon icon-lg muted">"image"</span>
                        <div class="pf-empty-title">"No files yet"</div>
                        <p class="pf-empty-copy">"Upload an image from a note or board, or choose a file above. Only you can open these files."</p>
                    </div>
                } else {
                    <div class="pf-media-grid">
                        for item in &visible {
                            <div class="pf-media-card" data-context="file" data-file-id=(item.id.to_string()) data-file-name=(item.filename.clone()) data-file-url=(format!("/media/{}", item.id))>
                                <div class="pf-media-preview">
                                    if item.content_type.starts_with("image/") {
                                        <img src=(format!("/media/{}", item.id)) alt=(item.filename.as_str()) loading="lazy">
                                    } else {
                                        <span class="icon icon-lg muted">(if item.content_type == "application/pdf" { "picture_as_pdf" } else if item.content_type.starts_with("video/") { "movie" } else { "description" })</span>
                                    }
                                </div>
                                <div class="stack" style="gap:2px;min-width:0">
                                    <span class="small truncate" title=(item.filename.as_str())>(truncate_chars(&item.filename, 36))</span>
                                    <span class="tiny muted">(format!("{} · {}", item.purpose, fmt_day_year(item.created_at.date_naive())))</span>
                                    <span class="tiny muted">(format!("{:.0} KB", item.size_bytes as f64 / 1024.0))</span>
                                </div>
                                <div class="row between">
                                    <a class="pf-btn ghost sm" href=(format!("/media/{}", item.id)) target="_blank" rel="noopener">"Open"</a>
                                    <form method="post" action=(format!("/media/{}/delete", item.id))>
                                        <button class="pf-btn ghost icon-only sm" type="submit" aria-label="Delete file"><span class="icon icon-xs danger">"delete"</span></button>
                                    </form>
                                </div>
                            </div>
                        }
                    </div>
                }
            </div>

            <aside class="pf-context" aria-label="Files context">
                <div class="pf-context-head"><span>"STORAGE"</span><span class="tiny muted">(format!("{} items", files.len()))</span></div>
                <div class="pf-context-section">
                    <h3>"Where files live"</h3>
                    <div class="pf-card compact small muted">
                        if state(cx).storage.configured() {
                            "Uploads go to Cloudflare R2 through the S3 API. The app serves them through an authenticated route, so bucket URLs never leak."
                        } else {
                            "Object storage is not configured, so uploads are kept on local disk under UPLOAD_DIR. Set R2_* variables for production."
                        }
                    </div>
                </div>
                <div class="pf-context-section">
                    <h3>"Limits"</h3>
                    <div class="pf-card compact stack" style="gap:4px">
                        <div class="row between small"><span class="muted">"Per file"</span><span>(format!("{max_mb} MB"))</span></div>
                        <div class="row between small"><span class="muted">"Types"</span><span>"images, PDF, MP4, MP3, text"</span></div>
                    </div>
                </div>
                <div class="pf-context-section">
                    <h3>"Deleting"</h3>
                    <div class="pf-card compact small muted">"Delete removes the row and the stored object. Notes that reference the file will show a broken image."</div>
                </div>
            </aside>
        </div>
    })
}
