//! The `clip` property (CSS Masking 1, "The deprecated clip property").
//!
//! Its main use today is the visually hidden label that only a screen reader
//! presents: `position: absolute; clip: rect(0, 0, 0, 0)`.

use div_geometry::Length;

use crate::shorthand::parts;
use crate::value_parts::{comma_list, function, pixels};
use crate::{ComputedStyle, Position, RendererStyleValue, StyleProperty, StyleValue};

/// `rect()`: the top, right, bottom and left edges of what stays visible.
/// Each counts from the top left corner of the border box. `None` is `auto`,
/// the edge of the border box itself.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct ClipRect {
    pub edges: [Option<Length>; 4],
}

impl ClipRect {
    /// The left, top, right and bottom edges for a border box of this size.
    /// The right edge is never left of the left one, nor the bottom edge
    /// above the top one.
    pub fn used(&self, width: f32, height: f32) -> [f32; 4] {
        let edge = |index: usize, auto: f32| {
            let edge = self.edges[index].as_ref();
            edge.map_or(auto, Length::value)
        };
        let (left, top) = (edge(3, 0.0), edge(0, 0.0));
        [
            left,
            top,
            edge(1, width).max(left),
            edge(2, height).max(top),
        ]
    }

    pub(crate) fn zoomed(&self, zoom: f64) -> Self {
        Self {
            edges: self
                .edges
                .map(|edge| edge.map(|edge| crate::zoomed_length(edge, zoom))),
        }
    }
}

impl ComputedStyle {
    /// The rectangle `clip` cuts the element to. It applies only to an
    /// absolutely positioned or fixed element.
    pub fn clip_rect(&self) -> Option<&ClipRect> {
        self.clip
            .as_ref()
            .filter(|_| matches!(self.position, Position::Absolute | Position::Fixed))
    }
}

/// `auto | rect(<top>, <right>, <bottom>, <left>)`. The commas may be left
/// out, but only all of them.
fn read(input: &str) -> Option<Option<ClipRect>> {
    if input.eq_ignore_ascii_case("auto") {
        return Some(None);
    }
    let all = parts(input);
    let [shape] = all.as_slice() else {
        return None;
    };
    let (name, body) = function(shape.text)?;
    if name != "rect" {
        return None;
    }
    let arguments = parts(body);
    let groups = comma_list(&arguments)?;
    let sides: Vec<_> = match groups.as_slice() {
        [only] => only.iter().collect(),
        groups => groups
            .iter()
            .map(|group| match group {
                [side] => Some(side),
                _ => None,
            })
            .collect::<Option<_>>()?,
    };
    let edges = sides
        .into_iter()
        .map(|side| {
            if side.is("auto") {
                Some(None)
            } else {
                pixels(side.text).map(|value| Some(Length::px(value)))
            }
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Some(ClipRect {
        edges: edges.try_into().ok()?,
    }))
}

/// `clip`: `None` for another property, `Some(None)` for an invalid value.
pub(crate) fn literal(property: StyleProperty, input: &str) -> Option<Option<StyleValue>> {
    (property == StyleProperty::Clip)
        .then(|| read(input).map(|rect| StyleValue::Renderer(RendererStyleValue::Clip(rect))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_forms_with_and_without_commas() {
        let px = |value| Some(Length::px(value));
        let hidden = Some(Some(ClipRect {
            edges: [px(0.0); 4],
        }));
        assert_eq!(read("rect(0, 0, 0, 0)"), hidden);
        assert_eq!(read("rect(0 0 0 0)"), hidden);
        assert_eq!(
            read("RECT(-1px, auto, 20px, AUTO)"),
            Some(Some(ClipRect {
                edges: [px(-1.0), None, px(20.0), None]
            }))
        );
        assert_eq!(read("auto"), Some(None));
        for wrong in [
            "none",
            "rect(0, 0 0, 0)",
            "rect(0 0 0)",
            "rect(1px, 2px, 3px, 4px, 5px)",
            "rect(1%, 0, 0, 0)",
            "inset(0)",
            "rect(0, 0, 0, 0) auto",
        ] {
            assert_eq!(read(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn auto_is_the_edge_of_the_border_box() {
        let rect = ClipRect {
            edges: [None, Some(Length::px(5.0)), None, Some(Length::px(8.0))],
        };
        assert_eq!(rect.used(30.0, 40.0), [8.0, 0.0, 8.0, 40.0]);
    }
}
