//! Custom properties, `var()`, shorthands and `css!` blocks written while
//! the application runs (RFC 0014 step 5, RFC 0001).
//!
//! How a custom property inherits and what `var()` falls back to is CSS
//! Custom Properties 1; `custom_properties_oracle.rs` compares the same
//! cascade with pinned Chrome.

use div::prelude::*;
use div::typed_style::{Color, Length};

fn green() -> Color {
    Color::from_rgba8(0, 128, 0, 255)
}

fn blue() -> Color {
    Color::from_rgba8(0, 0, 255, 255)
}

fn mounted<V: IntoView>(view: impl FnOnce() -> V) -> (HeadlessApp, Element) {
    let mut app =
        HeadlessApp::new(ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap()).unwrap();
    app.mount(view).unwrap();
    let first = app.document().body().first_child().unwrap().unwrap();
    (app, first)
}

fn pixel(app: &HeadlessApp, x: usize, y: usize) -> [u8; 4] {
    let bitmap = app.render(RenderOptions::default()).unwrap();
    let start = y * bitmap.stride() + x * 4;
    bitmap.pixels()[start..start + 4].try_into().unwrap()
}

#[test]
fn a_theme_switch_reaches_what_uses_the_tokens() {
    div::stylesheet!(theme {
        body { margin: 0 }
        .card { width: 50px; height: 50px; background-color: var(--card, rgb(9, 9, 9)) }
        .plain { width: 50px; height: 50px; background-color: rgb(1, 2, 3) }
    });
    let mut app =
        HeadlessApp::new(ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap()).unwrap();
    app.document().adopt_stylesheet(&theme::SHEET).unwrap();
    app.mount(|| {
        view! {
            <div>
                <div class="card" />
                <div class="plain" />
            </div>
        }
    })
    .unwrap();
    let document = app.document().clone();
    let html = document.document_element();
    assert_eq!(pixel(&app, 10, 10), [9, 9, 9, 255]);
    html.set_custom_properties([("--card", "rgb(0, 128, 0)"), ("--unused", "1px")])
        .unwrap();
    assert_eq!(pixel(&app, 10, 10), [0, 128, 0, 255]);
    assert_eq!(pixel(&app, 10, 60), [1, 2, 3, 255]);
    let card = document.elements_with_class("card").unwrap().remove(0);
    assert_eq!(
        card.custom_property("--card").unwrap().as_deref(),
        Some("rgb(0, 128, 0)")
    );
    // The element's own value wins over the inherited one.
    card.set_style("--card", "rgb(0, 0, 255)").unwrap();
    assert_eq!(pixel(&app, 10, 10), [0, 0, 255, 255]);
    assert!(card.remove_custom_property("--card").unwrap());
    assert!(!card.remove_custom_property("--card").unwrap());
    assert_eq!(pixel(&app, 10, 10), [0, 128, 0, 255]);
    assert!(html.remove_style("--card").unwrap());
    assert_eq!(pixel(&app, 10, 10), [9, 9, 9, 255]);
}

#[test]
fn a_token_that_sets_a_size_lays_out_again() {
    let (app, item) = mounted(|| {
        view! { <div style:width="var(--w, 10px)" style:height="5px" style:font-size="var(--f)" /> }
    });
    let width = || {
        app.advance_frame(16.0).unwrap();
        item.width().unwrap()
    };
    assert_eq!(width(), 10.0);
    let body = app.document().body();
    body.set_custom_property("--w", "120px").unwrap();
    assert_eq!(width(), 120.0);
    // `em` counts from the font size, which a token sets as well.
    body.set_custom_properties([("--w", "2em"), ("--f", "30px")])
        .unwrap();
    assert_eq!(width(), 60.0);
}

#[test]
fn text_sets_and_removes_any_property() {
    let (_app, item) = mounted(|| view! { <div /> });
    item.set_style("padding", "8px 16px").unwrap();
    item.set_style("PADDING-LEFT", "1px").unwrap();
    item.set_style("color", "Blue").unwrap();
    let style = item.computed_style().unwrap();
    assert_eq!(*style.padding_top(), Length::px(8.0));
    assert_eq!(*style.padding_right(), Length::px(16.0));
    assert_eq!(*style.padding_left(), Length::px(1.0));
    assert_eq!(*style.color(), blue());
    assert!(item.remove_style("padding").unwrap());
    assert!(!item.remove_style("padding").unwrap());
    assert_eq!(
        *item.computed_style().unwrap().padding_left(),
        Length::px(0.0)
    );
    for (name, value) in [
        ("color", "blu"),
        ("colour", "blue"),
        ("width", "1px; height: 2px"),
        ("--x", ""),
        ("--", "1px; 2px"),
    ] {
        let before = item.computed_style().unwrap();
        let result = item.set_style(name, value);
        if name == "--x" {
            // An empty value is a valid custom property.
            result.unwrap();
            continue;
        }
        assert!(
            matches!(result, Err(Error::InvalidStyle(_))),
            "{name}: {value}: {result:?}"
        );
        assert_eq!(item.computed_style().unwrap(), before);
    }
}

static BUTTON: ScopedStyle = css! {
    width: 100px;
    height: 40px;
    background-color: rgb(0, 0, 255);
    &:hover { background-color: rgb(0, 128, 0) }
    .icon { width: 7px }
    @media (max-width: 300px) { width: 50px }
};

#[test]
fn a_css_block_styles_its_element_and_follows_hover_and_the_window() {
    let (app, button) = mounted(|| {
        view! { <div class={("button", BUTTON)}><div class="icon" /></div> }
    });
    let document = app.document();
    document.body().set_style("margin", "0").unwrap();
    assert!(button.has_class("button").unwrap());
    assert!(button.has_class(BUTTON.class()).unwrap());
    app.advance_frame(16.0).unwrap();
    assert_eq!(button.width().unwrap(), 100.0);
    let icon = button.first_child().unwrap().unwrap();
    assert_eq!(icon.width().unwrap(), 7.0);
    assert_eq!(*button.computed_style().unwrap().background_color(), blue());
    document
        .dispatch_mouse_event(
            div::MouseEventType::Move,
            10.0,
            10.0,
            MouseButton::Main,
            Modifiers::NONE,
        )
        .unwrap();
    app.advance_frame(16.0).unwrap();
    assert_eq!(
        *button.computed_style().unwrap().background_color(),
        green()
    );
    document
        .set_viewport(ViewportMetrics::from_logical_size(200.0, 300.0, 1.0).unwrap())
        .unwrap();
    app.advance_frame(16.0).unwrap();
    assert_eq!(button.width().unwrap(), 50.0);
}

#[test]
fn a_css_block_is_adopted_once_and_equal_blocks_are_one() {
    let same = css! { color: rgb(0, 0, 255) };
    let again = css!("color:   rgb(0, 0, 255)");
    assert_eq!(same.class(), again.class());
    let (_app, item) = mounted(|| view! { <div /> });
    item.apply_scoped(&same).unwrap();
    item.apply_scoped(&again).unwrap();
    assert_eq!(
        item.get_attribute("class").unwrap().as_deref(),
        Some(same.class())
    );
    assert_eq!(*item.computed_style().unwrap().color(), blue());
    assert!(item.remove_scoped(&same).unwrap());
    assert_ne!(*item.computed_style().unwrap().color(), blue());
}

/// Gap `style-attribute-after-setters`: assigning the `style` attribute
/// replaces the whole block in Chromium. Div keeps what setters wrote.
const BLOCK_GAPS: &[(&str, usize)] = &[("css_text", 2)];

/// After each write of the capture, the element computes to what Chromium's
/// resulting block computes to.
#[test]
fn run_time_writes_leave_the_block_chromium_leaves() {
    const ORACLE: &str =
        include_str!("../../../tests/fidelity/fixtures/app-services-v1/inline-style-linux.json");
    let oracle: serde_json::Value = serde_json::from_str(ORACLE).unwrap();
    let mut compared = 0;
    for scenario in [
        "rewrite_keeps_place",
        "remove_and_set_goes_last",
        "custom_properties",
        "invalid_is_ignored",
        "empty_removes",
        "keywords",
        "important",
        "css_text",
        "attribute",
    ] {
        let document = Document::new(200, 100).unwrap();
        let [written, expected] = [(); 2].map(|()| {
            let element = Element::create(&document, "div").unwrap();
            document.body().append_child(&element).unwrap();
            element
        });
        let captured = &oracle["scenarios"][scenario];
        let steps = captured["steps"].as_array().unwrap();
        let records = captured["records"].as_array().unwrap();
        assert_eq!(steps.len(), records.len());
        for (index, (step, record)) in steps.iter().zip(records).enumerate() {
            let block = record["cssText"].as_str().unwrap();
            let word = |index: usize| step[index].as_str().unwrap();
            match word(0) {
                // `set_style` has no priority argument. The block Chromium
                // had after such a call comes from the attribute instead.
                "set" if step.get(3).is_some() => written.set_attribute("style", block).unwrap(),
                // `cssText = text` writes the attribute.
                "text" | "attribute" => written.set_attribute("style", word(1)).unwrap(),
                // Chromium ignores a bad value, which is an error here.
                "set" => match written.set_style(word(1), word(2)) {
                    Ok(()) | Err(Error::InvalidStyle(_)) => {}
                    Err(error) => panic!("{scenario} {step}: {error}"),
                },
                "remove" => assert!(written.remove_style(word(1)).unwrap()),
                other => panic!("unknown step {other}"),
            }
            expected.set_attribute("style", block).unwrap();
            assert_eq!(
                written.computed_style().unwrap() == expected.computed_style().unwrap(),
                !BLOCK_GAPS.contains(&(scenario, index)),
                "{scenario} {step}: compared with `{block}`"
            );
            compared += 1;
        }
    }
    assert_eq!(compared, 34);
}

/// Every setter edits the block of the `style` attribute, as the capture's
/// `important` and `attribute` scenarios show for `setProperty`.
#[test]
fn every_setter_replaces_the_attributes_declaration() {
    const TEXT: &str = "color: red !important; --x: 1 !important; width: 3px";
    let document = Document::new(200, 100).unwrap();
    let make = || {
        let element = Element::create(&document, "div").unwrap();
        document.body().append_child(&element).unwrap();
        element.set_attribute("style", TEXT).unwrap();
        element
    };
    let color = |element: &Element| *element.computed_style().unwrap().color();
    let typed = make();
    typed.set_color(blue()).unwrap();
    assert_eq!(color(&typed), blue());
    // Assigning the same text again restores the attribute's block.
    typed.set_attribute("style", TEXT).unwrap();
    assert_eq!(color(&typed), Color::RED);
    // The setter's value did not change, and applies again.
    typed.set_color(blue()).unwrap();
    assert_eq!(color(&typed), blue());
    let block = make();
    block
        .apply_style(&div::style! { color: rgb(0, 0, 255); width: 5px })
        .unwrap();
    assert_eq!(color(&block), blue());
    assert_eq!(block.width().unwrap(), 5.0);
    let custom = make();
    custom.set_custom_property("--x", "2").unwrap();
    assert_eq!(custom.custom_property("--x").unwrap().unwrap(), "2");
    assert!(custom.remove_custom_property("--x").unwrap());
    assert_eq!(custom.custom_property("--x").unwrap(), None);
    // Nothing of the attribute comes back after a removal.
    custom.set_style("width", "9px").unwrap();
    assert!(custom.remove_style("width").unwrap());
    assert!(custom.width().unwrap() > 9.0);
    assert!(!custom.remove_style("width").unwrap());
}
