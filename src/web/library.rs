use chrono::{Datelike, Duration};
use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{
        content::{Form, multipart::Multipart},
        error::{SeeOther, see_other},
        page, path_param, route,
    },
    view::{View, view},
};
use uuid::Uuid;

use crate::{
    auth::{current, log_activity},
    models::{Book, BookProgress},
    services::notes::create_note,
    state::{config, pool, state},
    views::common::{flash_url, fmt_day, progress, today_for, truncate_chars},
    web::media::{safe_filename, sniff_content_type},
};

path_param!(book_id: Uuid else not_found);

#[derive(Debug, Deserialize)]
pub struct BookForm {
    pub title: String,
    pub author: Option<String>,
    pub publisher: Option<String>,
    pub total_pages: Option<i32>,
    pub status: Option<String>,
    pub redirect: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct BookUpdateForm {
    pub title: String,
    pub author: Option<String>,
    pub publisher: Option<String>,
    pub total_pages: Option<i32>,
    pub status: Option<String>,
    pub review: Option<String>,
    pub rating: Option<i16>,
}

#[derive(Debug, Deserialize)]
pub struct ProgressForm {
    pub page: i32,
    pub note: Option<String>,
    pub redirect: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RatingForm {
    pub rating: Option<i16>,
}

#[derive(Debug, Deserialize)]
pub struct StatusForm {
    pub status: String,
    pub redirect: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct EmptyForm {}

const STATUSES: [(&str, &str); 5] = [
    ("reading", "Reading"),
    ("up_next", "Up next"),
    ("to_read", "To read"),
    ("done", "Finished"),
    ("dropped", "Dropped"),
];

fn status(value: Option<&str>) -> &'static str {
    match value {
        Some("reading") => "reading",
        Some("to_read") => "to_read",
        Some("done") => "done",
        Some("dropped") => "dropped",
        _ => "up_next",
    }
}

fn status_label(value: &str) -> &'static str {
    STATUSES
        .iter()
        .find(|(key, _)| *key == value)
        .map(|(_, label)| *label)
        .unwrap_or("Book")
}

#[page("/(app)/library")]
pub async fn library(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let books: Vec<Book> =
        sqlx::query_as("SELECT * FROM books WHERE user_id = $1 ORDER BY updated_at DESC")
            .bind(user.id)
            .fetch_all(pool)
            .await?;
    let latest: Vec<(Uuid, i32)> = sqlx::query_as(
        "SELECT DISTINCT ON (book_id) book_id, page FROM book_progress
         WHERE user_id = $1 ORDER BY book_id, logged_on DESC, created_at DESC",
    )
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    let pages: std::collections::HashMap<Uuid, i32> = latest.into_iter().collect();
    let reading: Vec<Book> = books
        .iter()
        .filter(|book| book.status == "reading")
        .cloned()
        .collect();
    let this_year = today_for(user).year();
    let finished_this_year = books
        .iter()
        .filter(|book| book.status == "done")
        .filter(|book| {
            book.finished_on
                .map(|date| date.year() == this_year)
                .unwrap_or(false)
        })
        .count();
    let pages_week: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(GREATEST(delta, 0)), 0) FROM book_progress
         WHERE user_id = $1 AND logged_on >= $2",
    )
    .bind(user.id)
    .bind(today_for(user) - Duration::days(7))
    .fetch_one(pool)
    .await?;
    let goal = i64::from(user.reading_goal.max(1));
    let finished_count = books.iter().filter(|book| book.status == "done").count() as i64;
    let (goal_bar, goal_percent) = progress(finished_count.min(goal), goal);
    let filter = crate::views::common::query_value(cx, "status");
    let create = crate::views::common::query_value(cx, "new").is_some();
    let visible: Vec<Book> = books
        .iter()
        .filter(|book| {
            filter
                .as_deref()
                .map(|value| book.status == value)
                .unwrap_or(true)
        })
        .cloned()
        .collect();

    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div>
                        <div class="pf-eyebrow">"Life / Library"</div>
                        <h1 class="pf-page-title display">"Library"</h1>
                        <p class="pf-page-sub">"What you are reading, what is next, and what you kept from each book."</p>
                    </div>
                    <div class="pf-actions">
                        <a class="pf-btn primary" href="/library?new=1"><span class="icon icon-sm">"add"</span>"Add a book"</a>
                    </div>
                </div>

                <div class="pf-grid-4" style="margin-bottom:18px">
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(reading.len())</span><span class="label">"Reading now"</span></div></div>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(pages_week)</span><span class="label">"Pages this week"</span></div></div>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(finished_this_year)</span><span class="label">(format!("Finished in {}", this_year))</span></div></div>
                    <div class="pf-card compact"><div class="pf-meta-stat"><span class="value">(format!("{}/{}", finished_count.min(goal), goal))</span><span class="label">"Reading goal"</span></div></div>
                </div>

                if create || books.is_empty() {
                    <section class="pf-card" style="margin-bottom:18px">
                        <div class="pf-card-head"><span class="pf-card-title">"Add a book"</span><span class="tiny muted">"no catalogue, just yours"</span></div>
                        <form method="post" action="/books" class="pf-form">
                            <div class="pf-field-row"><label for="book-title">"Title"</label><div class="value"><input id="book-title" class="pf-input" name="title" required="true" maxlength="300" placeholder="Book title"></div></div>
                            <div class="pf-field-row"><label for="book-author">"Author"</label><div class="value"><input id="book-author" class="pf-input" name="author" maxlength="200" placeholder="Author"></div></div>
                            <div class="pf-field-row">
                                <label for="book-pages">"Pages"</label>
                                <div class="value">
                                    <input id="book-pages" class="pf-input" type="number" name="total_pages" min="0" max="20000" placeholder="0" style="max-width:100px">
                                    <select class="pf-select" name="status" aria-label="Status">
                                        for (key, label) in STATUSES {
                                            <option value=(key) if key == "up_next" { selected="true" }>(label)</option>
                                        }
                                    </select>
                                    <input class="pf-input" name="publisher" maxlength="200" placeholder="Publisher (optional)" style="max-width:180px">
                                </div>
                            </div>
                            <div class="row between"><span class="hint">"Start with a title. You can log pages as you read."</span><button class="pf-btn primary" type="submit">"Add to library"</button></div>
                        </form>
                    </section>
                }

                if !reading.is_empty() {
                    <section class="pf-section" style="margin-top:0">
                        <div class="pf-section-head"><div class="pf-section-title">"Continue reading"</div><span class="tiny muted">(format!("{} active", reading.len()))</span></div>
                        <div class="pf-grid-3">
                            for book in &reading {
                                let page = pages.get(&book.id).copied().unwrap_or(0);
                                let total = book.total_pages.max(0) as i64;
                                let (bar, percent) = progress(i64::from(page).min(total), total);
                                <a class="pf-card interactive stack" href=(format!("/books/{}", book.id)) style="gap:8px" data-context="book" data-book-id=(book.id.to_string()) data-book-title=(book.title.clone()) data-book-status=(book.status.clone())>
                                    <div class="row" style="gap:10px;align-items:flex-start">
                                        <div class="pf-book-cover">
                                            if let Some(cover_id) = book.cover_media_id {
                                                <img src=(format!("/media/{cover_id}")) alt="">
                                            } else {
                                                <span class="icon">"book_2"</span>
                                            }
                                        </div>
                                        <div class="row between grow" style="align-items:flex-start">
                                            <div class="stack" style="gap:2px;min-width:0">
                                                <strong class="truncate">(book.title.as_str())</strong>
                                                <span class="small muted truncate">(book.author.as_str())</span>
                                            </div>
                                            <span class="pf-badge">(status_label(&book.status))</span>
                                        </div>
                                    </div>
                                    <div class="pf-progress"><span class="bar">(bar)</span><span>
                                        if total > 0 { (format!("{} / {} pages · {}%", page, total, percent)) } else { (format!("{} pages logged", page)) }
                                    </span></div>
                                </a>
                            }
                        </div>
                    </section>
                }

                <section class="pf-section">
                    <div class="pf-section-head">
                        <div class="pf-section-title">"Shelf" <span class="muted">(format!("{} books", books.len()))</span></div>
                        <div class="row wrap" style="gap:2px">
                            <a class=(if filter.is_none() { "pf-btn ghost sm active" } else { "pf-btn ghost sm" }) href="/library">"All"</a>
                            for (key, label) in STATUSES {
                                <a class=(if filter.as_deref() == Some(key) { "pf-btn ghost sm active" } else { "pf-btn ghost sm" }) href=(format!("/library?status={key}"))>(label)</a>
                            }
                        </div>
                    </div>
                    if visible.is_empty() {
                        if books.is_empty() {
                            <div class="pf-empty page">
                                <span class="icon icon-lg muted">"book_2"</span>
                                <div class="pf-empty-title">"Your library is empty"</div>
                                <p class="pf-empty-copy">"Add the book on your desk. Log pages, keep a review, and link a note for the ideas worth keeping."</p>
                                <a class="pf-btn" href="/library?new=1">"Add your first book"</a>
                            </div>
                        } else {
                            <div class="pf-empty inline">
                                <span>"No books in this shelf yet."</span>
                                <a class="pf-btn sm" href="/library?new=1">"Add a book"</a>
                            </div>
                        }
                    } else {
                        <div class="pf-card flush">
                            for book in &visible {
                                let page = pages.get(&book.id).copied().unwrap_or(0);
                                <div class="pf-list-row" style="align-items:flex-start" data-context="book" data-book-id=(book.id.to_string()) data-book-title=(book.title.clone()) data-book-status=(book.status.clone())>
                                    <span class="pf-book-cover">
                                        if let Some(cover_id) = book.cover_media_id {
                                            <img src=(format!("/media/{cover_id}")) alt="">
                                        } else {
                                            (book.title.chars().next().unwrap_or('?'))
                                        }
                                    </span>
                                    <div class="stack grow" style="gap:2px;min-width:0">
                                        <a href=(format!("/books/{}", book.id)) class="truncate"><strong>(book.title.as_str())</strong></a>
                                        <span class="small muted truncate">(book.author.as_str())
                                            if !book.publisher.is_empty() { <span>(format!(" · {}", book.publisher))</span> }
                                        </span>
                                        if let Some(rating) = book.rating {
                                            <span class="small">(format!("{} / 5", rating))</span>
                                        }
                                    </div>
                                    <div class="stack" style="gap:2px;align-items:flex-end">
                                        <span class="pf-badge">(status_label(&book.status))</span>
                                        <span class="tiny muted">(format!("p. {}", page))</span>
                                    </div>
                                </div>
                            }
                        </div>
                    }
                </section>
            </div>

            <aside class="pf-context" aria-label="Library context">
                <div class="pf-context-head"><span>"READING"</span><span class="tiny muted">(format!("{} in progress", reading.len()))</span></div>
                <div class="pf-context-section">
                    <h3>(format!("{} goal", this_year))</h3>
                    <div class="pf-card compact">
                        <div class="pf-meta-stat"><span class="value">(format!("{}/{}", finished_count.min(goal), goal))</span><span class="label">"Books finished"</span></div>
                        <div class="pf-progress" style="margin-top:8px"><span class="bar">(goal_bar)</span><span>(format!("{goal_percent}%"))</span></div>
                    </div>
                </div>
                <div class="pf-context-section">
                    <h3>"Shelf counts"</h3>
                    <div class="pf-card compact stack" style="gap:4px">
                        for (key, label) in STATUSES {
                            <div class="row between small"><span>(label)</span><span class="muted">(books.iter().filter(|book| book.status == key).count())</span></div>
                        }
                    </div>
                </div>
                <div class="pf-context-section">
                    <h3>"Reading log"</h3>
                    <div class="pf-card compact small muted">"Every progress entry is dated. Pages this week counts positive deltas from the last seven days."</div>
                </div>
            </aside>
        </div>
    })
}

#[route(POST "/(app)/books")]
pub async fn create_book(cx: &Cx, Form(form): Form<BookForm>) -> Result<SeeOther> {
    let title = form.title.trim();
    if title.is_empty() {
        return Ok(see_other(flash_url(
            "/library?new=1",
            None,
            Some("A title is required."),
        )));
    }
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO books (user_id, title, author, publisher, total_pages, status, started_on)
         VALUES ($1,$2,$3,$4,$5,$6,CASE WHEN $6 = 'reading' THEN CURRENT_DATE ELSE NULL END) RETURNING id",
    )
    .bind(current(cx).id)
    .bind(title.chars().take(300).collect::<String>())
    .bind(form.author.unwrap_or_default().chars().take(200).collect::<String>())
    .bind(form.publisher.unwrap_or_default().chars().take(200).collect::<String>())
    .bind(form.total_pages.unwrap_or(0).clamp(0, 20000))
    .bind(status(form.status.as_deref()))
    .fetch_one(pool(cx))
    .await?;
    log_activity(
        pool(cx),
        current(cx).id,
        "book.create",
        "Added a book",
        title,
        Some("book"),
        Some(id),
    )
    .await;
    let target =
        crate::web::quick_add::safe_return(form.redirect.as_deref(), &format!("/books/{id}"));
    Ok(see_other(flash_url(&target, Some("Book added"), None)))
}

#[page("/(app)/books/{book_id}")]
pub async fn book_detail(cx: &Cx) -> Result<impl View> {
    let pool = pool(cx);
    let user = current(cx);
    let book: Option<Book> = sqlx::query_as("SELECT * FROM books WHERE id = $1 AND user_id = $2")
        .bind(book_id(cx)?)
        .bind(user.id)
        .fetch_optional(pool)
        .await?;
    let Some(record) = book else {
        return Err(topcoat::router::error::not_found().into());
    };
    let entries: Vec<BookProgress> = sqlx::query_as(
        "SELECT * FROM book_progress WHERE book_id = $1 AND user_id = $2
         ORDER BY logged_on DESC, created_at DESC LIMIT 60",
    )
    .bind(record.id)
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    let page = entries.first().map(|entry| entry.page).unwrap_or(0);
    let total = i64::from(record.total_pages.max(0));
    let (bar, percent) = progress(i64::from(page).min(total), total);
    let sessions = entries.len();
    let (month_bar, month_percent) = progress(
        entries
            .iter()
            .filter(|entry| entry.logged_on >= today_for(user) - Duration::days(30))
            .count() as i64,
        30,
    );
    let linked_note: Option<(Uuid, String)> = if let Some(note_id) = record.note_id {
        sqlx::query_as("SELECT id, title FROM notes WHERE id = $1 AND user_id = $2")
            .bind(note_id)
            .bind(user.id)
            .fetch_optional(pool)
            .await?
    } else {
        None
    };

    Ok(view! {
        <div class="pf-content-grid">
            <div class="pf-content-main">
                <div class="pf-page-head">
                    <div>
                        <div class="pf-eyebrow"><a href="/library">"Library"</a><span>"/"</span><span>(truncate_chars(&record.title, 60))</span></div>
                        <h1 class="pf-page-title display">(record.title.as_str())</h1>
                        <p class="pf-page-sub">
                            if record.author.is_empty() { "Unknown author" } else { (record.author.as_str()) }
                            if !record.publisher.is_empty() { <span>(format!(" · {}", record.publisher))</span> }
                        </p>
                    </div>
                    <div class="pf-actions">
                        <span class="pf-badge lg">(status_label(&record.status))</span>
                        <button class="pf-btn primary" type="button" data-open-quick-add="true"><span class="icon icon-sm">"add"</span>"Quick add"</button>
                    </div>
                </div>

                <div class="pf-grid-3" style="margin-bottom:18px;align-items:start">
                    <div class="pf-card" style="align-items:center;text-align:center">
                        <div class="pf-book-cover lg">
                            if let Some(cover_id) = record.cover_media_id {
                                <img src=(format!("/media/{cover_id}")) alt=(record.title.as_str())>
                            } else {
                                (record.title.chars().next().unwrap_or('?'))
                            }
                        </div>
                        <form method="post" action=(format!("/books/{}/cover", record.id)) enctype="multipart/form-data" class="stack" style="gap:4px;width:100%;margin-top:8px">
                            <input class="pf-input" type="file" name="file" accept="image/png,image/jpeg,image/gif,image/webp,image/avif" required="true" aria-label="Book cover" style="font-size:10px">
                            <button class="pf-btn sm" type="submit">(if record.cover_media_id.is_some() { "Replace cover" } else { "Add cover" })</button>
                        </form>
                        if record.cover_media_id.is_some() {
                            <form method="post" action=(format!("/books/{}/cover/delete", record.id))>
                                <button class="pf-btn ghost sm" type="submit">"Remove cover"</button>
                            </form>
                        }
                        <div class="pf-stars" style="margin-top:10px">
                            for star in 1..=5i16 {
                                <form method="post" action=(format!("/books/{}/rate", record.id)) style="display:inline">
                                    <input type="hidden" name="rating" value=(star.to_string())>
                                    <button class=(if record.rating.map(|r| r >= star).unwrap_or(false) { "pf-star active" } else { "pf-star" }) type="submit" aria-label=(format!("Rate {} stars", star))>"★"</button>
                                </form>
                            }
                        </div>
                        <span class="small muted">
                            if let Some(rating) = record.rating { (format!("{} / 5", rating)) } else { "Not rated" }
                        </span>
                    </div>
                    <div class="pf-card stack" style="gap:10px">
                        <div class="pf-meta-stat"><span class="value">
                            if total > 0 { (format!("{} / {}", page, total)) } else { (page.to_string()) }
                        </span><span class="label">"Page"</span></div>
                        <div class="pf-progress"><span class="bar">(bar)</span><span>(format!("{}%", percent))</span></div>
                        <form method="post" action=(format!("/books/{}/progress", record.id)) class="row wrap" style="gap:6px">
                            <input type="hidden" name="redirect" value=(format!("/books/{}", record.id))>
                            <input class="pf-input" type="number" name="page" min="0" max=(record.total_pages.max(0).to_string()) value=(page.to_string()) required="true" aria-label="Current page" style="width:100px">
                            <input class="pf-input" name="note" placeholder="session note" maxlength="500" style="width:150px">
                            <button class="pf-btn" type="submit">"Log progress"</button>
                        </form>
                        <div class="row between small muted"><span>(format!("{} sessions", sessions))</span><span>(format!("started {}", record.started_on.map(fmt_day).unwrap_or_else(|| "—".to_owned())))</span></div>
                    </div>
                    <div class="pf-card stack" style="gap:8px">
                        <div class="pf-card-title">"Reading note"</div>
                        if let Some((note_id, title)) = &linked_note {
                            <p class="small muted" style="margin:0">"One note for this book: quotes, chapters, review and links."</p>
                            <a class="pf-btn sm" href=(format!("/notes/{note_id}"))><span class="icon icon-sm">"description"</span>"Open reading note"</a>
                            <span class="tiny muted truncate" title=(title.as_str())>(title.as_str())</span>
                        } else {
                            <p class="small muted" style="margin:0">"Keep quotes, chapter notes and the review in one note."</p>
                            <form method="post" action=(format!("/books/{}/note", record.id))>
                                <button class="pf-btn sm" type="submit"><span class="icon icon-sm">"note_add"</span>"Create reading note"</button>
                            </form>
                        }
                    </div>
                </div>

                <section class="pf-section">
                    <div class="pf-section-head"><div class="pf-section-title">"Reading log" <span class="muted">(entries.len())</span></div><span class="tiny muted">"latest first"</span></div>
                    <div class="pf-card flush">
                        if entries.is_empty() {
                            <div class="pf-empty" style="border:0">
                                <div class="pf-empty-title">"No sessions yet"</div>
                                <p class="pf-empty-copy">"Log the page you reached after each sitting. The bar above is calculated from the latest entry."</p>
                            </div>
                        } else {
                            for entry in &entries {
                                <div class="pf-list-row">
                                    <span class="tiny muted" style="width:80px">(fmt_day(entry.logged_on))</span>
                                    <span class="pf-badge">(format!("p. {}", entry.page))</span>
                                    <span class="grow small">(entry.note.as_str())</span>
                                    <span class="tiny muted">(if entry.delta > 0 { format!("+{}", entry.delta) } else { String::new() })</span>
                                </div>
                            }
                        }
                    </div>
                </section>

                <section class="pf-section">
                    <div class="pf-section-head"><div class="pf-section-title">"Review & details"</div></div>
                    <div class="pf-card">
                        <form method="post" action=(format!("/books/{}/update", record.id)) class="pf-form">
                            <div class="pf-field-row"><label for="edit-book-title">"Title"</label><div class="value"><input id="edit-book-title" class="pf-input" name="title" value=(record.title.as_str()) required="true" maxlength="300"></div></div>
                            <div class="pf-field-row"><label for="edit-book-author">"Author"</label><div class="value"><input id="edit-book-author" class="pf-input" name="author" value=(record.author.as_str()) maxlength="200"></div></div>
                            <div class="pf-field-row"><label for="edit-book-pages">"Pages"</label><div class="value"><input id="edit-book-pages" class="pf-input" type="number" name="total_pages" value=(record.total_pages.to_string()) min="0" max="20000"><input class="pf-input" name="publisher" value=(record.publisher.as_str()) maxlength="200" placeholder="Publisher" style="max-width:200px"></div></div>
                            <div class="pf-field-row">
                                <label for="edit-book-status">"Status"</label>
                                <div class="value">
                                    <select id="edit-book-status" class="pf-select" name="status">
                                        for (key, label) in STATUSES {
                                            <option value=(key) if record.status == key { selected="true" }>(label)</option>
                                        }
                                    </select>
                                    <input class="pf-input" type="number" name="rating" min="0" max="5" value=(record.rating.map(|r| r.to_string()).unwrap_or_default()) placeholder="Rating 0–5" style="max-width:130px">
                                </div>
                            </div>
                            <div class="pf-field-row"><label for="edit-book-review">"Review"</label><div class="value"><textarea id="edit-book-review" class="pf-textarea" name="review" rows="5" maxlength="20000" placeholder="What will you keep?">(record.review.as_str())</textarea></div></div>
                            <div class="row between"><span class="hint">"Marking done stamps the finish date."</span><button class="pf-btn primary" type="submit">"Save book"</button></div>
                        </form>
                        <div class="pf-divider"></div>
                        <form method="post" action=(format!("/books/{}/delete", record.id)) data-confirm=(format!("Delete “{}” and its reading log?", record.title)) data-confirm-label="Delete book">
                            <button class="pf-btn danger sm" type="submit">"Delete book and its log"</button>
                        </form>
                    </div>
                </section>
            </div>

            <aside class="pf-context" aria-label="Book context">
                <div class="pf-context-head"><span>"BOOK"</span><span class="tiny muted">(status_label(&record.status))</span></div>
                <div class="pf-context-section">
                    <h3>"Progress"</h3>
                    <div class="pf-card compact">
                        <div class="pf-meta-stat"><span class="value">(format!("{}%", percent))</span><span class="label">"Complete"</span></div>
                        <div class="pf-divider"></div>
                        <div class="row between small"><span class="muted">"Sessions"</span><span>(sessions)</span></div>
                        <div class="row between small"><span class="muted">"Last 30 days"</span><span>(format!("{month_percent}%"))</span></div>
                        <div class="pf-progress" style="margin-top:6px"><span class="bar">(month_bar)</span></div>
                    </div>
                </div>
                <div class="pf-context-section">
                    <h3>"Dates"</h3>
                    <div class="pf-card compact small">
                        <div class="row between"><span class="muted">"Started"</span><span>(record.started_on.map(fmt_day).unwrap_or_else(|| "—".to_owned()))</span></div>
                        <div class="row between"><span class="muted">"Finished"</span><span>(record.finished_on.map(fmt_day).unwrap_or_else(|| "—".to_owned()))</span></div>
                    </div>
                </div>
                <div class="pf-context-section">
                    <h3>"Quick progress"</h3>
                    <div class="pf-card compact">
                        <form method="post" action=(format!("/books/{}/progress", record.id)) class="stack" style="gap:6px">
                            <input type="hidden" name="redirect" value=(format!("/books/{}", record.id))>
                            <input class="pf-input" type="number" name="page" min="0" max=(record.total_pages.max(0).to_string()) placeholder="Page" required="true" aria-label="Page">
                            <input class="pf-input" type="date" name="logged_on" value=(today_for(user).format("%Y-%m-%d").to_string()) aria-label="Date" hidden="true">
                            <button class="pf-btn sm" type="submit">"Save page"</button>
                        </form>
                    </div>
                </div>
            </aside>
        </div>
    })
}

#[route(POST "/(app)/books/{book_id}/cover")]
pub async fn upload_cover(cx: &Cx, mut multipart: Multipart) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let book_id = *book_id(cx)?;
    let title: Option<String> =
        sqlx::query_scalar("SELECT title FROM books WHERE id=$1 AND user_id=$2")
            .bind(book_id)
            .bind(user.id)
            .fetch_optional(pool)
            .await?;
    let Some(title) = title else {
        return Ok(see_other(flash_url(
            "/library",
            None,
            Some("Book not found."),
        )));
    };
    let max = config(cx).upload_max_bytes;
    let mut filename = None;
    let mut bytes = Vec::new();
    while let Some(field) = multipart.next_field().await? {
        if field.name() == Some("file") {
            filename = field.file_name().map(str::to_owned);
            let data = field.bytes().await?;
            if data.len() > max {
                return Ok(see_other(flash_url(
                    &format!("/books/{book_id}"),
                    None,
                    Some("That image is larger than the upload limit."),
                )));
            }
            bytes = data.to_vec();
        }
    }
    if bytes.is_empty() {
        return Ok(see_other(flash_url(
            &format!("/books/{book_id}"),
            None,
            Some("Choose an image for the cover."),
        )));
    }
    let Some(content_type) = sniff_content_type(&bytes).filter(|kind| kind.starts_with("image/"))
    else {
        return Ok(see_other(flash_url(
            &format!("/books/{book_id}"),
            None,
            Some("Book covers must be PNG, JPEG, GIF, WebP or AVIF images."),
        )));
    };
    let media_id = Uuid::new_v4();
    let key = format!(
        "{}/covers/{}/{}",
        user.id,
        media_id,
        safe_filename(filename.as_deref())
    );
    if let Err(error) = state(cx)
        .storage
        .put(&key, content_type, bytes.clone())
        .await
    {
        tracing::error!("book cover upload failed: {error}");
        return Ok(see_other(flash_url(
            &format!("/books/{book_id}"),
            None,
            Some("Could not store that cover."),
        )));
    }
    sqlx::query(
        "INSERT INTO media (id, user_id, object_key, filename, content_type, size_bytes, purpose)
         VALUES ($1,$2,$3,$4,$5,$6,'book')",
    )
    .bind(media_id)
    .bind(user.id)
    .bind(&key)
    .bind(safe_filename(filename.as_deref()))
    .bind(content_type)
    .bind(bytes.len() as i64)
    .execute(pool)
    .await?;
    sqlx::query("UPDATE books SET cover_media_id=$3, updated_at=now() WHERE id=$1 AND user_id=$2")
        .bind(book_id)
        .bind(user.id)
        .bind(media_id)
        .execute(pool)
        .await?;
    log_activity(
        pool,
        user.id,
        "book.cover",
        "Updated a book cover",
        &title,
        Some("book"),
        Some(book_id),
    )
    .await;
    Ok(see_other(flash_url(
        &format!("/books/{book_id}"),
        Some("Cover saved"),
        None,
    )))
}

#[route(POST "/(app)/books/{book_id}/cover/delete")]
pub async fn delete_cover(cx: &Cx, Form(_form): Form<EmptyForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let book_id = book_id(cx)?;
    let cover: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT m.id, m.object_key FROM media m
         JOIN books b ON b.cover_media_id=m.id
         WHERE b.id=$1 AND b.user_id=$2 AND m.user_id=$2",
    )
    .bind(book_id)
    .bind(user.id)
    .fetch_optional(pool)
    .await?;
    sqlx::query(
        "UPDATE books SET cover_media_id=NULL, updated_at=now() WHERE id=$1 AND user_id=$2",
    )
    .bind(book_id)
    .bind(user.id)
    .execute(pool)
    .await?;
    if let Some((media_id, object_key)) = cover {
        state(cx).storage.delete(&object_key).await;
        sqlx::query("DELETE FROM media WHERE id=$1 AND user_id=$2")
            .bind(media_id)
            .bind(user.id)
            .execute(pool)
            .await?;
    }
    Ok(see_other(flash_url(
        &format!("/books/{book_id}"),
        Some("Cover removed"),
        None,
    )))
}

#[route(POST "/(app)/books/{book_id}/update")]
pub async fn update_book(cx: &Cx, Form(form): Form<BookUpdateForm>) -> Result<SeeOther> {
    let new_status = status(form.status.as_deref());
    sqlx::query(
        "UPDATE books SET title=$3, author=$4, publisher=$5, total_pages=$6, status=$7,
            review=$8, rating=$9,
            started_on = CASE WHEN $7 = 'reading' AND started_on IS NULL THEN CURRENT_DATE ELSE started_on END,
            finished_on = CASE WHEN $7 = 'done' AND finished_on IS NULL THEN CURRENT_DATE
                               WHEN $7 != 'done' THEN NULL ELSE finished_on END,
            updated_at=now()
         WHERE id=$1 AND user_id=$2",
    )
    .bind(book_id(cx)?)
    .bind(current(cx).id)
    .bind(form.title.trim().chars().take(300).collect::<String>())
    .bind(form.author.unwrap_or_default().chars().take(200).collect::<String>())
    .bind(form.publisher.unwrap_or_default().chars().take(200).collect::<String>())
    .bind(form.total_pages.unwrap_or(0).clamp(0, 20000))
    .bind(new_status)
    .bind(form.review.unwrap_or_default().chars().take(20000).collect::<String>())
    .bind(form.rating.filter(|rating| (0..=5).contains(rating)))
    .execute(pool(cx))
    .await?;
    Ok(see_other(flash_url(
        &format!("/books/{}", book_id(cx)?),
        Some("Book saved"),
        None,
    )))
}

#[route(POST "/(app)/books/{book_id}/rate")]
pub async fn rate_book(cx: &Cx, Form(form): Form<RatingForm>) -> Result<SeeOther> {
    sqlx::query("UPDATE books SET rating = $3, updated_at=now() WHERE id=$1 AND user_id=$2")
        .bind(book_id(cx)?)
        .bind(current(cx).id)
        .bind(form.rating.filter(|rating| (0..=5).contains(rating)))
        .execute(pool(cx))
        .await?;
    Ok(see_other(format!("/books/{}", book_id(cx)?)))
}

#[route(POST "/(app)/books/{book_id}/status")]
pub async fn set_book_status(cx: &Cx, Form(form): Form<StatusForm>) -> Result<SeeOther> {
    let next = status(Some(form.status.as_str()));
    sqlx::query(
        "UPDATE books SET status=$3,
            started_on = CASE WHEN $3 = 'reading' AND started_on IS NULL THEN CURRENT_DATE ELSE started_on END,
            finished_on = CASE WHEN $3 = 'done' AND finished_on IS NULL THEN CURRENT_DATE
                               WHEN $3 != 'done' THEN NULL ELSE finished_on END,
            updated_at=now()
         WHERE id=$1 AND user_id=$2",
    )
    .bind(book_id(cx)?)
    .bind(current(cx).id)
    .bind(next)
    .execute(pool(cx))
    .await?;
    Ok(see_other(flash_url(
        &crate::web::quick_add::safe_return(
            form.redirect.as_deref(),
            &format!("/books/{}", book_id(cx)?),
        ),
        Some("Book status updated"),
        None,
    )))
}

#[route(POST "/(app)/books/{book_id}/progress")]
pub async fn log_progress(cx: &Cx, Form(form): Form<ProgressForm>) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let book: Option<Book> = sqlx::query_as("SELECT * FROM books WHERE id=$1 AND user_id=$2")
        .bind(book_id(cx)?)
        .bind(user.id)
        .fetch_optional(pool)
        .await?;
    let Some(record) = book else {
        return Ok(see_other(flash_url(
            "/library",
            None,
            Some("Book not found."),
        )));
    };
    let page = form.page.max(0);
    let previous: Option<i32> = sqlx::query_scalar(
        "SELECT page FROM book_progress WHERE book_id=$1 AND user_id=$2 ORDER BY logged_on DESC, created_at DESC LIMIT 1",
    )
    .bind(record.id)
    .bind(user.id)
    .fetch_optional(pool)
    .await?;
    let delta = page - previous.unwrap_or(0);
    let today = today_for(user);
    let existing: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM book_progress WHERE book_id=$1 AND user_id=$2 AND logged_on=$3 LIMIT 1",
    )
    .bind(record.id)
    .bind(user.id)
    .bind(today)
    .fetch_optional(pool)
    .await?;
    if let Some(id) = existing {
        sqlx::query("UPDATE book_progress SET page=$3, delta=$4 WHERE id=$1 AND user_id=$2")
            .bind(id)
            .bind(user.id)
            .bind(page)
            .bind(delta)
            .execute(pool)
            .await?;
    } else {
        sqlx::query(
            "INSERT INTO book_progress (user_id, book_id, logged_on, page, delta, note)
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(user.id)
        .bind(record.id)
        .bind(today)
        .bind(page)
        .bind(delta)
        .bind(
            form.note
                .unwrap_or_default()
                .chars()
                .take(500)
                .collect::<String>(),
        )
        .execute(pool)
        .await?;
    }
    let finished = record.total_pages > 0 && page >= record.total_pages;
    sqlx::query(
        "UPDATE books SET status = CASE WHEN $3 THEN 'done' ELSE 'reading' END,
            started_on = COALESCE(started_on, CURRENT_DATE),
            finished_on = CASE WHEN $3 THEN CURRENT_DATE ELSE NULL END,
            updated_at = now() WHERE id=$1 AND user_id=$2",
    )
    .bind(record.id)
    .bind(user.id)
    .bind(finished)
    .execute(pool)
    .await?;
    log_activity(
        pool,
        user.id,
        "book.progress",
        "Logged reading",
        &record.title,
        Some("book"),
        Some(record.id),
    )
    .await;
    Ok(see_other(flash_url(
        &crate::web::quick_add::safe_return(
            form.redirect.as_deref(),
            &format!("/books/{}", record.id),
        ),
        Some(if finished {
            "Book finished"
        } else {
            "Page logged"
        }),
        None,
    )))
}

#[route(POST "/(app)/books/{book_id}/note")]
pub async fn book_note(cx: &Cx) -> Result<SeeOther> {
    let pool = pool(cx);
    let user = current(cx);
    let book: Option<Book> = sqlx::query_as("SELECT * FROM books WHERE id=$1 AND user_id=$2")
        .bind(book_id(cx)?)
        .bind(user.id)
        .fetch_optional(pool)
        .await?;
    let Some(record) = book else {
        return Ok(see_other(flash_url(
            "/library",
            None,
            Some("Book not found."),
        )));
    };
    if let Some(note_id) = record.note_id {
        let linked: Option<Uuid> =
            sqlx::query_scalar("SELECT id FROM notes WHERE id=$1 AND user_id=$2")
                .bind(note_id)
                .bind(user.id)
                .fetch_optional(pool)
                .await?;
        if let Some(note_id) = linked {
            return Ok(see_other(format!("/notes/{note_id}")));
        }
        sqlx::query("UPDATE books SET note_id=NULL, updated_at=now() WHERE id=$1 AND user_id=$2")
            .bind(record.id)
            .bind(user.id)
            .execute(pool)
            .await?;
    }
    let title = format!("{} — reading notes", record.title);
    match create_note(pool, user.id, &title, "note", None, "", None).await {
        Ok(note) => {
            sqlx::query("UPDATE books SET note_id=$3, updated_at=now() WHERE id=$1 AND user_id=$2")
                .bind(record.id)
                .bind(user.id)
                .bind(note.id)
                .execute(pool)
                .await?;
            Ok(see_other(format!("/notes/{}?new=1", note.id)))
        }
        Err(crate::services::notes::NoteError::DuplicateTitle) => {
            let existing: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM notes WHERE user_id=$1 AND lower(title)=lower($2) LIMIT 1",
            )
            .bind(user.id)
            .bind(&title)
            .fetch_optional(pool)
            .await?;
            if let Some(note_id) = existing {
                sqlx::query(
                    "UPDATE books SET note_id=$3, updated_at=now() WHERE id=$1 AND user_id=$2",
                )
                .bind(record.id)
                .bind(user.id)
                .bind(note_id)
                .execute(pool)
                .await?;
                return Ok(see_other(format!("/notes/{note_id}")));
            }
            Ok(see_other(flash_url(
                &format!("/books/{}", record.id),
                None,
                Some("Could not open the reading note."),
            )))
        }
        Err(_) => Ok(see_other(flash_url(
            &format!("/books/{}", record.id),
            None,
            Some("Could not create the reading note."),
        ))),
    }
}

#[route(POST "/(app)/books/{book_id}/delete")]
pub async fn delete_book(cx: &Cx, Form(_form): Form<EmptyForm>) -> Result<SeeOther> {
    sqlx::query("DELETE FROM books WHERE id=$1 AND user_id=$2")
        .bind(book_id(cx)?)
        .bind(current(cx).id)
        .execute(pool(cx))
        .await?;
    Ok(see_other(flash_url("/library", Some("Book removed"), None)))
}
