//! The color-values-v1 oracle: Div computes colour functions as pinned
//! Chromium 147 does.
//!
//! `tools/qualification/capture_color_values_oracle.py` records what
//! `getComputedStyle` gives for each colour, or null when Chromium refuses it.
//! Div has to refuse the same ones and serialize the others alike.

use div::typed_style::{parse_css_color, parse_css_color_in_space, Color, SpacedColor};
use serde_json::Value;

// Chromium's two builds print one of the colours with another last digit.
#[cfg(target_os = "windows")]
const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/color-values-v1/chromium-windows.json");
#[cfg(not(target_os = "windows"))]
const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/color-values-v1/chromium-linux.json");

/// Gap: these colours go through conversions that Div does in double precision
/// and Chromium in single, so the result has other last digits. It has the same
/// form. An entry has the start of the text, what every number is closer than,
/// and how many colours differ: a new one fails, and so does one that is
/// repaired, so that this list follows.
const GAPS: &[(&str, f64, usize)] = &[
    ("color-mix(in srgb,", 0.0002, 1),
    ("color-mix(in srgb-linear,", 0.0002, 4),
    ("color-mix(in display-p3,", 0.0002, 25),
    ("color-mix(in a98-rgb,", 0.0002, 20),
    ("color-mix(in prophoto-rgb,", 0.0002, 42),
    ("color-mix(in rec2020,", 0.0002, 21),
    ("color-mix(in lab,", 0.0002, 14),
    ("color-mix(in oklab,", 0.0002, 7),
    ("color-mix(in xyz,", 0.0002, 10),
    ("color-mix(in xyz-d50,", 0.0002, 5),
    // Div has the last digit of Chromium's Linux build in the colour above.
    (
        "color-mix(in hsl,",
        0.0002,
        if cfg!(target_os = "windows") { 18 } else { 17 },
    ),
    ("color-mix(in hwb,", 0.0002, 12),
    ("color-mix(in lch,", 0.0002, 6),
    // The last digit of a hue of three digits.
    ("color-mix(in oklch", 0.0015, 18),
    ("lch(from #808182 l c h)", 0.0002, 1),
    ("lab(from oklab(none 0.1 0.1) l a b)", 0.0002, 1),
    ("color(from color(prophoto-rgb", 0.0002, 8),
    (
        "color(from color(xyz-d50 0.0005 0.001 0.0015) prophoto-rgb",
        0.0002,
        1,
    ),
    // A grey that is converted has the hue of what the rounding leaves: a
    // little chroma, and in Div another one. Close in the first colour, any
    // hue in the second.
    ("lch(from oklab(0.5 0.00004 0) l c h)", 0.03, 1),
    (
        "oklch(from color(display-p3 0.5 0.5 0.5) l 0.1 h)",
        360.0,
        1,
    ),
];

/// Whether two values have the same form and numbers closer than `limit`.
fn digits_differ(one: &str, other: &str, limit: f64) -> bool {
    let words =
        |text: &str| -> Vec<String> { text.split([' ', '(', ')']).map(str::to_owned).collect() };
    let (one, other) = (words(one), words(other));
    one.len() == other.len()
        && one.iter().zip(&other).all(|(one, other)| {
            one == other
                || match (one.parse::<f64>(), other.parse::<f64>()) {
                    (Ok(one), Ok(other)) => (one - other).abs() < limit,
                    _ => false,
                }
        })
}

/// CSS Color 4 section 16.1: `rgb()`, or `rgba()` with an alpha of as few
/// digits, two or else three, as give the same byte.
fn legacy(color: Color) -> String {
    let byte = |value: f32| (value * 255.0).round() as u8;
    let [r, g, b, a] = [color.r, color.g, color.b, color.a].map(byte);
    if a == 255 {
        return format!("rgb({r}, {g}, {b})");
    }
    let alpha = f64::from(a) / 255.0;
    let two = (alpha * 100.0).round() / 100.0;
    let alpha = if (two * 255.0).round() == f64::from(a) {
        two
    } else {
        (alpha * 1000.0).round() / 1000.0
    };
    format!("rgba({r}, {g}, {b}, {alpha})")
}

fn computed(color: SpacedColor) -> String {
    color.to_css().unwrap_or_else(|| legacy(color.color()))
}

#[test]
fn colour_functions_compute_to_chromiums_values() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    let mut failures = Vec::new();
    let mut found = vec![0; GAPS.len()];
    let colors = oracle["colors"].as_array().unwrap();
    for case in colors {
        let text = case[0].as_str().unwrap();
        // The `color` property has its own parser for these two, with its own
        // meaning of 100%. The computed value has plain numbers for it.
        let percentage = text.contains('%') && !text.contains("from");
        if let (true, Some(chromium)) = (
            percentage && (text.starts_with("oklab(") || text.starts_with("oklch(")),
            case[1].as_str(),
        ) {
            if parse_css_color(text) != parse_css_color(chromium) {
                failures.push(format!("{text}: Div paints not as {chromium}"));
            }
        }
        let div = parse_css_color_in_space(text, None).map(computed);
        if div.as_deref() == case[1].as_str() {
            continue;
        }
        let gap = GAPS.iter().position(|(start, limit, _)| {
            let (Some(div), Some(chromium)) = (&div, case[1].as_str()) else {
                return false;
            };
            text.starts_with(start) && digits_differ(div, chromium, *limit)
        });
        match gap {
            Some(gap) => found[gap] += 1,
            None => failures.push(format!("{text}: Chromium {}, Div {div:?}", case[1])),
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} colours differ\n{}",
        failures.len(),
        colors.len(),
        failures.join("\n")
    );
    let found: Vec<_> = GAPS
        .iter()
        .zip(found)
        .map(|((start, limit, _), found)| (*start, *limit, found))
        .collect();
    assert_eq!(found, GAPS);
}
