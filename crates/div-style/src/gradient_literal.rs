//! `<image>` values: the six gradient functions (CSS Images 3 and 4).

use div_geometry::Length;

use crate::shorthand::{parts, Part};
use crate::value_parts::{angle_or_zero, function, length_percentage, non_negative, position};
use crate::{
    BackgroundPosition, ConicGradient, CssImage, CssLinearGradient, GradientColorSpace,
    GradientStop, GradientStopPosition, HueDirection, PolarColorSpace, RadialGradient,
    RadialGradientShape, RadialGradientSize, StyleColor,
};

/// A gradient, or the image `url()` names. That one is the element's to
/// resolve, so that the value keeps its text until then.
pub(crate) fn image(text: &str) -> Option<CssImage> {
    let (name, body) = function(text)?;
    if name == "url" {
        let url = crate::image_url::url(text).filter(|_| crate::contextual::resolving())?;
        return Some(CssImage::Raster(crate::image_url::image_for_url(&url)));
    }
    let (kind, repeating) = match name.strip_prefix("repeating-") {
        Some(kind) => (kind, true),
        None => (name.as_str(), false),
    };
    let arguments = parts(body);
    let mut groups: Vec<&[Part]> = arguments.split(|part| part.is(",")).collect();
    // The part before the stops is a direction, a shape or an interpolation
    // method, and no colour.
    let prelude = match groups.first() {
        Some(first) if stop_color(first).is_none() => groups.remove(0),
        _ => &[][..],
    };
    let (prelude, space) = interpolation(prelude)?;
    let conic = kind == "conic-gradient";
    let (stops, legacy) = stops(&groups, conic)?;
    let color_space = space.unwrap_or(if legacy {
        GradientColorSpace::Srgb
    } else {
        GradientColorSpace::Oklab
    });
    let prelude = prelude.as_slice();
    Some(match kind {
        "linear-gradient" => {
            let (angle_degrees, corner_direction) = direction(prelude)?;
            CssImage::LinearGradient(CssLinearGradient {
                angle_degrees,
                corner_direction,
                repeating,
                color_space,
                stops,
            })
        }
        "radial-gradient" => {
            let (shape, size, (center_x, center_y)) = radial(prelude)?;
            CssImage::RadialGradient(RadialGradient {
                repeating,
                color_space,
                shape,
                size,
                center_x,
                center_y,
                stops,
            })
        }
        "conic-gradient" => {
            let (prelude, (center_x, center_y)) = at(prelude)?;
            let from_degrees = match prelude {
                [] => 0.0,
                [from, angle] if from.is("from") => angle_or_zero(angle.text)?,
                _ => return None,
            };
            CssImage::ConicGradient(ConicGradient {
                from_degrees,
                center_x,
                center_y,
                repeating,
                color_space,
                stops,
            })
        }
        _ => return None,
    })
}

/// The colour a stop starts or ends with, and whether its syntax is a legacy
/// one, which interpolates in sRGB.
fn stop_color(group: &[Part]) -> Option<(StyleColor, bool)> {
    let color = |part: &Part| {
        let value = crate::property::color(part.text)
            .or_else(|| crate::property::color(&part.text.to_ascii_lowercase()))?;
        let legacy = function(part.text).is_none_or(|(name, body)| {
            matches!(name.as_str(), "rgb" | "rgba" | "hsl" | "hsla" | "hwb")
                && !body.trim_start().to_ascii_lowercase().starts_with("from ")
        });
        Some((StyleColor::Resolved(value), legacy))
    };
    color(group.first()?).or_else(|| color(group.last()?))
}

/// `in <color-space>` taken out of the prelude, wherever it stands.
fn interpolation<'a>(prelude: &[Part<'a>]) -> Option<(Vec<Part<'a>>, Option<GradientColorSpace>)> {
    let Some(at) = prelude.iter().position(|part| part.is("in")) else {
        return Some((prelude.to_vec(), None));
    };
    let space = match prelude.get(at + 1)?.text.to_ascii_lowercase().as_str() {
        "srgb" => GradientColorSpace::Srgb,
        "srgb-linear" => GradientColorSpace::SrgbLinear,
        "hsl" => GradientColorSpace::Hsl,
        "hwb" => GradientColorSpace::Hwb,
        "lab" => GradientColorSpace::Lab,
        "lch" => GradientColorSpace::Lch,
        "oklab" => GradientColorSpace::Oklab,
        "oklch" => GradientColorSpace::Oklch,
        _ => return None,
    };
    let mut end = at + 2;
    let mut space = space;
    if let [method, hue, ..] = &prelude[end..] {
        if hue.is("hue") {
            // Only a space with a hue can go round it.
            let polar = PolarColorSpace::of(space)?;
            let direction = match method.text.to_ascii_lowercase().as_str() {
                "shorter" => None,
                "longer" => Some(HueDirection::Longer),
                "increasing" => Some(HueDirection::Increasing),
                "decreasing" => Some(HueDirection::Decreasing),
                _ => return None,
            };
            if let Some(direction) = direction {
                space = GradientColorSpace::Around(polar, direction);
            }
            end += 2;
        }
    }
    let rest = prelude[..at]
        .iter()
        .chain(&prelude[end..])
        .copied()
        .collect();
    Some((rest, Some(space)))
}

/// `<angle> | to <side-or-corner>`, `to bottom` when it is left out.
#[allow(clippy::type_complexity)]
fn direction(prelude: &[Part]) -> Option<(f32, Option<(f32, f32)>)> {
    match prelude {
        [] => Some((180.0, None)),
        [angle] => angle_or_zero(angle.text).map(|angle| (angle, None)),
        [to, sides @ ..] if to.is("to") => {
            let (mut x, mut y) = (0.0, 0.0);
            for side in sides {
                let (axis, value) = if side.is("left") {
                    (&mut x, -1.0)
                } else if side.is("right") {
                    (&mut x, 1.0)
                } else if side.is("top") {
                    (&mut y, -1.0)
                } else if side.is("bottom") {
                    (&mut y, 1.0)
                } else {
                    return None;
                };
                if *axis != 0.0 {
                    return None;
                }
                *axis = value;
            }
            match (x, y) {
                (0.0, 0.0) => None,
                (0.0, y) => Some((if y < 0.0 { 0.0 } else { 180.0 }, None)),
                (x, 0.0) => Some((if x < 0.0 { 270.0 } else { 90.0 }, None)),
                corner => Some((0.0, Some(corner))),
            }
        }
        _ => None,
    }
}

/// `at <position>` at the end of a prelude, the centre when it is left out.
#[allow(clippy::type_complexity)]
fn at<'p, 'a>(
    prelude: &'p [Part<'a>],
) -> Option<(&'p [Part<'a>], (BackgroundPosition, BackgroundPosition))> {
    match prelude.iter().position(|part| part.is("at")) {
        None => Some((
            prelude,
            (BackgroundPosition::center(), BackgroundPosition::center()),
        )),
        Some(at) => Some((&prelude[..at], position(&prelude[at + 1..], false)?)),
    }
}

#[allow(clippy::type_complexity)]
fn radial(
    prelude: &[Part],
) -> Option<(
    RadialGradientShape,
    RadialGradientSize,
    (BackgroundPosition, BackgroundPosition),
)> {
    let (prelude, center) = at(prelude)?;
    let mut shape = None;
    let mut size = None;
    let mut radii: Vec<Length> = Vec::new();
    for part in prelude {
        let new_shape = if part.is("circle") {
            Some(RadialGradientShape::Circle)
        } else if part.is("ellipse") {
            Some(RadialGradientShape::Ellipse)
        } else {
            None
        };
        if let Some(new) = new_shape {
            if shape.replace(new).is_some() {
                return None;
            }
            continue;
        }
        let extent = crate::value_parts::keyword(
            part.text,
            &[
                ("closest-side", RadialGradientSize::ClosestSide),
                ("closest-corner", RadialGradientSize::ClosestCorner),
                ("farthest-side", RadialGradientSize::FarthestSide),
                ("farthest-corner", RadialGradientSize::FarthestCorner),
            ],
        );
        if let Some(extent) = extent {
            if size.replace(extent).is_some() {
                return None;
            }
            continue;
        }
        radii.push(non_negative(part.text)?);
    }
    let size = match (size, radii.as_slice()) {
        (Some(size), []) => size,
        (None, []) => RadialGradientSize::FarthestCorner,
        // One radius makes a circle, and is a length.
        (None, [radius]) if radius.is_fixed() && shape != Some(RadialGradientShape::Ellipse) => {
            shape = Some(RadialGradientShape::Circle);
            RadialGradientSize::Explicit(*radius, *radius)
        }
        (None, [x, y]) if shape != Some(RadialGradientShape::Circle) => {
            RadialGradientSize::Explicit(*x, *y)
        }
        _ => return None,
    };
    Some((shape.unwrap_or(RadialGradientShape::Ellipse), size, center))
}

/// `<color-stop-list>`: colours with up to two positions, and hints between
/// them. The second value is whether every colour has a legacy syntax.
fn stops(groups: &[&[Part]], conic: bool) -> Option<(Vec<GradientStop>, bool)> {
    let mut stops: Vec<GradientStop> = Vec::new();
    let mut legacy = true;
    let mut after_color = false;
    for (index, group) in groups.iter().enumerate() {
        let Some((color, is_legacy)) = stop_color(group) else {
            // A hint has a colour on each side.
            let [hint] = group else { return None };
            if !after_color || index + 1 == groups.len() {
                return None;
            }
            let position = match stop_position(hint.text, conic)? {
                GradientStopPosition::Percent(percent) => {
                    GradientStopPosition::HintPercent(percent)
                }
                GradientStopPosition::Px(px) => GradientStopPosition::HintPx(px),
                GradientStopPosition::Calc { percent, px } => {
                    GradientStopPosition::HintCalc { percent, px }
                }
                _ => return None,
            };
            let color = stops.last()?.color;
            stops.push(GradientStop { color, position });
            after_color = false;
            continue;
        };
        legacy &= is_legacy;
        after_color = true;
        let positions: &[Part] = if stop_color(&group[..1]).is_some() {
            &group[1..]
        } else {
            &group[..group.len() - 1]
        };
        match positions {
            [] => stops.push(GradientStop {
                color,
                position: GradientStopPosition::Auto,
            }),
            [_] | [_, _] => {
                for position in positions {
                    stops.push(GradientStop {
                        color,
                        position: stop_position(position.text, conic)?,
                    });
                }
            }
            _ => return None,
        }
    }
    if !after_color {
        return None;
    }
    // A single stop fills the gradient with its colour.
    if let [only] = stops.as_slice() {
        stops.push(only.clone());
    }
    Some((stops, legacy))
}

/// A `<length-percentage>`, or for a conic gradient an `<angle-percentage>`,
/// which is kept as a percentage of the turn.
fn stop_position(text: &str, conic: bool) -> Option<GradientStopPosition> {
    if conic {
        if let Some(angle) = angle_or_zero(text) {
            return Some(GradientStopPosition::Percent(angle / 360.0 * 100.0));
        }
        let percent = length_percentage(text)?;
        return percent
            .is_percent()
            .then_some(GradientStopPosition::Percent(percent.value()));
    }
    let length = length_percentage(text)?;
    if length.tree().is_some() {
        return None;
    }
    Some(if length.is_percent() {
        GradientStopPosition::Percent(length.value())
    } else if length.is_calculated() {
        GradientStopPosition::Calc {
            percent: length.value(),
            px: length.calc_offset(),
        }
    } else {
        GradientStopPosition::Px(length.value())
    })
}
