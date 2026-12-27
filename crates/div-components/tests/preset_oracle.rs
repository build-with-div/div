//! Plain HTML under `div_components::PRESET` against pinned Chromium 147,
//! with shadcn/ui's compiled style sheet on the same page
//! (`capture_ua_defaults_oracle.py --sheet`).

use div::prelude::*;
use div_components::{register_fonts, Theme, PRESET};

#[path = "../../divui/tests/support/ua_compare.rs"]
mod ua_compare;
#[path = "../../divui/tests/support/ua_gaps.rs"]
#[allow(dead_code)]
mod ua_gaps;
use ua_compare::{compare, gap, Gap, Suite};

const GAPS: &[Gap] = &[gap(
    "media",
    "canvas",
    "aspect-ratio",
    "a canvas has the ratio as its natural one, not as a declaration",
)];

fn fonts(document: &Document) {
    register_fonts(document).unwrap();
}

#[test]
fn plain_html_looks_as_under_shadcns_sheet() {
    compare(&Suite {
        fixtures: "tests/fidelity/components/evidence/base-sheet-v1",
        preset: PRESET,
        font: fonts,
        gaps: GAPS,
        not_compared: ua_gaps::NOT_COMPARED,
    });
}

fn document() -> Document {
    let document = Document::new(320, 240).unwrap();
    document.set_style_preset(PRESET).unwrap();
    document
}

fn background(element: &Element) -> [u8; 4] {
    let color = element.computed_style().unwrap().background_color;
    [color.r, color.g, color.b, color.a].map(|channel| (channel * 255.0).round() as u8)
}

/// Every token of `Theme` is a custom property with the same value, in both
/// themes, and `.dark` can be nested and removed.
#[test]
fn tokens_are_custom_properties() {
    let document = document();
    let outer = Element::create(&document, "div").unwrap();
    document.body().append_child(&outer).unwrap();
    let inner = Element::create(&document, "div").unwrap();
    outer.append_child(&inner).unwrap();
    let check = |theme: &Theme| {
        for (name, token) in theme.tokens() {
            inner
                .set_attribute("style", &format!("background-color: var(--{name})"))
                .unwrap();
            document.update_all().unwrap();
            let color = token.color();
            let expected = [color.r, color.g, color.b, color.a]
                .map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8);
            assert_eq!(background(&inner), expected, "--{name}");
        }
        inner
            .set_attribute("style", "width: var(--radius)")
            .unwrap();
        document.update_all().unwrap();
        let width = inner.bounding_rect().unwrap().unwrap().width;
        assert_eq!(width, theme.radius);
    };
    check(&Theme::LIGHT);
    outer.set_attribute("class", "dark").unwrap();
    check(&Theme::DARK);
    outer.set_attribute("class", "").unwrap();
    check(&Theme::LIGHT);
}

/// The reset is in `@layer base`, so any rule of the app's own wins, however
/// weak its selector is.
#[test]
fn an_app_sheet_wins_over_the_reset() {
    div::stylesheet!(app {
        p { margin-top: 5px }
        @layer components { p { padding-left: 4px } }
    });
    let document = document();
    let p = Element::create(&document, "p").unwrap();
    p.set_attribute("id", "p").unwrap();
    document.body().append_child(&p).unwrap();
    let app = document.adopt_stylesheet(&app::SHEET).unwrap();
    document.update_all().unwrap();
    let style = p.computed_style().unwrap();
    assert_eq!(style.margin_top.value(), 5.0);
    assert_eq!(style.padding_left.value(), 4.0);
    assert_eq!(style.margin_bottom.value(), 0.0);
    document.remove_stylesheet(app).unwrap();
    document.update_all().unwrap();
    assert_eq!(p.computed_style().unwrap().margin_top.value(), 0.0);
}
