//! The shorthands-v1 oracle: a shorthand in a `style` attribute sets the
//! longhands pinned Chromium 147 sets, and an invalid one is dropped whole.
//!
//! `tools/qualification/capture_shorthands_oracle.py` recorded, for each case
//! of `tests/fidelity/fixtures/shorthands-v1/cases.json`, whether Chromium
//! accepts the declaration and what every longhand computes to. This test
//! builds the same element and compares every longhand; one Div has no
//! property for counts as its initial value. The cases Div reads otherwise are
//! listed in `div-gaps.json` with the reason, and the test fails when that
//! list is out of date in either direction.
//!
//! `crates/div-macros/tests/shorthands_oracle.rs` checks that `style!` and
//! `stylesheet!` read each case as the attribute does.

use std::collections::{BTreeMap, BTreeSet};

use div::typed_style::{
    parse_style_attribute, BackgroundAttachment, BackgroundClip, BorderStyle, Color, ColumnWrap,
    ContentAlignment, ContentDistribution, ContentPosition, FontFamily, FontKerning,
    FontLanguageOverride, FontOpticalSizing, FontSizeAdjust, FontStyleEnum, FontVariantAlternates,
    FontVariantCaps, FontVariantEastAsian, FontVariantEmoji, FontVariantLigatures,
    FontVariantNumeric, FontVariantPosition, GridLine, ItemAlignment, ItemPosition, Length,
    LineHeight, ListStylePosition, OverflowAlignment, StyleColor, TextDecorationStyle,
    TextDecorationThickness,
};
use div::{ComputedStyle, Document, Element};

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/shorthands-v1/chromium-linux.json");
const CASES: &str = include_str!("../../../tests/fidelity/fixtures/shorthands-v1/cases.json");
const GAPS: &str = include_str!("../../../tests/fidelity/fixtures/shorthands-v1/div-gaps.json");

/// Chromium longhands Div has no property for, and their initial values: all
/// that Div can stand for, so any other value is a gap.
const MISSING: [(&str, &str); 1] = [("list-style-image", "none")];

/// The lists of a background's layers. Chromium writes one item for each
/// image; Div keeps a list as it was declared, and an empty one for the
/// initial value.
const LAYERS: [&str; 8] = [
    "background-attachment",
    "background-clip",
    "background-image",
    "background-origin",
    "background-position-x",
    "background-position-y",
    "background-repeat",
    "background-size",
];

/// How Div's list of `name` differs from Chromium's text, which is read with
/// Div's own parser.
fn layer_difference(style: &ComputedStyle, name: &str, chromium: &str) -> Option<String> {
    fn compare<T: PartialEq + std::fmt::Debug>(
        name: &str,
        chromium: &[T],
        div: &[T],
        initial: T,
    ) -> Option<String> {
        let div: Vec<&T> = (0..chromium.len())
            .map(|index| div.get(index % div.len().max(1)).unwrap_or(&initial))
            .collect();
        (div != chromium.iter().collect::<Vec<_>>())
            .then(|| format!("{name}: Chromium {chromium:?}, Div {div:?}"))
    }
    use div::typed_style::{
        url_of_image, BackgroundPosition, BackgroundRepeat, BackgroundSize, CssImage,
        RendererStyleValue as V, StyleValue,
    };
    // An image keeps the address it was named by.
    if let Some(url) = chromium.strip_prefix("url(\"") {
        let url = url.strip_suffix("\")").unwrap();
        let found = match style.background_images()[..] {
            [Some(CssImage::Raster(image))] => url_of_image(image),
            _ => None,
        };
        return (found.as_deref() != Some(url))
            .then(|| format!("{name}: Chromium {url}, Div {found:?}"));
    }
    let text = format!("{name}: {chromium}");
    let parsed = parse_style_attribute(&text);
    let list = parsed.declarations.iter().find_map(|declaration| {
        let StyleValue::Renderer(value) = &declaration.value else {
            return None;
        };
        let repeat = (BackgroundRepeat::Repeat, BackgroundRepeat::Repeat);
        Some(match value {
            V::BackgroundImages(list) => compare(name, list, style.background_images(), None),
            V::BackgroundPositionX(list) => compare(
                name,
                list,
                style.background_position_x(),
                BackgroundPosition::Percent(0.0),
            ),
            V::BackgroundPositionY(list) => compare(
                name,
                list,
                style.background_position_y(),
                BackgroundPosition::Percent(0.0),
            ),
            V::BackgroundSizes(list) => {
                compare(name, list, style.background_sizes(), BackgroundSize::Auto)
            }
            V::BackgroundRepeats(list) => compare(name, list, style.background_repeats(), repeat),
            V::BackgroundOrigins(list) => compare(
                name,
                list,
                style.background_origins(),
                BackgroundClip::PaddingBox,
            ),
            V::BackgroundClips(list) => compare(
                name,
                list,
                style.background_clips(),
                BackgroundClip::BorderBox,
            ),
            V::BackgroundAttachments(list) => compare(
                name,
                list,
                style.background_attachments(),
                BackgroundAttachment::Scroll,
            ),
            _ => return None,
        })
    });
    list.unwrap_or_else(|| Some(format!("{name}: Div does not read {chromium}")))
}

/// The parts of `border-image`, which Div keeps in one property without a
/// literal: every case here leaves them at their initial values.
const BORDER_IMAGE: [(&str, &str); 5] = [
    ("border-image-outset", "0"),
    ("border-image-repeat", "stretch"),
    ("border-image-slice", "100%"),
    ("border-image-source", "none"),
    ("border-image-width", "1"),
];

/// Longhands `font` only resets. The test tells their initial value, `normal`,
/// from any other.
const RESET_ONLY: [&str; 9] = [
    "font-feature-settings",
    "font-language-override",
    "font-variant-alternates",
    "font-variant-east-asian",
    "font-variant-emoji",
    "font-variant-ligatures",
    "font-variant-numeric",
    "font-variant-position",
    "font-variation-settings",
];

fn json(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

fn strings(value: &serde_json::Value) -> Vec<String> {
    serde_json::from_value(value.clone()).unwrap()
}

/// `div-gaps.json`'s cases of one kind, as (shorthand, value).
fn gaps(kind: &str) -> BTreeSet<(String, String)> {
    json(GAPS)[kind]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|gap| gap["cases"].as_object().unwrap().clone())
        .flat_map(|(shorthand, values)| {
            strings(&values)
                .into_iter()
                .map(move |value| (shorthand.clone(), value))
        })
        .collect()
}

struct Page {
    element: Element,
    _document: Document,
}

impl Page {
    fn new() -> Self {
        let document = Document::new(640, 360).unwrap();
        let parent = Element::create(&document, "div").unwrap();
        let context = json(CASES)["context"].as_str().unwrap().to_owned();
        parent
            .set_attribute("style", &format!("{context}; display: none"))
            .unwrap();
        document.body().append_child(&parent).unwrap();
        let element = Element::create(&document, "div").unwrap();
        parent.append_child(&element).unwrap();
        Self {
            element,
            _document: document,
        }
    }

    fn compute(&self, style: &str) -> ComputedStyle {
        self.element.set_attribute("style", style).unwrap();
        self.element.computed_style().unwrap()
    }
}

/// `expected` holds what Chromium computes for each longhand it lists; the
/// result is each difference.
fn differences<'a>(
    style: &ComputedStyle,
    expected: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Vec<String> {
    expected
        .into_iter()
        .filter_map(|(name, chromium)| {
            if LAYERS.contains(&name) {
                return layer_difference(style, name, chromium);
            }
            let div = value(style, name);
            (div != normal(name, chromium))
                .then(|| format!("{name}: Chromium {chromium}, Div {div}"))
        })
        .collect()
}

#[test]
fn list_style_preserves_custom_name_case_in_computed_style() {
    // CSS Counter Styles 3 §4 and CSS Values 4 §4.2: custom counter
    // style names are case-sensitive, while the position is a keyword.
    let style = Page::new().compute("list-style: INSIDE ChapterMarker");
    assert_eq!(style.list_style_position, ListStylePosition::Inside);
    assert_eq!(style.list_style_type.to_css(), "ChapterMarker");
}

#[test]
fn style_attribute_shorthands_compute_as_in_chromium() {
    let oracle = json(ORACLE);
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    let page = Page::new();
    let rejected = gaps("rejected");
    let computed = gaps("computed");
    let mut found_rejected = BTreeSet::new();
    let mut found_computed = BTreeSet::new();
    let mut report = Vec::new();
    let mut compared = 0;
    for (shorthand, entry) in oracle["shorthands"].as_object().unwrap() {
        let longhands = strings(&entry["longhands"]);
        let base = json(CASES)["shorthands"][shorthand]["base"]
            .as_str()
            .unwrap()
            .to_owned();
        let expected = strings(&entry["base"]);
        let pairs = |values: &'_ [String]| -> Vec<(String, String)> {
            longhands.iter().cloned().zip(values.to_vec()).collect()
        };
        let compare = |style: &ComputedStyle, values: &[String]| {
            let pairs = pairs(values);
            differences(style, pairs.iter().map(|(name, value)| (&**name, &**value)))
        };
        let wrong = compare(&page.compute(&base), &expected);
        assert!(wrong.is_empty(), "{shorthand} base: {wrong:?}");
        for row in entry["rows"].as_array().unwrap() {
            let text = row[0].as_str().unwrap();
            let accepted = row[1].as_bool().unwrap();
            let case = (shorthand.clone(), text.to_owned());
            let parsed = parse_style_attribute(&format!("{shorthand}: {text}"));
            compared += 1;
            // A dropped declaration sets nothing: never a part of it.
            assert_eq!(
                parsed.declarations.is_empty(),
                !parsed.dropped.is_empty() || text.is_empty(),
                "{case:?}"
            );
            if parsed.declarations.is_empty() == accepted {
                if !rejected.contains(&case) {
                    report.push(format!(
                        "{case:?}: Chromium accepts: {accepted}; dropped: {:?}",
                        parsed.dropped
                    ));
                }
                found_rejected.insert(case);
                continue;
            }
            let style = page.compute(&format!("{base}; {shorthand}: {text}"));
            let wrong = compare(&style, &strings(&row[2]));
            if !wrong.is_empty() {
                if !computed.contains(&case) {
                    report.push(format!("{case:?}: {wrong:?}"));
                }
                found_computed.insert(case);
            }
        }
    }
    assert!(
        report.is_empty(),
        "{} of {compared} cases differ:\n{}",
        report.len(),
        report.join("\n")
    );
    assert_eq!(
        found_rejected, rejected,
        "a gap that closed leaves div-gaps.json"
    );
    let computed: BTreeSet<_> = computed
        .into_iter()
        .filter(|gap| gap.0 != "block")
        .collect();
    assert_eq!(
        found_computed, computed,
        "a gap that closed leaves div-gaps.json"
    );
    assert_eq!(compared, 1302);
}

#[test]
fn the_order_in_a_block_decides_as_in_chromium() {
    let oracle = json(ORACLE);
    let defaults: BTreeMap<String, String> =
        serde_json::from_value(oracle["defaults"].clone()).unwrap();
    let page = Page::new();
    let known = gaps("computed");
    let mut found = BTreeSet::new();
    let mut report = Vec::new();
    for row in oracle["blocks"].as_array().unwrap() {
        let block = row[0].as_str().unwrap();
        let mut expected = defaults.clone();
        let changed: BTreeMap<String, String> = serde_json::from_value(row[1].clone()).unwrap();
        expected.extend(changed);
        // Both start from their own default font.
        if expected["font-family"] == defaults["font-family"] {
            expected.remove("font-family");
        }
        let style = page.compute(block);
        let wrong = differences(
            &style,
            expected.iter().map(|(name, value)| (&**name, &**value)),
        );
        let case = ("block".to_owned(), block.to_owned());
        if !wrong.is_empty() {
            if !known.contains(&case) {
                report.push(format!("`{block}`: {wrong:?}"));
            }
            found.insert(case);
        }
    }
    assert!(report.is_empty(), "{}", report.join("\n"));
    let known: BTreeSet<_> = known.into_iter().filter(|gap| gap.0 == "block").collect();
    assert_eq!(found, known, "a gap that closed leaves div-gaps.json");
}

/// Chromium's text, written as `value` writes Div's.
fn normal(name: &str, chromium: &str) -> String {
    match name {
        // `oklch()` keeps its own notation in Chromium.
        name if name.ends_with("color") && !chromium.starts_with("rgb") => {
            let parsed = div::typed_style::parse_css_color(chromium)
                .unwrap_or_else(|| panic!("`{chromium}` is not a colour"));
            color(parsed)
        }
        // The percentage of 1em that Div has already resolved.
        "text-decoration-thickness" if chromium.ends_with('%') => {
            let percent: f32 = chromium.trim_end_matches('%').parse().unwrap();
            format!("{}px", percent / 100.0 * 20.0)
        }
        name if RESET_ONLY.contains(&name) => keyword(chromium == "normal"),
        _ => chromium.to_owned(),
    }
}

/// Div's computed value of a longhand, as Chromium serializes it.
fn value(style: &ComputedStyle, name: &str) -> String {
    if let Some((_, initial)) = BORDER_IMAGE.iter().find(|(part, _)| *part == name) {
        return match &style.border_image {
            None => (*initial).to_owned(),
            Some(image) => format!("{image:?}"),
        };
    }
    if let Some((_, initial)) = MISSING.iter().find(|(missing, _)| *missing == name) {
        return (*initial).to_owned();
    }
    let current = |value: StyleColor| match value {
        StyleColor::CurrentColor => color(style.color),
        StyleColor::Resolved(value) => color(value),
    };
    let size = |value: Option<Length>, none: &str| value.map_or(none.to_owned(), length);
    match name {
        "margin-top" => length(style.margin_top),
        "margin-right" => length(style.margin_right),
        "margin-bottom" => length(style.margin_bottom),
        "margin-left" => length(style.margin_left),
        "padding-top" => length(style.padding_top),
        "padding-right" => length(style.padding_right),
        "padding-bottom" => length(style.padding_bottom),
        "padding-left" => length(style.padding_left),
        "top" => length(style.top),
        "right" => length(style.right),
        "bottom" => length(style.bottom),
        "left" => length(style.left),
        "row-gap" => size(style.row_gap, "normal"),
        "column-gap" => size(style.column_gap, "normal"),
        "overflow-x" => debug(style.overflow_x),
        "overflow-y" => debug(style.overflow_y),
        "flex-grow" => style.flex_grow.to_string(),
        "flex-shrink" => style.flex_shrink.to_string(),
        "flex-basis" => length(style.flex_basis),
        "flex-direction" => debug(style.flex_direction),
        "flex-wrap" => debug(style.flex_wrap),
        "align-content" => content_alignment(style.align_content),
        "justify-content" => content_alignment(style.justify_content),
        "align-items" => item_alignment(style.align_items),
        "align-self" => item_alignment(style.align_self),
        "justify-items" => item_alignment(style.justify_items),
        "justify-self" => item_alignment(style.justify_self),
        "border-top-width" => line_width(style.effective_border_top()),
        "border-right-width" => line_width(style.effective_border_right()),
        "border-bottom-width" => line_width(style.effective_border_bottom()),
        "border-left-width" => line_width(style.effective_border_left()),
        "border-top-style" => debug(style.border_top_style),
        "border-right-style" => debug(style.border_right_style),
        "border-bottom-style" => debug(style.border_bottom_style),
        "border-left-style" => debug(style.border_left_style),
        "border-top-color" => current(style.border_top_color),
        "border-right-color" => current(style.border_right_color),
        "border-bottom-color" => current(style.border_bottom_color),
        "border-left-color" => current(style.border_left_color),
        "border-top-left-radius" => radius(style, 0),
        "border-top-right-radius" => radius(style, 1),
        "border-bottom-right-radius" => radius(style, 2),
        "border-bottom-left-radius" => radius(style, 3),
        "outline-width" => line_width(style.outline_width),
        // The automatic outline uses the renderer's solid border style but
        // remains `auto` in the computed CSS value.
        "outline-style" if *style.outline_auto() => "auto".to_owned(),
        "outline-style" => debug::<BorderStyle>(style.outline_style),
        "outline-color" => current(style.outline_color),
        "column-rule-width" => line_width(style.column_rule_width),
        "column-rule-style" => debug(style.column_rule_style),
        "column-rule-color" => current(style.column_rule_color),
        "background-attachment" => debug::<BackgroundAttachment>(style.background_attachment),
        "background-clip" => debug::<BackgroundClip>(style.background_clip),
        "background-color" => color(style.background_color),
        "font-style" => match style.font_style {
            FontStyleEnum::Normal => "normal".into(),
            FontStyleEnum::Italic => "italic".into(),
            FontStyleEnum::Oblique(angle) => format!("oblique {angle}deg"),
        },
        "font-weight" => style.font_weight.0.to_string(),
        "font-stretch" => format!("{}%", style.font_stretch.0),
        "font-size" => format!("{}px", style.font_size),
        "line-height" => match style.line_height {
            LineHeight::Normal => "normal".into(),
            LineHeight::Length(length) => format!("{length}px"),
            LineHeight::Number(number) => {
                format!("{}px", LineHeight::number_to_px(number, style.font_size))
            }
            LineHeight::Percentage(percent) => format!("{}px", percent / 100.0 * style.font_size),
        },
        "font-family" => families(style),
        "font-variant-caps" => debug::<FontVariantCaps>(style.font_variant_caps),
        "font-variant-ligatures" => {
            keyword(style.font_variant_ligatures == FontVariantLigatures::default())
        }
        "font-variant-numeric" => {
            keyword(style.font_variant_numeric == FontVariantNumeric::default())
        }
        "font-variant-east-asian" => {
            keyword(style.font_variant_east_asian == FontVariantEastAsian::default())
        }
        "font-variant-alternates" => {
            keyword(style.font_variant_alternates == FontVariantAlternates::Normal)
        }
        "font-variant-position" => {
            keyword(style.font_variant_position == FontVariantPosition::Normal)
        }
        "font-variant-emoji" => keyword(style.font_variant_emoji == FontVariantEmoji::Normal),
        "font-optical-sizing" => debug::<FontOpticalSizing>(style.font_optical_sizing),
        "font-kerning" => debug::<FontKerning>(style.font_kerning),
        "font-size-adjust" => match style.font_size_adjust {
            FontSizeAdjust::None => "none".into(),
            FontSizeAdjust::ExHeight(ratio) => ratio.to_string(),
            other => format!("{other:?}"),
        },
        "font-feature-settings" => keyword(style.font_feature_settings.is_empty()),
        "font-variation-settings" => keyword(style.font_variation_settings.is_empty()),
        "font-language-override" => {
            keyword(style.font_language_override == FontLanguageOverride::default())
        }
        "list-style-position" => debug::<ListStylePosition>(style.list_style_position),
        "list-style-type" => style.list_style_type.to_css(),
        "grid-row-start" => grid_line(&style.grid_row.start),
        "grid-row-end" => grid_line(&style.grid_row.end),
        "grid-column-start" => grid_line(&style.grid_column.start),
        "grid-column-end" => grid_line(&style.grid_column.end),
        "column-width" => size(style.column_width, "auto"),
        "column-height" => size(style.column_height, "auto"),
        "column-count" => style
            .column_count
            .map_or("auto".into(), |count| count.to_string()),
        "column-wrap" => debug::<ColumnWrap>(style.column_wrap),
        "text-decoration-line" => {
            let bits = style.text_decoration_line.0;
            let names: Vec<_> = [
                (1, "underline"),
                (2, "overline"),
                (4, "line-through"),
                (8, "blink"),
                (16, "spelling-error"),
                (32, "grammar-error"),
            ]
            .iter()
            .filter(|(bit, _)| bits & bit != 0)
            .map(|(_, name)| *name)
            .collect();
            if names.is_empty() {
                "none".into()
            } else {
                names.join(" ")
            }
        }
        "text-decoration-style" => debug::<TextDecorationStyle>(style.text_decoration_style),
        "text-decoration-color" => current(style.text_decoration_color),
        "text-decoration-thickness" => match style.text_decoration_thickness {
            TextDecorationThickness::Auto => "auto".into(),
            TextDecorationThickness::FromFont => "from-font".into(),
            TextDecorationThickness::Length(length) => format!("{length}px"),
        },
        other => panic!("no comparison for `{other}`"),
    }
}

/// An enum variant's name in CSS spelling: `ColumnReverse` is
/// `column-reverse`.
fn debug<T: std::fmt::Debug>(value: T) -> String {
    let mut out = String::new();
    for character in format!("{value:?}").chars() {
        if character.is_ascii_uppercase() && !out.is_empty() {
            out.push('-');
        }
        out.push(character.to_ascii_lowercase());
    }
    out
}

/// A longhand of `RESET_ONLY`.
fn keyword(initial: bool) -> String {
    if initial { "normal" } else { "not normal" }.into()
}

fn length(value: Length) -> String {
    if value.is_fixed() {
        format!("{}px", value.value())
    } else if value.is_percent() {
        format!("{}%", value.value())
    } else {
        debug(value.length_type())
    }
}

fn radius(style: &ComputedStyle, corner: usize) -> String {
    let radii = [
        style.border_top_left_radius,
        style.border_top_right_radius,
        style.border_bottom_right_radius,
        style.border_bottom_left_radius,
    ][corner];
    let percent = style.border_radius_percent[corner];
    let axis = |value: f32, percent| format!("{value}{}", if percent { "%" } else { "px" });
    let (x, y) = (axis(radii.0, percent.0), axis(radii.1, percent.1));
    if x == y {
        x
    } else {
        format!("{x} {y}")
    }
}

fn color(value: Color) -> String {
    let [r, g, b, a] =
        [value.r, value.g, value.b, value.a].map(|channel| (channel * 255.0).round() as u8);
    match a {
        255 => format!("rgb({r}, {g}, {b})"),
        0 => format!("rgba({r}, {g}, {b}, 0)"),
        // Two decimals when they give the same 8 bits, else three.
        _ => {
            let alpha = f32::from(a) / 255.0;
            let short = (alpha * 100.0).round() / 100.0;
            let alpha = if (short * 255.0).round() as u8 == a {
                short
            } else {
                (alpha * 1000.0).round() / 1000.0
            };
            format!("rgba({r}, {g}, {b}, {alpha})")
        }
    }
}

/// A line width: Chromium writes six digits of any number, and an exponent
/// from a million up.
fn line_width(value: i32) -> String {
    if value < 1_000_000 {
        return format!("{value}px");
    }
    let text = format!("{value:.5e}");
    let (digits, exponent) = text.split_once('e').unwrap();
    format!("{digits}e+{exponent:0>2}px")
}

fn content_alignment(value: ContentAlignment) -> String {
    let word = if value.distribution == ContentDistribution::Default {
        debug::<ContentPosition>(value.position)
    } else {
        debug(value.distribution)
    };
    overflow_position(value.overflow, word)
}

fn item_alignment(value: ItemAlignment) -> String {
    let word = match value.position {
        ItemPosition::LastBaseline => "last baseline".into(),
        position => debug(position),
    };
    overflow_position(value.overflow, word)
}

fn overflow_position(overflow: OverflowAlignment, word: String) -> String {
    match overflow {
        OverflowAlignment::Default => word,
        overflow => format!("{} {word}", debug(overflow)),
    }
}

fn families(style: &ComputedStyle) -> String {
    let names: Vec<_> = style
        .font_family
        .families
        .iter()
        .map(|family| match family {
            FontFamily::Generic(generic) => debug(generic),
            FontFamily::Named(name) if name.contains([' ', ',']) => format!("{name:?}"),
            FontFamily::Named(name) => name.clone(),
        })
        .collect();
    names.join(", ")
}

fn grid_line(line: &GridLine) -> String {
    let words = |span: Option<&str>, number: Option<String>, name: &Option<String>| {
        span.map(str::to_owned)
            .into_iter()
            .chain(number)
            .chain(name.clone())
            .collect::<Vec<_>>()
            .join(" ")
    };
    match line {
        GridLine::Auto => "auto".into(),
        GridLine::Line { index, name } => {
            words(None, (*index != 0).then(|| index.to_string()), name)
        }
        GridLine::Span { count, name } => words(
            Some("span"),
            (name.is_none() || *count != 1).then(|| count.to_string()),
            name,
        ),
    }
}
