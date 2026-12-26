//! The `Default` of `TextAutospace` is the initial value of `text-autospace`
//! as pinned Chrome 147 computes it (`style-facts-v1`, `initial_computed`).
//! Font descriptions built with `Default` must agree with the initial style.

use div_style::{ComputedStyle, TextAutospace};

const STYLE_FACTS: &str =
    include_str!("../../../tests/fidelity/fixtures/style-facts-v1/chromium-linux.json");

/// The `initial_computed` value recorded for one property.
fn initial_computed(property: &str) -> &'static str {
    let entry = STYLE_FACTS
        .find(&format!("\"{property}\": {{"))
        .expect("the property is recorded");
    let field = "\"initial_computed\": \"";
    let start = entry + STYLE_FACTS[entry..].find(field).expect("an initial value") + field.len();
    let end = start + STYLE_FACTS[start..].find('"').expect("a closing quote");
    &STYLE_FACTS[start..end]
}

#[test]
fn the_default_is_the_initial_value_chrome_computes() {
    assert_eq!(initial_computed("text-autospace"), "no-autospace");
    assert_eq!(TextAutospace::default(), TextAutospace::NoAutospace);
    assert_eq!(
        *ComputedStyle::initial().text_autospace(),
        TextAutospace::default()
    );
}
