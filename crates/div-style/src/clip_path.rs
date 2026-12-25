//! `clip-path` with a basic shape (CSS Shapes 1).

use div_geometry::Length;

use crate::shorthand::{parts, Part};
use crate::value_parts::{comma_list, function, length_percentage, non_negative, position};
use crate::{BackgroundPosition, RadialGradientSize};

/// A basic shape. Percentages are of the border box.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum ClipShape {
    /// `inset()`: offsets from the top, right, bottom and left, and the radii
    /// of the corners from the top left clockwise.
    Inset {
        /// Top, right, bottom, left.
        offsets: [Length; 4],
        /// Horizontal and vertical radius of each corner.
        radii: [(Length, Length); 4],
    },
    /// `circle()`.
    Circle {
        /// A side or an explicit radius.
        radius: RadialGradientSize,
        /// Its centre.
        center: (BackgroundPosition, BackgroundPosition),
    },
    /// `ellipse()`.
    Ellipse {
        /// A side or an explicit radius for each axis.
        radii: (RadialGradientSize, RadialGradientSize),
        /// Its centre.
        center: (BackgroundPosition, BackgroundPosition),
    },
    /// `polygon()`.
    Polygon {
        /// Whether the fill rule is `evenodd`.
        even_odd: bool,
        /// Its corners.
        points: Vec<(Length, Length)>,
    },
    /// `path()`: an SVG path from the box's corner.
    Path {
        /// Whether the fill rule is `evenodd`.
        even_odd: bool,
        /// The path data, in CSS pixels.
        data: String,
        /// Pixels of the used style per CSS pixel.
        scale: f32,
    },
    /// A box alone, with its rounded corners.
    Box(crate::BackgroundClip),
}

/// `none | <basic-shape>`.
pub(crate) fn literal(input: &str) -> Option<Option<ClipShape>> {
    if input.eq_ignore_ascii_case("none") {
        return Some(None);
    }
    let all = parts(input);
    let area = |part: &Part| {
        crate::value_parts::keyword(
            part.text,
            &[
                ("border-box", crate::BackgroundClip::BorderBox),
                ("padding-box", crate::BackgroundClip::PaddingBox),
                ("content-box", crate::BackgroundClip::ContentBox),
                ("stroke-box", crate::BackgroundClip::BorderBox),
                ("view-box", crate::BackgroundClip::BorderBox),
                ("fill-box", crate::BackgroundClip::ContentBox),
            ],
        )
    };
    if let [part] = all.as_slice() {
        if let Some(area) = area(part) {
            return Some(Some(ClipShape::Box(area)));
        }
    }
    let shape = match all.as_slice() {
        [shape] => shape,
        // The default reference box.
        [shape, area] if area.is("border-box") => shape,
        _ => return None,
    };
    let (name, body) = function(shape.text)?;
    let arguments = parts(body);
    Some(Some(match name.as_str() {
        "path" => {
            let (even_odd, data) = match arguments.as_slice() {
                [data] => (false, data),
                [rule, comma, data] if comma.is(",") && rule.is("nonzero") => (false, data),
                [rule, comma, data] if comma.is(",") && rule.is("evenodd") => (true, data),
                _ => return None,
            };
            let data = data.is_string().then(|| data.decoded())?;
            // Path data starts with a move.
            let known = |c: char| "MmLlHhVvCcSsQqTtAaZzeE.,+-".contains(c);
            if !data.trim_start().starts_with(['M', 'm'])
                || !data
                    .chars()
                    .all(|c| known(c) || c.is_ascii_digit() || c.is_ascii_whitespace())
            {
                return None;
            }
            ClipShape::Path {
                even_odd,
                data,
                scale: 1.0,
            }
        }
        "inset" => inset(&arguments)?,
        "circle" => {
            let (radius, center) = at(&arguments)?;
            ClipShape::Circle {
                radius: match radius {
                    [] => RadialGradientSize::ClosestSide,
                    [radius] => side(radius)?,
                    _ => return None,
                },
                center,
            }
        }
        "ellipse" => {
            let (radii, center) = at(&arguments)?;
            ClipShape::Ellipse {
                radii: match radii {
                    [] => (
                        RadialGradientSize::ClosestSide,
                        RadialGradientSize::ClosestSide,
                    ),
                    [x, y] => (side(x)?, side(y)?),
                    _ => return None,
                },
                center,
            }
        }
        "polygon" => {
            let mut groups = comma_list(&arguments)?;
            let rule = match groups[0] {
                [rule] if rule.is("evenodd") => Some(true),
                [rule] if rule.is("nonzero") => Some(false),
                _ => None,
            };
            if rule.is_some() {
                groups.remove(0);
            }
            let points = groups
                .into_iter()
                .map(|point| match point {
                    [x, y] => Some((length_percentage(x.text)?, length_percentage(y.text)?)),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?;
            if points.is_empty() {
                return None;
            }
            ClipShape::Polygon {
                even_odd: rule.unwrap_or(false),
                points,
            }
        }
        _ => return None,
    }))
}

/// A radius: a side, or a length-percentage held in both axes.
fn side(part: &Part) -> Option<RadialGradientSize> {
    if part.is("closest-side") {
        return Some(RadialGradientSize::ClosestSide);
    }
    if part.is("farthest-side") {
        return Some(RadialGradientSize::FarthestSide);
    }
    non_negative(part.text).map(|radius| RadialGradientSize::Explicit(radius, radius))
}

#[allow(clippy::type_complexity)]
fn at<'p, 'a>(
    arguments: &'p [Part<'a>],
) -> Option<(&'p [Part<'a>], (BackgroundPosition, BackgroundPosition))> {
    match arguments.iter().position(|part| part.is("at")) {
        None => Some((
            arguments,
            (BackgroundPosition::center(), BackgroundPosition::center()),
        )),
        Some(at) => Some((&arguments[..at], position(&arguments[at + 1..], false)?)),
    }
}

/// `<length-percentage>{1,4} [ round <border-radius> ]?`
fn inset(arguments: &[Part]) -> Option<ClipShape> {
    let round = arguments.iter().position(|part| part.is("round"));
    let offsets = four(&arguments[..round.unwrap_or(arguments.len())], |part| {
        length_percentage(part.text)
    })?;
    let radii = match round {
        None => [(Length::zero(), Length::zero()); 4],
        Some(round) => {
            let radii = &arguments[round + 1..];
            let slash = radii.iter().position(|part| part.is("/"));
            let read = |parts: &[Part]| four(parts, |part| non_negative(part.text));
            let x = read(&radii[..slash.unwrap_or(radii.len())])?;
            let y = match slash {
                None => x,
                Some(slash) => read(&radii[slash + 1..])?,
            };
            std::array::from_fn(|corner| (x[corner], y[corner]))
        }
    };
    Some(ClipShape::Inset { offsets, radii })
}

/// One to four values; a missing one copies the opposite one.
fn four(parts: &[Part], read: impl Fn(&Part) -> Option<Length>) -> Option<[Length; 4]> {
    let values = parts.iter().map(read).collect::<Option<Vec<_>>>()?;
    Some(match *values.as_slice() {
        [all] => [all; 4],
        [one, two] => [one, two, one, two],
        [one, two, three] => [one, two, three, two],
        [one, two, three, four] => [one, two, three, four],
        _ => return None,
    })
}

impl ClipShape {
    /// The shape with its lengths multiplied by `zoom`.
    pub(crate) fn zoomed(&self, zoom: f64) -> Self {
        let length = |value: Length| crate::zoomed_length(value, zoom);
        let position = |value: BackgroundPosition| match value {
            BackgroundPosition::Length(value) => BackgroundPosition::Length(length(value)),
            BackgroundPosition::Edge { end, offset } => BackgroundPosition::Edge {
                end,
                offset: length(offset),
            },
            percent => percent,
        };
        let size = |value: &RadialGradientSize| match value {
            RadialGradientSize::Explicit(x, y) => {
                RadialGradientSize::Explicit(length(*x), length(*y))
            }
            side => side.clone(),
        };
        let pair = |(x, y): (Length, Length)| (length(x), length(y));
        let center_of =
            |(x, y): (BackgroundPosition, BackgroundPosition)| (position(x), position(y));
        match self {
            Self::Inset { offsets, radii } => Self::Inset {
                offsets: offsets.map(length),
                radii: radii.map(pair),
            },
            Self::Circle { radius, center } => Self::Circle {
                radius: size(radius),
                center: center_of(*center),
            },
            Self::Ellipse { radii, center } => Self::Ellipse {
                radii: (size(&radii.0), size(&radii.1)),
                center: center_of(*center),
            },
            Self::Polygon { even_odd, points } => Self::Polygon {
                even_odd: *even_odd,
                points: points.iter().copied().map(pair).collect(),
            },
            Self::Path {
                even_odd,
                data,
                scale,
            } => Self::Path {
                even_odd: *even_odd,
                data: data.clone(),
                scale: (f64::from(*scale) * zoom) as f32,
            },
            Self::Box(area) => Self::Box(*area),
        }
    }
}
