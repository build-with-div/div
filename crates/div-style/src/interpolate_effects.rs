//! Interpolation of `translate`, `rotate`, `scale`, filters, positions and
//! sizes of backgrounds, masks and replaced content, the shapes of
//! `clip-path`, `clip`, `perspective`, grid tracks, `aspect-ratio`,
//! `caret-color`, `accent-color`, the axes of a variable font, and the step
//! of `display` that keeps an element drawn. Each function returns `None` for
//! values that do not interpolate and change in one step.

use div_geometry::Length;

use crate::clip_path::rest_of;
use crate::interpolate_css::{blend_color as color, blend_length, blend_number as number};
use crate::{
    AspectRatio, BackgroundPosition, BackgroundSize, ClipRect, ClipShape, Color, Display,
    FilterOperation, FontVariation, FontVariationList, GridTrackBreadth, GridTrackComponent,
    GridTrackList, GridTrackSize, LengthValue, ObjectPosition, RadialGradientSize,
    RendererStyleValue as R, Rotate, Scale, StyleColor, StyleProperty as P, StyleValue,
    SvgReference, Translate, TypographyValue,
};

fn length(from: Length, to: Length, progress: f64) -> Option<Length> {
    let blended = blend_length(from, to, progress)?;
    // A sum without pixels is the percentage it holds.
    let whole = blended.is_calculated() && blended.tree().is_none() && blended.calc_offset() == 0.0;
    Some(if whole {
        Length::percent(blended.value())
    } else {
        blended
    })
}

/// `translate`: `none` is a move by nothing (CSS Transforms 2).
fn translate(
    from: &Option<Translate>,
    to: &Option<Translate>,
    progress: f64,
) -> Option<Option<Translate>> {
    let still = Translate {
        x: Length::px(0.0),
        y: Length::px(0.0),
        z: 0.0,
    };
    if from.is_none() && to.is_none() {
        return None;
    }
    let (from, to) = (from.unwrap_or(still), to.unwrap_or(still));
    Some(Some(Translate {
        x: length(from.x, to.x, progress)?,
        y: length(from.y, to.y, progress)?,
        z: number(from.z, to.z, progress),
    }))
}

/// `scale`: `none` is a factor of one on every axis.
fn scale(from: &Option<Scale>, to: &Option<Scale>, progress: f64) -> Option<Option<Scale>> {
    if from.is_none() && to.is_none() {
        return None;
    }
    let one = Scale([1.0; 3]);
    let (from, to) = (from.unwrap_or(one).0, to.unwrap_or(one).0);
    Some(Some(Scale(std::array::from_fn(|axis| {
        number(from[axis], to[axis], progress)
    }))))
}

/// A direction of length one; `None` for no direction.
fn unit(axis: [f32; 3]) -> Option<[f64; 3]> {
    let axis = axis.map(f64::from);
    let size = axis.iter().map(|value| value * value).sum::<f64>().sqrt();
    (size > 0.0).then(|| axis.map(|value| value / size))
}

/// The turn as a unit quaternion `[x, y, z, w]`.
fn quaternion(axis: [f64; 3], degrees: f32) -> [f64; 4] {
    let half = f64::from(degrees).to_radians() / 2.0;
    let [x, y, z] = axis.map(|value| value * half.sin());
    [x, y, z, half.cos()]
}

/// `rotate`: `none` is a turn of nothing about the other value's axis. Turns
/// about one axis interpolate their angles, others go the shortest way on
/// the sphere of quaternions (CSS Transforms 2).
fn rotate(from: &Option<Rotate>, to: &Option<Rotate>, progress: f64) -> Option<Option<Rotate>> {
    let still = |axis| Rotate { axis, degrees: 0.0 };
    let (from, to) = match (from, to) {
        (None, None) => return None,
        (Some(from), Some(to)) => (*from, *to),
        (Some(from), None) => (*from, still(from.axis)),
        (None, Some(to)) => (still(to.axis), *to),
    };
    let degrees = number(from.degrees, to.degrees, progress);
    let (Some(a), Some(b)) = (unit(from.axis), unit(to.axis)) else {
        // A turn about no axis turns nothing.
        return Some(Some(Rotate {
            axis: to.axis,
            degrees,
        }));
    };
    // A turn by nothing has every axis.
    let axis = if from.degrees == 0.0 {
        to.axis
    } else {
        from.axis
    };
    let one_axis = a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6);
    if one_axis || from.degrees == 0.0 || to.degrees == 0.0 {
        return Some(Some(Rotate { axis, degrees }));
    }
    let (a, mut b) = (quaternion(a, from.degrees), quaternion(b, to.degrees));
    let mut cosine: f64 = a.iter().zip(b).map(|(a, b)| a * b).sum();
    if cosine < 0.0 {
        b = b.map(|value| -value);
        cosine = -cosine;
    }
    let angle = cosine.min(1.0).acos();
    let (keep, take) = if angle.sin() < 1e-6 {
        (1.0 - progress, progress)
    } else {
        (
            ((1.0 - progress) * angle).sin() / angle.sin(),
            (progress * angle).sin() / angle.sin(),
        )
    };
    let [x, y, z, w]: [f64; 4] = std::array::from_fn(|index| a[index] * keep + b[index] * take);
    let size = (x * x + y * y + z * z).sqrt();
    if size < 1e-12 {
        return Some(Some(still(to.axis)));
    }
    Some(Some(Rotate {
        axis: [x, y, z].map(|value| (value / size) as f32),
        degrees: (2.0 * size.atan2(w)).to_degrees() as f32,
    }))
}

/// The function that changes nothing, of the same kind.
fn without_effect(operation: &FilterOperation) -> FilterOperation {
    use FilterOperation as F;
    match operation {
        F::Blur(_) => F::Blur(0.0),
        F::Brightness(_) => F::Brightness(1.0),
        F::Contrast(_) => F::Contrast(1.0),
        F::Grayscale(_) => F::Grayscale(0.0),
        F::HueRotate(_) => F::HueRotate(0.0),
        F::Invert(_) => F::Invert(0.0),
        F::Opacity(_) => F::Opacity(1.0),
        F::Saturate(_) => F::Saturate(1.0),
        F::Sepia(_) => F::Sepia(0.0),
        F::DropShadow { .. } => F::DropShadow {
            x: 0.0,
            y: 0.0,
            blur: 0.0,
            color: Color::TRANSPARENT,
        },
    }
}

/// `filter` and `backdrop-filter` (Filter Effects 1, "Interpolation of
/// Filters"): function by function while the lists hold the same ones; what
/// only the longer list has starts from no effect.
fn filters(
    from: &[FilterOperation],
    to: &[FilterOperation],
    progress: f64,
) -> Option<Vec<FilterOperation>> {
    use FilterOperation as F;
    if from.is_empty() && to.is_empty() {
        return None;
    }
    let least = |a: f32, b: f32| number(a, b, progress).max(0.0);
    let share = |a: f32, b: f32| number(a, b, progress).clamp(0.0, 1.0);
    (0..from.len().max(to.len()))
        .map(|index| {
            let (a, b) = match (from.get(index), to.get(index)) {
                (Some(a), Some(b)) => (*a, *b),
                (Some(a), None) => (*a, without_effect(a)),
                (None, Some(b)) => (without_effect(b), *b),
                (None, None) => return None,
            };
            Some(match (a, b) {
                (F::Blur(a), F::Blur(b)) => F::Blur(least(a, b)),
                (F::Brightness(a), F::Brightness(b)) => F::Brightness(least(a, b)),
                (F::Contrast(a), F::Contrast(b)) => F::Contrast(least(a, b)),
                (F::Grayscale(a), F::Grayscale(b)) => F::Grayscale(share(a, b)),
                (F::HueRotate(a), F::HueRotate(b)) => F::HueRotate(number(a, b, progress)),
                (F::Invert(a), F::Invert(b)) => F::Invert(share(a, b)),
                (F::Opacity(a), F::Opacity(b)) => F::Opacity(share(a, b)),
                (F::Saturate(a), F::Saturate(b)) => F::Saturate(least(a, b)),
                (F::Sepia(a), F::Sepia(b)) => F::Sepia(share(a, b)),
                (
                    F::DropShadow {
                        x: from_x,
                        y: from_y,
                        blur: from_blur,
                        color: from_color,
                    },
                    F::DropShadow {
                        x,
                        y,
                        blur,
                        color: to_color,
                    },
                ) => F::DropShadow {
                    x: number(from_x, x, progress),
                    y: number(from_y, y, progress),
                    blur: least(from_blur, blur),
                    color: color(from_color, to_color, progress),
                },
                _ => return None,
            })
        })
        .collect()
}

/// The position as the length from the start edge that it is short for.
fn offset(position: BackgroundPosition) -> Option<Length> {
    match position {
        BackgroundPosition::Percent(value) => Some(Length::percent(value)),
        BackgroundPosition::Length(offset) | BackgroundPosition::Edge { end: false, offset } => {
            Some(offset)
        }
        BackgroundPosition::Edge { end: true, offset } => rest_of(&[offset]),
    }
}

fn position(
    from: BackgroundPosition,
    to: BackgroundPosition,
    progress: f64,
) -> Option<BackgroundPosition> {
    let blended = length(offset(from)?, offset(to)?, progress)?;
    Some(if blended.is_percent() {
        BackgroundPosition::Percent(blended.value())
    } else {
        BackgroundPosition::Length(blended)
    })
}

fn center(
    from: (BackgroundPosition, BackgroundPosition),
    to: (BackgroundPosition, BackgroundPosition),
    progress: f64,
) -> Option<(BackgroundPosition, BackgroundPosition)> {
    Some((
        position(from.0, to.0, progress)?,
        position(from.1, to.1, progress)?,
    ))
}

/// The most items a repeated list may grow to.
const LONGEST_LIST: usize = 1024;

/// A "repeatable list" (Web Animations 1): both lists repeat
/// until they are equally long.
fn repeated<T>(from: &[T], to: &[T], item: impl Fn(&T, &T) -> Option<T>) -> Option<Vec<T>> {
    if from.is_empty() || to.is_empty() {
        return None;
    }
    let (mut a, mut b) = (from.len(), to.len());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    let count = from.len() / a * to.len();
    if count > LONGEST_LIST {
        return None;
    }
    (0..count)
        .map(|index| item(&from[index % from.len()], &to[index % to.len()]))
        .collect()
}

fn not_negative(value: Length) -> Length {
    if value.is_fixed() {
        Length::px(value.value().max(0.0))
    } else if value.is_percent() {
        Length::percent(value.value().max(0.0))
    } else {
        value
    }
}

/// Two sizes in lengths; a side is `auto` in both or in neither. The keywords
/// step, even one that stays the same (`visual-effects-v1`, `motion`).
fn size(from: &BackgroundSize, to: &BackgroundSize, progress: f64) -> Option<BackgroundSize> {
    use BackgroundSize as S;
    let sides = |size: &S| match size {
        S::Explicit(width, height) => Some((*width, *height)),
        S::Auto | S::Cover | S::Contain => None,
    };
    let side = |from: Length, to: Length| match (from.is_auto(), to.is_auto()) {
        (true, true) => Some(from),
        (false, false) => length(from, to, progress).map(not_negative),
        _ => None,
    };
    let (from, to) = (sides(from)?, sides(to)?);
    Some(S::Explicit(side(from.0, to.0)?, side(from.1, to.1)?))
}

fn radius(
    from: &RadialGradientSize,
    to: &RadialGradientSize,
    progress: f64,
) -> Option<RadialGradientSize> {
    match (from, to) {
        (RadialGradientSize::Explicit(a, b), RadialGradientSize::Explicit(c, d)) => {
            Some(RadialGradientSize::Explicit(
                not_negative(length(*a, *c, progress)?),
                not_negative(length(*b, *d, progress)?),
            ))
        }
        _ => None,
    }
}

/// Two basic shapes of one kind (CSS Shapes 1, "Interpolation of Basic
/// Shapes"). `rect()` and `xywh()` are read as `inset()` already.
fn shape(from: &ClipShape, to: &ClipShape, progress: f64) -> Option<ClipShape> {
    use ClipShape as S;
    let pair = |from: (Length, Length), to: (Length, Length)| {
        Some((
            length(from.0, to.0, progress)?,
            length(from.1, to.1, progress)?,
        ))
    };
    Some(match (from, to) {
        (
            S::Inset {
                offsets: from,
                radii: from_radii,
            },
            S::Inset { offsets, radii },
        ) => {
            let mut sides = *offsets;
            for (side, from) in sides.iter_mut().zip(from) {
                *side = length(*from, *side, progress)?;
            }
            let mut corners = *radii;
            for (corner, from) in corners.iter_mut().zip(from_radii) {
                let (x, y) = pair(*from, *corner)?;
                *corner = (not_negative(x), not_negative(y));
            }
            S::Inset {
                offsets: sides,
                radii: corners,
            }
        }
        (
            S::Circle {
                radius: from,
                center: from_center,
            },
            S::Circle {
                radius: to,
                center: to_center,
            },
        ) => S::Circle {
            radius: radius(from, to, progress)?,
            center: center(*from_center, *to_center, progress)?,
        },
        (
            S::Ellipse {
                radii: from,
                center: from_center,
            },
            S::Ellipse {
                radii: to,
                center: to_center,
            },
        ) => S::Ellipse {
            radii: (
                radius(&from.0, &to.0, progress)?,
                radius(&from.1, &to.1, progress)?,
            ),
            center: center(*from_center, *to_center, progress)?,
        },
        (
            S::Polygon {
                even_odd: from_rule,
                points: from,
            },
            S::Polygon { even_odd, points },
        ) if from_rule == even_odd && from.len() == points.len() => S::Polygon {
            even_odd: *even_odd,
            points: from
                .iter()
                .zip(points)
                .map(|(from, to)| pair(*from, *to))
                .collect::<Option<_>>()?,
        },
        _ => return None,
    })
}

/// `clip`: edges that are both a length, or both `auto`.
fn clip(from: &ClipRect, to: &ClipRect, progress: f64) -> Option<ClipRect> {
    let mut edges = to.edges;
    for (edge, from) in edges.iter_mut().zip(from.edges) {
        *edge = match (from, *edge) {
            (Some(from), Some(to)) => Some(length(from, to, progress)?),
            (None, None) => None,
            _ => return None,
        };
    }
    Some(ClipRect { edges })
}

/// Track lists of the same form interpolate track by track; a track whose
/// sizes do not steps on its own (CSS Grid 2). The names of
/// the lines step, and they may stand between other tracks in each list.
fn tracks(
    from: &[GridTrackComponent],
    to: &[GridTrackComponent],
    progress: f64,
) -> Option<Vec<GridTrackComponent>> {
    use GridTrackBreadth as B;
    use GridTrackComponent as C;
    use GridTrackSize as S;
    let step = progress >= 0.5;
    let breadth = |from: &B, to: &B| match (from, to) {
        (B::Length(from), B::Length(to)) => {
            Some(B::Length(not_negative(length(*from, *to, progress)?)))
        }
        (B::Flex(from), B::Flex(to)) => Some(B::Flex(number(*from, *to, progress).max(0.0))),
        (B::FitContent(from), B::FitContent(to)) => {
            Some(B::FitContent(not_negative(length(*from, *to, progress)?)))
        }
        _ => (from == to).then_some(*from),
    };
    let sized = |from: &S, to: &S| match (from, to) {
        (S::Breadth(from), S::Breadth(to)) => breadth(from, to).map(S::Breadth),
        (
            S::MinMax { min, max },
            S::MinMax {
                min: to_min,
                max: to_max,
            },
        ) => breadth(min, to_min)
            .zip(breadth(max, to_max))
            .map(|(min, max)| S::MinMax { min, max }),
        _ => None,
    };
    let is_track = |component: &&C| !matches!(component, C::LineNames(_));
    if from.iter().filter(is_track).count() != to.iter().filter(is_track).count() {
        return None;
    }
    let mut pairs = from.iter().filter(is_track).zip(to.iter().filter(is_track));
    if step { to } else { from }
        .iter()
        .map(|component| {
            if let C::LineNames(names) = component {
                return Some(C::LineNames(names.clone()));
            }
            Some(match pairs.next()? {
                (C::Track(from), C::Track(to)) => {
                    C::Track(sized(from, to).unwrap_or(if step { *to } else { *from }))
                }
                (
                    C::Repeat {
                        repetition: from_count,
                        tracks: from,
                    },
                    C::Repeat {
                        repetition,
                        tracks: to,
                    },
                ) if from_count == repetition => C::Repeat {
                    repetition: *repetition,
                    tracks: tracks(from, to, progress)?,
                },
                _ => return None,
            })
        })
        .collect()
}

fn track_list(from: &GridTrackList, to: &GridTrackList, progress: f64) -> Option<GridTrackList> {
    match (from, to) {
        (GridTrackList::Tracks(from), GridTrackList::Tracks(to)) => {
            tracks(from, to, progress).map(GridTrackList::Tracks)
        }
        _ => None,
    }
}

/// `aspect-ratio`: two ratios move on a logarithmic scale (CSS Sizing 4); with
/// `auto` at one end only, or a side of nothing, it steps.
fn ratio(from: &AspectRatio, to: &AspectRatio, progress: f64) -> Option<AspectRatio> {
    let quotient = |of: &AspectRatio| {
        let quotient = f64::from(of.ratio.0) / f64::from(of.ratio.1);
        (quotient.is_finite() && quotient > 0.0).then_some(quotient.ln())
    };
    if from.auto_flag != to.auto_flag {
        return None;
    }
    let (from_log, to_log) = (quotient(from)?, quotient(to)?);
    Some(AspectRatio {
        ratio: (
            (from_log + (to_log - from_log) * progress).exp() as f32,
            1.0,
        ),
        auto_flag: from.auto_flag,
    })
}

/// A color that may be `auto`, which steps. `currentcolor` steps as well: it
/// is not known here.
fn optional_color(
    from: &Option<StyleColor>,
    to: &Option<StyleColor>,
    progress: f64,
) -> Option<Option<StyleColor>> {
    match (from, to) {
        (Some(StyleColor::Resolved(from)), Some(StyleColor::Resolved(to))) => {
            Some(Some(StyleColor::Resolved(color(*from, *to, progress))))
        }
        _ => None,
    }
}

/// `font-variation-settings`: lists that name the same axes, in any order
/// (CSS Fonts 4).
fn axes(from: &StyleValue, to: &StyleValue, progress: f64) -> Option<StyleValue> {
    let list = |value: &StyleValue| match value {
        StyleValue::Typography(TypographyValue::FontVariations(list)) => Some(list.0.clone()),
        StyleValue::Renderer(R::FontVariationSettings(list)) => Some(list.clone()),
        _ => None,
    };
    let (from, to) = (list(from)?, list(to)?);
    if from.is_empty() || from.len() != to.len() {
        return None;
    }
    let axes = from.iter().map(|axis| {
        let end = to.iter().find(|end| end.tag == axis.tag)?;
        Some(FontVariation {
            tag: axis.tag,
            value: number(axis.value, end.value, progress),
        })
    });
    let list = FontVariationList::new(axes.collect::<Option<Vec<_>>>()?)?;
    Some(StyleValue::Typography(TypographyValue::FontVariations(
        list,
    )))
}

/// `display` with `none` at one end: the element is there until the end of the
/// interpolation (CSS Display 4; `visual-effects-v1`, `popovers` and `motion`).
fn display(from: Display, to: Display, progress: f64) -> Option<Display> {
    let shown = match (from, to) {
        (Display::None, Display::None) => return None,
        (Display::None, shown) | (shown, Display::None) => shown,
        _ => return None,
    };
    Some(if progress >= 1.0 { to } else { shown })
}

/// `perspective`: two distances; `none` steps.
fn perspective(from: &StyleValue, to: &StyleValue, progress: f64) -> Option<StyleValue> {
    let distance = |value: &StyleValue| match value {
        StyleValue::Length(LengthValue::Computed(value))
        | StyleValue::Renderer(R::Perspective(value)) => Some(*value).filter(Length::is_fixed),
        _ => None,
    };
    let blended = length(distance(from)?, distance(to)?, progress)?;
    Some(StyleValue::Length(LengthValue::Computed(not_negative(
        blended,
    ))))
}

/// The interpolated value of a property of this module; `None` for another
/// property and for values that do not interpolate.
pub(crate) fn interpolate(
    property: P,
    from: &StyleValue,
    to: &StyleValue,
    progress: f64,
) -> Option<StyleValue> {
    if let (P::Display, StyleValue::Display(from), StyleValue::Display(to)) = (property, from, to) {
        return display(*from, *to, progress).map(StyleValue::Display);
    }
    if property == P::Perspective {
        return perspective(from, to, progress);
    }
    if property == P::FontVariationSettings {
        return axes(from, to, progress);
    }
    let (StyleValue::Renderer(from), StyleValue::Renderer(to)) = (from, to) else {
        return None;
    };
    let positions = |from: &[BackgroundPosition], to: &[BackgroundPosition]| {
        repeated(from, to, |from, to| position(*from, *to, progress))
    };
    let sizes = |from: &[BackgroundSize], to: &[BackgroundSize]| {
        repeated(from, to, |from, to| size(from, to, progress))
    };
    let value = match (from, to) {
        (R::Translate(from), R::Translate(to)) => R::Translate(translate(from, to, progress)?),
        (R::Rotate(from), R::Rotate(to)) => R::Rotate(rotate(from, to, progress)?),
        (R::Scale(from), R::Scale(to)) => R::Scale(scale(from, to, progress)?),
        (R::Filter(from), R::Filter(to)) => R::Filter(filters(from, to, progress)?),
        (R::BackdropFilter(from), R::BackdropFilter(to)) => {
            R::BackdropFilter(filters(from, to, progress)?)
        }
        (R::BackgroundPositionX(from), R::BackgroundPositionX(to)) => {
            R::BackgroundPositionX(positions(from, to)?)
        }
        (R::BackgroundPositionY(from), R::BackgroundPositionY(to)) => {
            R::BackgroundPositionY(positions(from, to)?)
        }
        (R::MaskPositions(from), R::MaskPositions(to)) => {
            R::MaskPositions(repeated(from, to, |from, to| center(*from, *to, progress))?)
        }
        (R::BackgroundSizes(from), R::BackgroundSizes(to)) => R::BackgroundSizes(sizes(from, to)?),
        (R::MaskSizes(from), R::MaskSizes(to)) => R::MaskSizes(sizes(from, to)?),
        (R::PerspectiveOrigin(from), R::PerspectiveOrigin(to)) => R::PerspectiveOrigin((
            length(from.0, to.0, progress)?,
            length(from.1, to.1, progress)?,
        )),
        (R::ObjectPosition(from), R::ObjectPosition(to)) => R::ObjectPosition(ObjectPosition {
            x: position(from.x, to.x, progress)?,
            y: position(from.y, to.y, progress)?,
        }),
        (R::ClipPath(SvgReference::Shape(from)), R::ClipPath(SvgReference::Shape(to))) => {
            R::ClipPath(SvgReference::Shape(shape(from, to, progress)?))
        }
        (R::AspectRatio(Some(from)), R::AspectRatio(Some(to))) => {
            R::AspectRatio(Some(ratio(from, to, progress)?))
        }
        (R::CaretColor(from), R::CaretColor(to)) => {
            R::CaretColor(optional_color(from, to, progress)?)
        }
        (R::AccentColor(from), R::AccentColor(to)) => {
            R::AccentColor(optional_color(from, to, progress)?)
        }
        (R::Clip(Some(from)), R::Clip(Some(to))) => R::Clip(Some(clip(from, to, progress)?)),
        (R::GridTemplateColumns(from), R::GridTemplateColumns(to)) => {
            R::GridTemplateColumns(track_list(from, to, progress)?)
        }
        (R::GridTemplateRows(from), R::GridTemplateRows(to)) => {
            R::GridTemplateRows(track_list(from, to, progress)?)
        }
        _ => return None,
    };
    Some(StyleValue::Renderer(value))
}
