//! Interpolation of values with parts. What Chromium 147 gives for whole
//! declarations is in `visual-effects-v1` (`motion`, `tracks`); these tests
//! hold the rules around it: values outside 0 to 1, lists of different
//! lengths and values that step.

use div_style::{interpolate_compound, parse_literal, StyleProperty as P, StyleValue};

fn value(property: P, text: &str) -> StyleValue {
    parse_literal(property, text).unwrap_or_else(|error| panic!("{text}: {error}"))
}

fn between(property: P, from: &str, to: &str, progress: f64) -> Option<StyleValue> {
    interpolate_compound(
        property,
        &value(property, from),
        &value(property, to),
        progress,
    )
}

#[test]
fn an_overshooting_curve_leaves_the_range_only_where_it_may() {
    for (property, from, to, progress, expected) in [
        (P::Translate, "0px", "10px", 1.5, "15px"),
        (P::Translate, "0px", "10px", -0.5, "-5px"),
        (P::Scale, "1", "2", -2.0, "-1"),
        // Filter Effects 1: a negative amount or radius is invalid.
        (P::Filter, "blur(0px)", "blur(4px)", -0.5, "blur(0px)"),
        (
            P::Filter,
            "brightness(1)",
            "brightness(3)",
            -1.0,
            "brightness(0)",
        ),
        (P::Filter, "opacity(0.5)", "opacity(1)", 1.5, "opacity(1)"),
        // CSS Backgrounds 3: a size is not negative.
        (P::BackgroundSizes, "0px 0px", "10px 10px", -1.0, "0px 0px"),
        (
            P::ClipPath,
            "circle(0px)",
            "circle(10px)",
            -1.0,
            "circle(0px)",
        ),
    ] {
        assert_eq!(
            between(property, from, to, progress),
            Some(value(property, expected)),
            "{property:?}: {from} to {to} at {progress}"
        );
    }
}

/// Web Animations 1, "repeatable list".
#[test]
fn lists_repeat_to_their_least_common_length() {
    for (property, from, to, expected) in [
        (
            P::BackgroundPositionX,
            "0px, 10px",
            "10px, 20px, 30px",
            "5px, 15px, 15px, 10px, 10px, 20px",
        ),
        (
            P::BackgroundSizes,
            "10px 10px",
            "20px 20px, 30px 10px",
            "15px 15px, 20px 10px",
        ),
    ] {
        assert_eq!(
            between(property, from, to, 0.5),
            Some(value(property, expected)),
            "{property:?}"
        );
    }
}

#[test]
fn values_of_different_kinds_step() {
    for (property, from, to) in [
        (P::BackgroundSizes, "auto", "10px 10px"),
        (P::BackgroundSizes, "cover", "contain"),
        (P::ClipPath, "circle(10px)", "inset(10px)"),
        (P::ClipPath, "none", "inset(10px)"),
        (P::Clip, "auto", "rect(0, 0, 0, 0)"),
        (P::Clip, "rect(auto, 0, 0, 0)", "rect(0, 0, 0, 0)"),
        (P::Perspective, "none", "100px"),
        (P::GridTemplateColumns, "10px", "10px 20px"),
        (P::Filter, "blur(1px) invert(1)", "invert(1) blur(1px)"),
        (P::Display, "block", "flex"),
    ] {
        assert_eq!(
            between(property, from, to, 0.5),
            None,
            "{property:?}: {from} to {to}"
        );
    }
}

/// CSS Transforms 2: about one axis the angles interpolate, also past a full
/// turn; `none` takes the axis of the other end.
#[test]
fn turns_about_one_axis_keep_their_direction() {
    for (from, to, expected) in [
        ("none", "720deg", "360deg"),
        ("y 0deg", "y 90deg", "y 45deg"),
        ("none", "x 40deg", "x 20deg"),
    ] {
        assert_eq!(
            between(P::Rotate, from, to, 0.5),
            Some(value(P::Rotate, expected)),
            "{from} to {to}"
        );
    }
}
