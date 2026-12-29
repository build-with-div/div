//! The default-features-v1 oracle: two behaviours pinned Chromium 147 has
//! behind a runtime feature, and Div follows as a browser without flags shows
//! them.
//!
//! `tools/qualification/capture_default_features_oracle.py` records the range
//! names of a progress timeline, and what a canvas shows for paths of one arc.

use div::typed_style::{AnimationRangeEdge, LengthValue, TimelineNamedRange};
use div::{Document, Element};
use div_canvas::{CanvasRenderingContext2D, FillRule};
use serde_json::Value;

fn oracle() -> Value {
    let oracle: Value = serde_json::from_str(include_str!(
        "../../../tests/fidelity/fixtures/default-features-v1/chromium-windows.json"
    ))
    .unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    oracle
}

/// The CSS name of a range; a new variant has to be recorded too.
fn range_name(range: TimelineNamedRange) -> &'static str {
    match range {
        TimelineNamedRange::Cover => "cover",
        TimelineNamedRange::Contain => "contain",
        TimelineNamedRange::Entry => "entry",
        TimelineNamedRange::EntryCrossing => "entry-crossing",
        TimelineNamedRange::Exit => "exit",
        TimelineNamedRange::ExitCrossing => "exit-crossing",
        TimelineNamedRange::Scroll => "scroll",
    }
}

#[test]
fn every_timeline_range_is_there_by_default() {
    let oracle = oracle();
    let ranges = &oracle["ranges"];
    let with_offset = |rows: &Value| -> Vec<(String, bool)> {
        let rows = rows.as_array().unwrap().iter();
        rows.map(|row| (row[0].as_str().unwrap().to_owned(), !row[2].is_null()))
            .collect()
    };
    let accepted: Vec<String> = with_offset(&ranges["default"])
        .into_iter()
        .filter_map(|(name, accepted)| accepted.then_some(name))
        .collect();
    let ours = [
        TimelineNamedRange::Cover,
        TimelineNamedRange::Contain,
        TimelineNamedRange::Entry,
        TimelineNamedRange::EntryCrossing,
        TimelineNamedRange::Exit,
        TimelineNamedRange::ExitCrossing,
        TimelineNamedRange::Scroll,
    ]
    .map(range_name);
    assert_eq!(accepted, ours);
    // Only `scroll` goes away with the feature.
    assert_eq!(
        with_offset(&ranges["different without it"]),
        [("scroll".to_owned(), false)]
    );

    // In CSS: the start for `name` and `name 10%`, and both ends for
    // `name 10% name 90%`.
    for row in ranges["default"].as_array().unwrap() {
        let name = row[0].as_str().unwrap();
        for (declaration, recorded) in [
            (format!("animation-range-start: {name}"), &row[1]),
            (format!("animation-range-start: {name} 10%"), &row[2]),
            (format!("animation-range: {name} 10% {name} 90%"), &row[3]),
        ] {
            let recorded = recorded.as_str().unwrap_or("normal");
            assert_eq!(css_range(&declaration), recorded, "{declaration}");
        }
    }
}

/// The computed `animation-range-start` of an element with the declaration in
/// its `style` attribute, and `animation-range-end` when that has a value, as
/// Chromium writes them. A refused declaration leaves `normal`.
fn css_range(declaration: &str) -> String {
    let document = Document::new(100, 100).unwrap();
    let element = Element::create(&document, "div").unwrap();
    element.set_attribute("style", declaration).unwrap();
    document.body().append_child(&element).unwrap();
    let style = element.computed_style().unwrap();
    let edge = |edge: AnimationRangeEdge, usual: f32| {
        let range = edge.0?;
        let name = range_name(range.name);
        let LengthValue::Computed(offset) = range.offset else {
            panic!("{declaration}: {:?}", range.offset);
        };
        assert!(offset.is_percent(), "{declaration}");
        Some(if offset.value() == usual {
            name.to_owned()
        } else {
            format!("{name} {}%", offset.value())
        })
    };
    let start = edge(style.animation_range_start.at(0), 0.0);
    let end = edge(style.animation_range_end.at(0), 100.0);
    let start = start.unwrap_or_else(|| "normal".into());
    end.map_or(start.clone(), |end| format!("{start} {end}"))
}

/// The hash the capture makes of `getImageData()`: FNV-1a, 64 bits.
fn hash(data: &[u8]) -> String {
    let hash = data.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3)
    });
    format!("{hash:016x}")
}

fn draw(calls: &Value) -> String {
    let mut context = CanvasRenderingContext2D::new(160, 120).unwrap();
    context.set_fill_style("#336699");
    context.set_stroke_style("#336699");
    for call in calls.as_array().unwrap() {
        let number = |index: usize| call[index].as_f64().unwrap();
        let list = || -> Vec<f64> {
            let values = call[1].as_array().unwrap().iter();
            values.map(|value| value.as_f64().unwrap()).collect()
        };
        match call[0].as_str().unwrap() {
            "beginPath" => context.begin_path(),
            "closePath" => context.close_path(),
            "moveTo" => context.move_to(number(1), number(2)),
            "arc" => context
                .arc(
                    number(1),
                    number(2),
                    number(3),
                    number(4),
                    number(5),
                    call[6].as_bool().unwrap(),
                )
                .unwrap(),
            "fill" => context.fill(FillRule::NonZero),
            "stroke" => context.stroke(),
            "lineWidth" => context.set_line_width(number(1)),
            "lineCap" => context.set_line_cap(call[1].as_str().unwrap()),
            "dash" => context.set_line_dash(&list()),
            "transform" => {
                let [a, b, c, d, e, f] = list().try_into().unwrap();
                context.set_transform(a, b, c, d, e, f);
            }
            name => panic!("unknown call {name}"),
        }
    }
    hash(context.get_image_data(0, 0, 160, 120).unwrap().data())
}

#[test]
fn a_path_of_one_arc_is_drawn_as_by_default() {
    let oracle = oracle();
    let cases = oracle["arc cases"].as_array().unwrap();
    let mut failures = Vec::new();
    let mut depending = 0;
    for case in cases {
        depending += usize::from(!case[3].is_null());
        let div = draw(&case[1]);
        if case[2] != div.as_str() {
            let other = case[3] == div.as_str();
            failures.push(format!("{}; as without the feature: {other}", case[0]));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} cases differ\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
    // The cases can tell the two ways apart.
    assert_eq!(depending, 15);
}
