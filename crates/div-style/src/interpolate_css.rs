//! Interpolation of compound property values, where the property's schema
//! row has no numeric kind: shadow lists, pairs of lengths and
//! `visibility`. Also whether two values can be interpolated at all, which
//! decides if a change may start a transition.

use crate::{
    AnimationColor, BoxShadow, CompositedStyleValue, InterpolationKind, LengthValue,
    RendererStyleValue as R, StyleColor, StyleProperty as P, StyleValue, SvgPaintValue, TextShadow,
    TextShadowList, TypographyValue, Visibility,
};
use div_geometry::Length;

pub(crate) fn blend_number(from: f32, to: f32, progress: f64) -> f32 {
    (f64::from(from) * (1.0 - progress) + f64::from(to) * progress) as f32
}

pub(crate) fn blend_color(from: crate::Color, to: crate::Color, progress: f64) -> crate::Color {
    AnimationColor::from_color(from)
        .interpolate(AnimationColor::from_color(to), progress)
        .resolve()
}

pub(crate) fn blend_length(from: Length, to: Length, progress: f64) -> Option<Length> {
    let typed = |value: Length| {
        CompositedStyleValue::from_style_value(StyleValue::Length(LengthValue::Computed(value)))
    };
    match typed(from)
        .interpolate(&typed(to), progress)?
        .into_style_value(P::MarginLeft)
    {
        StyleValue::Length(LengthValue::Computed(value)) => Some(value),
        _ => None,
    }
}

/// CSS Backgrounds 3, section 7.1.1: the shorter list is padded with
/// transparent, zero-length shadows whose `inset` matches the longer list;
/// a pair with different `inset` values does not interpolate.
fn box_shadows(from: &[BoxShadow], to: &[BoxShadow], progress: f64) -> Option<Vec<BoxShadow>> {
    let blank = |other: &BoxShadow| BoxShadow {
        offset_x: 0.0,
        offset_y: 0.0,
        blur_radius: 0.0,
        spread_radius: 0.0,
        color: crate::Color::TRANSPARENT,
        inset: other.inset,
    };
    (0..from.len().max(to.len()))
        .map(|index| {
            let (a, b) = match (from.get(index), to.get(index)) {
                (Some(a), Some(b)) => (a.clone(), b.clone()),
                (Some(a), None) => (a.clone(), blank(a)),
                (None, Some(b)) => (blank(b), b.clone()),
                (None, None) => return None,
            };
            (a.inset == b.inset).then(|| BoxShadow {
                offset_x: blend_number(a.offset_x, b.offset_x, progress),
                offset_y: blend_number(a.offset_y, b.offset_y, progress),
                blur_radius: blend_number(a.blur_radius, b.blur_radius, progress).max(0.0),
                spread_radius: blend_number(a.spread_radius, b.spread_radius, progress),
                color: blend_color(a.color, b.color, progress),
                inset: a.inset,
            })
        })
        .collect()
}

fn text_shadows(from: &[TextShadow], to: &[TextShadow], progress: f64) -> Vec<TextShadow> {
    let blank = || TextShadow {
        offset_x: 0.0,
        offset_y: 0.0,
        blur_radius: 0.0,
        color: crate::Color::TRANSPARENT,
    };
    (0..from.len().max(to.len()))
        .map(|index| {
            let a = from.get(index).cloned().unwrap_or_else(blank);
            let b = to.get(index).cloned().unwrap_or_else(blank);
            TextShadow {
                offset_x: blend_number(a.offset_x, b.offset_x, progress),
                offset_y: blend_number(a.offset_y, b.offset_y, progress),
                blur_radius: blend_number(a.blur_radius, b.blur_radius, progress).max(0.0),
                color: blend_color(a.color, b.color, progress),
            }
        })
        .collect()
}

/// Two colors interpolate (SVG 2, section 13.2); `currentcolor`, `none` and
/// paint servers are stepped.
/// Two colors of `fill` or `stroke`. With `currentcolor` the result depends
/// on the element's `color`, which is known only where it is applied.
fn svg_paint(
    from: &SvgPaintValue,
    to: &SvgPaintValue,
    progress: f64,
    paint: impl Fn(SvgPaintValue) -> R,
) -> Option<StyleValue> {
    let (SvgPaintValue::Color(from), SvgPaintValue::Color(to)) = (from, to) else {
        return None;
    };
    if let (StyleColor::Resolved(from), StyleColor::Resolved(to)) = (from, to) {
        let color = StyleColor::Resolved(blend_color(*from, *to, progress));
        return Some(StyleValue::Renderer(paint(SvgPaintValue::Color(color))));
    }
    let typed = |color: &StyleColor| {
        CompositedStyleValue::from_style_value(StyleValue::Typography(TypographyValue::StyleColor(
            *color,
        )))
    };
    let blended = typed(from).interpolate(&typed(to), progress)?;
    Some(blended.into_style_value(P::TextDecorationColor))
}

/// `visibility` stays `visible` while an interpolation with `visible` runs
/// (CSS Display 4, appendix on animating visibility).
fn visibility(from: Visibility, to: Visibility, progress: f64) -> Option<Visibility> {
    if from != Visibility::Visible && to != Visibility::Visible {
        return None;
    }
    Some(if progress <= 0.0 {
        from
    } else if progress >= 1.0 {
        to
    } else {
        Visibility::Visible
    })
}

/// The interpolated value of a property whose schema kind is discrete but
/// whose values interpolate; `None` when they do not.
#[doc(hidden)]
pub fn interpolate_compound(
    property: P,
    from: &StyleValue,
    to: &StyleValue,
    progress: f64,
) -> Option<StyleValue> {
    if let Some(value) = crate::interpolate_effects::interpolate(property, from, to, progress) {
        return Some(value);
    }
    let renderer = |value| Some(StyleValue::Renderer(value));
    match (property, from, to) {
        (
            P::BoxShadow,
            StyleValue::Renderer(R::BoxShadow(from)),
            StyleValue::Renderer(R::BoxShadow(to)),
        ) => renderer(R::BoxShadow(box_shadows(from, to, progress)?)),
        (
            P::TextShadow,
            StyleValue::Typography(TypographyValue::TextShadows(from)),
            StyleValue::Typography(TypographyValue::TextShadows(to)),
        ) => Some(StyleValue::Typography(TypographyValue::TextShadows(
            TextShadowList(text_shadows(&from.0, &to.0, progress)),
        ))),
        (
            P::TransformOrigin,
            StyleValue::Renderer(R::TransformOrigin(from)),
            StyleValue::Renderer(R::TransformOrigin(to)),
        ) => renderer(R::TransformOrigin((
            blend_length(from.0.clone(), to.0.clone(), progress)?,
            blend_length(from.1.clone(), to.1.clone(), progress)?,
        ))),
        (
            P::Visibility,
            StyleValue::Renderer(R::Visibility(from)),
            StyleValue::Renderer(R::Visibility(to)),
        ) => renderer(R::Visibility(visibility(*from, *to, progress)?)),
        (P::Fill, StyleValue::Renderer(R::Fill(from)), StyleValue::Renderer(R::Fill(to))) => {
            svg_paint(from, to, progress, R::Fill)
        }
        (P::Stroke, StyleValue::Renderer(R::Stroke(from)), StyleValue::Renderer(R::Stroke(to))) => {
            svg_paint(from, to, progress, R::Stroke)
        }
        (
            P::StrokeDasharray,
            StyleValue::Renderer(R::StrokeDasharray(from)),
            StyleValue::Renderer(R::StrokeDasharray(to)),
        ) => renderer(R::StrokeDasharray(from.interpolate(to, |from, to| {
            let blended = crate::interpolate(
                P::StrokeDashoffset,
                &StyleValue::Length(from),
                &StyleValue::Length(to),
                progress,
            );
            match blended {
                Some(StyleValue::Length(length)) => Some(length),
                _ => None,
            }
        })?)),
        _ => None,
    }
}

/// Whether `from` and `to` interpolate, so that a change between them starts
/// a transition without `transition-behavior: allow-discrete`.
#[doc(hidden)]
pub fn interpolable(property: P, from: &StyleValue, to: &StyleValue) -> bool {
    if property == P::Display {
        return false;
    }
    if interpolate_compound(property, from, to, 0.25).is_some() {
        return true;
    }
    if property.metadata().interpolation == InterpolationKind::Discrete {
        return false;
    }
    match (from, to) {
        (StyleValue::Transform(_), StyleValue::Transform(_))
        | (StyleValue::Number(_), StyleValue::Number(_))
        | (StyleValue::Integer(_), StyleValue::Integer(_))
        | (StyleValue::FontWeight(_), StyleValue::FontWeight(_))
        | (StyleValue::Color(_), StyleValue::Color(_)) => return true,
        _ => {}
    }
    let typed = |value: &StyleValue| {
        CompositedStyleValue::from_style_value_for_property(property, value.clone())
    };
    if typed(from).interpolate(&typed(to), 0.25).is_some() {
        return true;
    }
    // A discrete step holds one end on each side of the middle.
    crate::interpolate(property, from, to, 0.25).is_some_and(|value| value != *from)
}
