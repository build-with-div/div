//! List markers, indents, boxes that `vertical-align` puts at the top or the
//! bottom, and lines under and through text, against pinned Chromium 147
//! (`tools/qualification/capture_text_details_oracle.py`).
//!
//! What still differs is listed by name, and a listed difference that goes
//! away fails too.

#[path = "support/oracle_page.rs"]
#[allow(dead_code)]
mod oracle_page;

use div::{Element, StylePreset};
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
        // The recorded letters are smoothed for an LCD, which colours the first
        // and the last column of a square. Div's picture has them all red.
        let marker = (red_bounds(&document, 1))
            .map(|[left, top, right, bottom]| [left + 1, top, right - 1, bottom]);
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
    // The words before a break, whose space hangs.
    let wider = "a word at a line's end is 1/64 of a pixel wider";
    let gaps = [
        "balance",
        "justify",
        "min-words",
        "second-word",
        "two-long-words",
    ]
    .map(|name| (name, wider));
    let gaps = if cfg!(target_os = "linux") {
        &gaps[..]
    } else {
        &[]
    };
    finish(wrong, gaps);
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
        let nodes = fill(&document, markup);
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
            continue;
        }
        // The text itself, to a tenth of a pixel: `middle` is a thirtieth off.
        let tenths = |line: [f64; 4]| {
            let [start, end] = if is_vertical { [0, 2] } else { [1, 3] };
            [line[start], line[end]].map(|edge| (edge * 10.0).round() as i64)
        };
        let lines: Vec<_> = (nodes.iter().filter(|node| node.tag == "span"))
            .flat_map(|node| node.element.client_rects().unwrap())
            .map(|line| [line.x, line.y, line.x + line.width, line.y + line.height])
            .map(|line| tenths(line.map(f64::from)))
            .collect();
        let expected: Vec<_> = (chromium["text"].as_array().unwrap().iter())
            .map(|line| tenths([0, 1, 2, 3].map(|edge| line[edge].as_f64().unwrap())))
            .collect();
        if lines != expected {
            let text = format!("text: Chromium {expected:?}, Div {lines:?} tenths");
            wrong.push((name.clone(), text));
        }
    }
    finish(wrong, gaps);
}

const FROM_FONT: &str = "`from-font` stands where `auto` does";
const WAVY: &str = "waves stand up to two pixels too high";

#[test]
fn underlines_stand_where_chromium_puts_them() {
    let gaps = [
        ("from-font|", FROM_FONT),
        ("auto|wavy", WAVY),
        ("under|wavy", WAVY),
        ("left|wavy", WAVY),
        ("right|wavy", WAVY),
    ];
    compare_underlines("underlines", "underline_cases", 1.0, &gaps);
}

#[test]
fn underlines_stand_where_chromium_puts_them_at_two_pixels_to_one() {
    let gaps = [("from-font|", FROM_FONT)];
    compare_underlines("scaled", "underline_cases", 2.0, &gaps);
}

#[test]
fn a_line_runs_straight_under_raised_text_as_in_chromium() {
    let link = "the line through the link's own text is a pixel lower in Chromium";
    let aligned = "the line follows a text that `top` or `bottom` moves";
    let gaps = [
        ("underline|top-", aligned),
        ("underline|bottom-", aligned),
        ("line-through|link-super", link),
        ("underline-from-font|", FROM_FONT),
        ("underline-wavy|", WAVY),
    ];
    compare_underlines("raised", "raised_cases", 1.0, &gaps);
    compare_underlines("raised_scaled", "raised_cases", 2.0, &gaps[2..]);
}

#[test]
fn vertical_text_has_its_line_where_chromium_puts_it() {
    compare_underlines("vertical", "vertical_cases", 1.0, &[]);
}

/// Whether two rectangles are equal but for the right edge, and that by at most
/// a sixty-fourth of a pixel.
fn is_a_64th(div: &Value, chromium: &Value) -> bool {
    let sides = |rect: &Value| -> Vec<i64> {
        (rect.as_array().unwrap().iter())
            .map(|side| side.as_i64().unwrap())
            .collect()
    };
    let (div, chromium) = (sides(div), sides(chromium));
    div.len() == 4 && (0..4).all(|side| div[side].abs_diff(chromium[side]) <= u64::from(side == 2))
}

#[test]
fn boxes_stand_where_chromium_puts_them() {
    let oracle = oracle();
    let base = oracle["box_base"].as_str().unwrap();
    let mut wrong = Vec::new();
    for (name, chromium) in oracle["boxes"].as_object().unwrap() {
        let case = &oracle["box_cases"][name];
        let [style, markup] = [0, 1].map(|index| case[index].as_str().unwrap());
        let (document, report) = page_and_report(&format!("{base} {style}"), 1.0);
        assert_eq!(report, "", "{name}");
        // Its sheet makes a list item of `summary`.
        if markup.contains("<summary>") {
            document.set_style_preset(StylePreset::BROWSER).unwrap();
        }
        let nodes = fill(&document, &format!("<main>{markup}</main>"));
        document.update_all().unwrap();
        // Windows has other widths and another raster for DejaVu Sans, so only
        // the rows are compared there.
        let is_lines = name.starts_with("dec-");
        let part = |bounds: &Value| match bounds.as_array() {
            Some(bounds) if is_lines => json!([bounds[1], bounds[3]]),
            _ => bounds.clone(),
        };
        let expected = chromium["rects"].as_array().unwrap();
        assert_eq!(nodes.len(), expected.len() + 1, "{name}");
        let mut found = Vec::new();
        // Whether nothing differs but right edges by a sixty-fourth.
        let mut only_a_64th = true;
        for (node, expected) in nodes[1..].iter().zip(expected) {
            assert_eq!(expected[0], json!(node.tag), "{name}");
            let rects: Vec<_> = (node.element.client_rects().unwrap().iter())
                .map(|rect| [rect.x, rect.y, rect.x + rect.width, rect.y + rect.height])
                .map(|rect| part(&units(&json!(rect.map(f64::from)))))
                .collect();
            let chromium: Vec<_> = (expected[1].as_array().unwrap().iter())
                .map(|rect| part(&units(rect)))
                .collect();
            if rects != chromium {
                only_a_64th &= rects.len() == chromium.len()
                    && (rects.iter().zip(&chromium))
                        .all(|(div, chromium)| is_a_64th(div, chromium));
                found.push(format!(
                    "{} in sixty-fourths: Chromium {}, Div {}",
                    node.tag,
                    json!(chromium),
                    json!(rects)
                ));
            }
        }
        // The letters of a marker are smoothed for an LCD in the recording (see
        // above), and the edges of a triangle are soft.
        let red = red_bounds(&document, 1).map(|[left, top, right, bottom]| match is_lines {
            true => [left, top, right, bottom],
            false => [left + 1, top, right - 1, bottom],
        });
        if part(&json!(red)) != part(&chromium["red"]) && !markup.contains("<summary>") {
            only_a_64th = false;
            found.push(format!("red: Chromium {}, Div {red:?}", chromium["red"]));
        }
        if !found.is_empty() {
            let kind = if only_a_64th { "64th " } else { "" };
            let text = format!("\n    {}", found.join("\n    "));
            wrong.push((format!("{kind}{name}"), text));
        }
    }
    let float = "Chromium puts a float beside the line that an inside marker has alone";
    let place = "a box out of the flow counts the line of an item without its marker";
    let mut gaps = vec![
        ("in-float-after", float),
        ("in-float-only", float),
        ("in-float-p", float),
        ("in-float-wide", float),
        ("in-abs-only", place),
        ("in-abs-text-p", place),
        ("out-abs-static", place),
        (
            "in-empty-inline",
            "an empty inline box is higher on the line",
        ),
        (
            "in-vertical",
            "markers beside vertical text stand as beside horizontal text",
        ),
        (
            "out-columns",
            "columns don't count how far a marker lowers its block",
        ),
        (
            "out-in-flex",
            "Chromium makes the item at least as wide as its marker",
        ),
        (
            "out-relative-p",
            "the marker moves with a block that `top` moves",
        ),
        (
            "out-table",
            "Chromium puts the marker 2px higher beside a table",
        ),
        (
            "indent-min-hang",
            "the least width leaves out spaces under a negative indent",
        ),
        ("indent-rows", "text right in a table row has no indent"),
        (
            "wrap-b-glued-long",
            "a word wider than the line breaks at the end of an inline box",
        ),
        (
            "dec-vertical-nested",
            "a smaller text in vertical text has its own line in Chromium",
        ),
    ];
    if cfg!(target_os = "linux") {
        let edge = "a word at a line's end is a sixty-fourth wider, or narrower by a float";
        gaps.push(("64th ", edge));
    }
    finish(wrong, &gaps);
}
