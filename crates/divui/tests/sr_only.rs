//! Tailwind's `sr-only` label: an absolutely positioned span, 1px by 1px
//! with `overflow: hidden`, `clip: rect(0, 0, 0, 0)` and `white-space:
//! nowrap`. Blockification (CSS Display 3 §2.7) makes it a block container,
//! so its overflow clips its text and nothing paints.

use div::prelude::*;

const SR_ONLY: &str = "position: absolute; width: 1px; height: 1px; padding: 0; \
    margin: -1px; overflow: hidden; clip: rect(0, 0, 0, 0); \
    white-space: nowrap; border-width: 0";

fn render(with_label: bool) -> Vec<u8> {
    let document = Document::new(200, 100).unwrap();
    let button = Element::create(&document, "div").unwrap();
    button
        .set_attribute(
            "style",
            "position: relative; margin: 20px; width: 100px; height: 40px; \
             font-size: 32px; color: rgb(0, 0, 0)",
        )
        .unwrap();
    if with_label {
        let label = Element::create(&document, "span").unwrap();
        label.set_attribute("style", SR_ONLY).unwrap();
        label.set_text("Close").unwrap();
        button.append_child(&label).unwrap();
        assert_eq!(label.computed_style().unwrap().display, Display::Block);
    }
    document.body().append_child(&button).unwrap();
    document.render_to_bitmap().unwrap().pixels().to_vec()
}

#[test]
fn an_sr_only_label_paints_nothing() {
    assert!(render(false) == render(true), "the sr-only label painted");
}
