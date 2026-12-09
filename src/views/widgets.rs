use std::collections::HashMap;

use chrono::{Datelike, NaiveDate};
use sqlx::FromRow;
use topcoat::{
    Result,
    context::Cx,
    view::{View, component, view},
};
use uuid::Uuid;

use crate::{
    models::{Book, Habit},
    views::common::{
        due_label, fmt_day, heat_level, mood_face, progress, protocol_label, today_for,
    },
};

#[derive(Debug, Clone, FromRow)]
pub struct TaskDisplay {
    pub id: Uuid,
    pub title: String,
    pub priority: i16,
    pub due_date: Option<NaiveDate>,
    pub completed: bool,
    pub is_focus: bool,
    pub project_id: Option<Uuid>,
    pub project_name: Option<String>,
    pub project_color: Option<String>,
    pub labels: Vec<String>,
    pub note_id: Option<Uuid>,
    pub section_id: Option<Uuid>,
    pub parent_task_id: Option<Uuid>,
    pub parent_title: Option<String>,
    pub subtask_count: i64,
    pub subtask_done: i64,
}

#[derive(Debug, Clone, FromRow)]
pub struct BookDisplay {
    #[sqlx(flatten)]
    pub book: Book,
    pub current_page: Option<i32>,
}

#[derive(Debug, Clone)]
pub struct HabitDisplay {
    pub habit: Habit,
    pub done_today: bool,
    pub minutes_today: Option<i32>,
    pub streak: i64,
}

#[derive(Debug, Clone)]
pub struct HeatCell {
    pub date: NaiveDate,
    pub count: i64,
    pub level: u8,
    pub today: bool,
    pub future: bool,
}

pub fn heatmap_cells(
    today: NaiveDate,
    counts: &HashMap<NaiveDate, i64>,
    weeks: i64,
) -> Vec<HeatCell> {
    let start_of_week =
        today - chrono::Duration::days(i64::from(today.weekday().num_days_from_monday()));
    let start = start_of_week - chrono::Duration::weeks((weeks - 1).max(0));
    let max = counts.values().copied().max().unwrap_or(0);
    (0..weeks * 7)
        .map(|offset| {
            let date = start + chrono::Duration::days(offset);
            let count = counts.get(&date).copied().unwrap_or(0);
            HeatCell {
                date,
                count,
                level: heat_level(count, max),
                today: date == today,
                future: date > today,
            }
        })
        .collect()
}

pub fn counts_by_local_day(
    events: &[chrono::DateTime<chrono::Utc>],
    timezone: &str,
) -> HashMap<NaiveDate, i64> {
    let tz = timezone.parse::<chrono_tz::Tz>().ok();
    let mut counts = HashMap::new();
    for event in events {
        let date = tz
            .map(|tz| event.with_timezone(&tz).date_naive())
            .unwrap_or_else(|| event.date_naive());
        *counts.entry(date).or_insert(0) += 1;
    }
    counts
}

#[component]
pub async fn heatmap(
    cx: &Cx,
    cells: Vec<HeatCell>,
    #[default(365)] weeks: i64,
    #[default("")] label: &str,
) -> Result<impl View> {
    let _ = (weeks, cx);
    let label = if label.is_empty() {
        "Activity over the last year".to_owned()
    } else {
        label.to_owned()
    };
    Ok(view! {
        <div class="pf-heatmap-wrap">
            <div class="pf-heatmap" role="img" aria-label=(label)>
                for cell in cells {
                    <div
                        class=(format!(
                            "pf-heat-cell l{} {}{}",
                            cell.level,
                            if cell.today { "today" } else { "" },
                            if cell.future { "future" } else { "" },
                        ))
                        title=(format!("{} · {} event{}", fmt_day(cell.date), cell.count, if cell.count == 1 { "" } else { "s" }))
                    ></div>
                }
            </div>
            <div class="pf-heat-legend">
                <span>"less"</span>
                <span class="pf-heat-cell"></span>
                <span class="pf-heat-cell l1"></span>
                <span class="pf-heat-cell l2"></span>
                <span class="pf-heat-cell l3"></span>
                <span class="pf-heat-cell l4"></span>
                <span>"more"</span>
            </div>
        </div>
    })
}

#[component]
pub async fn editor_toolbar(cx: &Cx) -> Result<impl View> {
    let _ = cx;
    Ok(view! {
        <div class="pf-editor-toolbar" role="toolbar" aria-label="Formatting">
            <button type="button" data-cmd="bold" title="Bold"><b>"B"</b></button>
            <button type="button" data-cmd="italic" title="Italic"><i>"I"</i></button>
            <button type="button" data-cmd="strike" title="Strikethrough">"S"</button>
            <button type="button" data-cmd="code" title="Inline code"><span class="icon icon-sm">"code"</span></button>
            <span class="pf-toolbar-sep"></span>
            <button type="button" data-cmd="h1" title="Heading 1">"H1"</button>
            <button type="button" data-cmd="h2" title="Heading 2">"H2"</button>
            <button type="button" data-cmd="h3" title="Heading 3">"H3"</button>
            <span class="pf-toolbar-sep"></span>
            <button type="button" data-cmd="bullet" title="Bullet list"><span class="icon icon-sm">"format_list_bulleted"</span></button>
            <button type="button" data-cmd="ordered" title="Numbered list"><span class="icon icon-sm">"format_list_numbered"</span></button>
            <button type="button" data-cmd="task" title="Task list"><span class="icon icon-sm">"checklist"</span></button>
            <button type="button" data-cmd="quote" title="Quote"><span class="icon icon-sm">"format_quote"</span></button>
            <button type="button" data-cmd="codeblock" title="Code block"><span class="icon icon-sm">"terminal"</span></button>
            <button type="button" data-cmd="callout" title="Callout"><span class="icon icon-sm">"lightbulb"</span></button>
            <span class="pf-toolbar-sep"></span>
            <button type="button" data-cmd="link" title="Link"><span class="icon icon-sm">"link"</span></button>
            <button type="button" data-cmd="wikilink" title="Link a note"><span class="icon icon-sm">"hub"</span></button>
            <button type="button" data-cmd="image" title="Upload image"><span class="icon icon-sm">"image"</span></button>
            <button type="button" data-cmd="math" title="Inline math"><span class="icon icon-sm">"functions"</span></button>
            <button type="button" data-cmd="mathblock" title="Math block"><span class="icon icon-sm">"data_object"</span></button>
            <button type="button" data-cmd="board" title="Embed a board"><span class="icon icon-sm">"dashboard"</span></button>
        </div>
    })
}

#[component]
pub async fn task_row(
    cx: &Cx,
    task: TaskDisplay,
    redirect: &str,
    #[default(true)] show_project: bool,
) -> Result<impl View> {
    let mut classes = String::from("pf-task-row");
    if task.completed {
        classes.push_str(" done");
    }
    if task.parent_task_id.is_some() {
        classes.push_str(" subtask");
    }
    let today = today_for(crate::auth::current(cx));
    let overdue = task
        .due_date
        .map(|date| date < today && !task.completed)
        .unwrap_or(false);
    if overdue {
        classes.push_str(" overdue");
    }
    let priority_class = format!("pf-priority p{}", task.priority);
    Ok(view! {
        <div
            class=(classes)
            data-task-id=(task.id.to_string())
            data-context="task"
            data-task-title=(task.title.clone())
            data-task-completed=(if task.completed { "true" } else { "false" })
            data-task-focus=(if task.is_focus { "true" } else { "false" })
            data-task-project=(task.project_id.map(|id| id.to_string()).unwrap_or_default())
            data-task-parent=(task.parent_task_id.map(|id| id.to_string()).unwrap_or_default())
            data-task-redirect=(redirect)
        >
            <form method="post" action=(format!("/tasks/{}/toggle", task.id))>
                <input type="hidden" name="redirect" value=(redirect)>
                <button class=(if task.completed { "pf-check done" } else { "pf-check" }) type="submit" aria-label=(if task.completed { "Mark incomplete" } else { "Mark complete" }) title="Toggle complete">
                    <span class="icon icon-xs">"check"</span>
                </button>
            </form>
            <div class="pf-task-body">
                <div class="row" style="gap:6px;min-width:0">
                    <button class="task-title task-open truncate" type="button" data-edit-task=(task.id.to_string()) title="Edit task">(task.title.as_str())</button>
                    if task.is_focus && !task.completed {
                        <span class="pf-badge accent">"focus"</span>
                    }
                    if task.subtask_count > 0 {
                        <span class="pf-badge" title="Subtasks completed">(format!("{}/{}", task.subtask_done, task.subtask_count))</span>
                    }
                    if task.parent_task_id.is_some() {
                        <span class="pf-badge" title=(task.parent_title.clone().unwrap_or_else(|| "Parent task".to_owned()))>"subtask"</span>
                    }
                </div>
                <div class="pf-task-meta">
                    if let Some(due) = task.due_date {
                        let (label, due_class) = due_label(due, today);
                        <span class=(due_class)>(label)</span>
                    }
                    if show_project {
                        if let (Some(project_id), Some(project_name)) = (task.project_id, task.project_name.as_deref()) {
                            <a href=(format!("/projects/{project_id}")) class="row" style="gap:4px">
                                <span class=(format!("pf-dot {}", task.project_color.as_deref().unwrap_or("dot-cyan")))></span>
                                <span>(project_name)</span>
                            </a>
                        }
                    }
                    if task.priority == 1 {
                        <span class=(priority_class)>"P1"</span>
                    }
                    for label in &task.labels {
                        <span class="pf-tag">(label.as_str())</span>
                    }
                    if let Some(note_id) = task.note_id {
                        <a href=(format!("/notes/{note_id}")) class="row" style="gap:2px">
                            <span class="icon icon-xs">"description"</span>
                            <span>"note"</span>
                        </a>
                    }
                </div>
            </div>
            <button class="pf-btn ghost icon-only sm" type="button" data-edit-task=(task.id.to_string()) title="Edit task" aria-label="Edit task">
                <span class="icon icon-sm">"edit"</span>
            </button>
            <form method="post" action=(format!("/tasks/{}/focus", task.id)) class="row">
                <input type="hidden" name="redirect" value=(redirect)>
                <button class="pf-btn ghost icon-only sm" type="submit" title=(if task.is_focus { "Remove from top 3" } else { "Add to top 3" }) aria-label="Toggle focus">
                    <span class=(if task.is_focus { "icon icon-sm accent" } else { "icon icon-sm" })>"star"</span>
                </button>
            </form>
        </div>
    })
}

#[component]
pub async fn habit_row(
    cx: &Cx,
    habit: HabitDisplay,
    date: NaiveDate,
    redirect: &str,
    #[default(true)] show_timer: bool,
) -> Result<impl View> {
    let _ = cx;
    let target = habit
        .habit
        .target_minutes
        .map(|minutes| format!("{minutes}m"))
        .unwrap_or_default();
    Ok(view! {
        <div class=(if habit.done_today { "pf-habit-row done" } else { "pf-habit-row" })>
            <form method="post" action=(format!("/habits/{}/check", habit.habit.id))>
                <input type="hidden" name="date" value=(date.format("%Y-%m-%d").to_string())>
                <input type="hidden" name="redirect" value=(redirect)>
                <button class=(if habit.done_today { "pf-check done" } else { "pf-check" }) type="submit" aria-label="Toggle habit" title="Toggle habit">
                    <span class="icon icon-xs">"check"</span>
                </button>
            </form>
            <div class="grow" style="min-width:0">
                <a href=(format!("/habits/{}", habit.habit.id)) class="habit-name truncate" style="display:block">(habit.habit.name.as_str())</a>
                <div class="pf-task-meta">
                    if habit.streak > 1 {
                        <span class="pf-streak">(format!("{} day streak", habit.streak))</span>
                    }
                    if let Some(minutes) = habit.minutes_today {
                        <span>(format!("{minutes}m logged"))</span>
                    }
                    if !target.is_empty() {
                        <span class="muted">"target "(target.as_str())</span>
                    }
                </div>
            </div>
            if show_timer {
                <a href=(format!("/habits/{}", habit.habit.id)) class="pf-btn ghost icon-only sm" title="Open timer" aria-label="Open timer">
                    <span class="icon icon-sm">"timer"</span>
                </a>
            }
        </div>
    })
}

#[component]
pub async fn book_row(
    cx: &Cx,
    book: BookDisplay,
    #[default(false)] large: bool,
) -> Result<impl View> {
    let _ = cx;
    let current = book.current_page.unwrap_or(0).max(0);
    let total = book.book.total_pages.max(0);
    let percent = if total > 0 {
        ((current as f64 / total as f64) * 100.0).round() as i64
    } else {
        0
    };
    let (bar, bar_percent) = progress(current as i64, total as i64);
    Ok(view! {
        <a
            href=(format!("/books/{}", book.book.id))
            class="pf-reading-row"
            style="display:flex"
            data-context="book"
            data-book-id=(book.book.id.to_string())
            data-book-title=(book.book.title.clone())
            data-book-status=(book.book.status.clone())
        >
            <div class=(if large { "pf-book-cover large" } else { "pf-book-cover" })>
                if book.book.cover_media_id.is_some() {
                    <img src=(format!("/media/{}", book.book.cover_media_id.unwrap())) alt="">
                } else {
                    <span class="icon">"book_2"</span>
                }
            </div>
            <div class="grow stack" style="gap:3px;min-width:0">
                <span class="truncate" style="font-weight:600">(book.book.title.as_str())</span>
                <span class="muted small truncate">(book.book.author.as_str())</span>
                if total > 0 {
                    <span class="pf-progress">
                        <span class=(if percent >= 100 { "bar done" } else { "bar" })>(bar.as_str())</span>
                        <span>(format!("{bar_percent}% · {current}/{total} pages"))</span>
                    </span>
                } else {
                    <span class="muted small">"No page count yet"</span>
                }
            </div>
        </a>
    })
}

#[component]
pub async fn mood_buttons(
    cx: &Cx,
    entry_id: Option<Uuid>,
    current: Option<i16>,
    journal_id: Uuid,
    date: NaiveDate,
    redirect: &str,
) -> Result<impl View> {
    let _ = cx;
    Ok(view! {
        <div class="pf-mood-row" role="group" aria-label="Mood">
            for mood in 1..=5i16 {
                if let Some(entry_id) = entry_id {
                    <form method="post" action=(format!("/journal/entries/{entry_id}/mood"))>
                        <input type="hidden" name="mood" value=(mood.to_string())>
                        <input type="hidden" name="redirect" value=(redirect)>
                        <button class=(if current == Some(mood) { "pf-mood-btn active" } else { "pf-mood-btn" }) type="submit" aria-label=(format!("Mood {}", mood)) title=(crate::views::common::mood_label(mood))>
                            (mood_face(mood))
                        </button>
                    </form>
                } else {
                    <a class=(if current == Some(mood) { "pf-mood-btn active" } else { "pf-mood-btn" })
                       href=(format!("/journal/entry/new?journal={journal_id}&date={}&mood={mood}", date.format("%Y-%m-%d")))
                       aria-label=(format!("New entry with mood {}", mood))
                       title=(crate::views::common::mood_label(mood))
                    >(mood_face(mood))</a>
                }
            }
        </div>
    })
}
pub fn protocol_name(habit: &Habit) -> &'static str {
    protocol_label(&habit.protocol)
}
