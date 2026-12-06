use std::collections::HashMap;

use pulldown_cmark::{Options, Parser, html};
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct NoteIndexItem {
    pub id: Uuid,
    pub title: String,
    pub aliases: Vec<String>,
    pub kind: String,
    pub board: Option<serde_json::Value>,
}

#[derive(Debug, Default)]
pub struct RenderedMarkdown {
    pub html: String,
    pub linked_note_ids: Vec<Uuid>,
    pub linked_board_ids: Vec<Uuid>,
}

#[derive(Debug, Default, Clone)]
pub struct NoteIndex {
    by_name: HashMap<String, NoteIndexItem>,
}

impl NoteIndex {
    pub async fn load(pool: &PgPool, user_id: Uuid) -> Result<Self, sqlx::Error> {
        let rows: Vec<(Uuid, String, Vec<String>, String, Option<serde_json::Value>)> = sqlx::query_as(
            "SELECT id, title, aliases, kind, board FROM notes WHERE user_id = $1",
        )
        .bind(user_id)
        .fetch_all(pool)
        .await?;
        let mut by_name = HashMap::new();
        for (id, title, aliases, kind, board) in rows {
            let item = NoteIndexItem {
                id,
                title: title.clone(),
                aliases: aliases.clone(),
                kind,
                board,
            };
            by_name.insert(title.trim().to_lowercase(), item.clone());
            for alias in aliases {
                by_name.insert(alias.trim().to_lowercase(), item.clone());
            }
        }
        Ok(Self { by_name })
    }

    fn get(&self, name: &str) -> Option<&NoteIndexItem> {
        self.by_name.get(&name.trim().to_lowercase())
    }
}

pub async fn render_markdown(
    pool: &PgPool,
    user_id: Uuid,
    markdown: &str,
) -> Result<RenderedMarkdown, sqlx::Error> {
    let index = NoteIndex::load(pool, user_id).await?;
    Ok(render_with_index(markdown, &index))
}

pub fn render_with_index(markdown: &str, index: &NoteIndex) -> RenderedMarkdown {
    let mut rendered = RenderedMarkdown::default();
    let mut transformed = String::with_capacity(markdown.len() + 128);
    let lines: Vec<&str> = markdown.lines().collect();
    let mut i = 0;
    let mut in_fence = false;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            transformed.push_str(line);
            transformed.push('\n');
            i += 1;
            continue;
        }
        if in_fence {
            transformed.push_str(line);
            transformed.push('\n');
            i += 1;
            continue;
        }

        if let Some(callout) = parse_callout_start(line) {
            let (title, first_line) = callout;
            let mut body = String::new();
            if !first_line.trim().is_empty() {
                body.push_str(first_line.trim());
                body.push('\n');
            }
            i += 1;
            while i < lines.len() {
                let next = lines[i];
                let Some(content) = next.strip_prefix('>') else {
                    break;
                };
                let content = content.strip_prefix(' ').unwrap_or(content);
                body.push_str(content);
                body.push('\n');
                i += 1;
            }
            let inner = render_fragment(&body, index, &mut rendered);
            transformed.push_str(&format!(
                "\n<aside class=\"callout\" data-callout=\"{}\"><div class=\"callout-title\">{}</div>{}</aside>\n\n",
                html_escape::encode_double_quoted_attribute(title.trim()),
                html_escape::encode_text(title.trim()),
                inner
            ));
            continue;
        }

        if let Some(embed) = parse_embed(line) {
            transformed.push_str(&embed_html(embed, index, &mut rendered));
            transformed.push('\n');
            i += 1;
            continue;
        }

        transformed.push_str(&transform_inline(line, index, &mut rendered));
        transformed.push('\n');
        i += 1;
    }

    let mut options = Options::empty();
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_FOOTNOTES);
    let parser = Parser::new_ext(&transformed, options);
    let mut html_out = String::with_capacity(transformed.len());
    html::push_html(&mut html_out, parser);
    html_out = add_heading_ids(&html_out);
    let html_out = sanitize_html(&html_out);
    rendered.html = html_out;
    rendered.linked_note_ids.sort_unstable();
    rendered.linked_note_ids.dedup();
    rendered.linked_board_ids.sort_unstable();
    rendered.linked_board_ids.dedup();
    rendered
}

fn render_fragment(
    markdown: &str,
    index: &NoteIndex,
    rendered: &mut RenderedMarkdown,
) -> String {
    let transformed = transform_inline(markdown, index, rendered);
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    let parser = Parser::new_ext(&transformed, options);
    let mut out = String::new();
    html::push_html(&mut out, parser);
    out
}

fn parse_callout_start(line: &str) -> Option<(&str, &str)> {
    let rest = line.trim_start().strip_prefix('>')?;
    let rest = rest.trim_start();
    let rest = rest.strip_prefix("[!")?;
    let end = rest.find(']')?;
    let title = rest[..end].trim();
    if title.is_empty() {
        return None;
    }
    Some((title, &rest[end + 1..]))
}

fn parse_embed(line: &str) -> Option<&str> {
    let trimmed = line.trim();
    let inner = trimmed.strip_prefix("![[")?.strip_suffix("]]")?;
    if inner.contains("[[") || inner.is_empty() {
        None
    } else {
        Some(inner)
    }
}

fn embed_html(target: &str, index: &NoteIndex, rendered: &mut RenderedMarkdown) -> String {
    let (name, _label, _heading) = split_target(target);
    if let Some(item) = index.get(&name) {
        if let Some(board_id) = board_id_for(item) {
            rendered.linked_board_ids.push(board_id);
            rendered.linked_note_ids.push(item.id);
            return format!(
                "<div class=\"pf-board-embed\" data-board-id=\"{board}\" data-board-title=\"{title}\">\
                 <div class=\"pf-board-embed-head\"><span class=\"icon icon-sm\">dashboard</span>\
                 <span class=\"truncate\">{label}</span><span class=\"pf-badge accent\">BOARD</span>\
                 <span class=\"right\"><a href=\"/notes/{board}\">Open</a></span></div>\
                 <div class=\"pf-board-embed-preview\" data-board-preview=\"{board}\">{preview}</div>\
                 <div class=\"toolbar\"><button type=\"button\" class=\"pf-btn sm\" data-board-edit-inline=\"{board}\">Edit in place</button>\
                 <a class=\"pf-btn sm\" href=\"/notes/{board}\">Open board</a></div></div>",
                board = board_id,
                title = html_escape::encode_double_quoted_attribute(&item.title),
                label = html_escape::encode_text(&item.title),
                preview = crate::services::board::render_preview(item.board.as_ref()),
            );
        }
        return format!(
            "<div class=\"pf-board-embed missing\"><div class=\"pf-board-embed-head\"><span class=\"icon icon-sm\">link</span><span>{}</span><span class=\"right muted\">not a whiteboard</span></div></div>",
            html_escape::encode_text(&item.title)
        );
    }
    format!(
        "<div class=\"pf-board-embed missing\"><div class=\"pf-board-embed-head\"><span class=\"icon icon-sm\">link_off</span><span>{}</span><span class=\"right muted\">missing board</span></div></div>",
        html_escape::encode_text(&name)
    )
}

fn board_id_for(item: &NoteIndexItem) -> Option<Uuid> {
    if item.kind == "board" {
        Some(item.id)
    } else {
        None
    }
}

fn split_target(target: &str) -> (String, Option<String>, Option<String>) {
    let mut parts = target.splitn(2, '|');
    let left = parts.next().unwrap_or(target).trim();
    let label = parts
        .next()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    let (name, heading) = match left.split_once('#') {
        Some((name, heading)) => (
            name.trim().to_owned(),
            Some(heading.trim().to_owned()).filter(|h| !h.is_empty()),
        ),
        None => (left.to_owned(), None),
    };
    (name, label, heading)
}

fn transform_inline(line: &str, index: &NoteIndex, rendered: &mut RenderedMarkdown) -> String {
    // Protect inline code spans from wikilink and math replacement.
    let mut output = String::with_capacity(line.len());
    let mut in_code = false;
    let mut code_buffer = String::new();
    let mut chunks: Vec<(bool, String)> = Vec::new();
    for ch in line.chars() {
        if ch == '`' {
            if in_code {
                chunks.push((true, std::mem::take(&mut code_buffer)));
                in_code = false;
            } else {
                if !output.is_empty() {
                    chunks.push((false, std::mem::take(&mut output)));
                }
                in_code = true;
            }
        } else if in_code {
            code_buffer.push(ch);
        } else {
            output.push(ch);
        }
    }
    if in_code {
        // Unbalanced backtick: treat as plain text.
        output.push('`');
        output.push_str(&code_buffer);
    }
    if !output.is_empty() {
        chunks.push((false, output));
    }

    let mut result = String::new();
    for (is_code, chunk) in chunks {
        if is_code {
            result.push('`');
            result.push_str(&chunk);
            result.push('`');
            continue;
        }
        result.push_str(&replace_math(&replace_wikilinks(&chunk, index, rendered)));
    }
    result
}

fn replace_wikilinks(
    text: &str,
    index: &NoteIndex,
    rendered: &mut RenderedMarkdown,
) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("[[") {
        output.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        if let Some(end) = after.find("]]") {
            let target = &after[..end];
            let mut parts = target.splitn(2, '|');
            let raw_target = parts.next().unwrap_or(target).trim();
            let label = parts.next().map(str::trim).filter(|v| !v.is_empty());
            let (name, _target_label, _heading) = split_target(raw_target);
            let display = label.unwrap_or_else(|| raw_target.split('#').next().unwrap_or(raw_target));
            if let Some(item) = index.get(&name) {
                rendered.linked_note_ids.push(item.id);
                let href = format!("/notes/{}", item.id);
                output.push_str(&format!(
                    "<a class=\"wikilink\" data-wikilink=\"{}\" href=\"{}\">{}</a>",
                    html_escape::encode_double_quoted_attribute(&item.title),
                    href,
                    html_escape::encode_text(display)
                ));
            } else {
                let href = format!(
                    "/search?q={}",
                    urlencoding::encode(name.trim()).to_string()
                );
                output.push_str(&format!(
                    "<a class=\"wikilink missing\" data-wikilink=\"{}\" href=\"{}\">{}</a>",
                    html_escape::encode_double_quoted_attribute(name.trim()),
                    html_escape::encode_double_quoted_attribute(&href),
                    html_escape::encode_text(display)
                ));
            }
            rest = &after[end + 2..];
        } else {
            output.push_str(&rest[start..]);
            return output;
        }
    }
    output.push_str(rest);
    output
}

fn replace_math(text: &str) -> String {
    static DISPLAY_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    static INLINE_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let display = DISPLAY_RE.get_or_init(|| {
        regex::Regex::new(r"\$\$([^$]+)\$\$").expect("display math regex")
    });
    let inline = INLINE_RE.get_or_init(|| {
        regex::Regex::new(r"(^|[^\\])\$([^$\n]+?)\$").expect("inline math regex")
    });
    let text = display.replace_all(text, |caps: &regex::Captures<'_>| {
        let latex = caps[1].trim();
        format!(
            "<span class=\"math math-display\" data-math=\"{}\">{}</span>",
            html_escape::encode_double_quoted_attribute(latex),
            html_escape::encode_text(latex)
        )
    });
    inline
        .replace_all(&text, |caps: &regex::Captures<'_>| {
            let prefix = &caps[1];
            let latex = caps[2].trim();
            format!(
                "{prefix}<span class=\"math\" data-math=\"{}\">{}</span>",
                html_escape::encode_double_quoted_attribute(latex),
                html_escape::encode_text(latex)
            )
        })
        .into_owned()
}

fn add_heading_ids(html: &str) -> String {
    static HEADING_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let regex = HEADING_RE.get_or_init(|| {
        regex::Regex::new(r"(?s)<h([1-6])>(.*?)</h[1-6]>").expect("heading regex")
    });
    regex
        .replace_all(html, |caps: &regex::Captures<'_>| {
            let level = &caps[1];
            let inner = &caps[2];
            let plain = strip_html(inner);
            let slug = slugify(&plain);
            format!("<h{level} id=\"{slug}\">{inner}</h{level}>")
        })
        .into_owned()
}

pub fn slugify(value: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in value.chars().flat_map(char::to_lowercase) {
        if ch.is_alphanumeric() {
            slug.push(ch);
            last_dash = false;
        } else if !last_dash && !slug.is_empty() {
            slug.push('-');
            last_dash = true;
        }
    }
    slug.trim_matches('-').to_owned()
}

pub fn sanitize_html(html: &str) -> String {
    let mut builder = ammonia::Builder::default();
    builder
        .add_tags([
            "aside", "div", "span", "img", "figure", "figcaption", "input", "table", "thead",
            "tbody", "tr", "th", "td", "details", "summary", "mark", "del", "ins", "kbd", "sup",
            "sub", "video", "audio", "source", "colgroup", "col", "dl", "dt", "dd",
        ])
        .add_generic_attributes(["class", "id"])
        .add_tag_attributes("a", ["href", "title", "data-wikilink", "target"])
        .add_tag_attributes("img", ["src", "alt", "title", "width", "height", "loading"])
        .add_tag_attributes("span", ["data-math", "data-math-display", "data-board-preview"])
        .add_tag_attributes("div", ["data-board-id", "data-board-title", "data-board-preview"])
        .add_tag_attributes("aside", ["data-callout"])
        .add_tag_attributes(
            "input",
            ["type", "checked", "disabled", "aria-label", "class"],
        )
        .add_tag_attributes("video", ["src", "controls", "poster", "width", "height"])
        .add_tag_attributes("audio", ["src", "controls"])
        .add_tag_attributes("source", ["src", "type"])
        .add_tag_attributes("th", ["scope", "colspan", "rowspan"])
        .add_tag_attributes("td", ["colspan", "rowspan"])
        .add_tag_attributes("ol", ["start"])
        .add_tag_attributes("details", ["open"])
        .add_tag_attributes("button", ["type", "data-board-edit-inline"])
        .link_rel(Some("noopener noreferrer"));
    builder.clean(html).to_string()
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

pub fn word_count(markdown: &str) -> i32 {
    let without_fences = regex::Regex::new(r"(?s)```.*?```")
        .expect("fence regex")
        .replace_all(markdown, " ");
    let without_inline = regex::Regex::new(r"`[^`]*`")
        .expect("inline regex")
        .replace_all(&without_fences, " ");
    without_inline
        .split_whitespace()
        .filter(|word| word.chars().any(char::is_alphanumeric))
        .count() as i32
}

pub fn excerpt(markdown: &str, limit: usize) -> String {
    let text = strip_html(&render_with_index(markdown, &NoteIndex::default()).html);
    let cleaned = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if cleaned.chars().count() <= limit {
        cleaned
    } else {
        let mut out: String = cleaned.chars().take(limit.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

pub fn outline(markdown: &str) -> Vec<(u8, String, String)> {
    let mut items = Vec::new();
    for line in markdown.lines() {
        let trimmed = line.trim_start();
        let hashes = trimmed.chars().take_while(|c| *c == '#').count();
        if !(1..=4).contains(&hashes) {
            continue;
        }
        let rest = trimmed[hashes..].trim_start();
        if rest.is_empty() {
            continue;
        }
        let title = strip_html(rest.trim_end_matches('#').trim());
        if title.is_empty() {
            continue;
        }
        let slug = slugify(&title);
        items.push((hashes as u8, title, slug));
    }
    items
}

pub fn backlink_targets(markdown: &str) -> Vec<String> {
    static WIKI_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let regex = WIKI_RE
        .get_or_init(|| regex::Regex::new(r"\[\[([^\]|#]+)(?:#[^\]|]+)?(?:\|[^\]]+)?\]\]").expect("wiki regex"));
    regex
        .captures_iter(markdown)
        .map(|caps| caps[1].trim().to_owned())
        .filter(|value| !value.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index_with(title: &str, id: Uuid) -> NoteIndex {
        let mut index = NoteIndex::default();
        index.by_name.insert(
            title.to_lowercase(),
            NoteIndexItem {
                id,
                title: title.into(),
                aliases: vec![],
                kind: "note".into(),
                board: None,
            },
        );
        index
    }

    #[test]
    fn wikilinks_render_and_collect_targets() {
        let id = Uuid::new_v4();
        let index = index_with("KV Cache.md", id);
        let rendered = render_with_index("See [[KV Cache.md|the cache]] now.", &index);
        assert!(rendered.html.contains("class=\"wikilink\""));
        assert!(rendered.html.contains(&format!("/notes/{id}")));
        assert_eq!(rendered.linked_note_ids, vec![id]);
    }

    #[test]
    fn missing_links_point_at_search() {
        let rendered = render_with_index("[[No Such Note]]", &NoteIndex::default());
        assert!(rendered.html.contains("wikilink missing"));
        assert!(rendered.html.contains("/search?q=No%20Such%20Note"));
    }

    #[test]
    fn callouts_become_asides() {
        let rendered = render_with_index(
            "> [!MEMORY BOTTLENECK]\n> KV cache is bound by bandwidth.",
            &NoteIndex::default(),
        );
        assert!(rendered.html.contains("data-callout=\"MEMORY BOTTLENECK\""));
        assert!(rendered.html.contains("KV cache is bound by bandwidth"));
    }

    #[test]
    fn math_is_preserved_for_katex() {
        let rendered = render_with_index("The time is $O(n)$ today.", &NoteIndex::default());
        assert!(rendered.html.contains("data-math=\"O(n)\""));
    }

    #[test]
    fn unsafe_html_is_removed() {
        let cleaned = sanitize_html("<script>alert(1)</script><p onclick=\"x\">ok</p>");
        assert!(!cleaned.contains("script"));
        assert!(!cleaned.contains("onclick"));
        assert!(cleaned.contains("ok"));
    }

    #[test]
    fn code_is_not_treated_as_wikilink() {
        let index = index_with("Target", Uuid::new_v4());
        let rendered = render_with_index("`[[Target]]` and [[Target]]", &index);
        assert!(rendered.html.contains("<code>[[Target]]</code>"));
        assert_eq!(rendered.html.matches("class=\"wikilink\"").count(), 1);
    }

    #[test]
    fn headings_get_stable_ids_and_outline() {
        let rendered = render_with_index("## Memory hierarchy\n\ntext", &NoteIndex::default());
        assert!(rendered.html.contains("id=\"memory-hierarchy\""));
        let outline = outline("## Memory hierarchy\n### Cache\ntext");
        assert_eq!(outline.len(), 2);
        assert_eq!(outline[0].2, "memory-hierarchy");
    }

    #[test]
    fn word_count_ignores_code() {
        assert_eq!(word_count("one two\n```\nthree four\n```"), 2);
    }
}
