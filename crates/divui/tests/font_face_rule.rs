//! `@font-face` rules in `stylesheet!` against pinned Chromium 147.
//!
//! Chromium loaded the same sheets from
//! `tests/fidelity/fixtures/font-face-rule-v1/sheets`
//! (`tools/qualification/capture_font_face_rule_oracle.py`). Each font there
//! has its own letter widths, so a letter's width tells which face drew it:
//! one of the family `T` in the sheet, or `F`, the fallback every page has.
//! Sheets that Chromium accepts only in part don't compile here; the parser
//! tests in `div-style` cover them.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::prelude::*;
use serde_json::Value;
use std::sync::LazyLock;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/font-face-rule-v1/chromium-linux.json");

/// Sheets whose text differs from Chromium's, with what differs.
const GAPS: &[(&str, &str)] = &[(
    "size_adjust_zero",
    "a line of text without a size is one pixel high",
)];

stylesheet!(fallback {
    @font-face {
        font-family: F;
        src: url("../div-text/fonts/DejaVuSansMono.ttf");
    }
});

stylesheet!(
    basic,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/basic.css"
);
stylesheet!(
    broken_duplicate,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/broken_duplicate.css"
);
stylesheet!(
    broken_first,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/broken_first.css"
);
stylesheet!(
    broken_only,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/broken_only.css"
);
stylesheet!(
    descriptor_values,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/descriptor_values.css"
);
stylesheet!(
    descriptor_values_2,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/descriptor_values_2.css"
);
stylesheet!(
    descriptor_values_3,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/descriptor_values_3.css"
);
stylesheet!(
    display,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/display.css"
);
stylesheet!(
    duplicate,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/duplicate.css"
);
stylesheet!(
    duplicate_reversed,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/duplicate_reversed.css"
);
stylesheet!(
    family_case,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/family_case.css"
);
stylesheet!(
    family_two_words,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/family_two_words.css"
);
stylesheet!(
    features,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/features.css"
);
stylesheet!(
    format_collection,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/format_collection.css"
);
stylesheet!(
    format_keyword,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/format_keyword.css"
);
stylesheet!(
    format_opentype,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/format_opentype.css"
);
stylesheet!(
    format_opentype_variations,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/format_opentype_variations.css"
);
stylesheet!(
    format_truetype_upper,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/format_truetype_upper.css"
);
stylesheet!(
    format_truetype_upper_string,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/format_truetype_upper_string.css"
);
stylesheet!(
    format_truetype_variations,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/format_truetype_variations.css"
);
stylesheet!(
    format_two,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/format_two.css"
);
stylesheet!(
    format_variations,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/format_variations.css"
);
stylesheet!(
    format_woff,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/format_woff.css"
);
stylesheet!(
    format_woff2,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/format_woff2.css"
);
stylesheet!(
    format_woff2_variations_word,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/format_woff2_variations_word.css"
);
stylesheet!(
    format_woff_variations,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/format_woff_variations.css"
);
stylesheet!(
    invalid_13,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/invalid_13.css"
);
stylesheet!(
    layer_then_plain,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/layer_then_plain.css"
);
stylesheet!(
    layers,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/layers.css"
);
stylesheet!(
    local_missing,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/local_missing.css"
);
stylesheet!(
    local_only_missing,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/local_only_missing.css"
);
stylesheet!(
    media_not,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/media_not.css"
);
stylesheet!(
    media_yes,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/media_yes.css"
);
stylesheet!(
    oblique,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/oblique.css"
);
stylesheet!(
    overrides,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/overrides.css"
);
stylesheet!(
    overrides_normal,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/overrides_normal.css"
);
stylesheet!(
    plain_then_layer,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/plain_then_layer.css"
);
stylesheet!(
    query_and_fragment,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/query_and_fragment.css"
);
stylesheet!(
    size_adjust,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/size_adjust.css"
);
stylesheet!(
    size_adjust_zero,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/size_adjust_zero.css"
);
stylesheet!(
    skipped_formats,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/skipped_formats.css"
);
stylesheet!(
    src_later_wins,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/src_later_wins.css"
);
stylesheet!(
    src_part_invalid,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/src_part_invalid.css"
);
stylesheet!(
    stretch,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/stretch.css"
);
stylesheet!(
    styles,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/styles.css"
);
stylesheet!(
    tech_before_format,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/tech_before_format.css"
);
stylesheet!(
    tech_color_cbdt,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/tech_color_cbdt.css"
);
stylesheet!(
    tech_color_colrv0,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/tech_color_colrv0.css"
);
stylesheet!(
    tech_color_colrv1,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/tech_color_colrv1.css"
);
stylesheet!(
    tech_color_sbix,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/tech_color_sbix.css"
);
stylesheet!(
    tech_features_aat,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/tech_features_aat.css"
);
stylesheet!(
    tech_features_opentype,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/tech_features_opentype.css"
);
stylesheet!(
    tech_graphite,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/tech_graphite.css"
);
stylesheet!(
    tech_incremental,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/tech_incremental.css"
);
stylesheet!(
    tech_only,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/tech_only.css"
);
stylesheet!(
    tech_palettes,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/tech_palettes.css"
);
stylesheet!(
    tech_unknown,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/tech_unknown.css"
);
stylesheet!(
    tech_variations,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/tech_variations.css"
);
stylesheet!(
    tech_variations_and_color_svg,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/tech_variations_and_color_svg.css"
);
stylesheet!(
    tech_variations_and_palettes,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/tech_variations_and_palettes.css"
);
stylesheet!(
    unicode_range,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/unicode_range.css"
);
stylesheet!(
    unicode_range_first,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/unicode_range_first.css"
);
stylesheet!(
    unicode_range_overlap,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/unicode_range_overlap.css"
);
stylesheet!(
    unicode_range_wildcard,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/unicode_range_wildcard.css"
);
stylesheet!(
    unknown_format,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/unknown_format.css"
);
stylesheet!(
    unquoted_url,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/unquoted_url.css"
);
stylesheet!(
    variations,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/variations.css"
);
stylesheet!(
    weight_auto_variable,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/weight_auto_variable.css"
);
stylesheet!(
    weight_fixed_variable,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/weight_fixed_variable.css"
);
stylesheet!(
    weight_keyword,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/weight_keyword.css"
);
stylesheet!(
    weight_narrow_variable,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/weight_narrow_variable.css"
);
stylesheet!(
    weight_normal_variable,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/weight_normal_variable.css"
);
stylesheet!(
    weight_one_variable,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/weight_one_variable.css"
);
stylesheet!(
    weight_range,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/weight_range.css"
);
stylesheet!(
    weight_range_reversed,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/weight_range_reversed.css"
);

stylesheet!(
    weight_omitted_static,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/weight_omitted_static.css"
);
stylesheet!(
    weight_auto_static,
    "../../tests/fidelity/fixtures/font-face-rule-v1/sheets/weight_auto_static.css"
);
stylesheet!(
    reference_fonts,
    "../../tests/fidelity/fixtures/font-face-rule-v1/reference-fonts.css"
);

type Sheet = LazyLock<div::typed_style::stylesheet::StyleSheet>;

static SHEETS: &[(&str, &Sheet)] = &[
    ("weight_omitted_static", &weight_omitted_static::SHEET),
    ("weight_auto_static", &weight_auto_static::SHEET),
    ("basic", &basic::SHEET),
    ("broken_duplicate", &broken_duplicate::SHEET),
    ("broken_first", &broken_first::SHEET),
    ("broken_only", &broken_only::SHEET),
    ("descriptor_values", &descriptor_values::SHEET),
    ("descriptor_values_2", &descriptor_values_2::SHEET),
    ("descriptor_values_3", &descriptor_values_3::SHEET),
    ("display", &display::SHEET),
    ("duplicate", &duplicate::SHEET),
    ("duplicate_reversed", &duplicate_reversed::SHEET),
    ("family_case", &family_case::SHEET),
    ("family_two_words", &family_two_words::SHEET),
    ("features", &features::SHEET),
    ("format_collection", &format_collection::SHEET),
    ("format_keyword", &format_keyword::SHEET),
    ("format_opentype", &format_opentype::SHEET),
    (
        "format_opentype_variations",
        &format_opentype_variations::SHEET,
    ),
    ("format_truetype_upper", &format_truetype_upper::SHEET),
    (
        "format_truetype_upper_string",
        &format_truetype_upper_string::SHEET,
    ),
    (
        "format_truetype_variations",
        &format_truetype_variations::SHEET,
    ),
    ("format_two", &format_two::SHEET),
    ("format_variations", &format_variations::SHEET),
    ("format_woff", &format_woff::SHEET),
    ("format_woff2", &format_woff2::SHEET),
    (
        "format_woff2_variations_word",
        &format_woff2_variations_word::SHEET,
    ),
    ("format_woff_variations", &format_woff_variations::SHEET),
    ("invalid_13", &invalid_13::SHEET),
    ("layer_then_plain", &layer_then_plain::SHEET),
    ("layers", &layers::SHEET),
    ("local_missing", &local_missing::SHEET),
    ("local_only_missing", &local_only_missing::SHEET),
    ("media_not", &media_not::SHEET),
    ("media_yes", &media_yes::SHEET),
    ("oblique", &oblique::SHEET),
    ("overrides", &overrides::SHEET),
    ("overrides_normal", &overrides_normal::SHEET),
    ("plain_then_layer", &plain_then_layer::SHEET),
    ("query_and_fragment", &query_and_fragment::SHEET),
    ("size_adjust", &size_adjust::SHEET),
    ("size_adjust_zero", &size_adjust_zero::SHEET),
    ("skipped_formats", &skipped_formats::SHEET),
    ("src_later_wins", &src_later_wins::SHEET),
    ("src_part_invalid", &src_part_invalid::SHEET),
    ("stretch", &stretch::SHEET),
    ("styles", &styles::SHEET),
    ("tech_before_format", &tech_before_format::SHEET),
    ("tech_color_cbdt", &tech_color_cbdt::SHEET),
    ("tech_color_colrv0", &tech_color_colrv0::SHEET),
    ("tech_color_colrv1", &tech_color_colrv1::SHEET),
    ("tech_color_sbix", &tech_color_sbix::SHEET),
    ("tech_features_aat", &tech_features_aat::SHEET),
    ("tech_features_opentype", &tech_features_opentype::SHEET),
    ("tech_graphite", &tech_graphite::SHEET),
    ("tech_incremental", &tech_incremental::SHEET),
    ("tech_only", &tech_only::SHEET),
    ("tech_palettes", &tech_palettes::SHEET),
    ("tech_unknown", &tech_unknown::SHEET),
    ("tech_variations", &tech_variations::SHEET),
    (
        "tech_variations_and_color_svg",
        &tech_variations_and_color_svg::SHEET,
    ),
    (
        "tech_variations_and_palettes",
        &tech_variations_and_palettes::SHEET,
    ),
    ("unicode_range", &unicode_range::SHEET),
    ("unicode_range_first", &unicode_range_first::SHEET),
    ("unicode_range_overlap", &unicode_range_overlap::SHEET),
    ("unicode_range_wildcard", &unicode_range_wildcard::SHEET),
    ("unknown_format", &unknown_format::SHEET),
    ("unquoted_url", &unquoted_url::SHEET),
    ("variations", &variations::SHEET),
    ("weight_auto_variable", &weight_auto_variable::SHEET),
    ("weight_fixed_variable", &weight_fixed_variable::SHEET),
    ("weight_keyword", &weight_keyword::SHEET),
    ("weight_narrow_variable", &weight_narrow_variable::SHEET),
    ("weight_normal_variable", &weight_normal_variable::SHEET),
    ("weight_one_variable", &weight_one_variable::SHEET),
    ("weight_range", &weight_range::SHEET),
    ("weight_range_reversed", &weight_range_reversed::SHEET),
];

fn probe(document: &Document, family: &str, probe: &Value) -> [f64; 2] {
    let span = Element::create(document, "span").unwrap();
    span.set_style("display", "inline-block").unwrap();
    span.set_style("white-space", "pre").unwrap();
    span.set_style("font-size", "100px").unwrap();
    span.set_style("font-family", &format!("{family}, F"))
        .unwrap();
    span.set_style("font-weight", &probe[0].to_string())
        .unwrap();
    span.set_style("font-style", probe[1].as_str().unwrap())
        .unwrap();
    span.append_text_node(probe[2].as_str().unwrap()).unwrap();
    document.body().append_child(&span).unwrap();
    let bounds = span.bounding_rect().unwrap().unwrap();
    [f64::from(bounds.width), f64::from(bounds.height)]
}

/// The letters' widths and heights in the sheet's font, next to Chromium's.
fn differences(name: &str, sheet: &Sheet, oracle: &Value) -> Vec<String> {
    let document = Document::new(2000, 2000).unwrap();
    document.on_error(|_| {});
    document.adopt_stylesheet(&fallback::SHEET).unwrap();
    document.adopt_stylesheet(sheet).unwrap();
    let family = oracle["families"][name].as_str().unwrap_or("T");
    let expected = oracle["sheets"][name]["probes"].as_array().unwrap();
    let mut differences = Vec::new();
    for (step, expected) in oracle["probes"].as_array().unwrap().iter().zip(expected) {
        let actual = probe(&document, family, step);
        let close = |side: usize| (actual[side] - expected[side].as_f64().unwrap()).abs() < 0.02;
        if !close(0) || !close(1) {
            differences.push(format!("{step}: Chromium {expected}, Div {actual:?}"));
        }
    }
    differences
}

#[test]
fn font_faces_draw_the_text_that_chromium_draws_with_them() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let mut failures = Vec::new();
    for (name, sheet) in SHEETS {
        let differences = differences(name, sheet, &oracle);
        let gap = GAPS.iter().find(|(gap, _)| gap == name);
        match (differences.is_empty(), gap) {
            (true, None) | (false, Some(_)) => {}
            (true, Some((_, reason))) => {
                failures.push(format!("{name} matches now, so its gap can go: {reason}"));
            }
            (false, None) => failures.push(format!("{name}:\n  {}", differences.join("\n  "))),
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} sheets differ\n{}",
        failures.len(),
        SHEETS.len(),
        failures.join("\n")
    );
}

#[test]
fn removing_a_sheet_takes_its_fonts_along() {
    let document = Document::new(400, 200).unwrap();
    document.adopt_stylesheet(&fallback::SHEET).unwrap();
    let step = serde_json::json!([400, "normal", "a"]);
    let faces = || document.font_collection_stats().unwrap().registered_faces;
    let before = faces();
    let ahem = document.adopt_stylesheet(&basic::SHEET).unwrap();
    assert_eq!(faces(), before + 1);
    assert_eq!(probe(&document, "T", &step)[0], 100.0);
    // The later sheet's rule wins until it goes.
    let sans = document.adopt_stylesheet(&size_adjust::SHEET).unwrap();
    assert!(probe(&document, "T", &step)[0] < 31.0);
    document.remove_stylesheet(sans).unwrap();
    assert_eq!(probe(&document, "T", &step)[0], 100.0);
    document.remove_stylesheet(ahem).unwrap();
    assert_eq!(faces(), before);
    assert!(probe(&document, "T", &step)[0] < 61.0);
}

#[test]
fn a_font_that_does_not_load_is_reported_once() {
    let document = Document::new(400, 200).unwrap();
    let reported = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let log = reported.clone();
    document.on_error(move |error| log.borrow_mut().push(error.to_string()));
    document.adopt_stylesheet(&broken_only::SHEET).unwrap();
    document.adopt_stylesheet(&fallback::SHEET).unwrap();
    let reported = reported.borrow();
    assert_eq!(reported.len(), 1, "{reported:?}");
    assert!(reported[0].contains("\"T\""), "{reported:?}");
}

/// Geist, Geist Mono and Inter, the fonts of the component library's
/// reference sheet, draw the same from a sheet as registered by hand.
#[test]
fn a_sheet_draws_as_registered_fonts_do() {
    const FONTS: [(&str, &[u8]); 3] = [
        (
            "Geist",
            include_bytes!(
                "../../../tests/fidelity/components/assets/fonts/geist/Geist-Variable.woff2"
            ),
        ),
        (
            "Geist Mono",
            include_bytes!(
                "../../../tests/fidelity/components/assets/fonts/geist/GeistMono-Variable.woff2"
            ),
        ),
        (
            "Inter",
            include_bytes!(
                "../../../tests/fidelity/components/assets/fonts/inter/InterVariable.woff2"
            ),
        ),
    ];
    let page = |document: &Document| {
        for (family, _) in FONTS {
            for weight in ["100", "400", "550", "700", "900"] {
                let line = Element::create(document, "div").unwrap();
                line.set_style("font-family", &format!("\"{family}\""))
                    .unwrap();
                line.set_style("font-weight", weight).unwrap();
                line.set_style("font-size", "15px").unwrap();
                line.append_text_node("Hamburgefonstiv 0123 -> != fi")
                    .unwrap();
                document.body().append_child(&line).unwrap();
            }
        }
        document.render_to_bitmap().unwrap().pixels().to_vec()
    };
    let adopted = Document::new(400, 400).unwrap();
    let without = page(&adopted);
    let adopted = Document::new(400, 400).unwrap();
    adopted.adopt_stylesheet(&reference_fonts::SHEET).unwrap();
    let registered = Document::new(400, 400).unwrap();
    for (family, bytes) in FONTS {
        let mut descriptor = div::FontFaceDescriptor::new(family);
        descriptor.weight = div::FontAxisRange::new(100.0, 900.0);
        registered
            .register_font_face(std::sync::Arc::<[u8]>::from(bytes), descriptor)
            .unwrap();
    }
    let from_sheet = page(&adopted);
    assert!(from_sheet == page(&registered));
    assert!(from_sheet != without);
}
