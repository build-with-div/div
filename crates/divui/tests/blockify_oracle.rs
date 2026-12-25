//! Blockification (CSS 2.1 §9.7, CSS Display 3 §2.7) against pinned
//! Chromium 147: an absolutely or fixed positioned box, a float, and a flex
//! or grid item compute a block-level `display`, and take their size.
//! Replays `tests/fidelity/fixtures/blockify-v1`, recorded by
//! `tools/qualification/capture_blockify_oracle.py`.

use div::prelude::*;
use serde_json::Value;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/blockify-v1/chromium-windows.json");

/// Named gaps, (context, display): cases where Div's box differs from
/// Chromium's for reasons other than blockification. The computed display
/// matches in each; the size does not.
/// - An empty static span: Chromium's rect is 0×0, Div's has the line height.
/// - A lone table row, row group or column inside a block, which Chromium
///   wraps in an anonymous table that sizes it from its (absent) cells.
/// - `display: contents` with `position: absolute | fixed` or a float: the
///   element has no box, but Div's layout lays it out as positioned or
///   floated.
const KNOWN_GAPS: &[(&str, &str)] = &[
    ("static", "inline"),
    ("static", "table-row-group"),
    ("static", "table-row"),
    ("static", "table-column"),
    ("absolute", "contents"),
    ("fixed", "contents"),
    ("float", "contents"),
];

#[test]
fn blockified_displays_and_sizes_match_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let document = Document::new(800, 600).unwrap();
    document.body().set_attribute("style", "margin: 0").unwrap();
    let mut probes = Vec::new();
    for case in oracle["cases"].as_array().unwrap() {
        let context = case[0].as_str().unwrap();
        let display = case[1].as_str().unwrap();
        let styles = &oracle["contexts"][context];
        let (parent_style, own_style) = (styles[0].as_str().unwrap(), styles[1].as_str().unwrap());
        let wrapper = Element::create(&document, "div").unwrap();
        wrapper
            .set_attribute(
                "style",
                &format!("position: relative; height: 40px; {parent_style}"),
            )
            .unwrap();
        let probe = Element::create(&document, "span").unwrap();
        probe
            .set_attribute(
                "style",
                &format!("display: {display}; width: 50px; height: 20px; {own_style}"),
            )
            .unwrap();
        wrapper.append_child(&probe).unwrap();
        document.body().append_child(&wrapper).unwrap();
        probes.push((case.clone(), probe));
    }
    let mut mismatches = Vec::new();
    for (case, probe) in &probes {
        let computed = css_display(probe.computed_style().unwrap().display);
        let (width, height) = probe
            .bounding_rect()
            .unwrap()
            .map_or((0.0, 0.0), |rect| (rect.width, rect.height));
        let expected = (
            case[2].as_str().unwrap(),
            case[3].as_f64().unwrap() as f32,
            case[4].as_f64().unwrap() as f32,
        );
        let known_gap =
            KNOWN_GAPS.contains(&(case[0].as_str().unwrap(), case[1].as_str().unwrap()));
        if computed != expected.0 {
            mismatches.push(format!("{case}: Div computes {computed}"));
        } else if ((width, height) != (expected.1, expected.2)) != known_gap {
            let note = if known_gap {
                "named gap now matches; remove it"
            } else {
                "size"
            };
            mismatches.push(format!("{case}: Div {width}x{height} ({note})"));
        }
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches: {mismatches:#?}",
        mismatches.len()
    );
}

fn css_display(display: Display) -> &'static str {
    match display {
        Display::None => "none",
        Display::Inline => "inline",
        Display::Block => "block",
        Display::Flex => "flex",
        Display::Grid => "grid",
        Display::InlineBlock => "inline-block",
        Display::InlineFlex => "inline-flex",
        Display::InlineGrid => "inline-grid",
        Display::FlowRoot => "flow-root",
        Display::Table => "table",
        Display::ListItem => "list-item",
        Display::Contents => "contents",
        Display::InlineTable => "inline-table",
        Display::TableRowGroup => "table-row-group",
        Display::TableHeaderGroup => "table-header-group",
        Display::TableFooterGroup => "table-footer-group",
        Display::TableRow => "table-row",
        Display::TableCell => "table-cell",
        Display::TableColumnGroup => "table-column-group",
        Display::TableColumn => "table-column",
        Display::TableCaption => "table-caption",
        Display::WebkitBox => "-webkit-box",
        Display::WebkitInlineBox => "-webkit-inline-box",
    }
}
