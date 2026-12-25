//! What `letter-spacing` and `word-spacing` add to text, against pinned
//! Chromium 147 (`tools/qualification/capture_text_spacing_oracle.py`).
//!
//! Each probe is measured without spacing and with 10px of either kind; the
//! difference doesn't depend on the font, so scripts that DejaVu Sans lacks
//! are compared too. [`GAPS`] lists what differs and must keep differing
//! until it is fixed.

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
/// Windows' own Devanagari font joins the conjunct into one glyph.
const LINUX_FONTS_ONLY: &[&str] = &["cluster/conjunct"];

fn width(document: &Document, text: &str, direction: &str, spacing: &str) -> f64 {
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
    if !spacing.is_empty() {
        span.set_style(spacing, "10px").unwrap();
    }
    span.append_text_node(text).unwrap();
    document.body().append_child(&span).unwrap();
    let width = f64::from(span.bounding_rect().unwrap().unwrap().width);
    span.remove().unwrap();
    width
}

#[test]
fn spacing_goes_where_chromium_puts_it() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let document = Document::new(3000, 400).unwrap();
    document
        .register_font_face(
            std::sync::Arc::<[u8]>::from(
                include_bytes!("../../div-text/fonts/DejaVuSans.ttf").as_slice(),
            ),
            div::FontFaceDescriptor::new("S"),
        )
        .unwrap();
    let probes = oracle["probes"].as_object().unwrap();
    let mut failures = Vec::new();
    for (name, probe) in probes {
        let base = name.rsplit_once('/').unwrap().0;
        if cfg!(not(target_os = "linux")) && LINUX_FONTS_ONLY.contains(&base) {
            continue;
        }
        let text = probe[0].as_str().unwrap();
        let direction = name.rsplit('/').next().unwrap();
        let plain = width(&document, text, direction, "");
        let added = ["letter-spacing", "word-spacing"]
            .map(|spacing| width(&document, text, direction, spacing) - plain);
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
