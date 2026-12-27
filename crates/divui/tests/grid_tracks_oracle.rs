//! Pinned Chromium 147's grid tracks, items and grid areas (the
//! `grid-tracks-v1` fixture): collapsed `auto-fit` tracks, percentage sizes in
//! tracks that depend on their content, percentage tracks and gutters in a
//! grid of automatic size, the number of automatic repetitions, tracks with a
//! fixed minimum, flexible tracks, and the minimum and maximum sizes of items.
//!
//! Positions are compared relative to the grid: an `inline-grid` sits on the
//! baseline of a line whose height depends on the platform's font.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::prelude::*;
use div::typed_style::{
    parse_literal, AspectRatio, GridLine, GridPlacement, GridRepetition, GridTrackBreadth,
    GridTrackComponent, GridTrackList, GridTrackSize, ItemAlignment, ItemPosition,
    RendererStyleValue, StyleValue,
};
use serde_json::Value;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/grid-tracks-v1/chromium-linux.json");

fn renderer(element: &Element, property: StyleProperty, value: RendererStyleValue) {
    element
        .set_property(property, StyleValue::Renderer(value))
        .unwrap();
}

/// `start` or `start / end`, both numbers.
fn placement(text: &str) -> GridPlacement {
    let mut lines = text.split('/').map(|line| GridLine::Line {
        index: line.trim().parse().unwrap(),
        name: None,
    });
    GridPlacement {
        start: lines.next().unwrap(),
        end: lines.next().unwrap_or(GridLine::Auto),
    }
}

fn set(element: &Element, name: &str, text: &str) {
    // Div has no literal for these properties, so they get typed values.
    match name {
        "gap" => {
            set(element, "row-gap", text);
            set(element, "column-gap", text);
        }
        "aspect-ratio" => {
            let (width, height) = text.split_once('/').unwrap();
            let ratio = AspectRatio {
                ratio: (
                    width.trim().parse().unwrap(),
                    height.trim().parse().unwrap(),
                ),
                auto_flag: false,
            };
            renderer(
                element,
                StyleProperty::AspectRatio,
                RendererStyleValue::AspectRatio(Some(ratio)),
            );
        }
        "align-content" => {
            let StyleValue::ContentAlignment(value) =
                parse_literal(StyleProperty::JustifyContent, text).unwrap()
            else {
                panic!("{text}");
            };
            renderer(
                element,
                StyleProperty::AlignContent,
                RendererStyleValue::AlignContent(value),
            );
        }
        "align-self" | "justify-self" => {
            let position = match text {
                "start" => ItemPosition::Start,
                "center" => ItemPosition::Center,
                "end" => ItemPosition::End,
                _ => panic!("{text}"),
            };
            let value = ItemAlignment {
                position,
                ..ItemAlignment::default()
            };
            let (property, value) = if name == "align-self" {
                (
                    StyleProperty::AlignSelf,
                    RendererStyleValue::AlignSelf(value),
                )
            } else {
                (
                    StyleProperty::JustifySelf,
                    RendererStyleValue::JustifySelf(value),
                )
            };
            renderer(element, property, value);
        }
        "grid-column" => renderer(
            element,
            StyleProperty::GridColumn,
            RendererStyleValue::GridColumn(placement(text)),
        ),
        "grid-row" => renderer(
            element,
            StyleProperty::GridRow,
            RendererStyleValue::GridRow(placement(text)),
        ),
        _ => {
            let property = StyleProperty::from_css_name(name).unwrap();
            let value = parse_literal(property, text).unwrap_or_else(|_| panic!("{name}: {text}"));
            element.set_property(property, value).unwrap();
        }
    }
}

fn set_all(element: &Element, declarations: &Value) {
    for (name, value) in declarations.as_object().unwrap() {
        set(element, name, value.as_str().unwrap());
    }
}

fn tracks(text: &str) -> Vec<GridTrackComponent> {
    // Track list literals have neither `calc()` nor `fit-content()`.
    if let Some((function, rest)) = text.split_once(')') {
        let breadth = match function {
            "calc(10% + 4px" => Some(GridTrackBreadth::Length(Length::calc_percent_px(10.0, 4.0))),
            "fit-content(10%" => Some(GridTrackBreadth::FitContent(Length::percent(10.0))),
            "fit-content(9px" => Some(GridTrackBreadth::FitContent(Length::px(9.0))),
            _ => None,
        };
        if let Some(breadth) = breadth {
            let mut list = vec![GridTrackComponent::Track(GridTrackSize::Breadth(breadth))];
            list.extend(tracks(rest.trim()));
            return list;
        }
    }
    let literal = parse_literal(StyleProperty::GridTemplateColumns, text).unwrap();
    let StyleValue::Renderer(RendererStyleValue::GridTemplateColumns(GridTrackList::Tracks(list))) =
        literal
    else {
        panic!("{text}");
    };
    list
}

/// A template of the fixture: `null`, a track list, or a list of track lists
/// and of `[repetition, track list]` pairs.
fn template(value: &Value) -> GridTrackList {
    let pieces = match value {
        Value::Null => return GridTrackList::None,
        Value::String(text) => return GridTrackList::Tracks(tracks(text)),
        _ => value.as_array().unwrap(),
    };
    let mut list = Vec::new();
    for piece in pieces {
        if let Some(text) = piece.as_str() {
            list.extend(tracks(text));
            continue;
        }
        let repetition = match piece[0].as_str().unwrap() {
            "auto-fill" => GridRepetition::AutoFill,
            "auto-fit" => GridRepetition::AutoFit,
            other => panic!("{other}"),
        };
        list.push(GridTrackComponent::Repeat {
            repetition,
            tracks: tracks(piece[1].as_str().unwrap()),
        });
    }
    GridTrackList::Tracks(list)
}

fn child(document: &Document, parent: &Element, style: &[(&str, &str)]) -> Element {
    let element = Element::create(document, "div").unwrap();
    for (name, value) in style {
        set(&element, name, value);
    }
    parent.append_child(&element).unwrap();
    element
}

/// `[x, y, width, height]` of the box.
fn rect(element: &Element) -> [f64; 4] {
    let rect = element.bounding_rect().unwrap().unwrap();
    [rect.x, rect.y, rect.width, rect.height].map(f64::from)
}

fn numbers(value: &Value) -> Vec<f64> {
    let numbers = value.as_array().unwrap().iter();
    numbers.map(|number| number.as_f64().unwrap()).collect()
}

/// The groups of the fixture's cases, by the start of their names.
const COLLAPSED_TRACKS: &[&str] = &["collapse-"];
const PERCENTAGES: &[&str] = &["percent-"];
const REPETITIONS: &[&str] = &["repeat-"];
const CONTRIBUTIONS: &[&str] = &["minimum-", "small-maximum-"];
const FIXED_MINIMUMS: &[&str] = &["fixed-minimum-"];
const FLEXIBLE_TRACKS: &[&str] = &["flexible-"];
const ITEM_LIMITS: &[&str] = &["overflow-", "stretch-"];

#[test]
fn collapsed_tracks_match_chromium() {
    compare_cases(COLLAPSED_TRACKS);
}

#[test]
fn percentages_match_chromium() {
    compare_cases(PERCENTAGES);
}

#[test]
fn automatic_repetitions_match_chromium() {
    compare_cases(REPETITIONS);
}

#[test]
fn minimum_contributions_match_chromium() {
    compare_cases(CONTRIBUTIONS);
}

#[test]
fn items_in_tracks_with_a_fixed_minimum_match_chromium() {
    compare_cases(FIXED_MINIMUMS);
}

#[test]
fn flexible_tracks_match_chromium() {
    compare_cases(FLEXIBLE_TRACKS);
}

#[test]
fn item_sizes_and_overflow_match_chromium() {
    compare_cases(ITEM_LIMITS);
}

#[test]
fn every_case_is_in_one_group() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let groups = [
        COLLAPSED_TRACKS,
        PERCENTAGES,
        REPETITIONS,
        CONTRIBUTIONS,
        FIXED_MINIMUMS,
        FLEXIBLE_TRACKS,
        ITEM_LIMITS,
    ]
    .concat();
    for case in oracle["cases"].as_object().unwrap().keys() {
        let count = groups.iter().filter(|group| case.starts_with(**group));
        assert_eq!(count.count(), 1, "{case}");
    }
}

/// Lay out the cases whose names start with one of `group`, and compare every
/// box with Chromium's.
fn compare_cases(group: &[&str]) {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    let document = Document::new(800, 600).unwrap();
    let body = document.body();
    set(&body, "margin", "0px");
    let cases: Vec<_> = oracle["cases"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(case, _)| group.iter().any(|start| case.starts_with(start)))
        .collect();
    let mut differences = Vec::new();
    for (case, spec) in &cases {
        let wrapper = child(
            &document,
            &body,
            &[
                ("position", "absolute"),
                ("left", "0px"),
                ("top", "0px"),
                ("width", "800px"),
                ("height", "600px"),
            ],
        );
        let grid = child(&document, &wrapper, &[("position", "relative")]);
        set_all(&grid, &spec["style"]);
        renderer(
            &grid,
            StyleProperty::GridTemplateColumns,
            RendererStyleValue::GridTemplateColumns(template(&spec["columns"])),
        );
        renderer(
            &grid,
            StyleProperty::GridTemplateRows,
            RendererStyleValue::GridTemplateRows(template(&spec["rows"])),
        );
        let mut items = Vec::new();
        for item in spec["items"].as_array().unwrap() {
            let element = child(&document, &grid, &[]);
            set_all(&element, &item["style"]);
            if let Some(content) = item.get("content") {
                let size = numbers(content);
                child(
                    &document,
                    &element,
                    &[
                        ("width", &format!("{}px", size[0])),
                        ("height", &format!("{}px", size[1])),
                    ],
                );
            }
            items.push(element);
        }
        let probes = |key: &str, property: &str| -> Vec<Element> {
            let lines = spec[key].as_array().unwrap().iter();
            lines
                .map(|lines| {
                    let area = format!("{} / {}", lines[0], lines[1]);
                    child(
                        &document,
                        &grid,
                        &[
                            ("position", "absolute"),
                            ("left", "0px"),
                            ("top", "0px"),
                            ("right", "0px"),
                            ("bottom", "0px"),
                            (property, &area),
                        ],
                    )
                })
                .collect()
        };
        let columns = probes("column-probes", "grid-column");
        let rows = probes("row-probes", "grid-row");

        let expected = &spec["chromium"];
        let chromium_grid = numbers(&expected["grid"]);
        let div_grid = rect(&grid);
        let mut what = Vec::new();
        let mut compare = |label: String, actual: &[f64], expected: &[f64]| {
            if actual != expected {
                what.push(format!("{label} {actual:?} (Chromium {expected:?})"));
            }
        };
        compare("grid".into(), &div_grid[2..], &chromium_grid[2..]);
        for (index, item) in items.iter().enumerate() {
            let [x, y, width, height] = rect(item);
            let other = numbers(&expected["items"][index]);
            compare(
                format!("item {index}"),
                &[x - div_grid[0], y - div_grid[1], width, height],
                &[
                    other[0] - chromium_grid[0],
                    other[1] - chromium_grid[1],
                    other[2],
                    other[3],
                ],
            );
        }
        for (key, probes, axis) in [("column-areas", &columns, 0), ("row-areas", &rows, 1)] {
            for (index, probe) in probes.iter().enumerate() {
                let actual = rect(probe);
                let other = numbers(&expected[key][index]);
                compare(
                    format!("{key} {index}"),
                    &[actual[axis] - div_grid[axis], actual[axis + 2]],
                    &[other[0] - chromium_grid[axis], other[1]],
                );
            }
        }
        if !what.is_empty() {
            differences.push((case.as_str(), what.join("; ")));
        }
        wrapper.remove().unwrap();
    }
    assert!(
        differences.is_empty(),
        "{} of {} cases differ from Chromium: {differences:#?}",
        differences.len(),
        cases.len(),
    );
}
