//! Shorthands compiled by `style!`, `stylesheet!` and `view!` set the same
//! typed longhands as the `style` attribute parses at run time.
//!
//! `shorthands_oracle.rs` compares the attribute with Chromium for every
//! value; here each shorthand passes through the macros' constructors once.

use div::typed_style::{parse_style_attribute, Shorthand, StyleProperty, StyleValue};
use div::{style, stylesheet, Document, Element, Style};

fn attribute(text: &str) -> Vec<(StyleProperty, StyleValue)> {
    let parsed = parse_style_attribute(text);
    assert!(parsed.dropped.is_empty(), "{:?}", parsed.dropped);
    parsed
        .declarations
        .into_iter()
        .map(|declaration| (declaration.property, declaration.value))
        .collect()
}

fn declared(style: &Style) -> Vec<(StyleProperty, StyleValue)> {
    style
        .declarations()
        .iter()
        .map(|declaration| (declaration.property, declaration.value.clone()))
        .collect()
}

macro_rules! cases {
    ($($text:literal),+ $(,)?) => {
        vec![$(($text, style!($text))),+]
    };
}

#[test]
fn style_constructs_the_longhands_of_every_shorthand() {
    let cases = cases![
        "display: inline flex",
        "-webkit-line-clamp: 3",
        "line-clamp: 2 \"more\"",
        "margin: 1px auto 2em",
        "padding: 5% 2px",
        "inset: 0",
        "gap: normal 3px",
        "overflow: hidden auto",
        "flex: 1",
        "flex-flow: column wrap",
        "place-content: baseline",
        "place-items: safe center end",
        "place-self: auto stretch",
        "border: 0",
        "border-top: 1px solid red",
        "border-right: thick dashed currentcolor",
        "border-bottom: 0.1em double",
        "border-left: none",
        "border-width: thin 2px",
        "border-style: solid dotted",
        "border-color: red blue",
        "border-radius: 1px 2px / 50%",
        "outline: 2px solid red",
        "column-rule: medium groove blue",
        "background: red",
        "font: italic small-caps bold condensed 16px/1.5 'A B', serif",
        "list-style: inside none",
        "grid-area: 1 / foo / span 2 / 3 bar",
        "columns: 2 100px / 30px",
        "text-decoration: underline overline wavy red 10%",
        "background-image: linear-gradient(to right, red 10%, blue), radial-gradient(circle at 10px 20%, red, currentcolor)",
        "background-position: right 10px top, center",
        "background-clip: padding-box, text",
        "background-attachment: fixed",
        "mask: linear-gradient(black, transparent) no-repeat center / 10px",
        "mask-image: conic-gradient(from 45deg, red, blue)",
        "-webkit-text-stroke: 1px red",
        "overflow-clip-margin: content-box 5px",
        "border-image: linear-gradient(red, blue) 10 / 5px / 2px round",
        "border-top-left-radius: 1px 2px",
        "border-top-right-radius: 1em",
        "border-bottom-right-radius: 50%",
        "border-bottom-left-radius: calc(infinity * 1px)",
        "border-start-start-radius: 1px 2px",
        "border-start-end-radius: 1px",
        "border-end-start-radius: 1px",
        "border-end-end-radius: 1px",
        "margin-block: 1px 2px",
        "margin-inline: auto",
        "padding-block: 1px 2px",
        "padding-inline: 1em",
        "inset-block: 1px 2px",
        "inset-inline: 0",
        "border-block-width: 1px 2px",
        "border-inline-width: thin",
        "border-block-style: solid dotted",
        "border-inline-style: solid",
        "border-block-color: red blue",
        "border-inline-color: currentcolor",
        "border-block: 1px solid red",
        "border-inline: 2px dashed",
        "border-block-start: 1px solid red",
        "border-block-end: 1px solid red",
        "border-inline-start: 1px solid red",
        "border-inline-end: 1px solid red",
        "scroll-margin: 1px 2px",
        "scroll-padding: 1px 10%",
        "scroll-margin-block: 1px 2px",
        "scroll-margin-inline: 3px",
        "scroll-padding-block: 1px 10%",
        "scroll-padding-inline: auto 2px",
        "scroll-snap-type: x mandatory",
        "scrollbar-color: red blue",
        "overscroll-behavior: contain none",
        "container: card / inline-size",
        "position-try: most-width --beside, flip-block flip-inline",
        "animation-range: entry 10% exit",
        "scroll-timeline: --page y",
        "view-timeline: --card x 10px",
        "page-break-before: always",
        "page-break-after: avoid",
        "page-break-inside: avoid",
        "contain-intrinsic-size: auto 10px 20px",
        "grid-template: 'a b' 10px 'a c' / 1fr 2fr",
        "grid: auto-flow dense 10px / repeat(2, 1fr)",
        "marker: none",
        "transition: opacity 1s ease-in 10ms, color 200ms",
        "animation: spin 1s linear infinite",
    ];
    for shorthand in Shorthand::ALL {
        let name = format!("{}:", shorthand.css_name());
        assert_eq!(
            cases
                .iter()
                .filter(|case| case.0.starts_with(&name))
                .count(),
            1,
            "{name}"
        );
    }
    let document = Document::new(200, 200).unwrap();
    for (text, style) in &cases {
        assert_eq!(declared(style), attribute(text), "{text}");
        // The typed initial values of the resets apply at run time too.
        let [typed, parsed] = [(); 2].map(|()| {
            let element = Element::create(&document, "div").unwrap();
            document.body().append_child(&element).unwrap();
            element
        });
        typed.apply_style(style).unwrap();
        parsed.set_attribute("style", text).unwrap();
        assert_eq!(
            format!("{:?}", typed.computed_style().unwrap()),
            format!("{:?}", parsed.computed_style().unwrap()),
            "{text}"
        );
    }
    for (text, style) in cases![
        "grid-row: 1 / 3",
        "grid-column: span 2 foo",
        "margin: var(--a) 2px",
        "border: 1px solid var(--line, red)",
        "font: inherit",
    ] {
        assert_eq!(declared(&style), attribute(text), "{text}");
    }
}

stylesheet!(sheet {
    .card { flex: 1; border: 1px solid var(--line, red); inset: 0 5px; margin: 3px; margin-left: 4px }
    .card.bare { border: 0; background: rgb(1, 2, 3) !important }
    .card.later { background: red }
});

#[test]
fn sheets_and_views_expand_shorthands() {
    let document = Document::new(200, 200).unwrap();
    document.adopt_stylesheet(&sheet::SHEET).unwrap();
    let element = Element::create(&document, "div").unwrap();
    document.body().append_child(&element).unwrap();
    element.set_attribute("class", "card").unwrap();
    let style = element.computed_style().unwrap();
    assert_eq!((style.flex_grow, style.effective_border_left()), (1.0, 1));
    assert_eq!(
        (style.margin_left.value(), style.margin_top.value()),
        (4.0, 3.0)
    );
    assert_eq!((style.top.value(), style.left.value()), (0.0, 5.0));
    element.set_attribute("class", "card bare later").unwrap();
    let style = element.computed_style().unwrap();
    assert_eq!(style.effective_border_left(), 0);
    // The important shorthand wins over the later normal one.
    let [r, g, b] = [
        style.background_color.r,
        style.background_color.g,
        style.background_color.b,
    ]
    .map(|channel| (channel * 255.0).round() as u8);
    assert_eq!([r, g, b], [1, 2, 3]);
}

#[test]
fn view_style_attributes_expand_shorthands() {
    use div::prelude::*;

    let mut app =
        HeadlessApp::new(ViewportMetrics::from_logical_size(64.0, 64.0, 1.0).unwrap()).unwrap();
    app.mount(|| {
        view! {
            <div
                style:flex="2 0 5px"
                style:border="1px dashed"
                style:border-left="0"
                style:margin="1in"
                style:list-style-type="none"
            />
        }
    })
    .unwrap();
    let element = app.document().body().first_child().unwrap().unwrap();
    let style = element.computed_style().unwrap();
    assert_eq!((style.flex_grow, style.flex_shrink), (2.0, 0.0));
    assert_eq!(style.flex_basis.value(), 5.0);
    assert_eq!(
        (style.effective_border_top(), style.effective_border_left()),
        (1, 0)
    );
    assert_eq!(style.margin_top.value(), 96.0);
    assert_eq!(style.list_style_type, ListStyleType::None);
}

/// CSS text can ask for any width; painting it must not overflow.
#[test]
fn huge_line_widths_paint() {
    let document = Document::new(64, 64).unwrap();
    let element = Element::create(&document, "div").unwrap();
    document.body().append_child(&element).unwrap();
    for text in [
        "outline: 1e8px solid",
        "outline: 1e10px solid",
        "outline: 2147483647px solid",
        "outline-style: solid; outline-width: 2147483647",
        "border: 1e8px solid",
        "border-left: 1e10px dashed",
        "width: 50px; border-radius: 5px; border: 1e8px solid; outline: 1e8px solid",
        "columns: 2; column-rule: 1e8px solid; height: 10px",
    ] {
        element.set_attribute("style", text).unwrap();
        document
            .render_to_bitmap()
            .unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}
