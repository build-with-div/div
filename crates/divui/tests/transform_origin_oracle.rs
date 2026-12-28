//! The transform-origin-v1 oracle: Div resolves and rounds `transform-origin`
//! as pinned Chromium 147 does.
//!
//! `tools/qualification/capture_transform_origin_oracle.py` records
//! `getBoundingClientRect()`, the computed `transform` and the computed
//! `transform-origin` of single boxes, some under scales that make a rounding
//! error of the origin visible. Every value is compared exactly.

use div::prelude::*;
use div::typed_style::{transform_length_for_reference_box, TransformMatrix};
use serde_json::Value;

const WINDOWS: &str =
    include_str!("../../../tests/fidelity/fixtures/transform-origin-v1/chromium-windows.json");
const LINUX: &str =
    include_str!("../../../tests/fidelity/fixtures/transform-origin-v1/chromium-linux.json");

/// A number with six significant digits, as C's `%.6g`, which is how
/// Chromium prints the numbers of a computed transform.
fn number(value: f64) -> String {
    if value == 0.0 {
        return "0".to_owned();
    }
    let text = format!("{value:.5e}");
    let (digits, exponent) = text.split_once('e').unwrap();
    let exponent: i32 = exponent.parse().unwrap();
    let trim = |text: &str| {
        if text.contains('.') {
            text.trim_end_matches('0').trim_end_matches('.').to_owned()
        } else {
            text.to_owned()
        }
    };
    if (-5..6).contains(&exponent) {
        trim(&format!("{value:.*}", (5 - exponent) as usize))
    } else {
        let sign = if exponent < 0 { '-' } else { '+' };
        format!("{}e{sign}{:02}", trim(digits), exponent.abs())
    }
}

/// A style from the macro keeps the same precision as a style attribute.
#[test]
fn transforms_of_the_style_macro_have_chromiums_precision() {
    let oracle: Value = serde_json::from_str(WINDOWS).unwrap();
    let styles = [
        (
            "whole",
            "matrix(1.1, 0.2, -0.3, 0.9, 5.5, -7.25)",
            style! { transform: matrix(1.1, 0.2, -0.3, 0.9, 5.5, -7.25) },
        ),
        (
            "whole",
            "skew(12deg, 7deg)",
            style! { transform: skew(12deg, 7deg) },
        ),
        (
            "whole",
            "matrix3d(1.2, 0.1, 0, 0, -0.2, 0.8, 0, 0, 0, 0, 1, 0, 3.3, 4.4, 0, 1)",
            style! { transform: matrix3d(1.2, 0.1, 0, 0, -0.2, 0.8, 0, 0, 0, 0, 1, 0, 3.3, 4.4, 0, 1) },
        ),
        (
            "point",
            "translate(134849px, -501511px) rotate(30.1deg)",
            style! { transform: translate(134849px, -501511px) rotate(30.1deg) },
        ),
        (
            "point",
            "translate(786970px, -977046px) rotateZ(77.7deg)",
            style! { transform: translate(786970px, -977046px) rotateZ(77.7deg) },
        ),
    ];
    for (place, transform, style) in styles {
        let case = oracle["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|case| case[0] == place && case[2] == transform)
            .unwrap();
        let document = Document::with_viewport_metrics(
            ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap(),
        )
        .unwrap();
        document.body().set_attribute("style", "margin: 0").unwrap();
        let element = Element::create(&document, "div").unwrap();
        document.body().append_child(&element).unwrap();
        element
            .set_attribute(
                "style",
                &format!(
                    "{}; transform-origin: {}",
                    oracle["boxes"][place].as_str().unwrap(),
                    case[1].as_str().unwrap()
                ),
            )
            .unwrap();
        element.apply_style(&style).unwrap();
        let rect = element.bounding_rect().unwrap().unwrap();
        let rect = [rect.x, rect.y, rect.width, rect.height].map(f64::from);
        let expected: Vec<f64> = case[3]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_f64().unwrap())
            .collect();
        assert_eq!(rect[..], expected[..], "{transform}");
    }
}

/// The computed `transform` of a two-dimensional matrix.
fn computed_transform(matrix: TransformMatrix, transformed: bool) -> String {
    if !transformed {
        return "none".to_owned();
    }
    let m = matrix.0;
    let values = [m[0], m[1], m[4], m[5], m[12], m[13]].map(number);
    format!("matrix({})", values.join(", "))
}

#[test]
fn origins_have_chromiums_precision() {
    let oracle: Value = serde_json::from_str(WINDOWS).unwrap();
    let linux: Value = serde_json::from_str(LINUX).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    assert_eq!(oracle["cases"], linux["cases"]);
    let cases = oracle["cases"].as_array().unwrap();
    let mut failures = Vec::new();
    for case in cases {
        let text = |index: usize| case[index].as_str().unwrap();
        let name = format!("{}, {}, {}", text(0), text(1), text(2));
        let document = Document::with_viewport_metrics(
            ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap(),
        )
        .unwrap();
        document.body().set_attribute("style", "margin: 0").unwrap();
        let element = Element::create(&document, "div").unwrap();
        document.body().append_child(&element).unwrap();
        let place = oracle["boxes"][text(0)].as_str().unwrap();
        let rects = ["none", text(2)].map(|transform| {
            let style = format!(
                "{place}; transform-origin: {}; transform: {transform}",
                text(1)
            );
            element.set_attribute("style", &style).unwrap();
            let rect = element.bounding_rect().unwrap().unwrap();
            [rect.x, rect.y, rect.width, rect.height]
        });
        let expected: Vec<f64> = case[3]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_f64().unwrap())
            .collect();
        let rect = rects[1].map(f64::from);
        if rect[..] != expected[..] {
            failures.push(format!("{name}: rect, Chromium {expected:?}, Div {rect:?}"));
        }

        // Chromium resolves the computed values against the border box, for
        // `transform-box: content-box` too.
        let [_, _, width, height] = rects[0];
        let style = element.computed_style().unwrap();
        let used = computed_transform(
            style.transform_for_reference_box(f64::from(width), f64::from(height)),
            style.has_transform(),
        );
        if used != text(4) {
            failures.push(format!("{name}: Chromium {}, Div {used}", text(4)));
        }
        let origin = [
            (style.transform_origin().0, width),
            (style.transform_origin().1, height),
        ]
        .map(|(length, size)| number(transform_length_for_reference_box(length, size).into()));
        let origin = format!("{}px {}px", origin[0], origin[1]);
        if origin != text(5) {
            failures.push(format!("{name}: Chromium {}, Div {origin}", text(5)));
        }
    }
    assert!(
        failures.is_empty(),
        "{} differences in {} cases\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
}
