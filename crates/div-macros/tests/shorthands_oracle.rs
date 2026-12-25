//! `style!` and `stylesheet!` read a shorthand as the `style` attribute does.
//!
//! The macros call [`parse_declaration_block`] and [`parse_stylesheet`]. For
//! every value and block of `tests/fidelity/fixtures/shorthands-v1/`, the
//! three parsers must accept the same declarations and give the same
//! longhands. `crates/divui/tests/shorthands_oracle.rs` compares the
//! attribute's result with pinned Chromium 147.

use div_style::declaration_block::{parse_declaration_block, BlockDeclaration};
use div_style::stylesheet_parser::{parse_stylesheet, SheetItem};
use div_style::{parse_style_attribute, Shorthand, StyleProperty, StyleValue};

const CASES: &str = include_str!("../../../tests/fidelity/fixtures/shorthands-v1/cases.json");

type Longhands = Vec<(StyleProperty, StyleValue, bool)>;

fn longhands(declarations: Vec<BlockDeclaration>) -> Longhands {
    declarations
        .iter()
        .map(|declaration| {
            (
                declaration.property().expect("no custom properties"),
                declaration.value().expect("no custom properties").clone(),
                declaration.important,
            )
        })
        .collect()
}

/// What each parser makes of one text; `None` when it rejects any part.
fn agree(text: &str) -> Option<Longhands> {
    let attribute = parse_style_attribute(text);
    let attribute = attribute.dropped.is_empty().then(|| {
        attribute
            .declarations
            .into_iter()
            .map(|declaration| {
                (
                    declaration.property,
                    declaration.value,
                    declaration.important,
                )
            })
            .collect::<Longhands>()
    });
    let block = parse_declaration_block(text).ok().map(longhands);
    let sheet = parse_stylesheet(&format!(".a {{ {text} }}"))
        .ok()
        .map(|items| {
            items
                .into_iter()
                .flat_map(|item| match item {
                    SheetItem::Rule(rule) => longhands(rule.declarations),
                    SheetItem::Layers(_) | SheetItem::Keyframes(_) | SheetItem::FontFace(_) => {
                        Vec::new()
                    },
                })
                .collect()
        });
    assert_eq!(attribute, block, "`{text}`: attribute and style!");
    assert_eq!(attribute, sheet, "`{text}`: attribute and stylesheet!");
    attribute
}

#[test]
fn the_three_entry_points_agree_on_every_case() {
    let cases: serde_json::Value = serde_json::from_str(CASES).expect("cases");
    let shorthands = cases["shorthands"].as_object().expect("shorthands");
    let (mut accepted, mut rejected) = (0, 0);
    for (name, entry) in shorthands {
        for value in entry["values"].as_array().expect("values") {
            let value = value.as_str().expect("text");
            let Some(declarations) = agree(&format!("{name}: {value}")) else {
                rejected += 1;
                continue;
            };
            accepted += 1;
            // Each longhand is set exactly once, whatever the value.
            if let Some(shorthand) = Shorthand::from_css_name(name) {
                let mut set: Vec<_> = declarations.iter().map(|row| row.0).collect();
                let mut all = shorthand.longhands().to_vec();
                set.sort_by_key(|property| *property as u16);
                all.sort_by_key(|property| *property as u16);
                assert_eq!(set, all, "`{name}: {value}`");
            }
        }
    }
    assert!(accepted > 700 && rejected > 400, "{accepted}, {rejected}");
    for block in cases["blocks"].as_array().expect("blocks") {
        agree(block.as_str().expect("text"));
    }
}

/// The same for every value and block of `everyday-css-v1`.
#[test]
fn the_three_entry_points_agree_on_everyday_css() {
    let cases: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fidelity/fixtures/everyday-css-v1/cases.json"
    ))
    .expect("cases");
    let mut accepted = 0;
    for (name, values) in cases["properties"].as_object().expect("properties") {
        for value in values.as_array().expect("values") {
            let value = value.as_str().expect("text");
            // Rust reads no macro with an open parenthesis.
            if value.matches('(').count() != value.matches(')').count() {
                continue;
            }
            accepted += usize::from(agree(&format!("{name}: {value}")).is_some());
        }
    }
    assert!(accepted > 800, "{accepted}");
    for block in cases["blocks"].as_array().expect("blocks") {
        let block = block.as_str().expect("text");
        // `longhands` has no form for a custom property.
        if !block.contains("--") {
            agree(block);
        }
    }
}

/// The errors a developer sees name the longhand and the offending text.
#[test]
fn errors_name_the_longhand_and_the_text() {
    for (text, message) in [
        (
            "margin: 1px nonsense",
            "`nonsense` in `margin` is not a value for `margin-right`",
        ),
        (
            "border: 1px sold red",
            "`sold` in `border` is not a value for `border-top-width`, `border-top-style` or \
             `border-top-color`",
        ),
        (
            "border-top: 1px 2px solid",
            "`2px` in `border-top` is a second value for `border-top-width`",
        ),
        (
            "flex: 1 1 nonsense",
            "`nonsense` in `flex` is not a value for `flex-grow`, `flex-shrink` or `flex-basis`",
        ),
        (
            "font: bold 16px 12px",
            "`12px` in `font` is not a value for `font-family`",
        ),
        (
            "list-style: 5",
            "`5` in `list-style` is not a value for `list-style-position` or `list-style-type`",
        ),
        (
            "background: red blue",
            "`blue` in `background` is a second value for `background-color`",
        ),
        (
            "padding: 1px 2px 3px 4px 5px",
            "`5px` in `padding` is one value too many (at most 4)",
        ),
        (
            "border: 5 solid",
            "`5` in `border` is not a value for `border-top-width`, `border-top-style` or \
             `border-top-color`",
        ),
        (
            "border-top-width: -5px",
            "invalid literal `-5px` for `border-top-width`",
        ),
    ] {
        let errors = parse_declaration_block(text).expect_err(text);
        assert_eq!(errors.len(), 1, "{text}");
        assert!(
            errors[0].message.starts_with(message),
            "{text}: {}",
            errors[0].message
        );
        assert_eq!(&text[errors[0].source.clone()], text);
    }
}
