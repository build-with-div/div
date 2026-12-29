//! Style presets (RFC 0004): the browser preset's user-agent sheet ranks
//! below every author style, and `NONE` leaves a document as it was.

use std::sync::LazyLock;

use div::prelude::*;
use div::{stylesheet, StylePreset, StyleSheet, UserAgentStyle};

stylesheet!(author {
    [hidden] { display: flex }
});

stylesheet!(theme, "tests/support/preset_theme.css");
stylesheet!(components {
    @layer components { p { color: rgb(0, 0, 4); padding-left: 4px } }
    @layer base { p { color: rgb(0, 0, 5); margin-top: 5px } }
});

static BASE: [&LazyLock<StyleSheet>; 1] = [&theme::SHEET];
const THEMED: StylePreset = StylePreset::BROWSER.with_base(&BASE);

fn document() -> Document {
    Document::with_font_collection(
        ViewportMetrics::from_logical_size(320.0, 240.0, 1.0).unwrap(),
        FontCollection::deterministic_test(),
    )
    .unwrap()
}

fn child(document: &Document, tag: &str) -> Element {
    let element = Element::create(document, tag).unwrap();
    document.body().append_child(&element).unwrap();
    element
}

fn display(element: &Element) -> Display {
    element.computed_style().unwrap().display
}

#[test]
fn none_is_the_default_and_adds_no_rules() {
    let document = document();
    assert_eq!(document.style_preset(), StylePreset::NONE);
    assert_eq!(StylePreset::default(), StylePreset::NONE);
    assert_eq!(StylePreset::BROWSER.user_agent, UserAgentStyle::Browser);
    let hidden = child(&document, "p");
    hidden.set_attribute("hidden", "").unwrap();
    assert_eq!(display(&hidden), Display::Block);
    // Setting the current preset again is a no-op.
    document.set_style_preset(StylePreset::NONE).unwrap();
    assert_eq!(display(&hidden), Display::Block);
}

#[test]
fn the_browser_preset_hides_what_the_rendering_section_hides() {
    let document = document();
    let hidden = child(&document, "p");
    hidden.set_attribute("hidden", "").unwrap();
    let until_found = child(&document, "p");
    until_found.set_attribute("hidden", "UNTIL-FOUND").unwrap();
    let hidden_input = child(&document, "input");
    hidden_input.set_attribute("type", "Hidden").unwrap();
    let embed = child(&document, "embed");
    embed.set_attribute("hidden", "").unwrap();
    let shown = child(&document, "p");

    document.set_style_preset(StylePreset::BROWSER).unwrap();
    assert_eq!(document.style_preset(), StylePreset::BROWSER);
    assert_eq!(display(&hidden), Display::None);
    assert_eq!(display(&hidden_input), Display::None);
    assert_eq!(display(&shown), Display::Block);
    // `hidden=until-found` keeps its box.
    assert_eq!(display(&until_found), Display::Block);
    // A hidden `embed` stays an empty inline box.
    assert_eq!(display(&embed), Display::Inline);

    // Back to `NONE`, the rules no longer apply.
    document.set_style_preset(StylePreset::NONE).unwrap();
    assert_eq!(display(&hidden), Display::Block);
    // A hidden input has no box without the preset either: HTML Standard,
    // 15.3.1 "Hidden elements", and `hidden` in `details-and-sources-v1`.
    assert_eq!(display(&hidden_input), Display::None);
}

#[test]
fn author_styles_outrank_the_preset() {
    let document = document();
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    let ruled = child(&document, "p");
    ruled.set_attribute("hidden", "").unwrap();
    let attributed = child(&document, "p");
    attributed.set_attribute("hidden", "").unwrap();
    attributed.set_attribute("style", "display: grid").unwrap();
    let own = child(&document, "p");
    own.set_attribute("hidden", "").unwrap();
    own.set_display(Display::InlineBlock).unwrap();
    assert_eq!(display(&ruled), Display::None);
    assert_eq!(display(&attributed), Display::Grid);
    assert_eq!(display(&own), Display::InlineBlock);

    // An author rule of any specificity beats a user-agent rule.
    document.adopt_stylesheet(&author::SHEET).unwrap();
    assert_eq!(display(&ruled), Display::Flex);

    // A user-agent `!important` declaration beats every author one.
    let input = child(&document, "input");
    input.set_attribute("type", "hidden").unwrap();
    input
        .set_attribute("style", "display: block !important")
        .unwrap();
    assert_eq!(display(&input), Display::None);
}

#[test]
fn hidden_does_not_reach_an_svg_element() {
    let document = document();
    let svg = child(&document, "svg");
    let unstyled = display(&svg);
    assert_ne!(unstyled, Display::None);
    svg.set_attribute("hidden", "").unwrap();
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    // Chromium 147 keeps `<svg hidden>` displayed: the standard's rule applies
    // to HTML elements only.
    assert_eq!(display(&svg), unstyled);
}

/// Named gap, owned by the engine. Chromium 147 keeps `<foreignObject hidden>`
/// at `block`, but its local name here is `div`, so the sheet cannot exclude
/// it. The engine's fix removes this pin.
#[test]
fn gap_hidden_foreign_object_computes_none() {
    let document = document();
    let svg = child(&document, "svg");
    let foreign = Element::create(&document, "foreignObject").unwrap();
    svg.append_child(&foreign).unwrap();
    assert_eq!(display(&foreign), Display::Block);
    foreign.set_attribute("hidden", "").unwrap();
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    assert_eq!(display(&foreign), Display::None);
}

/// `NONE` gives every element the computed style it had before presets
/// existed: a document that never sets a preset, one that sets `NONE`, and one
/// that returns to `NONE` from `BROWSER` compute the same full style for each
/// element the sheet's rules would reach, and for the body.
#[test]
fn none_keeps_the_computed_style_of_a_document_without_presets() {
    fn build(document: &Document) -> Vec<Element> {
        let mut elements = vec![document.body()];
        let hidden = child(document, "p");
        hidden.set_attribute("hidden", "").unwrap();
        elements.push(hidden);
        let until_found = child(document, "p");
        until_found.set_attribute("hidden", "until-found").unwrap();
        elements.push(until_found);
        let input = child(document, "input");
        input.set_attribute("type", "hidden").unwrap();
        elements.push(input);
        let embed = child(document, "embed");
        embed.set_attribute("hidden", "").unwrap();
        elements.push(embed);
        let svg = child(document, "svg");
        svg.set_attribute("hidden", "").unwrap();
        elements.push(svg);
        for tag in ["rp", "param", "p", "div"] {
            elements.push(child(document, tag));
        }
        elements
    }
    fn styles(elements: &[Element]) -> Vec<div::ComputedStyle> {
        elements
            .iter()
            .map(|element| element.computed_style().unwrap())
            .collect()
    }

    let untouched = document();
    let before = styles(&build(&untouched));

    let explicit = document();
    explicit.set_style_preset(StylePreset::NONE).unwrap();
    assert_eq!(styles(&build(&explicit)), before);

    let returned = document();
    let elements = build(&returned);
    returned.set_style_preset(StylePreset::BROWSER).unwrap();
    assert_ne!(styles(&elements), before);
    returned.set_style_preset(StylePreset::NONE).unwrap();
    assert_eq!(styles(&elements), before);
}

fn color(element: &Element) -> [u8; 3] {
    let color = element.computed_style().unwrap().color;
    [color.r, color.g, color.b].map(|channel| (channel * 255.0).round() as u8)
}

fn margin_top(element: &Element) -> f32 {
    element.computed_style().unwrap().margin_top.value()
}

/// RFC 0004: a preset's base sheets are author sheets before every adopted
/// one, so their `@layer` statement fixes the layer order, whenever the other
/// sheets were adopted, and the browser's rules rank below them.
#[test]
fn base_sheets_come_before_adopted_sheets() {
    let document = document();
    let paragraph = child(&document, "p");
    document.adopt_stylesheet(&components::SHEET).unwrap();
    // Alone, `components` declares its own order: `base` is the last layer.
    assert_eq!(color(&paragraph), [0, 0, 5]);
    document.set_style_preset(THEMED).unwrap();
    assert_eq!(document.style_preset(), THEMED);
    // The theme says `@layer theme, base, components`.
    assert_eq!(color(&paragraph), [0, 0, 4]);
    assert_eq!(margin_top(&paragraph), 5.0);
    let style = paragraph.computed_style().unwrap();
    assert_eq!(style.padding_left.value(), 4.0);
    // From the browser's sheet, which no author rule overrides here.
    assert_eq!(style.margin_bottom.value(), 16.0);
    // A custom property of the base sheet reaches a later sheet's rules.
    let heading = child(&document, "h1");
    assert_eq!(color(&heading), [1, 2, 3]);
    document.set_style_preset(StylePreset::NONE).unwrap();
    assert_eq!(color(&paragraph), [0, 0, 5]);
    assert_eq!(
        paragraph.computed_style().unwrap().margin_bottom.value(),
        0.0
    );
}

/// The attributes HTML maps to CSS follow a change at run time, and rank
/// below author rules.
#[test]
fn presentational_attributes_follow_their_changes() {
    let document = document();
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    let table = child(&document, "table");
    let row = Element::create(&document, "tr").unwrap();
    let cell = Element::create(&document, "td").unwrap();
    row.append_child(&cell).unwrap();
    table.append_child(&row).unwrap();
    let padding = || cell.computed_style().unwrap().padding_left.value();
    assert_eq!(padding(), 1.0);
    table.set_attribute("cellpadding", "7").unwrap();
    assert_eq!(padding(), 7.0);
    table.set_attribute("cellpadding", "9").unwrap();
    assert_eq!(padding(), 9.0);
    cell.set_attribute("style", "padding-left: 2px").unwrap();
    assert_eq!(padding(), 2.0);
    cell.remove_attribute("style").unwrap();
    table.remove_attribute("cellpadding").unwrap();
    assert_eq!(padding(), 1.0);
    // Without the preset the attribute means nothing.
    table.set_attribute("cellpadding", "7").unwrap();
    document.set_style_preset(StylePreset::NONE).unwrap();
    assert_eq!(padding(), 0.0);
}

/// An app names its preset once; a mounted view starts with it.
#[cfg(feature = "testing")]
#[test]
fn an_app_starts_with_its_preset() {
    let app = div::testing::TestApp::new(LogicalSize::new(200.0, 100.0))
        .style_preset(THEMED)
        .mount(|| view! { <h1 id="title">"Title"</h1> });
    assert_eq!(app.document().style_preset(), THEMED);
    let heading = app.document().element_by_id("title").unwrap().unwrap();
    let style = heading.computed_style().unwrap();
    assert_eq!((style.font_size, style.font_weight.0), (32.0, 700.0));
    assert_eq!(color(&heading), [1, 2, 3]);
}

/// A decoration reaches the inline text below the element that sets it, and
/// goes from there when the element drops it.
#[test]
fn changing_a_decoration_redraws_the_text_inside() {
    let build = |style: &str| {
        let document = document();
        document.set_style_preset(StylePreset::BROWSER).unwrap();
        let outer = child(&document, "span");
        outer.set_attribute("style", style).unwrap();
        let inner = Element::create(&document, "b").unwrap();
        inner.create_text_child("\u{a0}\u{a0}\u{a0}\u{a0}").unwrap();
        outer.append_child(&inner).unwrap();
        (document, outer)
    };
    let pixels = |document: &Document| document.render_to_bitmap().unwrap().pixels().to_vec();
    let (document, outer) = build("text-decoration: underline");
    let underlined = pixels(&document);
    let plain = pixels(&build("").0);
    assert_ne!(underlined, plain);
    outer.set_attribute("style", "").unwrap();
    assert_eq!(pixels(&document), plain);
    outer
        .set_attribute("style", "text-decoration: underline")
        .unwrap();
    assert_eq!(pixels(&document), underlined);
}
