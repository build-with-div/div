//! `style!` compiles everyday values to what the `style` attribute reads, and
//! a style sheet's rules apply them to an element.
//!
//! `everyday_css_oracle.rs` compares the attribute with Chromium for every
//! value; here each kind of value passes through the macros' constructors.

use div::typed_style::{parse_style_attribute, StyleProperty, StyleValue};
use div::typed_style::{Color, StyleColor};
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
fn style_constructs_every_kind_of_value() {
    for (text, style) in cases![
        "width: calc(100% - 2rem)",
        "width: clamp(10px, 50vw, 30em)",
        "height: 100dvh",
        "padding: calc(1rem * 2) 1rlh",
        "font-weight: bolder",
        "color: hsl(120 100% 25% / 50%)",
        "color: color-mix(in oklab, currentcolor 50%, transparent)",
        "background: Canvas",
        "color: light-dark(black, white)",
        "box-shadow: 0 1px 2px rgb(0 0 0 / 10%), inset 0 0 0 1px currentcolor",
        "text-shadow: 1px 1px 2px red",
        "filter: blur(4px) brightness(1.5) drop-shadow(0 1px 2px red)",
        "backdrop-filter: blur(8px)",
        "clip-path: polygon(50% 0, 100% 100%, 0 100%)",
        "clip-path: circle(50% at center)",
        "transform: translate(-50%, calc(-50% - 1px)) skewX(10deg)",
        "translate: 10px 20%",
        "rotate: 45deg",
        "scale: 1.05",
        "transform-origin: top left",
        "mix-blend-mode: multiply",
        "isolation: isolate",
        "will-change: transform, opacity",
        "user-select: none",
        "touch-action: pan-x pinch-zoom",
        "appearance: none",
        "color-scheme: dark light",
        "caret-color: red",
        "accent-color: auto",
        "image-rendering: pixelated",
        "scroll-behavior: smooth",
        "cursor: grab",
        "display: -webkit-box",
        "-webkit-line-clamp: 3",
        "grid-template-columns: [a] repeat(auto-fill, minmax(10rem, 1fr)) [b]",
        "grid-column-start: span 2",
        "aspect-ratio: 16 / 9",
        "object-fit: cover",
        "inline-size: fit-content",
        "margin-inline-start: auto",
        "z-index: auto",
        "content: 'a' counter(x)",
        "font-size: larger",
    ] {
        assert_eq!(declared(&style), attribute(text), "{text}");
    }
}

stylesheet!(sheet {
    .card {
        --accent: rgb(0 0 255);
        color: rgb(255 0 0);
        font-size: 20px;
        width: min(100%, 10rem);
        padding-inline: 1rem 2rem;
        border: 1px solid color-mix(in srgb, currentcolor 50%, rgb(0 0 255));
        background: linear-gradient(to right, var(--accent), currentcolor) no-repeat;
        translate: 0 -2px;
    }
    .card:hover { filter: brightness(1.1) }
});

#[test]
fn a_sheet_gives_a_card_its_look() {
    let document = Document::new(400, 300).unwrap();
    document.adopt_stylesheet(&sheet::SHEET).unwrap();
    let card = Element::create(&document, "div").unwrap();
    card.set_attribute("class", "card").unwrap();
    document.body().append_child(&card).unwrap();
    let style = card.computed_style().unwrap();
    // `min()` keeps both sides for layout: 160px is less than all of 400px.
    assert_eq!(style.width().calculated(400.0), 160.0);
    assert_eq!(style.width().calculated(100.0), 100.0);
    assert_eq!(style.padding_left().value(), 16.0);
    assert_eq!(style.padding_right().value(), 32.0);
    // Half red, half blue, as CSS Color 5 mixes them.
    assert_eq!(
        *style.border_top_color(),
        StyleColor::Resolved(Color::from_rgba_f32(0.5, 0.0, 0.5, 1.0))
    );
    assert_eq!(style.background_layers().len(), 1);
    assert!(style.has_transform());
}
