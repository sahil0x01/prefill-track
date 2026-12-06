use chrono::{Datelike, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use serde::de::DeserializeOwned;
use topcoat::{
    context::Cx,
    router::request,
    view::Unescaped,
};

use crate::models::User;

/// Wraps markup that has already been sanitized or escaped.
pub fn trusted(raw: impl Into<String>) -> Unescaped<String> {
    Unescaped::new_unchecked(raw.into())
}

pub fn query<T: DeserializeOwned + Default>(cx: &Cx) -> T {
    let raw = request::uri(cx).query().unwrap_or("");
    serde_urlencoded::from_str(raw).unwrap_or_default()
}

pub fn query_value(cx: &Cx, name: &str) -> Option<String> {
    request::uri(cx).query().and_then(|query| {
        query.split('&').find_map(|pair| {
            let (key, value) = pair.split_once('=')?;
            if urlencoding::decode(key).ok().as_deref() == Some(name) {
                urlencoding::decode(value)
                    .ok()
                    .map(|value| value.into_owned())
            } else {
                None
            }
        })
    })
}

pub fn today_for(user: &User) -> NaiveDate {
    let now = Utc::now();
    user.timezone
        .parse::<chrono_tz::Tz>()
        .map(|tz| now.with_timezone(&tz).date_naive())
        .unwrap_or_else(|_| now.date_naive())
}

pub fn local_now(user: &User) -> NaiveDateTime {
    let now = Utc::now();
    user.timezone
        .parse::<chrono_tz::Tz>()
        .map(|tz| now.with_timezone(&tz).naive_local())
        .unwrap_or_else(|_| now.naive_utc())
}

pub fn week_start_for(date: NaiveDate, week_start: i16) -> NaiveDate {
    let weekday = i64::from(date.weekday().num_days_from_monday());
    let start = (i64::from(week_start).clamp(0, 6) + 6) % 7;
    date - chrono::Duration::days((weekday - start).rem_euclid(7))
}

pub fn fmt_day(date: NaiveDate) -> String {
    date.format("%a %-d %b").to_string()
}

pub fn fmt_day_year(date: NaiveDate) -> String {
    date.format("%a %-d %b %Y").to_string()
}

pub fn fmt_date(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

pub fn fmt_long_date(date: NaiveDate) -> String {
    date.format("%A, %-d %B %Y").to_string()
}

pub fn fmt_month(year: i32, month: u32) -> String {
    NaiveDate::from_ymd_opt(year, month, 1)
        .map(|date| date.format("%B %Y").to_string())
        .unwrap_or_else(|| format!("{year}-{month:02}"))
}

pub fn fmt_time(time: NaiveTime) -> String {
    time.format("%H:%M").to_string()
}

pub fn week_number(date: NaiveDate) -> u32 {
    date.iso_week().week()
}

pub fn due_label(date: NaiveDate, today: NaiveDate) -> (String, &'static str) {
    if date < today {
        (format!("Overdue · {}", fmt_day(date)), "is-overdue")
    } else if date == today {
        ("Today".to_owned(), "is-accent")
    } else if date == today + chrono::Duration::days(1) {
        ("Tomorrow".to_owned(), "")
    } else if date <= today + chrono::Duration::days(6) {
        (fmt_day(date), "")
    } else {
        (fmt_day_year(date), "")
    }
}

pub fn mood_face(mood: i16) -> &'static str {
    match mood {
        1 => ":(",
        2 => ":|",
        3 => ":)",
        4 => ":D",
        5 => "★",
        _ => "·",
    }
}

pub fn mood_label(mood: i16) -> &'static str {
    match mood {
        1 => "Rough",
        2 => "Low",
        3 => "Okay",
        4 => "Good",
        5 => "Great",
        _ => "No mood",
    }
}

pub fn energy_label(energy: i16) -> &'static str {
    match energy {
        1 => "Drained",
        2 => "Low",
        3 => "Steady",
        4 => "Charged",
        5 => "Electric",
        _ => "No energy",
    }
}

pub fn protocol_label(protocol: &str) -> &'static str {
    match protocol {
        "morning" => "Morning",
        "afternoon" => "Afternoon",
        "night" => "Night",
        _ => "Anytime",
    }
}

pub fn protocol_icon(protocol: &str) -> &'static str {
    match protocol {
        "morning" => "light_mode",
        "afternoon" => "wb_twilight",
        "night" => "bedtime",
        _ => "schedule",
    }
}

pub fn progress(current: i64, total: i64) -> (String, i64) {
    let percent = if total <= 0 {
        0
    } else {
        ((current.max(0) as f64 / total as f64) * 100.0).round() as i64
    }
    .clamp(0, 100);
    let filled = ((percent + 5) / 10).clamp(0, 10) as usize;
    let mut bar = String::with_capacity(12);
    bar.push('[');
    for index in 0..10 {
        bar.push(if index < filled { '█' } else { '░' });
    }
    bar.push(']');
    (bar, percent)
}

pub fn heat_level(count: i64, max: i64) -> u8 {
    if count <= 0 {
        0
    } else if max <= 1 {
        2
    } else {
        let ratio = count as f64 / max as f64;
        if ratio <= 0.25 {
            1
        } else if ratio <= 0.5 {
            2
        } else if ratio <= 0.8 {
            3
        } else {
            4
        }
    }
}

pub fn plural(count: i64, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

pub fn truncate_chars(value: &str, limit: usize) -> String {
    let cleaned = value.split_whitespace().collect::<Vec<_>>().join(" ");
    if cleaned.chars().count() <= limit {
        cleaned
    } else {
        let mut trimmed: String = cleaned.chars().take(limit.saturating_sub(1)).collect();
        trimmed.push('…');
        trimmed
    }
}

pub fn strip_html(value: &str) -> String {
    static TAG_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let regex = TAG_RE.get_or_init(|| regex::Regex::new(r"<[^>]*>").expect("tag regex"));
    let text = regex.replace_all(value, " ");
    html_escape::decode_html_entities(&text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}


pub fn flash_url(path: &str, toast: Option<&str>, error: Option<&str>) -> String {
    let (mut url, fragment) = match path.split_once('#') {
        Some((path, fragment)) => (path.to_owned(), Some(fragment.to_owned())),
        None => (path.to_owned(), None),
    };
    let mut separator = if url.contains('?') { '&' } else { '?' };
    if let Some(toast) = toast {
        url.push(separator);
        url.push_str("toast=");
        url.push_str(&urlencoding::encode(toast));
        separator = '&';
    }
    if let Some(error) = error {
        url.push(separator);
        url.push_str("error=");
        url.push_str(&urlencoding::encode(error));
    }
    if let Some(fragment) = fragment {
        url.push('#');
        url.push_str(&fragment);
    }
    url
}

pub fn initials(email: &str, display_name: &str) -> String {
    let source = if display_name.trim().is_empty() {
        email.split('@').next().unwrap_or("")
    } else {
        display_name
    };
    source
        .split([' ', '.', '_', '-'])
        .filter_map(|part| part.chars().next())
        .take(2)
        .collect::<String>()
        .to_uppercase()
}

pub fn calendar_cells(year: i32, month: u32) -> Vec<Option<NaiveDate>> {
    let first = chrono::NaiveDate::from_ymd_opt(year, month, 1);
    let Some(first) = first else {
        return vec![];
    };
    let offset = first.weekday().num_days_from_monday() as usize;
    let days = days_in_month(year, month);
    let mut cells = vec![None; offset];
    for day in 1..=days {
        cells.push(NaiveDate::from_ymd_opt(year, month, day));
    }
    while cells.len() % 7 != 0 {
        cells.push(None);
    }
    cells
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    let next = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)
    };
    next.and_then(|date| date.pred_opt())
        .map(|date| date.day())
        .unwrap_or(31)
}

pub fn relative_time(then: chrono::DateTime<Utc>, now: chrono::DateTime<Utc>) -> String {
    let delta = now.signed_duration_since(then);
    if delta.num_minutes() < 1 {
        "just now".to_owned()
    } else if delta.num_minutes() < 60 {
        format!("{}m ago", delta.num_minutes())
    } else if delta.num_hours() < 24 {
        format!("{}h ago", delta.num_hours())
    } else if delta.num_days() < 7 {
        format!("{}d ago", delta.num_days())
    } else if delta.num_days() < 60 {
        format!("{}w ago", delta.num_days() / 7)
    } else {
        fmt_day_year(then.date_naive())
    }
}

pub fn streak_for_dates(today: NaiveDate, dates: &[NaiveDate]) -> i64 {
    let mut streak = 0;
    let mut cursor = today;
    for _ in 0..3660 {
        if dates.contains(&cursor) {
            streak += 1;
            cursor -= chrono::Duration::days(1);
        } else if cursor == today {
            // Today not logged yet doesn't break yesterday's streak.
            cursor -= chrono::Duration::days(1);
        } else {
            break;
        }
    }
    streak
}

pub fn sanitize_filename(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("file");
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches(['.', ' ']).to_owned();
    if trimmed.is_empty() {
        "file".to_owned()
    } else {
        trimmed.chars().take(120).collect()
    }
}

pub fn edit_distance(a: &str, b: &str) -> usize {
    let b_chars: Vec<char> = b.chars().collect();
    let mut previous: Vec<usize> = (0..=b_chars.len()).collect();
    for (i, a_char) in a.chars().enumerate() {
        let mut current = vec![i + 1];
        for (j, b_char) in b_chars.iter().enumerate() {
            let insert = current[j] + 1;
            let delete = previous[j + 1] + 1;
            let replace = previous[j] + usize::from(a_char != *b_char);
            current.push(insert.min(delete).min(replace));
        }
        previous = current;
    }
    previous[b_chars.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_bar_is_ten_cells() {
        let (bar, percent) = progress(6, 10);
        assert_eq!(bar, "[██████░░░░]");
        assert_eq!(percent, 60);
        assert_eq!(bar.chars().filter(|c| *c == '█' || *c == '░').count(), 10);
    }

    #[test]
    fn week_starts_on_the_configured_day() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 6).unwrap(); // Sunday
        assert_eq!(
            week_start_for(date, 1),
            NaiveDate::from_ymd_opt(2026, 11, 30).unwrap()
        );
        assert_eq!(
            week_start_for(date, 0),
            NaiveDate::from_ymd_opt(2026, 12, 6).unwrap()
        );
    }

    #[test]
    fn calendar_has_whole_weeks() {
        let cells = calendar_cells(2026, 12);
        assert_eq!(cells.len() % 7, 0);
        assert_eq!(cells.iter().filter(|c| c.is_some()).count(), 31);
    }

    #[test]
    fn due_labels_are_relative() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 6).unwrap();
        assert_eq!(due_label(today, today).0, "Today");
        assert_eq!(
            due_label(today + chrono::Duration::days(1), today).0,
            "Tomorrow"
        );
    }

    #[test]
    fn sanitized_filenames_stay_plain() {
        assert_eq!(sanitize_filename("../../etc/passwd"), "passwd");
        assert_eq!(sanitize_filename("my note.md"), "my note.md");
    }
}
