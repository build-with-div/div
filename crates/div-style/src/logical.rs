//! Properties without a field of their own, settled when an element's style
//! is computed.
//!
//! - A flow-relative property (`margin-inline-start`, `inline-size`,
//!   `border-start-end-radius`) sets the physical one its element's
//!   `writing-mode` and `direction` give (CSS Logical 1). The cascade keeps
//!   both in order, so the later of `margin-left` and `margin-inline-start`
//!   wins.
//! - `grid-row-start` and its siblings set one line of a [`GridPlacement`].

use crate::authored_style::{
    AuthoredStyleContribution, AuthoredStyleDeclarations, CanonicalStyleField, CanonicalStyleFields,
};
use crate::{
    ComputedStyle, CssWideKeyword, Direction, GridLine, GridPlacement, RendererStyleValue,
    StyleProperty, StyleValue, TypographyValue, WritingMode,
};

/// The four sides, clockwise from the top.
type Sides = [StyleProperty; 4];

#[derive(Clone, Copy)]
enum Side {
    BlockStart,
    BlockEnd,
    InlineStart,
    InlineEnd,
}

/// Where a side of the flow lies: 0 is the top, then clockwise.
fn side(side: Side, mode: WritingMode, direction: Direction) -> usize {
    let ltr = direction == Direction::Ltr;
    let (block_start, inline_start) = match mode {
        WritingMode::HorizontalTb => (0, if ltr { 3 } else { 1 }),
        WritingMode::VerticalRl | WritingMode::SidewaysRl => (1, if ltr { 0 } else { 2 }),
        WritingMode::VerticalLr => (3, if ltr { 0 } else { 2 }),
        WritingMode::SidewaysLr => (3, if ltr { 2 } else { 0 }),
    };
    match side {
        Side::BlockStart => block_start,
        Side::BlockEnd => (block_start + 2) % 4,
        Side::InlineStart => inline_start,
        Side::InlineEnd => (inline_start + 2) % 4,
    }
}

impl StyleProperty {
    /// The physical property a flow-relative one stands for, or `None` for
    /// any other property.
    #[doc(hidden)]
    pub fn physical(self, mode: WritingMode, direction: Direction) -> Option<Self> {
        use StyleProperty as P;
        const MARGIN: Sides = [P::MarginTop, P::MarginRight, P::MarginBottom, P::MarginLeft];
        const PADDING: Sides = [
            P::PaddingTop,
            P::PaddingRight,
            P::PaddingBottom,
            P::PaddingLeft,
        ];
        const SCROLL_MARGIN: Sides = [
            P::ScrollMarginTop,
            P::ScrollMarginRight,
            P::ScrollMarginBottom,
            P::ScrollMarginLeft,
        ];
        const SCROLL_PADDING: Sides = [
            P::ScrollPaddingTop,
            P::ScrollPaddingRight,
            P::ScrollPaddingBottom,
            P::ScrollPaddingLeft,
        ];
        const INSET: Sides = [P::Top, P::Right, P::Bottom, P::Left];
        const WIDTH: Sides = [
            P::BorderTopWidth,
            P::BorderRightWidth,
            P::BorderBottomWidth,
            P::BorderLeftWidth,
        ];
        const STYLE: Sides = [
            P::BorderTopStyle,
            P::BorderRightStyle,
            P::BorderBottomStyle,
            P::BorderLeftStyle,
        ];
        const COLOR: Sides = [
            P::BorderTopColor,
            P::BorderRightColor,
            P::BorderBottomColor,
            P::BorderLeftColor,
        ];
        use Side::{BlockEnd, BlockStart, InlineEnd, InlineStart};
        let of = |sides: Sides, name| Some(sides[side(name, mode, direction)]);
        // Width and height change places in a vertical writing mode. A corner
        // keeps its horizontal and its vertical radius.
        let size = |inline: bool, width, height| {
            Some(if inline == (mode == WritingMode::HorizontalTb) {
                width
            } else {
                height
            })
        };
        let corner = |block, inline, horizontal: bool| {
            let sides = [side(block, mode, direction), side(inline, mode, direction)];
            let (x, y) = match (sides.contains(&0), sides.contains(&3)) {
                (true, true) => (P::BorderTopLeftRadiusX, P::BorderTopLeftRadiusY),
                (true, false) => (P::BorderTopRightRadiusX, P::BorderTopRightRadiusY),
                (false, false) => (P::BorderBottomRightRadiusX, P::BorderBottomRightRadiusY),
                (false, true) => (P::BorderBottomLeftRadiusX, P::BorderBottomLeftRadiusY),
            };
            Some(if horizontal { x } else { y })
        };
        match self {
            P::MarginBlockStart => of(MARGIN, BlockStart),
            P::MarginBlockEnd => of(MARGIN, BlockEnd),
            P::MarginInlineStart => of(MARGIN, InlineStart),
            P::MarginInlineEnd => of(MARGIN, InlineEnd),
            P::PaddingBlockStart => of(PADDING, BlockStart),
            P::PaddingBlockEnd => of(PADDING, BlockEnd),
            P::PaddingInlineStart => of(PADDING, InlineStart),
            P::PaddingInlineEnd => of(PADDING, InlineEnd),
            P::InsetBlockStart => of(INSET, BlockStart),
            P::InsetBlockEnd => of(INSET, BlockEnd),
            P::InsetInlineStart => of(INSET, InlineStart),
            P::InsetInlineEnd => of(INSET, InlineEnd),
            P::ScrollMarginBlockStart => of(SCROLL_MARGIN, BlockStart),
            P::ScrollMarginBlockEnd => of(SCROLL_MARGIN, BlockEnd),
            P::ScrollMarginInlineStart => of(SCROLL_MARGIN, InlineStart),
            P::ScrollMarginInlineEnd => of(SCROLL_MARGIN, InlineEnd),
            P::ScrollPaddingBlockStart => of(SCROLL_PADDING, BlockStart),
            P::ScrollPaddingBlockEnd => of(SCROLL_PADDING, BlockEnd),
            P::ScrollPaddingInlineStart => of(SCROLL_PADDING, InlineStart),
            P::ScrollPaddingInlineEnd => of(SCROLL_PADDING, InlineEnd),
            P::OverflowInline => size(true, P::OverflowX, P::OverflowY),
            P::OverflowBlock => size(false, P::OverflowX, P::OverflowY),
            P::ContainIntrinsicInlineSize => {
                size(true, P::ContainIntrinsicWidth, P::ContainIntrinsicHeight)
            }
            P::ContainIntrinsicBlockSize => {
                size(false, P::ContainIntrinsicWidth, P::ContainIntrinsicHeight)
            }
            P::OverscrollBehaviorInline => {
                size(true, P::OverscrollBehaviorX, P::OverscrollBehaviorY)
            }
            P::OverscrollBehaviorBlock => {
                size(false, P::OverscrollBehaviorX, P::OverscrollBehaviorY)
            }
            P::BorderBlockStartWidth => of(WIDTH, BlockStart),
            P::BorderBlockEndWidth => of(WIDTH, BlockEnd),
            P::BorderInlineStartWidth => of(WIDTH, InlineStart),
            P::BorderInlineEndWidth => of(WIDTH, InlineEnd),
            P::BorderBlockStartStyle => of(STYLE, BlockStart),
            P::BorderBlockEndStyle => of(STYLE, BlockEnd),
            P::BorderInlineStartStyle => of(STYLE, InlineStart),
            P::BorderInlineEndStyle => of(STYLE, InlineEnd),
            P::BorderBlockStartColor => of(COLOR, BlockStart),
            P::BorderBlockEndColor => of(COLOR, BlockEnd),
            P::BorderInlineStartColor => of(COLOR, InlineStart),
            P::BorderInlineEndColor => of(COLOR, InlineEnd),
            P::BorderStartStartRadiusX => corner(BlockStart, InlineStart, true),
            P::BorderStartStartRadiusY => corner(BlockStart, InlineStart, false),
            P::BorderStartEndRadiusX => corner(BlockStart, InlineEnd, true),
            P::BorderStartEndRadiusY => corner(BlockStart, InlineEnd, false),
            P::BorderEndStartRadiusX => corner(BlockEnd, InlineStart, true),
            P::BorderEndStartRadiusY => corner(BlockEnd, InlineStart, false),
            P::BorderEndEndRadiusX => corner(BlockEnd, InlineEnd, true),
            P::BorderEndEndRadiusY => corner(BlockEnd, InlineEnd, false),
            P::InlineSize => size(true, P::Width, P::Height),
            P::BlockSize => size(false, P::Width, P::Height),
            P::MinInlineSize => size(true, P::MinWidth, P::MinHeight),
            P::MinBlockSize => size(false, P::MinWidth, P::MinHeight),
            P::MaxInlineSize => size(true, P::MaxWidth, P::MaxHeight),
            P::MaxBlockSize => size(false, P::MaxWidth, P::MaxHeight),
            _ => None,
        }
    }

    /// The physical property whose grammar and type this one has: itself, or
    /// what it stands for in left-to-right horizontal text.
    pub(crate) fn typed_as(self) -> Self {
        self.physical(WritingMode::HorizontalTb, Direction::Ltr)
            .unwrap_or(self)
    }
}

/// The line of a grid placement `property` sets, if it is one.
pub(crate) fn grid_line_mut(
    style: &mut ComputedStyle,
    property: StyleProperty,
) -> Option<&mut GridLine> {
    let fields = &mut style.fields;
    Some(match property {
        StyleProperty::GridRowStart => &mut fields.grid_row.start,
        StyleProperty::GridRowEnd => &mut fields.grid_row.end,
        StyleProperty::GridColumnStart => &mut fields.grid_column.start,
        StyleProperty::GridColumnEnd => &mut fields.grid_column.end,
        _ => return None,
    })
}

/// The line a value of one of those properties holds. Its other line is not
/// used.
pub(crate) fn grid_line_of(property: StyleProperty, value: &StyleValue) -> Option<GridLine> {
    let StyleValue::Renderer(
        RendererStyleValue::GridRow(placement) | RendererStyleValue::GridColumn(placement),
    ) = value
    else {
        return None;
    };
    Some(match property {
        StyleProperty::GridRowStart | StyleProperty::GridColumnStart => placement.start.clone(),
        _ => placement.end.clone(),
    })
}

/// `value` as one of `property`: a border's values name the side they are of.
pub(crate) fn retarget(property: StyleProperty, value: &StyleValue) -> StyleValue {
    use {RendererStyleValue as V, StyleProperty as P};
    let StyleValue::Renderer(renderer) = value else {
        return value.clone();
    };
    StyleValue::Renderer(match renderer {
        V::BorderTopWidth(width)
        | V::BorderRightWidth(width)
        | V::BorderBottomWidth(width)
        | V::BorderLeftWidth(width) => match property {
            P::BorderTopWidth => V::BorderTopWidth(*width),
            P::BorderRightWidth => V::BorderRightWidth(*width),
            P::BorderBottomWidth => V::BorderBottomWidth(*width),
            _ => V::BorderLeftWidth(*width),
        },
        V::BorderTopStyle(style)
        | V::BorderRightStyle(style)
        | V::BorderBottomStyle(style)
        | V::BorderLeftStyle(style) => match property {
            P::BorderTopStyle => V::BorderTopStyle(*style),
            P::BorderRightStyle => V::BorderRightStyle(*style),
            P::BorderBottomStyle => V::BorderBottomStyle(*style),
            _ => V::BorderLeftStyle(*style),
        },
        V::BorderTopColor(color)
        | V::BorderRightColor(color)
        | V::BorderBottomColor(color)
        | V::BorderLeftColor(color) => match property {
            P::BorderTopColor => V::BorderTopColor(*color),
            P::BorderRightColor => V::BorderRightColor(*color),
            P::BorderBottomColor => V::BorderBottomColor(*color),
            _ => V::BorderLeftColor(*color),
        },
        V::OverscrollBehaviorX(value) | V::OverscrollBehaviorY(value) => match property {
            P::OverscrollBehaviorX => V::OverscrollBehaviorX(*value),
            _ => V::OverscrollBehaviorY(*value),
        },
        V::ContainIntrinsicWidth(value) | V::ContainIntrinsicHeight(value) => match property {
            P::ContainIntrinsicWidth => V::ContainIntrinsicWidth(value.clone()),
            _ => V::ContainIntrinsicHeight(value.clone()),
        },
        other => other.clone(),
    })
}

fn is_grid_line(property: StyleProperty) -> bool {
    matches!(
        property,
        StyleProperty::GridRowStart
            | StyleProperty::GridRowEnd
            | StyleProperty::GridColumnStart
            | StyleProperty::GridColumnEnd
    )
}

/// `contributions` with each flow-relative property replaced by the physical
/// one, or `None` when there is none. `style` holds what the element
/// inherits.
#[doc(hidden)]
pub fn settle(
    contributions: &[AuthoredStyleContribution],
    style: &ComputedStyle,
    parent: &ComputedStyle,
) -> Option<Vec<AuthoredStyleContribution>> {
    let ltr = |property: StyleProperty| property.typed_as() != property;
    if !contributions.iter().any(|contribution| {
        ltr(contribution.property())
            || matches!(contribution.value(), StyleValue::Wide(_))
                && is_grid_line(contribution.property())
    }) {
        return None;
    }
    let initial = ComputedStyle::initial();
    // The last contribution that still owns the field is the winning one.
    let winner = |field| {
        contributions
            .iter()
            .rev()
            .find(|contribution| contribution.fields().contains(field))
            .map(AuthoredStyleContribution::value)
    };
    let mode = match winner(CanonicalStyleField::WritingMode) {
        Some(StyleValue::Typography(TypographyValue::WritingMode(mode))) => *mode,
        Some(StyleValue::Wide(CssWideKeyword::Initial)) => initial.fields.writing_mode,
        Some(StyleValue::Wide(CssWideKeyword::Inherit | CssWideKeyword::Unset)) => {
            parent.fields.writing_mode
        }
        _ => style.fields.writing_mode,
    };
    let direction = match winner(CanonicalStyleField::Direction) {
        Some(StyleValue::Typography(TypographyValue::Direction(direction))) => *direction,
        Some(StyleValue::Wide(CssWideKeyword::Initial)) => initial.fields.direction,
        Some(StyleValue::Wide(CssWideKeyword::Inherit | CssWideKeyword::Unset)) => {
            parent.fields.direction
        }
        _ => style.fields.direction,
    };
    let mut settled = AuthoredStyleDeclarations::default();
    for contribution in contributions {
        let property = contribution.property();
        let (property, value, fields) = if let Some(physical) = property.physical(mode, direction) {
            (
                physical,
                retarget(physical, contribution.value()),
                CanonicalStyleFields::for_property(physical),
            )
        } else {
            let value = match contribution.value() {
                // A keyword is applied before typed values, so the line it
                // stands for takes its place in the order.
                StyleValue::Wide(keyword) if is_grid_line(property) => {
                    let mut source = match keyword {
                        CssWideKeyword::Inherit => parent.clone(),
                        _ => initial.clone(),
                    };
                    let line = grid_line_mut(&mut source, property)
                        .map(|line| line.clone())
                        .unwrap_or_default();
                    StyleValue::Renderer(RendererStyleValue::GridRow(GridPlacement {
                        start: line.clone(),
                        end: line,
                    }))
                }
                value => value.clone(),
            };
            (property, value, contribution.fields())
        };
        // Growing the list failed for want of memory: the rest is not set.
        if settled.try_set_masked(property, value, fields).is_err() {
            break;
        }
    }
    Some(settled.into_contributions())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sides_follow_the_writing_mode() {
        use StyleProperty as P;
        use WritingMode as W;
        // The physical sides Chromium gives each (everyday-css-v1).
        for (mode, direction, block_start, inline_start) in [
            (W::HorizontalTb, Direction::Ltr, P::MarginTop, P::MarginLeft),
            (
                W::HorizontalTb,
                Direction::Rtl,
                P::MarginTop,
                P::MarginRight,
            ),
            (W::VerticalRl, Direction::Ltr, P::MarginRight, P::MarginTop),
            (
                W::VerticalLr,
                Direction::Rtl,
                P::MarginLeft,
                P::MarginBottom,
            ),
            (
                W::SidewaysLr,
                Direction::Ltr,
                P::MarginLeft,
                P::MarginBottom,
            ),
        ] {
            let physical = |property: P| property.physical(mode, direction);
            assert_eq!(physical(P::MarginBlockStart), Some(block_start));
            assert_eq!(physical(P::MarginInlineStart), Some(inline_start));
        }
        assert_eq!(
            P::InlineSize.physical(W::VerticalRl, Direction::Ltr),
            Some(P::Height)
        );
        assert_eq!(P::Width.physical(W::VerticalRl, Direction::Ltr), None);
    }
}
