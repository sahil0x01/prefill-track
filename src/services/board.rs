use serde_json::{Value, json};
use uuid::Uuid;

pub const MAX_OBJECTS: usize = 2000;

pub fn empty_board() -> Value {
    json!({ "version": 1, "objects": [] })
}

pub fn validate_board(value: Value) -> Value {
    let objects: Vec<Value> = value
        .get("objects")
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .take(MAX_OBJECTS)
                .filter_map(validate_object)
                .collect()
        })
        .unwrap_or_default();
    json!({ "version": 1, "objects": objects })
}

fn validate_object(value: &Value) -> Option<Value> {
    let kind = value.get("type")?.as_str()?;
    if !matches!(
        kind,
        "frame"
            | "rect"
            | "ellipse"
            | "diamond"
            | "arrow"
            | "line"
            | "text"
            | "sticky"
            | "note"
            | "image"
            | "stroke"
    ) {
        return None;
    }
    let number = |key: &str, default: f64, min: f64, max: f64| {
        value
            .get(key)
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite())
            .unwrap_or(default)
            .clamp(min, max)
    };
    let text = value
        .get("text")
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .take(2000)
        .collect::<String>();
    let tool = value
        .get("tool")
        .and_then(Value::as_str)
        .filter(|tool| matches!(*tool, "pencil" | "pen" | "highlighter"))
        .unwrap_or("pen");
    let stroke_width = number("stroke_width", 2.0, 0.5, 40.0);
    let opacity = number("opacity", 1.0, 0.05, 1.0);
    let points: Vec<Value> = value
        .get("points")
        .and_then(Value::as_array)
        .map(|points| {
            points
                .iter()
                .take(5000)
                .filter_map(|point| {
                    let pair = point.as_array()?;
                    let x = pair.first()?.as_f64()?;
                    let y = pair.get(1)?.as_f64()?;
                    if !x.is_finite() || !y.is_finite() {
                        return None;
                    }
                    Some(json!([
                        x.clamp(-10000.0, 10000.0),
                        y.clamp(-10000.0, 10000.0)
                    ]))
                })
                .collect()
        })
        .unwrap_or_default();
    if kind == "stroke" && points.is_empty() {
        return None;
    }
    let id = value
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty() && id.len() <= 64)
        .map(str::to_owned)
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let color = value
        .get("color")
        .and_then(Value::as_str)
        .filter(|color| valid_color(color))
        .map(str::to_owned)
        .unwrap_or_else(|| default_color(kind).to_owned());
    let stroke = value
        .get("stroke")
        .and_then(Value::as_str)
        .filter(|color| valid_color(color))
        .unwrap_or("#525252")
        .to_owned();
    let note_id = value
        .get("note_id")
        .and_then(Value::as_str)
        .and_then(|id| Uuid::parse_str(id).ok())
        .map(|id| id.to_string());
    let media_id = value
        .get("media_id")
        .and_then(Value::as_str)
        .and_then(|id| Uuid::parse_str(id).ok())
        .map(|id| id.to_string());
    let min_size = if kind == "stroke" { 1.0 } else { 8.0 };
    Some(json!({
        "id": id,
        "type": kind,
        "x": number("x", 80.0, -10000.0, 10000.0),
        "y": number("y", 80.0, -10000.0, 10000.0),
        "w": number("w", default_size(kind).0, min_size, 5000.0),
        "h": number("h", default_size(kind).1, min_size, 5000.0),
        "text": text,
        "color": color,
        "stroke": stroke,
        "tool": tool,
        "points": points,
        "stroke_width": stroke_width,
        "opacity": opacity,
        "note_id": note_id,
        "media_id": media_id,
    }))
}

fn default_color(kind: &str) -> &'static str {
    match kind {
        "frame" => "#111111",
        "sticky" => "#1d1508",
        "note" => "#111111",
        _ => "#111111",
    }
}

fn default_size(kind: &str) -> (f64, f64) {
    match kind {
        "frame" => (360.0, 240.0),
        "sticky" => (160.0, 150.0),
        "note" => (190.0, 120.0),
        "text" => (160.0, 32.0),
        "arrow" | "line" => (180.0, 0.1),
        "image" => (200.0, 140.0),
        "stroke" => (1.0, 1.0),
        _ => (160.0, 100.0),
    }
}

pub fn valid_color(value: &str) -> bool {
    let bytes = value.as_bytes();
    if !(4..=7).contains(&bytes.len()) || bytes[0] != b'#' {
        return false;
    }
    bytes[1..].iter().all(u8::is_ascii_hexdigit)
}

/// A sanitized server-side preview used in notes and embeds.
pub fn render_preview(board: Option<&Value>) -> String {
    let Some(board) = board else {
        return empty_preview("Empty board");
    };
    let objects = board
        .get("objects")
        .and_then(Value::as_array)
        .map(|values| values.iter().take(300).collect::<Vec<_>>())
        .unwrap_or_default();
    if objects.is_empty() {
        return empty_preview("Empty board");
    }
    let mut min_x = f64::MAX;
    let mut min_y = f64::MAX;
    let mut max_x = f64::MIN;
    let mut max_y = f64::MIN;
    for object in &objects {
        let x = object.get("x").and_then(Value::as_f64).unwrap_or(0.0);
        let y = object.get("y").and_then(Value::as_f64).unwrap_or(0.0);
        let w = object.get("w").and_then(Value::as_f64).unwrap_or(0.0);
        let h = object.get("h").and_then(Value::as_f64).unwrap_or(0.0);
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x + w.abs());
        max_y = max_y.max(y + h.abs());
    }
    let width = (max_x - min_x).max(100.0) + 80.0;
    let height = (max_y - min_y).max(60.0) + 80.0;
    let mut svg = format!(
        "<svg viewBox=\"{:.0} {:.0} {:.0} {:.0}\" role=\"img\" aria-label=\"Whiteboard preview\" preserveAspectRatio=\"xMidYMid meet\">",
        min_x - 40.0,
        min_y - 40.0,
        width,
        height
    );
    svg.push_str("<defs><marker id=\"pf-arrow\" markerWidth=\"8\" markerHeight=\"8\" refX=\"7\" refY=\"4\" orient=\"auto\"><path d=\"M0,0 L8,4 L0,8 z\" fill=\"#a3a3a3\"/></marker></defs>");
    for object in objects {
        let kind = object.get("type").and_then(Value::as_str).unwrap_or("rect");
        let x = object.get("x").and_then(Value::as_f64).unwrap_or(0.0);
        let y = object.get("y").and_then(Value::as_f64).unwrap_or(0.0);
        let w = object.get("w").and_then(Value::as_f64).unwrap_or(100.0);
        let h = object.get("h").and_then(Value::as_f64).unwrap_or(60.0);
        let text = object.get("text").and_then(Value::as_str).unwrap_or("");
        let color = object
            .get("color")
            .and_then(Value::as_str)
            .filter(|c| valid_color(c))
            .unwrap_or("#111111");
        let stroke = object
            .get("stroke")
            .and_then(Value::as_str)
            .filter(|c| valid_color(c))
            .unwrap_or("#525252");
        let label = html_escape::encode_text(text);
        if kind == "stroke" {
            let width = object
                .get("stroke_width")
                .and_then(Value::as_f64)
                .unwrap_or(2.0)
                .clamp(0.5, 40.0);
            let opacity = object
                .get("opacity")
                .and_then(Value::as_f64)
                .unwrap_or(1.0)
                .clamp(0.05, 1.0);
            let points = object
                .get("points")
                .and_then(Value::as_array)
                .map(|points| {
                    points
                        .iter()
                        .filter_map(|point| {
                            let pair = point.as_array()?;
                            let px = pair.first()?.as_f64()?;
                            let py = pair.get(1)?.as_f64()?;
                            Some(format!("{},{}", x + px, y + py))
                        })
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .unwrap_or_default();
            svg.push_str(&format!(
                "<polyline points=\"{points}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"{width}\" opacity=\"{opacity}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>"
            ));
            continue;
        }
        match kind {
            "frame" => {
                svg.push_str(&format!(
                    "<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" fill=\"none\" stroke=\"#333\" stroke-dasharray=\"4 3\"/>\
                     <text x=\"{tx}\" y=\"{ty}\" fill=\"#525252\" font-size=\"10\" font-family=\"monospace\">{label}</text>",
                    tx = x + 8.0,
                    ty = y + 16.0
                ));
            }
            "ellipse" => {
                svg.push_str(&format!(
                    "<ellipse cx=\"{cx}\" cy=\"{cy}\" rx=\"{rx}\" ry=\"{ry}\" fill=\"{color}\" stroke=\"{stroke}\"/>",
                    cx = x + w / 2.0,
                    cy = y + h / 2.0,
                    rx = w / 2.0,
                    ry = h / 2.0
                ));
                text_svg(&mut svg, x, y, w, h, &label);
            }
            "diamond" => {
                svg.push_str(&format!(
                    "<polygon points=\"{ax},{ay} {bx},{by} {cx2},{cy2} {dx},{dy}\" fill=\"{color}\" stroke=\"{stroke}\"/>",
                    ax = x + w / 2.0,
                    ay = y,
                    bx = x + w,
                    by = y + h / 2.0,
                    cx2 = x + w / 2.0,
                    cy2 = y + h,
                    dx = x,
                    dy = y + h / 2.0
                ));
                text_svg(&mut svg, x, y, w, h, &label);
            }
            "arrow" | "line" => {
                svg.push_str(&format!(
                    "<line x1=\"{x}\" y1=\"{y}\" x2=\"{x2}\" y2=\"{y2}\" stroke=\"#a3a3a3\" stroke-width=\"1.5\"{} />",
                    if kind == "arrow" { " marker-end=\"url(#pf-arrow)\"" } else { "" },
                    x2 = x + w,
                    y2 = y + h
                ));
            }
            "text" => {
                svg.push_str(&format!(
                    "<text x=\"{x}\" y=\"{ty}\" fill=\"#f5f5f5\" font-size=\"12\" font-family=\"monospace\">{label}</text>",
                    ty = y + 16.0
                ));
            }
            "sticky" => {
                svg.push_str(&format!(
                    "<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" fill=\"{color}\" stroke=\"{stroke}\"/>"
                ));
                text_svg(&mut svg, x, y, w, h, &label);
            }
            "note" => {
                svg.push_str(&format!(
                    "<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" fill=\"#111\" stroke=\"{stroke}\"/>"
                ));
                text_svg(&mut svg, x, y, w, h, &label);
            }
            "image" => {
                svg.push_str(&format!(
                    "<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" fill=\"#0d0d0d\" stroke=\"{stroke}\"/>\
                     <text x=\"{tx}\" y=\"{ty}\" fill=\"#525252\" font-size=\"10\" font-family=\"monospace\">image</text>",
                    tx = x + 8.0,
                    ty = y + h / 2.0
                ));
            }
            _ => {
                svg.push_str(&format!(
                    "<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" fill=\"{color}\" stroke=\"{stroke}\"/>"
                ));
                text_svg(&mut svg, x, y, w, h, &label);
            }
        }
    }
    svg.push_str("</svg>");
    svg
}

fn text_svg(svg: &mut String, x: f64, y: f64, w: f64, h: f64, label: &str) {
    if label.is_empty() || w < 30.0 {
        return;
    }
    let max_chars = ((w / 7.0) as usize).clamp(4, 40);
    let lines = wrap(label, max_chars, 4);
    let line_height = 14.0;
    let start_y = y + 18.0;
    svg.push_str(&format!(
        "<text x=\"{tx}\" y=\"{ty}\" fill=\"#f5f5f5\" font-size=\"11\" font-family=\"monospace\">",
        tx = x + 8.0,
        ty = start_y
    ));
    for (index, line) in lines.iter().enumerate() {
        if index > 0 {
            svg.push_str(&format!("<tspan x=\"{}\" dy=\"{}\">", x + 8.0, line_height));
        } else {
            svg.push_str("<tspan>");
        }
        svg.push_str(line);
        svg.push_str("</tspan>");
    }
    svg.push_str("</text>");
    let _ = h;
}

fn wrap(value: &str, max_chars: usize, max_lines: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in value.split_whitespace() {
        if !current.is_empty() && current.chars().count() + word.chars().count() + 1 > max_chars {
            lines.push(std::mem::take(&mut current));
            if lines.len() >= max_lines {
                break;
            }
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
    }
    if lines.len() < max_lines && !current.is_empty() {
        lines.push(current);
    }
    lines
}

fn empty_preview(message: &str) -> String {
    format!(
        "<svg viewBox=\"0 0 400 180\" role=\"img\" aria-label=\"{}\" preserveAspectRatio=\"xMidYMid meet\"><text x=\"200\" y=\"94\" text-anchor=\"middle\" fill=\"#525252\" font-size=\"11\" font-family=\"monospace\">{}</text></svg>",
        html_escape::encode_double_quoted_attribute(message),
        html_escape::encode_text(message)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_objects_are_dropped() {
        let board = validate_board(json!({
            "objects": [
                {"type": "rect", "x": 10, "y": 20, "w": 100, "h": 50, "text": "ok"},
                {"type": "script", "text": "<script>"},
            ]
        }));
        assert_eq!(board["objects"].as_array().unwrap().len(), 1);
        assert_eq!(board["objects"][0]["text"], "ok");
    }

    #[test]
    fn text_is_escaped_in_previews() {
        let board = validate_board(json!({
            "objects": [{"type": "sticky", "x": 0, "y": 0, "w": 100, "h": 100, "text": "<img src=x>"}]
        }));
        let preview = render_preview(Some(&board));
        assert!(preview.contains("&lt;img"));
        assert!(!preview.contains("<img"));
    }

    #[test]
    fn colors_are_restricted() {
        assert!(valid_color("#fff"));
        assert!(valid_color("#ff00aa"));
        assert!(!valid_color("url(javascript:alert(1))"));
    }

    #[test]
    fn freehand_strokes_keep_points_and_render_previews() {
        let board = validate_board(json!({
            "objects": [{
                "type": "stroke",
                "tool": "highlighter",
                "x": 10,
                "y": 20,
                "w": 40,
                "h": 15,
                "stroke": "#f59e0b",
                "stroke_width": 14,
                "opacity": 0.3,
                "points": [[0.0, 0.0], [20.0, 8.0], [40.0, 15.0]]
            }]
        }));
        let object = &board["objects"][0];
        assert_eq!(object["type"], "stroke");
        assert_eq!(object["tool"], "highlighter");
        assert_eq!(object["points"].as_array().unwrap().len(), 3);
        let preview = render_preview(Some(&board));
        assert!(preview.contains("<polyline"));
        assert!(preview.contains("#f59e0b"));
    }
}
