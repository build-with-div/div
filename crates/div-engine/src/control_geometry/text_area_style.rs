//! The used style of a natively sized `textarea`.
//!
//! A text area is a multiline text control whose default size makes room for
//! a scrollbar (HTML Standard, section 15.5.17, its effective width and
//! height), and which that section has render as an `inline-block` box. The
//! HTML default style sheet gives it no `overflow` value of its own (section
//! 15.3.10). The pinned Chrome 147 nevertheless computes its style as
//! follows (`tests/fidelity/fixtures/replaced-and-textarea-computed-v1`, case
//! `textarea`, every authored `overflow` pair and `display` value, Linux and
//! Windows; the `textarea`, `author-*`, `look-*` and `dark-*` cases of
//! `tests/fidelity/fixtures/ua-defaults-v1` agree, with native appearance and
//! with `appearance: none` alike). The recordings decide where the
//! specifications are silent:
//!
//! - an axis whose `overflow` is `visible` computes to `auto`, and the pair
//!   then follows CSS Overflow 3, section 3.1: a `clip` beside a scrollable
//!   value computes to `hidden`;
//! - `display: inline` computes to `inline-block`;
//! - `display: contents` computes to `none` (CSS Display 3, section 2.5 and
//!   Appendix B; also `tests/fidelity/fixtures/display-contents-v1`), and the
//!   overflow pair is still adjusted;
//! - an authored `display: none` leaves the whole style as it is: the
//!   overflow pair keeps `visible`.

use div_style::ComputedStyle;
use div_style::{Display, Overflow};

/// Adjust the style of a `textarea` element with native sizing, in place.
///
/// With `display: none` nothing changes. Otherwise a `visible` axis of
/// `overflow` becomes `auto`, a `clip` axis beside a scrollable one becomes
/// `hidden` (CSS Overflow 3, section 3.1), `display: inline` becomes
/// `inline-block` and `display: contents` becomes `none`. Both physical axes
/// are adjusted alike, whatever the writing mode.
///
/// No other field changes. The result depends only on the three values read,
/// and adjusting an adjusted style again changes nothing.
pub(super) fn adjust_text_area_style(style: &mut ComputedStyle) {
    if style.display == Display::None {
        return;
    }
    let (overflow_x, overflow_y) = scrolling_pair(style.overflow_x, style.overflow_y);
    let display = text_area_display(style.display);
    if (overflow_x, overflow_y, display) == (style.overflow_x, style.overflow_y, style.display) {
        return;
    }
    style.update_derived(|fields| {
        fields.overflow_x = overflow_x;
        fields.overflow_y = overflow_y;
        fields.display = display;
    });
}

/// A text area's overflow pair: `visible` is `auto` on each axis, as
/// recorded; then, as CSS Overflow 3, section 3.1, computes any pair, a
/// `clip` beside one of the scrollable values (`hidden`, `scroll`, `auto`)
/// is `hidden`. A pair of two `clip` values stays.
fn scrolling_pair(x: Overflow, y: Overflow) -> (Overflow, Overflow) {
    let raise = |value| match value {
        Overflow::Visible => Overflow::Auto,
        other => other,
    };
    let (x, y) = (raise(x), raise(y));
    let scrollable = |value| !matches!(value, Overflow::Clip);
    if scrollable(x) || scrollable(y) {
        let hide = |value| match value {
            Overflow::Clip => Overflow::Hidden,
            other => other,
        };
        (hide(x), hide(y))
    } else {
        (x, y)
    }
}

/// A text area's `display`: `inline` is `inline-block`, as recorded, and
/// `contents` is `none` (CSS Display 3, section 2.5 and Appendix B; also
/// recorded). Every other value is kept.
fn text_area_display(display: Display) -> Display {
    match display {
        Display::Inline => Display::InlineBlock,
        Display::Contents => Display::None,
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::path::Path;

    const OVERFLOWS: [Overflow; 5] = [
        Overflow::Visible,
        Overflow::Hidden,
        Overflow::Scroll,
        Overflow::Auto,
        Overflow::Clip,
    ];

    /// The oracle JSON at `relative`, under the repository's fidelity
    /// fixtures.
    fn oracle(relative: &str) -> Value {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fidelity/fixtures")
            .join(relative);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        serde_json::from_str(&text).unwrap()
    }

    fn overflow_named(value: &str) -> Overflow {
        match value {
            "visible" => Overflow::Visible,
            "hidden" => Overflow::Hidden,
            "scroll" => Overflow::Scroll,
            "auto" => Overflow::Auto,
            "clip" => Overflow::Clip,
            other => panic!("unexpected overflow value {other}"),
        }
    }

    fn display_named(value: &str) -> Display {
        match value {
            "none" => Display::None,
            "inline" => Display::Inline,
            "block" => Display::Block,
            "inline-block" => Display::InlineBlock,
            "flex" => Display::Flex,
            "contents" => Display::Contents,
            other => panic!("unexpected display value {other}"),
        }
    }

    fn adjusted(style: &ComputedStyle) -> ComputedStyle {
        let mut style = style.clone();
        adjust_text_area_style(&mut style);
        style
    }

    /// The pair CSS Overflow 3, section 3.1, computes for any box, which
    /// Chrome reports for a text area without a box too: beside a
    /// scrollable value, `visible` is `auto` and `clip` is `hidden`.
    fn paired(x: Overflow, y: Overflow) -> (Overflow, Overflow) {
        let scrollable =
            |value| matches!(value, Overflow::Hidden | Overflow::Scroll | Overflow::Auto);
        if scrollable(x) == scrollable(y) {
            return (x, y);
        }
        let raise = |value| match value {
            Overflow::Visible => Overflow::Auto,
            Overflow::Clip => Overflow::Hidden,
            other => other,
        };
        (raise(x), raise(y))
    }

    /// Every case of the text area in `replaced-and-textarea-computed-v1`,
    /// both platforms: each authored `overflow` pair under each authored
    /// `display` (none means the default `inline-block` of HTML, section
    /// 15.5.17), and each authored clip margin. The adjusted style has the
    /// recorded `display`, `overflow-x` and `overflow-y`. Where the authored
    /// `display` is `none` the function leaves the pair alone, and the
    /// recorded pair is the one any box computes (CSS Overflow 3, section
    /// 3.1).
    #[test]
    fn every_recorded_text_area_case_computes_as_chrome() {
        for platform in ["linux", "windows"] {
            let oracle = oracle(&format!(
                "replaced-and-textarea-computed-v1/chromium-{platform}.json"
            ));
            // The recording is compact: `settings[i]` is the authored
            // `[overflow, display, overflow-clip-margin]` of case `i` (null
            // where not authored), and `rows[element][i]` lists that case's
            // values in the order of `fields`.
            let settings = oracle["settings"].as_array().expect("settings");
            let names = oracle["fields"].as_array().expect("fields");
            let rows = oracle["rows"]["textarea"]
                .as_array()
                .expect("text area cases");
            assert_eq!(rows.len(), 126, "{platform}");
            assert_eq!(settings.len(), rows.len(), "{platform}");
            for (setting, row) in settings.iter().zip(rows) {
                let (overflow, authored) = (&setting[0], &setting[1]);
                let (x, y) = match overflow {
                    Value::Null => (Overflow::Visible, Overflow::Visible),
                    Value::String(both) => (overflow_named(both), overflow_named(both)),
                    Value::Array(pair) => (
                        overflow_named(pair[0].as_str().expect("an x value")),
                        overflow_named(pair[1].as_str().expect("a y value")),
                    ),
                    other => panic!("unexpected overflow {other}"),
                };
                let display = authored
                    .as_str()
                    .map_or(Display::InlineBlock, display_named);
                let start = ComputedStyle::initial().derive(|fields| {
                    fields.overflow_x = x;
                    fields.overflow_y = y;
                    fields.display = display;
                });
                let style = adjusted(&start);
                let recorded = |name: &str| {
                    let at = names
                        .iter()
                        .position(|field| field.as_str() == Some(name))
                        .expect("a recorded field");
                    row[at].as_str().expect("a computed value")
                };
                let label = format!("{platform} {overflow} {authored}");
                assert_eq!(style.display, display_named(recorded("display")), "{label}");
                let expected = (
                    overflow_named(recorded("overflow_x")),
                    overflow_named(recorded("overflow_y")),
                );
                if display == Display::None {
                    assert_eq!(style, start, "{label}");
                    assert_eq!(
                        paired(style.overflow_x, style.overflow_y),
                        expected,
                        "{label}"
                    );
                } else {
                    assert_eq!((style.overflow_x, style.overflow_y), expected, "{label}");
                }
            }
        }
    }

    /// Every text area of `ua-defaults-v1` sets neither `overflow` nor
    /// `display`, starts from the initial `visible` pair (no rule of HTML,
    /// section 15.3.10, names one) and its recorded `display`, and adjusted
    /// has the pair Chrome recorded, whichever `appearance` it has.
    #[test]
    fn ua_default_text_areas_scroll_on_both_axes() {
        for platform in ["linux", "windows"] {
            let oracle = oracle(&format!("ua-defaults-v1/chromium-{platform}.json"));
            let reference = &oracle["reference"];
            let mut seen = 0;
            let mut appearances = Vec::new();
            for (name, case) in oracle["cases"].as_object().expect("cases") {
                let mut found = Vec::new();
                text_areas(&case["tree"], &mut found);
                for (id, inline) in found {
                    assert!(
                        !inline.contains("overflow") && !inline.contains("display"),
                        "{platform} {name} {id}: authored overflow or display"
                    );
                    let computed = &case["elements"][id]["computed"];
                    let value = |property: &str| {
                        computed[property]
                            .as_str()
                            .or_else(|| reference[property].as_str())
                            .expect("a recorded value")
                    };
                    let start = ComputedStyle::initial().derive(|fields| {
                        fields.display = display_named(value("display"));
                    });
                    let style = adjusted(&start);
                    assert_eq!(
                        (style.overflow_x, style.overflow_y),
                        (
                            overflow_named(value("overflow-x")),
                            overflow_named(value("overflow-y"))
                        ),
                        "{platform} {name} {id}"
                    );
                    assert_eq!(style.display, start.display, "{platform} {name} {id}");
                    appearances.push(value("appearance"));
                    seen += 1;
                }
            }
            assert!(seen >= 10, "{platform}: only {seen} recorded text areas");
            // Native appearance and `appearance: none` (case `author-none`)
            // are both covered.
            assert!(appearances.contains(&"auto") && appearances.contains(&"none"));
        }
    }

    /// Each `textarea` of a `ua-defaults-v1` tree, as its id and inline style.
    fn text_areas<'a>(tree: &'a Value, out: &mut Vec<(&'a str, &'a str)>) {
        let Some(items) = tree.as_array() else { return };
        for item in items {
            let Some([tag, attributes, children]) = item.as_array().map(Vec::as_slice) else {
                continue;
            };
            if tag.as_str() == Some("textarea") {
                let id = attributes["id"]
                    .as_str()
                    .expect("a recorded text area has an id");
                out.push((id, attributes["style"].as_str().unwrap_or("")));
            }
            text_areas(children, out);
        }
    }

    /// `display: contents` on a text area computes to `none`, as recorded in
    /// `display-contents-v1`.
    #[test]
    fn contents_computes_to_none_as_recorded() {
        let oracle = oracle("display-contents-v1/chromium-linux.json");
        let recorded = oracle["computed"]
            .as_array()
            .expect("computed rows")
            .iter()
            .find(|row| row[0].as_str() == Some("textarea"))
            .expect("a textarea row");
        let start = ComputedStyle::initial().derive(|fields| fields.display = Display::Contents);
        let style = adjusted(&start);
        assert_eq!(
            style.display,
            display_named(recorded[1].as_str().expect("a display value"))
        );
        assert_eq!(style.display, Display::None);
        assert_eq!(
            (style.overflow_x, style.overflow_y),
            (Overflow::Auto, Overflow::Auto)
        );
    }

    /// Every pair of `overflow` values, beside a box: `visible` is `auto`,
    /// and `clip` is `hidden` unless both axes are `clip`.
    #[test]
    fn every_pair_scrolls_unless_both_axes_clip() {
        for x in OVERFLOWS {
            for y in OVERFLOWS {
                let start = ComputedStyle::initial().derive(|fields| {
                    fields.display = Display::Block;
                    fields.overflow_x = x;
                    fields.overflow_y = y;
                });
                let style = adjusted(&start);
                let pair = (style.overflow_x, style.overflow_y);
                assert!(!matches!(pair.0, Overflow::Visible), "{x:?} {y:?}");
                assert!(!matches!(pair.1, Overflow::Visible), "{x:?} {y:?}");
                if (x, y) == (Overflow::Clip, Overflow::Clip) {
                    assert_eq!(pair, (Overflow::Clip, Overflow::Clip));
                } else {
                    assert!(
                        pair.0 != Overflow::Clip && pair.1 != Overflow::Clip,
                        "{x:?} {y:?}"
                    );
                }
                for (before, after) in [(x, pair.0), (y, pair.1)] {
                    if matches!(before, Overflow::Hidden | Overflow::Scroll | Overflow::Auto) {
                        assert_eq!(after, before, "{x:?} {y:?}");
                    }
                }
            }
        }
    }

    /// Only `inline` and `contents` change among `display` values.
    #[test]
    fn only_inline_and_contents_change_display() {
        for display in [
            Display::None,
            Display::Inline,
            Display::Block,
            Display::InlineBlock,
            Display::Flex,
            Display::InlineFlex,
            Display::Grid,
            Display::InlineGrid,
            Display::FlowRoot,
            Display::Table,
            Display::ListItem,
            Display::Contents,
        ] {
            let start = ComputedStyle::initial().derive(|fields| fields.display = display);
            let expected = match display {
                Display::Inline => Display::InlineBlock,
                Display::Contents => Display::None,
                other => other,
            };
            assert_eq!(adjusted(&start).display, expected, "{display:?}");
        }
    }

    /// No field other than the two overflow axes and `display` changes, and
    /// a style already adjusted stays as it is.
    #[test]
    fn other_fields_stay_and_adjusting_again_changes_nothing() {
        let start = ComputedStyle::initial().derive(|fields| {
            fields.display = Display::Contents;
            fields.overflow_x = Overflow::Visible;
            fields.overflow_y = Overflow::Clip;
            fields.overflow_clip_margin = 3.0;
            fields.original_display = Some(Display::Inline);
        });
        let once = adjusted(&start);
        let expected = start.derive(|fields| {
            fields.display = Display::None;
            fields.overflow_x = Overflow::Auto;
            fields.overflow_y = Overflow::Hidden;
        });
        assert_eq!(once, expected);
        assert_eq!(adjusted(&once), once);
        let hidden = ComputedStyle::initial().derive(|fields| fields.display = Display::None);
        assert_eq!(adjusted(&hidden), hidden);
        let settled = ComputedStyle::initial().derive(|fields| {
            fields.display = Display::InlineBlock;
            fields.overflow_x = Overflow::Auto;
            fields.overflow_y = Overflow::Scroll;
        });
        assert_eq!(adjusted(&settled), settled);
    }
}
