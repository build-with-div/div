//! Whether a box can show a resizer.
//!
//! CSS Basic User Interface 4, §4.1 "Resizing Boxes: the `resize` property":
//! `resize` applies to elements that are scroll containers, and its value
//! `none` presents no resizing mechanism. CSS Overflow 3, §3.1 decides which
//! boxes are scroll containers: those with `hidden`, `scroll` or `auto` on
//! either axis, and never those with only `visible` or `clip`.
//!
//! The Chrome 147 recordings in `tests/fidelity/fixtures/textarea-resizer-v1/`
//! agree on both platforms: a `<div>` paints a resizer and follows a drag from
//! its corner for every `resize` value but `none` when its `overflow` is
//! `hidden`, `scroll` or `auto`, and never when it is `visible` or `clip`.

use div_style::{ComputedStyle, Resize};

/// Whether the element can show a resizer: it is a scroll container (CSS
/// Overflow 3, §3.1) and its `resize` is not `none` (CSS UI 4, §4.1).
///
/// No minimum box size applies: the recordings show the resizer on boxes far
/// smaller than the resizer itself, clipped to the border box.
pub(super) fn native_textarea_can_resize(style: &ComputedStyle) -> bool {
    style.resize != Resize::None && style.is_scroll_container()
}

#[cfg(test)]
mod tests {
    use super::native_textarea_can_resize;
    use crate::painter::canvas_background_layer::oracle_fixture::{
        read_fixture, style_from_declarations, Json,
    };
    use div_style::{ComputedStyle, Overflow, Resize};
    use std::collections::{BTreeMap, BTreeSet};

    const RESIZE: [Resize; 6] = [
        Resize::None,
        Resize::Both,
        Resize::Horizontal,
        Resize::Vertical,
        Resize::Block,
        Resize::Inline,
    ];
    const OVERFLOW: [Overflow; 5] = [
        Overflow::Visible,
        Overflow::Hidden,
        Overflow::Scroll,
        Overflow::Auto,
        Overflow::Clip,
    ];

    fn style(resize: Resize, overflow_x: Overflow, overflow_y: Overflow) -> ComputedStyle {
        ComputedStyle::initial().derive(|fields| {
            fields.resize = resize;
            fields.overflow_x = overflow_x;
            fields.overflow_y = overflow_y;
        })
    }

    /// CSS Overflow 3, §3.1: `hidden`, `scroll` and `auto` make a scrollport;
    /// `visible` and `clip` do not.
    fn makes_scroll_container(overflow: Overflow) -> bool {
        matches!(
            overflow,
            Overflow::Hidden | Overflow::Scroll | Overflow::Auto
        )
    }

    /// CSS UI 4, §4.1: every keyword but `none` presents a resizing
    /// mechanism on a scroll container, whatever its axis.
    #[test]
    fn every_resize_value_but_none_resizes_a_scroll_container() {
        for resize in RESIZE {
            for overflow in OVERFLOW {
                assert_eq!(
                    native_textarea_can_resize(&style(resize, overflow, overflow)),
                    resize != Resize::None && makes_scroll_container(overflow),
                    "resize {resize:?}, overflow {overflow:?}"
                );
            }
        }
    }

    /// CSS Overflow 3, §3.1: a box is a scroll container when either axis
    /// has a scrollport, so one axis that is `visible` or `clip` does not
    /// stop the resizer when the other scrolls.
    #[test]
    fn one_scrolling_axis_makes_the_box_resizable() {
        for x in OVERFLOW {
            for y in OVERFLOW {
                assert_eq!(
                    native_textarea_can_resize(&style(Resize::Both, x, y)),
                    makes_scroll_container(x) || makes_scroll_container(y),
                    "overflow {x:?} {y:?}"
                );
                assert!(!native_textarea_can_resize(&style(Resize::None, x, y)));
            }
        }
    }

    /// The initial style has `resize: none` and `overflow: visible`.
    #[test]
    fn the_initial_style_cannot_resize() {
        assert!(!native_textarea_can_resize(&ComputedStyle::initial()));
    }

    /// The style of one recorded box, from its `style` attribute text.
    fn recorded_style(case: &Json, field: &str) -> ComputedStyle {
        let name = case.get("name").and_then(Json::as_str).unwrap_or("?");
        let text = case
            .get(field)
            .and_then(Json::as_str)
            .unwrap_or_else(|| panic!("case {name} has no `{field}`"));
        style_from_declarations(text).unwrap_or_else(|error| panic!("case {name}: {error}"))
    }

    fn text<'a>(case: &'a Json, key: &str) -> &'a str {
        case.get(key)
            .and_then(Json::as_str)
            .unwrap_or_else(|| panic!("a case has no `{key}`"))
    }

    /// `textarea-resizer-v1`, frames: a box shows a resizer when a frame of
    /// its corner differs from the frame of the same box with `resize: none`
    /// at the same size and scale. Sizes are pooled, since no minimum box
    /// size applies and a box of size 0 may have only border in its corner.
    ///
    /// A `<textarea>` with an authored `overflow: visible` is left out: the
    /// recordings show a resizer on it, although CSS Overflow 3, §3.1 makes
    /// no scroll container of `visible`. That answer comes from the control,
    /// not from the computed `overflow` this function reads, so `visible` is
    /// checked with the `<div>` boxes, which show no resizer.
    #[test]
    fn recorded_corners_show_a_resizer_exactly_when_the_style_allows_one() {
        for platform in ["linux", "windows"] {
            let oracle = read_fixture(&format!("textarea-resizer-v1/chromium-{platform}.json"));
            let cases = oracle
                .get("cases")
                .and_then(Json::as_array)
                .expect("the oracle lists its cases");
            let mut frames = BTreeMap::new();
            for case in cases {
                let key = (
                    text(case, "tag"),
                    text(case, "resize"),
                    text(case, "overflow"),
                    case.get("size").and_then(Json::as_f64).expect("size") as i64,
                );
                let by_scale = case
                    .get("frames")
                    .and_then(Json::as_object)
                    .expect("frames");
                for (scale, frame) in by_scale {
                    let pixels = frame
                        .get("pixels_sha256")
                        .and_then(Json::as_str)
                        .expect("pixels_sha256");
                    frames.insert((key, scale.as_str()), pixels);
                }
            }
            let mut shown = BTreeMap::<(&str, &str, &str), bool>::new();
            for (((tag, resize, overflow, size), scale), pixels) in &frames {
                if *resize == "none" {
                    continue;
                }
                let twin = frames
                    .get(&((*tag, "none", *overflow, *size), *scale))
                    .unwrap_or_else(|| panic!("no resize:none twin of {tag} {overflow} {size}"));
                *shown.entry((*tag, *resize, *overflow)).or_default() |= pixels != twin;
            }
            let mut checked = BTreeSet::new();
            for case in cases {
                let (tag, resize, overflow) = (
                    text(case, "tag"),
                    text(case, "resize"),
                    text(case, "overflow"),
                );
                if resize == "none" || (tag == "textarea" && overflow == "visible") {
                    continue;
                }
                let expected = shown[&(tag, resize, overflow)];
                assert_eq!(
                    native_textarea_can_resize(&recorded_style(case, "style")),
                    expected,
                    "{platform}: {}",
                    text(case, "name")
                );
                checked.insert((tag, overflow, expected));
            }
            // The oracle exercises both answers for both elements.
            for tag in ["div", "textarea"] {
                assert!(checked.iter().any(|&(t, _, answer)| t == tag && answer));
                assert!(checked.iter().any(|&(t, _, answer)| t == tag && !answer));
            }
        }
    }

    /// `textarea-resizer-v1`, drags: a press on the box's resizer followed by
    /// a drag resizes the box exactly when the style allows a resizer. Only
    /// drags that press inside the bottom-right 15 px scroll corner (the
    /// overflow-controls corner the painter resolves) and whose declarations
    /// set `overflow` themselves are used: the others depend on where the
    /// press lands or on a user-agent `overflow`.
    #[test]
    fn recorded_corner_drags_resize_exactly_when_the_style_allows_it() {
        const CORNER: f64 = 15.0;
        let numbers = |value: Option<&Json>| -> Vec<f64> {
            value
                .and_then(Json::as_array)
                .expect("an array of numbers")
                .iter()
                .map(|number| number.as_f64().expect("a number"))
                .collect()
        };
        for platform in ["linux", "windows"] {
            let oracle = read_fixture(&format!("textarea-resizer-v1/chromium-{platform}.json"));
            let drags = oracle
                .get("drags")
                .and_then(Json::as_array)
                .expect("the oracle lists its drags");
            let mut answers = BTreeSet::new();
            for drag in drags {
                let declarations = text(drag, "declarations");
                let before = numbers(drag.get("before").and_then(|b| b.get("rect")));
                let after = numbers(drag.get("after").and_then(|a| a.get("rect")));
                let press = numbers(drag.get("press"));
                let (right, bottom) = (before[0] + before[2], before[1] + before[3]);
                let on_corner = (right - CORNER..right).contains(&press[0])
                    && (bottom - CORNER..bottom).contains(&press[1]);
                if !on_corner || !declarations.contains("overflow") {
                    continue;
                }
                let resized = before != after;
                assert_eq!(
                    native_textarea_can_resize(&recorded_style(drag, "declarations")),
                    resized,
                    "{platform}: {}",
                    text(drag, "name")
                );
                answers.insert(resized);
            }
            assert_eq!(answers.len(), 2, "{platform}: both answers are recorded");
        }
    }
}
