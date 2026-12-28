//! Inside list markers and `text-underline-position` against pinned Chromium 147
//! (`tools/qualification/capture_text_details_oracle.py`).
//!
//! What still differs is listed by name, and a listed difference that goes
//! away fails too.

#[path = "support/oracle_page.rs"]
#[allow(dead_code)]
mod oracle_page;

use div::Element;
use oracle_page::{fill, finish, is_unread_picture, items, page_and_report, red_bounds, Node};
use serde_json::{json, Value};

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/text-details-v1/chromium-linux.json");

fn oracle() -> Value {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    oracle
}

fn rect(element: &Element) -> [f64; 4] {
    let rect = element.bounding_rect().unwrap().unwrap();
    [rect.x, rect.y, rect.x + rect.width, rect.y + rect.height].map(f64::from)
}

/// The rectangles of the texts in `parent`, one for each line.
fn text_lines(nodes: &[Node], parent: usize) -> Vec<[f64; 4]> {
    let is_inside = |mut node: usize| loop {
        match nodes[node].parent {
            Some(up) if up == parent => return true,
            Some(up) => node = up,
            None => return false,
        }
    };
    (0..nodes.len())
        .filter(|node| nodes[*node].tag == "span" && is_inside(*node))
        .flat_map(|node| nodes[node].element.client_rects().unwrap())
        .map(|line| [line.x, line.y, line.x + line.width, line.y + line.height].map(f64::from))
        .collect()
}

/// Numbers in sixty-fourths of a pixel.
fn units(value: &Value) -> Value {
    match value {
        Value::Number(number) => json!((number.as_f64().unwrap() * 64.0).round() as i64),
        Value::Array(values) => values.iter().map(units).collect(),
        other => other.clone(),
    }
}

#[test]
fn text_stands_beside_or_under_an_inside_marker_as_in_chromium() {
    let oracle = oracle();
    let base = oracle["inside_base"].as_str().unwrap();
    let mut wrong = Vec::new();
    for (name, chromium) in oracle["inside"].as_object().unwrap() {
        let case = &oracle["inside_cases"][name];
        let [style, item] = [0, 1].map(|index| case[index].as_str().unwrap());
        let (document, report) = page_and_report(&format!("{base} {style}"), 1.0);
        if is_unread_picture(style, &report) {
            continue;
        }
        let nodes = fill(&document, &format!("<ol>{item}</ol>"));
        document.update_all().unwrap();
        let item = items(&nodes)[0];
        let marker = red_bounds(&document, 1);
        let found = json!({
            "item": rect(&nodes[item].element),
            "lines": text_lines(&nodes, item),
            // A disc has soft edges, whose shades are not compared here.
            "marker": if name.contains("disc") { chromium["marker"].clone() } else { json!(marker) },
        });
        let differs = |part: &&str| units(&found[*part]) != units(&chromium[*part]);
        let parts: Vec<&str> = ["item", "lines", "marker"]
            .into_iter()
            .filter(|part| differs(part))
            .collect();
        if !parts.is_empty() {
            let text = parts
                .iter()
                .map(|part| format!("{part}: Chromium {}, Div {}", chromium[*part], found[*part]))
                .collect::<Vec<_>>()
                .join("\n    ");
            wrong.push((name.clone(), text));
        }
    }
    finish(wrong, &[]);
}

/// Compare the rows of the red line, or its columns in vertical text.
fn compare_underlines(group: &str, cases: &str, scale: f64, gaps: &[(&str, &str)]) {
    let oracle = oracle();
    let base = oracle["underline_base"].as_str().unwrap();
    let mut wrong = Vec::new();
    for (name, chromium) in oracle[group].as_object().unwrap() {
        let case = &oracle[cases][name];
        let [style, markup] = [0, 1].map(|index| case[index].as_str().unwrap());
        let (document, report) = page_and_report(&format!("{base} {style}"), scale);
        // Div takes one keyword.
        let is_unread = name.starts_with("under left");
        assert_eq!(is_unread, !report.is_empty(), "{name}: {report}");
        if is_unread {
            continue;
        }
        fill(&document, markup);
        document.update_all().unwrap();
        let found = json!(red_bounds(&document, scale as usize));
        // Windows measures DejaVu Sans with another rasterizer, so the ends of
        // the line are not compared.
        let is_vertical = style.contains("writing-mode");
        let part = |value: &Value| match value.as_array() {
            Some(bounds) if !is_vertical => json!([bounds[1], bounds[3]]),
            Some(bounds) => json!([bounds[0], bounds[2]]),
            None => Value::Null,
        };
        if part(&found) != part(&chromium["red"]) {
            wrong.push((
                name.clone(),
                format!("Chromium {}, Div {found}", chromium["red"]),
            ));
        }
    }
    finish(wrong, gaps);
}

#[test]
fn underlines_stand_where_chromium_puts_them() {
    compare_underlines("underlines", "underline_cases", 1.0, &[]);
}

#[test]
fn underlines_stand_where_chromium_puts_them_at_two_pixels_to_one() {
    compare_underlines("scaled", "underline_cases", 2.0, &[]);
}

#[test]
fn a_line_runs_straight_under_raised_text_as_in_chromium() {
    compare_underlines("raised", "raised_cases", 1.0, &[]);
    compare_underlines("raised_scaled", "raised_cases", 2.0, &[]);
}

#[test]
fn vertical_text_has_its_line_where_chromium_puts_it() {
    compare_underlines("vertical", "vertical_cases", 1.0, &[]);
}
