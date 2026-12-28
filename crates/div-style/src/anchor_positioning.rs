//! The values of CSS Anchor Positioning 1: `position-area`,
//! `position-try-fallbacks`, `position-try-order`, `position-visibility` and
//! `anchor-scope`, and what the engine works out from them for one box.

use std::sync::Arc;

use div_geometry::WritingDirectionMode;

use crate::StyleProperty;

/// Which of the three tracks beside, at and beyond an anchor an area covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum AreaSpan {
    /// The track before the anchor.
    Start,
    /// The anchor's own track.
    Center,
    /// The track after the anchor.
    End,
    /// The track before the anchor and the anchor's own (`span-*-start`).
    SpanStart,
    /// The anchor's own track and the one after it (`span-*-end`).
    SpanEnd,
    /// All three (`span-all`).
    All,
}

/// The axis a `position-area` keyword names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum AreaAxis {
    /// `center` and `span-all` name none.
    Unnamed,
    /// `left`, `right`.
    Horizontal,
    /// `top`, `bottom`.
    Vertical,
    /// `x-start`, `x-end`: horizontal, in the direction of the text.
    X,
    /// `y-start`, `y-end`: vertical, in the direction of the text.
    Y,
    /// `block-start`, `block-end`.
    Block,
    /// `inline-start`, `inline-end`.
    Inline,
    /// `start`, `end`: the block axis when first and the inline axis second.
    Ordered,
}

/// One keyword of `position-area`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct AreaKeyword {
    pub axis: AreaAxis,
    /// `self-*`: the box's own writing mode counts, not its containing block's.
    pub own: bool,
    pub span: AreaSpan,
}

/// The `position-area` property: where around its anchor a box goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum PositionArea {
    /// `none`.
    None,
    /// Two keywords, the horizontal or block one first.
    Area(AreaKeyword, AreaKeyword),
}

const fn keyword(axis: AreaAxis, span: AreaSpan) -> AreaKeyword {
    AreaKeyword {
        axis,
        own: false,
        span,
    }
}

#[allow(non_upper_case_globals)]
impl PositionArea {
    /// `top`.
    pub const Top: Self = Self::physical(AreaSpan::All, AreaSpan::Start);
    /// `bottom`.
    pub const Bottom: Self = Self::physical(AreaSpan::All, AreaSpan::End);
    /// `left`.
    pub const Left: Self = Self::physical(AreaSpan::Start, AreaSpan::All);
    /// `right`.
    pub const Right: Self = Self::physical(AreaSpan::End, AreaSpan::All);
    /// `top left`.
    pub const TopLeft: Self = Self::physical(AreaSpan::Start, AreaSpan::Start);
    /// `top center`.
    pub const TopCenter: Self = Self::physical(AreaSpan::Center, AreaSpan::Start);
    /// `top right`.
    pub const TopRight: Self = Self::physical(AreaSpan::End, AreaSpan::Start);
    /// `left center`.
    pub const LeftCenter: Self = Self::physical(AreaSpan::Start, AreaSpan::Center);
    /// `center`.
    pub const Center: Self = Self::physical(AreaSpan::Center, AreaSpan::Center);
    /// `right center`.
    pub const RightCenter: Self = Self::physical(AreaSpan::End, AreaSpan::Center);
    /// `bottom left`.
    pub const BottomLeft: Self = Self::physical(AreaSpan::Start, AreaSpan::End);
    /// `bottom center`.
    pub const BottomCenter: Self = Self::physical(AreaSpan::Center, AreaSpan::End);
    /// `bottom right`.
    pub const BottomRight: Self = Self::physical(AreaSpan::End, AreaSpan::End);

    /// The area of the given columns and rows.
    pub const fn physical(columns: AreaSpan, rows: AreaSpan) -> Self {
        const fn axis(span: AreaSpan, named: AreaAxis) -> AreaAxis {
            match span {
                AreaSpan::Center | AreaSpan::All => AreaAxis::Unnamed,
                _ => named,
            }
        }
        Self::Area(
            keyword(axis(columns, AreaAxis::Horizontal), columns),
            keyword(axis(rows, AreaAxis::Vertical), rows),
        )
    }

    /// The value that `text` stands for.
    pub fn parse(text: &str) -> Option<Self> {
        let words: Vec<_> = text.split_ascii_whitespace().collect();
        match words.as_slice() {
            [word] if word.eq_ignore_ascii_case("none") => Some(Self::None),
            [word] => {
                let first = AreaKeyword::parse(word)?;
                let named = !matches!(first.axis, AreaAxis::Unnamed | AreaAxis::Ordered);
                let second = if named {
                    keyword(AreaAxis::Unnamed, AreaSpan::All)
                } else {
                    first
                };
                Self::pair(first, second)
            }
            [first, second] => Self::pair(AreaKeyword::parse(first)?, AreaKeyword::parse(second)?),
            _ => None,
        }
    }

    /// The area of two keywords in either order, if they go together.
    fn pair(first: AreaKeyword, second: AreaKeyword) -> Option<Self> {
        use AreaAxis::*;
        let leads = |axis| matches!(axis, Horizontal | X | Block);
        let trails = |axis| matches!(axis, Vertical | Y | Inline);
        let fits = match (first.axis, second.axis) {
            (Unnamed, _) | (_, Unnamed) => true,
            (Ordered, Ordered) => first.own == second.own,
            (Block, Inline) | (Inline, Block) => first.own == second.own,
            (Horizontal | X, Vertical | Y) | (Vertical | Y, Horizontal | X) => true,
            _ => false,
        };
        if !fits {
            return None;
        }
        Some(if trails(first.axis) || leads(second.axis) {
            Self::Area(second, first)
        } else {
            Self::Area(first, second)
        })
    }

    /// The columns and rows the area covers, counted from the left and the
    /// top.
    pub fn tracks(
        self,
        containing_block: WritingDirectionMode,
        own: WritingDirectionMode,
    ) -> Option<(AreaSpan, AreaSpan)> {
        let Self::Area(first, second) = self else {
            return None;
        };
        let horizontal = |word: AreaKeyword, leads: bool| {
            let mode = if word.own { own } else { containing_block };
            let block = !mode.is_horizontal();
            match word.axis {
                AreaAxis::Horizontal | AreaAxis::X => Some(true),
                AreaAxis::Vertical | AreaAxis::Y => Some(false),
                AreaAxis::Block => Some(block),
                AreaAxis::Inline => Some(!block),
                AreaAxis::Ordered => Some(block == leads),
                AreaAxis::Unnamed => None,
            }
        };
        let first_is_column = horizontal(first, true)
            .or_else(|| horizontal(second, false).map(|column| !column))
            .unwrap_or(true);
        let physical = |word: AreaKeyword, column: bool| {
            let mode = if word.own { own } else { containing_block };
            let named = matches!(word.axis, AreaAxis::Horizontal | AreaAxis::Vertical);
            if named || starts_low(mode, column) {
                word.span
            } else {
                word.span.reversed()
            }
        };
        Some(if first_is_column {
            (physical(first, true), physical(second, false))
        } else {
            (physical(second, true), physical(first, false))
        })
    }
}

/// Whether text in `mode` starts at the left (`horizontal`) or the top.
pub fn starts_low(mode: WritingDirectionMode, horizontal: bool) -> bool {
    match (mode.is_horizontal(), horizontal) {
        (true, true) => !mode.is_rtl(),
        (true, false) => true,
        (false, true) => !mode.is_flipped_blocks(),
        (false, false) => mode.is_flipped_lines() == mode.is_rtl(),
    }
}

impl AreaSpan {
    /// The span seen from the other side.
    pub fn reversed(self) -> Self {
        match self {
            Self::Start => Self::End,
            Self::End => Self::Start,
            Self::SpanStart => Self::SpanEnd,
            Self::SpanEnd => Self::SpanStart,
            other => other,
        }
    }
}

impl AreaKeyword {
    fn parse(word: &str) -> Option<Self> {
        use AreaAxis::*;
        let word = word.to_ascii_lowercase();
        match word.as_str() {
            "center" => return Some(keyword(Unnamed, AreaSpan::Center)),
            "span-all" => return Some(keyword(Unnamed, AreaSpan::All)),
            _ => {}
        }
        let (spans, rest) = match word.strip_prefix("span-") {
            Some(rest) => (true, rest),
            None => (false, word.as_str()),
        };
        let (own, side) = match rest.strip_prefix("self-") {
            Some(side) => (true, side),
            None => (false, rest),
        };
        let (axis, end) = match side {
            "left" if !own => (Horizontal, false),
            "right" if !own => (Horizontal, true),
            "top" if !own => (Vertical, false),
            "bottom" if !own => (Vertical, true),
            "x-start" => (X, false),
            "x-end" => (X, true),
            "y-start" => (Y, false),
            "y-end" => (Y, true),
            "block-start" => (Block, false),
            "block-end" => (Block, true),
            "inline-start" => (Inline, false),
            "inline-end" => (Inline, true),
            "start" => (Ordered, false),
            "end" => (Ordered, true),
            _ => return None,
        };
        let span = match (spans, end) {
            (false, false) => AreaSpan::Start,
            (false, true) => AreaSpan::End,
            (true, false) => AreaSpan::SpanStart,
            (true, true) => AreaSpan::SpanEnd,
        };
        Some(Self { axis, own, span })
    }
}

/// How a fallback moves a box to another side (section 5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum TryTactic {
    /// `flip-block`.
    FlipBlock,
    /// `flip-inline`.
    FlipInline,
    /// `flip-start`: the block and inline axes change places.
    FlipStart,
    /// `flip-x`.
    FlipX,
    /// `flip-y`.
    FlipY,
}

/// One entry of `position-try-fallbacks`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum PositionTry {
    /// The name of a `@position-try` rule, if any, and what moves its result.
    Options {
        rule: Option<String>,
        tactics: Vec<TryTactic>,
    },
    /// A `position-area` in place of the box's own.
    Area(PositionArea),
}

/// The value of `position-try-fallbacks`; empty is `none`.
pub(crate) fn parse_fallbacks(text: &str) -> Option<Vec<PositionTry>> {
    if text.trim().eq_ignore_ascii_case("none") {
        return Some(Vec::new());
    }
    text.split(',')
        .map(|entry| parse_fallback(entry.trim()))
        .collect()
}

fn parse_fallback(entry: &str) -> Option<PositionTry> {
    let mut rule = None;
    let mut tactics = Vec::new();
    for word in entry.split_ascii_whitespace() {
        if is_dashed(word) {
            if rule.replace(word.to_owned()).is_some() {
                return None;
            }
            continue;
        }
        let tactic = match word.to_ascii_lowercase().as_str() {
            "flip-block" => TryTactic::FlipBlock,
            "flip-inline" => TryTactic::FlipInline,
            "flip-start" => TryTactic::FlipStart,
            "flip-x" => TryTactic::FlipX,
            "flip-y" => TryTactic::FlipY,
            _ if rule.is_none() && tactics.is_empty() => {
                return PositionArea::parse(entry)
                    .filter(|area| *area != PositionArea::None)
                    .map(PositionTry::Area);
            }
            _ => return None,
        };
        if tactics.contains(&tactic) {
            return None;
        }
        tactics.push(tactic);
    }
    (rule.is_some() || !tactics.is_empty()).then_some(PositionTry::Options { rule, tactics })
}

/// The `position-try-order` property.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum PositionTryOrder {
    /// `normal`: in the order written.
    Normal,
    /// `most-width`.
    MostWidth,
    /// `most-height`.
    MostHeight,
    /// `most-block-size`.
    MostBlockSize,
    /// `most-inline-size`.
    MostInlineSize,
}

impl PositionTryOrder {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        Some(match text.trim().to_ascii_lowercase().as_str() {
            "normal" => Self::Normal,
            "most-width" => Self::MostWidth,
            "most-height" => Self::MostHeight,
            "most-block-size" => Self::MostBlockSize,
            "most-inline-size" => Self::MostInlineSize,
            _ => return None,
        })
    }
}

/// The `position-visibility` property: when a positioned box is not shown.
/// Both off is `always`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct PositionVisibility {
    /// `anchors-visible`: not while its anchor is scrolled out of view.
    pub anchors_visible: bool,
    /// `no-overflow`: not while it overflows its containing block.
    pub no_overflow: bool,
}

impl PositionVisibility {
    /// The initial value, `anchors-visible`.
    pub const INITIAL: Self = Self {
        anchors_visible: true,
        no_overflow: false,
    };

    pub(crate) fn parse(text: &str) -> Option<Self> {
        let mut value = Self {
            anchors_visible: false,
            no_overflow: false,
        };
        if text.trim().eq_ignore_ascii_case("always") {
            return Some(value);
        }
        let mut any = false;
        for word in text.split_ascii_whitespace() {
            let part = match word.to_ascii_lowercase().as_str() {
                "anchors-visible" => &mut value.anchors_visible,
                "no-overflow" => &mut value.no_overflow,
                _ => return None,
            };
            if std::mem::replace(part, true) {
                return None;
            }
            any = true;
        }
        any.then_some(value)
    }
}

/// The `anchor-scope` property: which anchor names are private to a subtree.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum AnchorScope {
    /// `none`.
    None,
    /// `all`.
    All,
    /// The names given.
    Names(Vec<String>),
}

impl AnchorScope {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text.trim() {
            word if word.eq_ignore_ascii_case("none") => Some(Self::None),
            word if word.eq_ignore_ascii_case("all") => Some(Self::All),
            names => dashed_names(names).map(Self::Names),
        }
    }

    /// Whether `name` is private to the element's subtree.
    pub fn holds(&self, name: &str) -> bool {
        match self {
            Self::None => false,
            Self::All => true,
            Self::Names(names) => names.iter().any(|one| one == name),
        }
    }
}

fn is_dashed(word: &str) -> bool {
    word.len() > 2
        && word.starts_with("--")
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || !c.is_ascii())
}

/// A comma-separated list of dashed names.
pub(crate) fn dashed_names(text: &str) -> Option<Vec<String>> {
    text.split(',')
        .map(|name| {
            Some(name.trim())
                .filter(|name| is_dashed(name))
                .map(str::to_owned)
        })
        .collect()
}

/// The name under which a sheet keeps the declarations of `@position-try
/// <name>`: as the one frame of an animation that no `animation-name` can
/// give.
pub fn position_try_rule_name(name: &str) -> String {
    format!("@position-try {name}")
}

/// The name in the prelude of a `@position-try` rule.
pub(crate) fn parse_rule_name(prelude: &str) -> Option<&str> {
    Some(prelude.trim()).filter(|name| is_dashed(name))
}

/// The names in the text of an `anchor-name`.
pub fn anchor_names(text: &str) -> impl Iterator<Item = &str> {
    text.split(',').map(str::trim)
}

/// What the engine worked out for a box that is placed against an anchor.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AnchoredBox {
    /// The declarations with an anchor function or `anchor-center`, their
    /// lengths in pixels.
    pub functions: Vec<(StyleProperty, Arc<str>)>,
    /// How far the box's area is inside its containing block, from the top,
    /// right, bottom and left, in CSS pixels.
    pub area: [f32; 4],
    /// How far the box goes right and down with its anchor as that scrolls.
    pub shift: [f32; 2],
    /// The anchor's centre from the area's left and top, in each axis in which
    /// `anchor-center` puts the box there.
    pub center: [Option<f32>; 2],
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Direction, WritingMode};

    #[test]
    fn two_keywords_have_to_name_two_axes() {
        for text in [
            "top top",
            "left right",
            "top start",
            "block-start block-end",
            "x-start inline-end",
            "auto",
            "",
        ] {
            assert_eq!(PositionArea::parse(text), None, "{text}");
        }
        assert_eq!(
            PositionArea::parse("left top"),
            PositionArea::parse("top left")
        );
        assert_eq!(
            PositionArea::parse("span-all top"),
            PositionArea::parse("top")
        );
        assert_eq!(PositionArea::parse("top"), Some(PositionArea::Top));
        assert_eq!(PositionArea::parse("center"), Some(PositionArea::Center));
        assert_eq!(
            PositionArea::parse("start"),
            PositionArea::parse("start start")
        );
    }

    #[test]
    fn flow_relative_keywords_follow_their_writing_mode() {
        let ltr = Direction::Ltr.writing_direction(WritingMode::HorizontalTb);
        let rtl = Direction::Rtl.writing_direction(WritingMode::HorizontalTb);
        let tracks = |text: &str, block, own| PositionArea::parse(text).unwrap().tracks(block, own);
        assert_eq!(
            tracks("start end", ltr, ltr),
            Some((AreaSpan::End, AreaSpan::Start))
        );
        assert_eq!(
            tracks("start end", rtl, ltr),
            Some((AreaSpan::Start, AreaSpan::Start))
        );
        assert_eq!(
            tracks("self-inline-end", rtl, ltr),
            Some((AreaSpan::End, AreaSpan::All))
        );
    }

    #[test]
    fn a_fallback_is_an_area_or_a_rule_with_tactics() {
        for text in [
            "flip-block flip-block",
            "--x --y",
            "top flip-block",
            "none, --x",
            "",
        ] {
            assert_eq!(parse_fallbacks(text), None, "{text}");
        }
        assert_eq!(parse_fallbacks("none"), Some(Vec::new()));
        assert_eq!(
            parse_fallbacks("top, --x flip-start, flip-block").map(|list| list.len()),
            Some(3)
        );
    }
}
