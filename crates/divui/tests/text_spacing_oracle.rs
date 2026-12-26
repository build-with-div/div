//! What `letter-spacing` and `word-spacing` add to text, against pinned
//! Chromium 147 (`tools/qualification/capture_text_spacing_oracle.py`).
//!
//! Each probe is measured without spacing and with 10px of either kind; the
//! difference doesn't depend on the font, so scripts that DejaVu Sans lacks
//! are compared too. [`GAPS`] lists what differs and must keep differing
//! until it is fixed.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::prelude::*;
use serde_json::Value;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/text-spacing-v1/chromium-linux.json");

/// Probes that differ from Chromium, with what differs.
const GAPS: &[(&str, &str)] = &[(
    "separator/tab",
    "a tab turns into whole spaces before shaping, so it ends up to half a space off its stop",
)];

/// Probes whose result depends on the fallback font of the machine.
/// The conjunct matches on Linux. On Windows it gets one spacing less, as if
/// the font found there joins it; no Windows capture says what Chromium does.
const LINUX_FONTS_ONLY: &[&str] = &["cluster/conjunct"];

fn width(document: &Document, text: &str, direction: &str, styles: &[(&str, &str)]) -> f64 {
    let span = Element::create(document, "span").unwrap();
    span.set_attribute("dir", direction).unwrap();
    for (name, value) in [
        ("display", "inline-block"),
        ("white-space", "pre"),
        ("font-family", "S"),
        ("font-size", "100px"),
    ] {
        span.set_style(name, value).unwrap();
    }
    for (name, value) in styles {
        span.set_style(name, value).unwrap();
    }
    span.append_text_node(text).unwrap();
    document.body().append_child(&span).unwrap();
    let width = f64::from(span.bounding_rect().unwrap().unwrap().width);
    span.remove().unwrap();
    width
}

fn document() -> Document {
    let document = Document::new(3000, 400).unwrap();
    document
        .register_font_face(
            std::sync::Arc::<[u8]>::from(
                include_bytes!("../../div-text/fonts/DejaVuSans.ttf").as_slice(),
            ),
            div::FontFaceDescriptor::new("S"),
        )
        .unwrap();
    document
}

/// Letter spacing splits ligatures, and one that `font-feature-settings`
/// keeps together gets the spacing once.
#[test]
fn ligatures_under_letter_spacing_are_as_wide_as_in_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let document = document();
    let spacing = ("letter-spacing", "10px");
    let styles: [&[(&str, &str)]; 4] = [
        &[],
        &[spacing],
        &[spacing, ("font-variant-ligatures", "common-ligatures")],
        &[spacing, ("font-feature-settings", "\"liga\" 1")],
    ];
    for (name, record) in oracle["ligatures"].as_object().unwrap() {
        let text = record[0].as_str().unwrap();
        for (index, styles) in styles.iter().enumerate() {
            let expected = record[index + 1].as_f64().unwrap();
            let width = width(&document, text, "ltr", styles);
            assert!(
                (width - expected).abs() < 0.05,
                "{name} with {styles:?}: Chromium {expected}, Div {width}"
            );
        }
    }
}

#[test]
fn spacing_goes_where_chromium_puts_it() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let document = document();
    let probes = oracle["probes"].as_object().unwrap();
    let mut failures = Vec::new();
    for (name, probe) in probes {
        let base = name.rsplit_once('/').unwrap().0;
        if cfg!(not(target_os = "linux")) && LINUX_FONTS_ONLY.contains(&base) {
            continue;
        }
        let text = probe[0].as_str().unwrap();
        let direction = name.rsplit('/').next().unwrap();
        let plain = width(&document, text, direction, &[]);
        let added = ["letter-spacing", "word-spacing"]
            .map(|spacing| width(&document, text, direction, &[(spacing, "10px")]) - plain);
        let expected = [&probe[2], &probe[3]].map(|value| value.as_f64().unwrap());
        // Box widths are whole 1/64 pixels.
        let same = (0..2).all(|kind| (added[kind] - expected[kind]).abs() < 0.05);
        let gap = GAPS.iter().find(|(gap, _)| base == *gap);
        match (same, gap) {
            (true, None) | (false, Some(_)) => {}
            (true, Some((_, reason))) => {
                failures.push(format!("{name} matches now, so its gap can go: {reason}"));
            }
            (false, None) => failures.push(format!("{name}: Chromium {expected:?}, Div {added:?}")),
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} probes differ\n{}",
        failures.len(),
        probes.len(),
        failures.join("\n")
    );
}
