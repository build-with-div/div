//! Keyword types and small value types of CSS properties.
//!
//! The types are grouped by the specification module that defines their
//! property. Two rules hold for all of them:
//!
//! - Discriminants written out on a `#[repr(u8)]` type are part of the frozen
//!   C ABI. New keywords go at the end; existing numbers never change.
//! - `INITIAL` and `Default` give the property's initial value.
//!
//! `tools/style/generate_properties.py` reads the declarations as text, so each
//! enum stays written out with one variant per line.

use crate::Color;
use div_geometry::WritingDirectionMode;

// ---------------------------------------------------------------------------
// CSS Display 3
// ---------------------------------------------------------------------------

/// The `display` property (CSS Display 3, section 2).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum Display {
    /// `none`: no box for the element or its descendants.
    None = 0,
    /// `inline`: inline-level box with flow content.
    Inline = 1,
    /// `block`: block-level box with flow content.
    Block = 2,
    /// `flex`: block-level flex container.
    Flex = 3,
    /// `grid`: block-level grid container.
    Grid = 4,
    /// `inline-block`: inline-level block container.
    InlineBlock = 5,
    /// `inline-flex`: inline-level flex container.
    InlineFlex = 6,
    /// `inline-grid`: inline-level grid container.
    InlineGrid = 7,
    /// `flow-root`: block container with its own block formatting context.
    FlowRoot = 8,
    /// `table`: block-level table wrapper box.
    Table = 9,
    /// `list-item`: block box with a marker.
    ListItem = 10,
    /// `contents`: no box for the element itself, only for its contents.
    Contents = 11,
    /// `inline-table`: inline-level table wrapper box.
    InlineTable = 12,
    /// `table-row-group`: body rows of a table.
    TableRowGroup = 13,
    /// `table-header-group`: header rows of a table.
    TableHeaderGroup = 14,
    /// `table-footer-group`: footer rows of a table.
    TableFooterGroup = 15,
    /// `table-row`: a row of cells.
    TableRow = 16,
    /// `table-cell`: a table cell.
    TableCell = 17,
    /// `table-column-group`: a group of columns.
    TableColumnGroup = 18,
    /// `table-column`: a column.
    TableColumn = 19,
    /// `table-caption`: a table caption.
    TableCaption = 20,
    /// `display: -webkit-box` — a block-level legacy flex container.
    WebkitBox = 21,
    /// `display: -webkit-inline-box` — an inline-level legacy flex container.
    WebkitInlineBox = 22,
}

impl Display {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Inline;

    /// Whether the outer display type is `block` (section 2.1).
    ///
    /// A caption is not included. It is one of the layout-internal types of
    /// section 2.4, which only have a meaning inside their table.
    pub const fn is_block_level(self) -> bool {
        if matches!(self, Self::WebkitBox) {
            return true;
        }
        matches!(
            self,
            Self::Block | Self::FlowRoot | Self::ListItem | Self::Flex | Self::Grid | Self::Table
        )
    }

    /// Whether the outer display type is `inline` (sections 2.1 and 2.6).
    pub const fn is_inline_level(self) -> bool {
        if matches!(self, Self::WebkitInlineBox) {
            return true;
        }
        matches!(
            self,
            Self::Inline
                | Self::InlineBlock
                | Self::InlineFlex
                | Self::InlineGrid
                | Self::InlineTable
        )
    }

    /// Whether the element is a flex container (CSS Flexbox 1, section 3).
    pub const fn is_flex(self) -> bool {
        matches!(self, Self::Flex | Self::InlineFlex)
    }

    /// Whether the element is a grid container (CSS Grid 2, section 5.1).
    pub const fn is_grid(self) -> bool {
        matches!(self, Self::Grid | Self::InlineGrid)
    }

    /// Whether the element generates a table wrapper box, which makes it a
    /// table-root element (CSS Tables 3, section 2.1.1).
    pub const fn is_table_wrapper(self) -> bool {
        matches!(self, Self::Table | Self::InlineTable)
    }

    /// Whether the box is table-internal: a cell, row, column, row group or
    /// column group (CSS Tables 3, section 2.1.1). Captions are not.
    pub const fn is_table_internal(self) -> bool {
        matches!(
            self,
            Self::TableRowGroup
                | Self::TableHeaderGroup
                | Self::TableFooterGroup
                | Self::TableRow
                | Self::TableCell
                | Self::TableColumnGroup
                | Self::TableColumn
        )
    }

    /// Whether the box is a part of a table: a table-internal box or a caption.
    /// Outside a table, such boxes get an anonymous table around them (CSS
    /// Tables 3, section 2.2).
    pub const fn is_table_part(self) -> bool {
        self.is_table_internal() || matches!(self, Self::TableCaption)
    }

    /// Whether the display type alone makes the box establish an independent
    /// formatting context for its contents (sections 2.2, 2.4 and 2.6).
    ///
    /// Cells and captions have a `flow-root` inner display type. Other
    /// properties, such as `float` and `overflow`, can establish one too; they
    /// are not visible here.
    pub const fn is_new_formatting_context(self) -> bool {
        self.is_flex()
            || self.is_grid()
            || self.is_table_wrapper()
            || matches!(
                self,
                Self::FlowRoot | Self::InlineBlock | Self::TableCell | Self::TableCaption
            )
    }
}

impl Default for Display {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `visibility` property (CSS Display 3, section 4).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum Visibility {
    /// `visible`: the box is painted.
    Visible = 0,
    /// `hidden`: the box takes up space but is invisible.
    Hidden = 1,
    /// `collapse`: rows, columns and flex items give up their space.
    Collapse = 2,
}

impl Visibility {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Visible;
}

impl Default for Visibility {
    fn default() -> Self {
        Self::INITIAL
    }
}

// ---------------------------------------------------------------------------
// CSS Positioned Layout 3 and the float rules of CSS 2.2
// ---------------------------------------------------------------------------

/// The `position` property (CSS Positioned Layout 3, section 2).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum Position {
    /// `static`: not positioned; insets do not apply.
    Static = 0,
    /// `relative`: moved from its place in the flow.
    Relative = 1,
    /// `absolute`: out of flow, placed in its containing block.
    Absolute = 2,
    /// `fixed`: like `absolute`, with a fixed containing block.
    Fixed = 3,
    /// `sticky`: in flow, moved to stay inside its scrollport.
    Sticky = 4,
}

impl Position {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Static;

    /// Whether the box is positioned, which every value but `static` makes it.
    pub const fn is_positioned(self) -> bool {
        !matches!(self, Self::Static)
    }

    /// Whether the box is absolutely positioned: `absolute` or `fixed`.
    pub const fn is_absolutely_positioned(self) -> bool {
        matches!(self, Self::Absolute | Self::Fixed)
    }

    /// Whether this positioning scheme leaves the box in the normal flow.
    /// Floats are out of flow too; `float` decides that.
    pub const fn is_in_flow(self) -> bool {
        !self.is_absolutely_positioned()
    }
}

impl Default for Position {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `float` property (CSS 2.2, section 9.5.1).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum Float {
    /// `none`: the box does not float.
    None = 0,
    /// `left`: floats to the left.
    Left = 1,
    /// `right`: floats to the right.
    Right = 2,
}

impl Float {
    /// The property's initial value.
    pub const INITIAL: Self = Self::None;
}

impl Default for Float {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `clear` property (CSS 2.2, section 9.5.2).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum Clear {
    /// `none`: floats do not move the box.
    None = 0,
    /// `left`: starts below earlier left floats.
    Left = 1,
    /// `right`: starts below earlier right floats.
    Right = 2,
    /// `both`: starts below all earlier floats.
    Both = 3,
}

impl Clear {
    /// The property's initial value.
    pub const INITIAL: Self = Self::None;
}

impl Default for Clear {
    fn default() -> Self {
        Self::INITIAL
    }
}

// ---------------------------------------------------------------------------
// CSS Box Sizing 3, CSS Overflow 3, CSS Scrollbars 1, CSS Basic UI 4
// ---------------------------------------------------------------------------

/// The `box-sizing` property (CSS Box Sizing 3, section 3.3).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum BoxSizing {
    /// `content-box`: sizes describe the content box.
    ContentBox = 0,
    /// `border-box`: sizes include padding and border.
    BorderBox = 1,
}

impl BoxSizing {
    /// The property's initial value.
    pub const INITIAL: Self = Self::ContentBox;
}

impl Default for BoxSizing {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// One axis of the `overflow` property (CSS Overflow 3, section 3.1).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum Overflow {
    /// `visible`: content is not clipped.
    Visible = 0,
    /// `hidden`: clipped; only scripts can scroll it.
    Hidden = 1,
    /// `scroll`: clipped, always with a way to scroll.
    Scroll = 2,
    /// `auto`: clipped, with a way to scroll when content overflows.
    Auto = 3,
    /// `clip`: clipped, and not a scroll container.
    Clip = 4,
}

impl Overflow {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Visible;

    /// Whether users can scroll the box: `scroll` or `auto`.
    pub const fn is_scrollable(self) -> bool {
        matches!(self, Self::Scroll | Self::Auto)
    }

    /// Whether overflowing content is clipped, which only `visible` avoids.
    pub const fn is_clipping(self) -> bool {
        !matches!(self, Self::Visible)
    }
}

impl Default for Overflow {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The box that `overflow-clip-margin` measures from, its `<visual-box>` part
/// (CSS Overflow 3, section 3.2). When it is left out, it is the padding box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum OverflowClipBox {
    /// `content-box`.
    ContentBox = 0,
    /// `padding-box`.
    PaddingBox = 1,
    /// `border-box`.
    BorderBox = 2,
}

impl Default for OverflowClipBox {
    fn default() -> Self {
        Self::PaddingBox
    }
}

/// The `text-overflow` property (CSS Overflow 3, section 5.1).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum TextOverflow {
    /// `clip`: overflowing text is cut off.
    Clip = 0,
    /// `ellipsis`: an ellipsis stands for the hidden text.
    Ellipsis = 1,
}

impl TextOverflow {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Clip;
}

impl Default for TextOverflow {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `scrollbar-gutter` property (CSS Overflow 3, section 4.2).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum ScrollbarGutter {
    /// `auto`: a classic scrollbar takes space only when it is there.
    Auto = 0,
    /// `stable`: the space is kept without a scrollbar too.
    Stable = 1,
    /// `stable both-edges`: the same, on both inline edges.
    StableBothEdges = 2,
}

impl ScrollbarGutter {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Auto;

    /// Whether the gutter is kept when no scrollbar is shown.
    pub const fn is_stable(self) -> bool {
        matches!(self, Self::Stable | Self::StableBothEdges)
    }

    /// Whether the opposite inline edge gets a gutter as well.
    pub const fn both_edges(self) -> bool {
        matches!(self, Self::StableBothEdges)
    }
}

impl Default for ScrollbarGutter {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `scrollbar-width` property (CSS Scrollbars Styling 1, section 3).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum ScrollbarWidth {
    /// `auto`: the platform's normal scrollbar.
    Auto = 0,
    /// `thin`: a thinner scrollbar.
    Thin = 1,
    /// `none`: no scrollbar; the box still scrolls.
    None = 2,
}

impl ScrollbarWidth {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Auto;
}

impl Default for ScrollbarWidth {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `resize` property (CSS Basic User Interface 4, section 4.1).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum Resize {
    /// `none`: users cannot resize the box.
    None = 0,
    /// `both`: width and height.
    Both = 1,
    /// `horizontal`: width only.
    Horizontal = 2,
    /// `vertical`: height only.
    Vertical = 3,
    /// `block`: block size only.
    Block = 4,
    /// `inline`: inline size only.
    Inline = 5,
}

impl Resize {
    /// The property's initial value.
    pub const INITIAL: Self = Self::None;
}

impl Default for Resize {
    fn default() -> Self {
        Self::INITIAL
    }
}

// ---------------------------------------------------------------------------
// CSS Backgrounds and Borders 3
// ---------------------------------------------------------------------------

/// The `background-attachment` property (CSS Backgrounds 3, section 2.5).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum BackgroundAttachment {
    /// `scroll`: fixed to the element itself.
    Scroll = 0,
    /// `fixed`: fixed to the viewport.
    Fixed = 1,
    /// `local`: fixed to the element's contents.
    Local = 2,
}

impl Default for BackgroundAttachment {
    fn default() -> Self {
        Self::Scroll
    }
}

/// The `background-clip` property (CSS Backgrounds 3, section 2.7).
///
/// Level 3 defines the three box keywords. The other two come from level 4.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum BackgroundClip {
    /// `border-box`.
    BorderBox = 0,
    /// `padding-box`.
    PaddingBox = 1,
    /// `content-box`.
    ContentBox = 2,
    /// `border-area`: the area the border strokes cover.
    BorderArea = 3,
    /// `text`: the shape of the element's text.
    Text = 4,
}

impl Default for BackgroundClip {
    fn default() -> Self {
        Self::BorderBox
    }
}

/// A `<line-style>`, the value of `border-*-style` (CSS Backgrounds 3, section 3.2).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum BorderStyle {
    /// `none`: no border; its used width is zero.
    None = 0,
    /// `hidden`: like `none`, but it wins in collapsed table borders.
    Hidden = 1,
    /// `dotted`.
    Dotted = 2,
    /// `dashed`.
    Dashed = 3,
    /// `solid`.
    Solid = 4,
    /// `double`.
    Double = 5,
    /// `groove`.
    Groove = 6,
    /// `ridge`.
    Ridge = 7,
    /// `inset`.
    Inset = 8,
    /// `outset`.
    Outset = 9,
}

impl BorderStyle {
    /// The property's initial value.
    pub const INITIAL: Self = Self::None;

    /// Whether the style draws a line, so that the border has a width.
    pub const fn has_visible_border(self) -> bool {
        !matches!(self, Self::None | Self::Hidden)
    }
}

impl Default for BorderStyle {
    fn default() -> Self {
        Self::INITIAL
    }
}

// ---------------------------------------------------------------------------
// CSS Flexible Box Layout 1
// ---------------------------------------------------------------------------

/// The `flex-direction` property (CSS Flexbox 1, section 5.1).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum FlexDirection {
    /// `row`: the main axis is the inline axis.
    Row = 0,
    /// `row-reverse`: `row` with main start and end swapped.
    RowReverse = 1,
    /// `column`: the main axis is the block axis.
    Column = 2,
    /// `column-reverse`: `column` with main start and end swapped.
    ColumnReverse = 3,
}

impl FlexDirection {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Row;

    /// Whether the main axis is the block axis.
    pub const fn is_column(self) -> bool {
        matches!(self, Self::Column | Self::ColumnReverse)
    }

    /// Whether main start and main end are swapped.
    pub const fn is_reverse(self) -> bool {
        matches!(self, Self::RowReverse | Self::ColumnReverse)
    }
}

impl Default for FlexDirection {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `flex-wrap` property (CSS Flexbox 1, section 5.2).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum FlexWrap {
    /// `nowrap`: a single-line container.
    Nowrap = 0,
    /// `wrap`: a multi-line container.
    Wrap = 1,
    /// `wrap-reverse`: multi-line, with cross start and end swapped.
    WrapReverse = 2,
}

impl FlexWrap {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Nowrap;

    /// Whether the container is multi-line: `wrap` or `wrap-reverse`.
    pub const fn is_wrap(self) -> bool {
        matches!(self, Self::Wrap | Self::WrapReverse)
    }

    /// Whether cross start and cross end are swapped.
    pub const fn is_wrap_reverse(self) -> bool {
        matches!(self, Self::WrapReverse)
    }
}

impl Default for FlexWrap {
    fn default() -> Self {
        Self::INITIAL
    }
}

// ---------------------------------------------------------------------------
// CSS Box Alignment 3
// ---------------------------------------------------------------------------

/// An `<overflow-position>`: what happens when the aligned box is larger than
/// its container (CSS Box Alignment 3, section 4.4).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum OverflowAlignment {
    /// Neither keyword was given.
    Default = 0,
    /// `unsafe`: the alignment is kept, even if content is lost.
    Unsafe = 1,
    /// `safe`: an overflowing box is start-aligned instead.
    Safe = 2,
}

impl OverflowAlignment {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Default;
}

impl Default for OverflowAlignment {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The position part of `align-content` and `justify-content`
/// (CSS Box Alignment 3, sections 4.1, 4.2 and 5.1).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum ContentPosition {
    /// `normal`: the layout mode's own behaviour.
    Normal = 0,
    /// `baseline` or `first baseline`.
    Baseline = 1,
    /// `last baseline`.
    LastBaseline = 2,
    /// `center`.
    Center = 3,
    /// `start`.
    Start = 4,
    /// `end`.
    End = 5,
    /// `flex-start`.
    FlexStart = 6,
    /// `flex-end`.
    FlexEnd = 7,
    /// `left`; `justify-content` only.
    Left = 8,
    /// `right`; `justify-content` only.
    Right = 9,
}

impl ContentPosition {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Normal;
}

impl Default for ContentPosition {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// A `<content-distribution>` value (CSS Box Alignment 3, section 4.3).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum ContentDistribution {
    /// No distribution keyword was given; the position applies.
    Default = 0,
    /// `space-between`.
    SpaceBetween = 1,
    /// `space-around`.
    SpaceAround = 2,
    /// `space-evenly`.
    SpaceEvenly = 3,
    /// `stretch`.
    Stretch = 4,
}

impl ContentDistribution {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Default;
}

impl Default for ContentDistribution {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The position part of `align-items`, `align-self`, `justify-items` and
/// `justify-self` (CSS Box Alignment 3, sections 4.1 to 4.3 and 6).
///
/// `INITIAL` is the value for the two `*-items` properties. The `*-self`
/// properties start as `auto`; see [`ItemAlignment::INITIAL_SELF`].
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum ItemPosition {
    /// `legacy`; `justify-items` only (section 7.1).
    Legacy = 0,
    /// `auto`: the parent's `*-items` value; `*-self` only.
    Auto = 1,
    /// `normal`: the layout mode's own behaviour.
    Normal = 2,
    /// `stretch`.
    Stretch = 3,
    /// `baseline` or `first baseline`.
    Baseline = 4,
    /// `last baseline`.
    LastBaseline = 5,
    /// `center`.
    Center = 6,
    /// `start`.
    Start = 7,
    /// `end`.
    End = 8,
    /// `self-start`.
    SelfStart = 9,
    /// `self-end`.
    SelfEnd = 10,
    /// `flex-start`.
    FlexStart = 11,
    /// `flex-end`.
    FlexEnd = 12,
    /// `left`; `justify-*` only.
    Left = 13,
    /// `right`; `justify-*` only.
    Right = 14,
}

impl ItemPosition {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Normal;
}

impl Default for ItemPosition {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The value of `align-content` or `justify-content`
/// (CSS Box Alignment 3, section 5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct ContentAlignment {
    /// Where the content goes when no distribution applies.
    pub position: ContentPosition,
    /// How free space is shared out.
    pub distribution: ContentDistribution,
    /// `safe`, `unsafe` or neither.
    pub overflow: OverflowAlignment,
}

impl ContentAlignment {
    /// The initial value, `normal`.
    pub const INITIAL: Self = Self::new(ContentPosition::Normal);

    /// Aligns to `position`, with no distribution or overflow keyword.
    pub const fn new(position: ContentPosition) -> Self {
        Self {
            position,
            distribution: ContentDistribution::Default,
            overflow: OverflowAlignment::Default,
        }
    }

    /// Shares out free space, with no position or overflow keyword.
    pub const fn with_distribution(distribution: ContentDistribution) -> Self {
        Self {
            position: ContentPosition::Normal,
            distribution,
            overflow: OverflowAlignment::Default,
        }
    }
}

impl Default for ContentAlignment {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The value of `align-items`, `align-self`, `justify-items` or `justify-self`
/// (CSS Box Alignment 3, sections 6 and 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct ItemAlignment {
    /// Where the item goes in its alignment container.
    pub position: ItemPosition,
    /// `safe`, `unsafe` or neither.
    pub overflow: OverflowAlignment,
}

impl ItemAlignment {
    /// The initial value of `align-items` and `justify-items`, `normal`.
    pub const INITIAL_ITEMS: Self = Self::new(ItemPosition::Normal);

    /// The initial value of `align-self` and `justify-self`, `auto`.
    pub const INITIAL_SELF: Self = Self::new(ItemPosition::Auto);

    /// Aligns to `position`, with no overflow keyword.
    pub const fn new(position: ItemPosition) -> Self {
        Self::with_overflow(position, OverflowAlignment::Default)
    }

    /// Aligns to `position` with an overflow keyword.
    pub const fn with_overflow(position: ItemPosition, overflow: OverflowAlignment) -> Self {
        Self { position, overflow }
    }
}

impl Default for ItemAlignment {
    /// The initial value of the `*-items` properties.
    fn default() -> Self {
        Self::INITIAL_ITEMS
    }
}

// ---------------------------------------------------------------------------
// CSS Fragmentation and CSS Multi-column Layout 1
// ---------------------------------------------------------------------------

/// The `break-before` and `break-after` properties. CSS Multi-column Layout 1,
/// section 5.1, takes them from the CSS Fragmentation module.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum BreakValue {
    /// `auto`: a break is neither forced nor avoided.
    Auto = 0,
    /// `avoid`: avoids any break.
    Avoid = 1,
    /// `avoid-page`: avoids a page break.
    AvoidPage = 2,
    /// `avoid-column`: avoids a column break.
    AvoidColumn = 3,
    /// `page`: forces a page break.
    Page = 4,
    /// `column`: forces a column break.
    Column = 5,
    /// `left`: forces page breaks up to a left page.
    Left = 6,
    /// `right`: forces page breaks up to a right page.
    Right = 7,
    /// `always`: forces a break.
    Always = 8,
    /// `recto`: forces page breaks up to a right page in a left-to-right
    /// document, and up to a left page in a right-to-left one.
    Recto = 9,
    /// `verso`: forces page breaks up to the page `recto` does not choose.
    Verso = 10,
}

impl BreakValue {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Auto;

    /// Reads a `page-break-before` or `page-break-after` keyword
    /// (CSS 2.2, section 13.3.1). `always` there means a page break. A string
    /// that is not a keyword of those properties gives `auto`.
    pub fn from_legacy_page_break(keyword: &str) -> Self {
        match keyword {
            "always" => Self::Page,
            "avoid" => Self::Avoid,
            "left" => Self::Left,
            "right" => Self::Right,
            _ => Self::Auto,
        }
    }

    /// Whether the value forces a break.
    pub const fn is_forced(self) -> bool {
        matches!(
            self,
            Self::Always
                | Self::Page
                | Self::Column
                | Self::Left
                | Self::Right
                | Self::Recto
                | Self::Verso
        )
    }

    /// Whether the value asks to avoid a break of some kind.
    pub const fn is_avoid(self) -> bool {
        matches!(self, Self::Avoid | Self::AvoidPage | Self::AvoidColumn)
    }

    /// Whether the value ends a column. Only `column` does in Chrome 147, and
    /// no value that is for pages (the `page-break-columns-v1` fixture).
    pub const fn forces_column(self) -> bool {
        matches!(self, Self::Column)
    }

    /// Whether the value asks to avoid the end of a column.
    pub const fn avoids_column(self) -> bool {
        matches!(self, Self::Avoid | Self::AvoidColumn)
    }
}

impl Default for BreakValue {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `break-inside` property; defined with [`BreakValue`].
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum BreakInside {
    /// `auto`: the box may break.
    Auto = 0,
    /// `avoid`: avoids any break inside the box.
    Avoid = 1,
    /// `avoid-page`: avoids a page break inside the box.
    AvoidPage = 2,
    /// `avoid-column`: avoids a column break inside the box.
    AvoidColumn = 3,
}

impl BreakInside {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Auto;

    /// Reads a `page-break-inside` keyword (CSS 2.2, section 13.3.1). A string
    /// that is not a keyword of that property gives `auto`.
    pub fn from_legacy_page_break_inside(keyword: &str) -> Self {
        match keyword {
            "avoid" => Self::Avoid,
            _ => Self::Auto,
        }
    }

    /// Whether the value asks to avoid a break of some kind.
    pub const fn is_avoid(self) -> bool {
        !matches!(self, Self::Auto)
    }

    /// Whether the value asks to avoid the end of a column inside the box.
    pub const fn avoids_column(self) -> bool {
        matches!(self, Self::Avoid | Self::AvoidColumn)
    }
}

impl Default for BreakInside {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `box-decoration-break` property of the CSS Fragmentation module: how a
/// broken box shares its borders and background among its fragments.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum BoxDecorationBreak {
    /// `slice`: the box is decorated as a whole, then cut.
    Slice = 0,
    /// `clone`: every fragment is decorated by itself.
    Clone = 1,
}

impl BoxDecorationBreak {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Slice;
}

impl Default for BoxDecorationBreak {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `column-fill` property (CSS Multi-column Layout 1, section 7.1).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum ColumnFill {
    /// `balance`: columns get equal content; when paginated, on the last page.
    Balance = 0,
    /// `balance-all`: columns are balanced on every page.
    BalanceAll = 1,
    /// `auto`: columns are filled one after another.
    Auto = 2,
}

impl ColumnFill {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Balance;
}

impl Default for ColumnFill {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `column-span` property (CSS Multi-column Layout 1, section 6.1).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum ColumnSpan {
    /// `none`: the element stays in its column.
    None = 0,
    /// `all`: the element spans all columns.
    All = 1,
}

impl ColumnSpan {
    /// The property's initial value.
    pub const INITIAL: Self = Self::None;
}

impl Default for ColumnSpan {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `column-wrap` property: whether columns that do not fit start a new row
/// of columns. CSS Multi-column Layout 1 does not define it.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum ColumnWrap {
    /// `auto`: decided by the other column properties.
    Auto = 0,
    /// `wrap`: columns wrap to a new row.
    Wrap = 1,
    /// `nowrap`: columns overflow in the inline direction.
    NoWrap = 2,
}

impl ColumnWrap {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Auto;
}

impl Default for ColumnWrap {
    fn default() -> Self {
        Self::INITIAL
    }
}

// ---------------------------------------------------------------------------
// CSS Writing Modes 4
// ---------------------------------------------------------------------------

/// The `direction` property (CSS Writing Modes 4, section 2.1).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum Direction {
    /// `ltr`: left to right.
    Ltr = 0,
    /// `rtl`: right to left.
    Rtl = 1,
}

impl Direction {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Ltr;

    /// Joins this direction with a writing mode, for coordinate conversion.
    pub const fn writing_direction(self, writing_mode: WritingMode) -> WritingDirectionMode {
        WritingDirectionMode::new(
            writing_mode.is_horizontal(),
            writing_mode.is_flipped_blocks(),
            writing_mode.is_flipped_lines(),
            matches!(self, Self::Rtl),
        )
    }
}

impl Default for Direction {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `unicode-bidi` property (CSS Writing Modes 4, section 2.2).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum UnicodeBidi {
    /// `normal`: no extra embedding level.
    Normal = 0,
    /// `embed`: a directional embedding.
    Embed = 1,
    /// `bidi-override`: text runs strictly in `direction`.
    Override = 2,
    /// `isolate`: contents are ordered apart from their surroundings.
    Isolate = 3,
    /// `isolate-override`: `isolate` and `bidi-override` together.
    IsolateOverride = 4,
    /// `plaintext`: `isolate`, with the direction found from the text.
    Plaintext = 5,
}

impl UnicodeBidi {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Normal;
}

impl Default for UnicodeBidi {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `writing-mode` property (CSS Writing Modes 4, section 3.2).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum WritingMode {
    /// `horizontal-tb`: horizontal lines, top to bottom.
    HorizontalTb = 0,
    /// `vertical-rl`: vertical lines, right to left.
    VerticalRl = 1,
    /// `vertical-lr`: vertical lines, left to right.
    VerticalLr = 2,
    /// `sideways-rl`: like `vertical-rl`, typeset as horizontal text turned right.
    SidewaysRl = 3,
    /// `sideways-lr`: like `vertical-lr`, typeset as horizontal text turned left.
    SidewaysLr = 4,
}

impl WritingMode {
    /// The property's initial value.
    pub const INITIAL: Self = Self::HorizontalTb;

    /// Whether lines run horizontally.
    pub const fn is_horizontal(self) -> bool {
        matches!(self, Self::HorizontalTb)
    }

    /// Whether lines run vertically.
    pub const fn is_vertical(self) -> bool {
        !self.is_horizontal()
    }

    /// Whether the block axis runs against its physical axis, from right to
    /// left (section 6.4).
    pub const fn is_flipped_blocks(self) -> bool {
        matches!(self, Self::VerticalRl | Self::SidewaysRl)
    }

    /// Whether the inline axis runs from bottom to top for left-to-right text
    /// (section 6.4).
    pub const fn is_flipped_lines(self) -> bool {
        matches!(self, Self::SidewaysLr)
    }

    /// Joins this writing mode with a direction, for coordinate conversion.
    pub const fn to_writing_direction(self, direction: Direction) -> WritingDirectionMode {
        direction.writing_direction(self)
    }
}

impl Default for WritingMode {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `text-orientation` property (CSS Writing Modes 4, section 5.1).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum TextOrientation {
    /// `mixed`: horizontal scripts lie sideways, vertical ones stand.
    Mixed = 0,
    /// `upright`: all characters stand upright.
    Upright = 1,
    /// `sideways`: the whole line is horizontal text, turned right.
    Sideways = 2,
}

impl TextOrientation {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Mixed;
}

impl Default for TextOrientation {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `text-combine-upright` property (CSS Writing Modes 4, section 9.1).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum TextCombineUpright {
    /// `none`: characters are not combined.
    None = 0,
    /// `all`: the text is set side by side in one upright character box.
    All = 1,
}

impl TextCombineUpright {
    /// The property's initial value.
    pub const INITIAL: Self = Self::None;
}

impl Default for TextCombineUpright {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// How the glyphs of a run stand in their line: the combined effect of
/// `writing-mode` and `text-orientation`, found by [`font_orientation`].
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum FontOrientation {
    /// A horizontal line.
    Horizontal = 0,
    /// A vertical line set as horizontal text and then turned.
    VerticalRotated = 1,
    /// A vertical line; each character stands or lies by its script.
    VerticalMixed = 2,
    /// A vertical line with every character upright.
    VerticalUpright = 3,
}

impl FontOrientation {
    /// Whether the line is vertical.
    pub const fn is_vertical(self) -> bool {
        !matches!(self, Self::Horizontal)
    }

    /// Whether the run is typeset as horizontal text. That is the horizontal
    /// typographic mode, which sideways lines use too (section 3.2).
    pub const fn uses_horizontal_shaping(self) -> bool {
        matches!(self, Self::Horizontal | Self::VerticalRotated)
    }

    /// Whether the line is measured from the central baseline with vertical
    /// metrics, as `mixed` and `upright` text is (section 4.2).
    pub const fn uses_vertical_metrics(self) -> bool {
        matches!(self, Self::VerticalMixed | Self::VerticalUpright)
    }
}

impl Default for FontOrientation {
    fn default() -> Self {
        Self::Horizontal
    }
}

/// The glyph orientation that `writing-mode` and `text-orientation` give.
///
/// The sideways writing modes use the horizontal typographic mode, where
/// `text-orientation` has no effect (CSS Writing Modes 4, sections 3.2 and 5.1).
pub const fn font_orientation(
    writing_mode: WritingMode,
    text_orientation: TextOrientation,
) -> FontOrientation {
    match writing_mode {
        WritingMode::HorizontalTb => FontOrientation::Horizontal,
        WritingMode::SidewaysRl | WritingMode::SidewaysLr => FontOrientation::VerticalRotated,
        WritingMode::VerticalRl | WritingMode::VerticalLr => match text_orientation {
            TextOrientation::Mixed => FontOrientation::VerticalMixed,
            TextOrientation::Upright => FontOrientation::VerticalUpright,
            TextOrientation::Sideways => FontOrientation::VerticalRotated,
        },
    }
}

// ---------------------------------------------------------------------------
// CSS Inline Layout 3
// ---------------------------------------------------------------------------

/// The `line-height` property (CSS Inline Layout 3, section 5.1).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum LineHeight {
    /// `normal`: the font's own line spacing.
    Normal,
    /// A number to multiply the element's font size by.
    Number(f32),
    /// A length in CSS pixels.
    Length(f32),
    /// A percentage of the font size; `150.0` is `150%`.
    Percentage(f32),
}

impl Default for LineHeight {
    fn default() -> Self {
        Self::Normal
    }
}

/// The `vertical-align` property (CSS Inline Layout 3, section 4.2).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum VerticalAlign {
    /// `baseline`: on the parent's baseline.
    Baseline,
    /// `sub`: lowered to subscript position.
    Sub,
    /// `super`: raised to superscript position.
    Super,
    /// `text-top`: at the top of the parent's text.
    TextTop,
    /// `text-bottom`: at the bottom of the parent's text.
    TextBottom,
    /// `middle`: centred half an x-height above the parent's baseline.
    Middle,
    /// `top`: at the top of the line box.
    Top,
    /// `bottom`: at the bottom of the line box.
    Bottom,
    /// Raised from the baseline by a length in CSS pixels.
    Length(f32),
    /// Raised by a percentage of the line height; `50.0` is `50%`.
    Percentage(f32),
}

impl Default for VerticalAlign {
    fn default() -> Self {
        Self::Baseline
    }
}

/// The size and sink of an initial letter, for a value of `initial-letter`
/// other than `normal` (CSS Inline Layout 3, section 7.3).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct InitialLetter {
    /// How many lines the letter is high.
    pub size: f32,
    /// How many lines the letter sinks; `None` when it was left out.
    pub sink: Option<f32>,
}

impl InitialLetter {
    /// The number of lines the letter sinks.
    ///
    /// A sink that was left out behaves as `drop`: the size, rounded down to a
    /// whole number of at least one.
    pub fn effective_sink(&self) -> f32 {
        self.sink.unwrap_or_else(|| self.size.floor().max(1.0))
    }

    /// Whether this is a raised initial, one that sinks a single line.
    pub fn is_raised(&self) -> bool {
        self.effective_sink() <= 1.0
    }

    /// The height of the lines the letter spans, in the unit of `line_height`.
    pub fn compute_height(&self, line_height: f32) -> f32 {
        self.size * line_height
    }

    /// How far the letter's baseline lies below the first line's baseline, in
    /// the unit of `line_height`. A sink of one stays on the first baseline.
    pub fn compute_sink_offset(&self, line_height: f32) -> f32 {
        (self.effective_sink() - 1.0) * line_height
    }
}

// ---------------------------------------------------------------------------
// CSS Text 4
// ---------------------------------------------------------------------------

/// The `text-transform` property (CSS Text 4, section 2.1).
///
/// Chromium 147 does not accept `full-width` and `full-size-kana`.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum TextTransform {
    /// `none`.
    None = 0,
    /// `capitalize`: the first letter of each word in titlecase.
    Capitalize = 1,
    /// `uppercase`.
    Uppercase = 2,
    /// `lowercase`.
    Lowercase = 3,
    /// `full-width`: characters in their full-width forms.
    FullWidth = 4,
    /// `full-size-kana`: small kana as full-size kana.
    FullSizeKana = 5,
    /// `math-auto`: single letters in mathematical italic.
    MathAuto = 6,
}

impl TextTransform {
    /// The property's initial value.
    pub const INITIAL: Self = Self::None;
}

impl Default for TextTransform {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `white-space` property (CSS Text 3, section 3).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum WhiteSpace {
    /// `normal`: collapses white space and wraps.
    Normal = 0,
    /// `nowrap`: collapses white space and does not wrap.
    Nowrap = 1,
    /// `pre`: keeps white space and does not wrap.
    Pre = 2,
    /// `pre-wrap`: keeps white space and wraps.
    PreWrap = 3,
    /// `pre-line`: collapses spaces, keeps line breaks and wraps.
    PreLine = 4,
    /// `break-spaces`: `pre-wrap` where kept spaces take up space at line ends.
    BreakSpaces = 5,
}

impl WhiteSpace {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Normal;
}

impl Default for WhiteSpace {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `text-wrap` property (CSS Text 4, sections 5.4 and 5.5).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum TextWrap {
    /// `wrap`: lines wrap in the usual way.
    Wrap = 0,
    /// `nowrap`: lines do not wrap.
    Nowrap = 1,
    /// `balance`: lines get similar lengths.
    Balance = 2,
    /// `pretty`: prefers better line breaks to speed.
    Pretty = 3,
    /// `stable`: edits do not move the breaks of earlier lines.
    Stable = 4,
}

impl TextWrap {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Wrap;

    /// Whether wrapping is off.
    pub const fn is_nowrap(self) -> bool {
        matches!(self, Self::Nowrap)
    }

    /// Whether breaks are chosen by scoring several lines together, which only
    /// `balance` and `pretty` ask for.
    pub const fn uses_scoring(self) -> bool {
        matches!(self, Self::Balance | Self::Pretty)
    }
}

impl Default for TextWrap {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `word-break` property (CSS Text 4, section 6.1).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum WordBreak {
    /// `normal`: the usual rules of each script.
    Normal = 0,
    /// `break-all`: breaks between any two letters.
    BreakAll = 1,
    /// `keep-all`: no breaks inside words, also in Chinese and Japanese.
    KeepAll = 2,
    /// `break-word`: `normal` together with `overflow-wrap: anywhere`.
    BreakWord = 3,
    /// `auto-phrase`: `normal`, but keeps phrases together.
    AutoPhrase = 4,
}

impl WordBreak {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Normal;
}

impl Default for WordBreak {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `line-break` property (CSS Text 4, section 6.2).
///
/// `AfterWhiteSpace` is not in the specification, and Chromium 147 does not
/// accept it as a CSS keyword.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum LineBreak {
    /// `auto`: the strictness is up to the layout engine.
    Auto = 0,
    /// `loose`: the least strict rules.
    Loose = 1,
    /// `normal`: the most common rules.
    Normal = 2,
    /// `strict`: the strictest rules.
    Strict = 3,
    /// `anywhere`: a break is allowed around every character.
    Anywhere = 4,
    /// Breaks are allowed after white space.
    AfterWhiteSpace = 5,
}

impl LineBreak {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Auto;
}

impl Default for LineBreak {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `overflow-wrap` property (CSS Text 4, section 6.4).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum OverflowWrap {
    /// `normal`: lines break only where that is allowed.
    Normal = 0,
    /// `break-word`: like `anywhere`, but not for the min-content size.
    BreakWord = 1,
    /// `anywhere`: a word that does not fit may break at any point.
    Anywhere = 2,
}

impl OverflowWrap {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Normal;
}

impl Default for OverflowWrap {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `hyphens` property (CSS Text 4, section 6.3.1).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum Hyphens {
    /// `none`: words are not hyphenated.
    None = 0,
    /// `manual`: only where the text has a hyphenation character.
    Manual = 1,
    /// `auto`: also where the language allows it.
    Auto = 2,
}

impl Hyphens {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Manual;
}

impl Default for Hyphens {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `text-align` property (CSS Text 4, section 7.1).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum TextAlign {
    /// `left`.
    Left = 0,
    /// `right`.
    Right = 1,
    /// `center`.
    Center = 2,
    /// `justify`.
    Justify = 3,
    /// `start`: the line's start edge.
    Start = 4,
    /// `end`: the line's end edge.
    End = 5,
}

impl TextAlign {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Start;
}

impl Default for TextAlign {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `text-align-last` property (CSS Text 4, section 7.4).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum TextAlignLast {
    /// `auto`: follows `text-align`; `justify` becomes `start`.
    Auto = 0,
    /// `start`.
    Start = 1,
    /// `end`.
    End = 2,
    /// `left`.
    Left = 3,
    /// `right`.
    Right = 4,
    /// `center`.
    Center = 5,
    /// `justify`.
    Justify = 6,
}

impl TextAlignLast {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Auto;
}

impl Default for TextAlignLast {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `text-justify` property (CSS Text 4, section 7.5).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum TextJustify {
    /// `auto`: the layout engine chooses the method.
    Auto = 0,
    /// `none`: no justification.
    None = 1,
    /// `inter-word`: space is added between words.
    InterWord = 2,
    /// `inter-character`: space is added between characters.
    InterCharacter = 3,
}

impl TextJustify {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Auto;
}

impl Default for TextJustify {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `tab-size` property (CSS Text 4, section 4.4).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum TabSize {
    /// A number of space advances.
    Spaces(u32),
    /// A length in CSS pixels.
    Length(f32),
}

impl Default for TabSize {
    fn default() -> Self {
        Self::Spaces(8)
    }
}

/// The `hanging-punctuation` property (CSS Text 4, section 9.2.1).
///
/// The fields are its keywords. A parsed value never has both `force_end` and
/// `allow_end`. Chromium 147 does not support the property.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct HangingPunctuation {
    /// `first`: an opening bracket or quote at the start hangs.
    pub first: bool,
    /// `last`: a closing bracket or quote at the end hangs.
    pub last: bool,
    /// `force-end`: a stop or comma at the end of a line hangs.
    pub force_end: bool,
    /// `allow-end`: a stop or comma at the end of a line hangs if it does not fit.
    pub allow_end: bool,
}

impl HangingPunctuation {
    /// The initial value, `none`.
    pub const NONE: Self = Self {
        first: false,
        last: false,
        force_end: false,
        allow_end: false,
    };

    /// Whether no punctuation hangs.
    pub const fn is_none(self) -> bool {
        !(self.first || self.last || self.force_end || self.allow_end)
    }
}

impl Default for HangingPunctuation {
    fn default() -> Self {
        Self::NONE
    }
}

// ---------------------------------------------------------------------------
// CSS Text Decoration 4
// ---------------------------------------------------------------------------

/// The `text-decoration-line` property (CSS Text Decoration 4, section 2.1): a
/// set of lines, one bit each. Join two sets with `|` on the inner numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct TextDecorationLine(pub u8);

impl TextDecorationLine {
    /// The initial value, `none`.
    pub const NONE: Self = Self(0);
    /// `underline`.
    pub const UNDERLINE: Self = Self(1);
    /// `overline`.
    pub const OVERLINE: Self = Self(1 << 1);
    /// `line-through`.
    pub const LINE_THROUGH: Self = Self(1 << 2);

    /// Whether the set is empty.
    pub const fn is_none(self) -> bool {
        self.0 == 0
    }

    /// Whether the set has `underline`.
    pub const fn has_underline(self) -> bool {
        self.contains(Self::UNDERLINE)
    }

    /// Whether the set has `overline`.
    pub const fn has_overline(self) -> bool {
        self.contains(Self::OVERLINE)
    }

    /// Whether the set has `line-through`.
    pub const fn has_line_through(self) -> bool {
        self.contains(Self::LINE_THROUGH)
    }

    const fn contains(self, line: Self) -> bool {
        self.0 & line.0 != 0
    }
}

impl Default for TextDecorationLine {
    fn default() -> Self {
        Self::NONE
    }
}

/// The `text-decoration-style` property (CSS Text Decoration 4, section 2.2).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum TextDecorationStyle {
    /// `solid`.
    Solid = 0,
    /// `double`.
    Double = 1,
    /// `dotted`.
    Dotted = 2,
    /// `dashed`.
    Dashed = 3,
    /// `wavy`.
    Wavy = 4,
}

impl TextDecorationStyle {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Solid;
}

impl Default for TextDecorationStyle {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `text-decoration-thickness` property (CSS Text Decoration 4, section 2.4).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum TextDecorationThickness {
    /// `auto`: the layout engine chooses.
    Auto,
    /// `from-font`: the font's own thickness, or `auto` without one.
    FromFont,
    /// A length in CSS pixels.
    Length(f32),
}

impl Default for TextDecorationThickness {
    fn default() -> Self {
        Self::Auto
    }
}

/// The `text-decoration-skip-ink` property (CSS Text Decoration 4, section 2.10.5).
///
/// Chromium 147 does not accept `all`.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum TextDecorationSkipInk {
    /// `none`: lines run through glyphs.
    None = 0,
    /// `auto`: lines may leave gaps where glyphs cross them.
    Auto = 1,
    /// `all`: lines always leave gaps where glyphs cross them.
    All = 2,
}

impl TextDecorationSkipInk {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Auto;
}

impl Default for TextDecorationSkipInk {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `text-underline-position` property (CSS Text Decoration 4, section 2.7).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum TextUnderlinePosition {
    /// `auto`: at or under the alphabetic baseline.
    Auto = 0,
    /// `under`: under the element's text.
    Under = 1,
    /// `left`: in vertical text, on the left as if `under`.
    Left = 2,
    /// `right`: in vertical text, on the right as if `under`.
    Right = 3,
}

impl TextUnderlinePosition {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Auto;
}

impl Default for TextUnderlinePosition {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The shape in `text-emphasis-style` (CSS Text Decoration 4, section 3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum TextEmphasisMark {
    /// `none`: no marks.
    None,
    /// `dot`: small circles.
    Dot,
    /// `circle`: large circles.
    Circle,
    /// `double-circle`.
    DoubleCircle,
    /// `triangle`.
    Triangle,
    /// `sesame`.
    Sesame,
    /// A string; its first character is the mark.
    Custom(char),
}

impl TextEmphasisMark {
    /// The property's initial value.
    pub const INITIAL: Self = Self::None;

    /// The character to draw, or `None` when there are no marks. `fill` does
    /// not change a custom mark.
    pub const fn character(self, fill: TextEmphasisFill) -> Option<char> {
        let (filled, open) = match self {
            Self::None => return None,
            Self::Dot => ('\u{2022}', '\u{25E6}'),
            Self::Circle => ('\u{25CF}', '\u{25CB}'),
            Self::DoubleCircle => ('\u{25C9}', '\u{25CE}'),
            Self::Triangle => ('\u{25B2}', '\u{25B3}'),
            Self::Sesame => ('\u{FE45}', '\u{FE46}'),
            Self::Custom(mark) => (mark, mark),
        };
        Some(match fill {
            TextEmphasisFill::Filled => filled,
            TextEmphasisFill::Open => open,
        })
    }
}

impl Default for TextEmphasisMark {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The fill in `text-emphasis-style` (CSS Text Decoration 4, section 3.1).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum TextEmphasisFill {
    /// `filled`: a solid shape.
    Filled = 0,
    /// `open`: an outline.
    Open = 1,
}

impl TextEmphasisFill {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Filled;
}

impl Default for TextEmphasisFill {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `text-emphasis-position` property (CSS Text Decoration 4, section 3.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct TextEmphasisPosition {
    /// In horizontal lines, marks go over the text (`over`), not `under`.
    pub over: bool,
    /// In vertical lines, marks go to the right of the text, not the `left`.
    pub right: bool,
}

impl TextEmphasisPosition {
    /// The initial value, `over right`.
    pub const INITIAL: Self = Self {
        over: true,
        right: true,
    };
}

impl Default for TextEmphasisPosition {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// One shadow of the `text-shadow` property (CSS Text Decoration 4, section 4).
/// Lengths are in CSS pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct TextShadow {
    /// Distance to the right.
    pub offset_x: f32,
    /// Distance down.
    pub offset_y: f32,
    /// Blur radius; zero gives a sharp shadow.
    pub blur_radius: f32,
    /// Colour of the shadow.
    pub color: Color,
}

// ---------------------------------------------------------------------------
// CSS Ruby Annotation Layout 1
// ---------------------------------------------------------------------------

/// The `ruby-position` property (CSS Ruby 1, section 4.1).
///
/// The specification's initial value is `alternate`. Chromium 147 has only these
/// two keywords and starts with `over`, which is what `alternate` means for the
/// first level of annotations.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum RubyPosition {
    /// `over`: the annotation is on the over side of the base.
    Over = 0,
    /// `under`: the annotation is on the under side of the base.
    Under = 1,
}

impl RubyPosition {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Over;

    /// Whether the annotation is on the over side.
    pub const fn is_over(self) -> bool {
        matches!(self, Self::Over)
    }

    /// Whether the annotation is on the under side.
    pub const fn is_under(self) -> bool {
        matches!(self, Self::Under)
    }
}

impl Default for RubyPosition {
    fn default() -> Self {
        Self::INITIAL
    }
}

/// The `ruby-align` property (CSS Ruby 1, section 4.3).
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum RubyAlign {
    /// `space-around`: free space goes between and around the parts.
    SpaceAround = 0,
    /// `center`: the content is centred.
    Center = 1,
    /// `space-between`: free space goes between the parts.
    SpaceBetween = 2,
    /// `start`: the content is at the start edge.
    Start = 3,
}

impl RubyAlign {
    /// The property's initial value.
    pub const INITIAL: Self = Self::SpaceAround;
}

impl Default for RubyAlign {
    fn default() -> Self {
        Self::INITIAL
    }
}

// ---------------------------------------------------------------------------
// CSS Lists 3
// ---------------------------------------------------------------------------

/// The `list-style-type` property (CSS Lists 3, section 3.4), as far as the
/// renderer draws it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum ListStyleType {
    /// `none`: no marker text.
    None,
    /// `disc`: a filled circle.
    Disc,
    /// `disclosure-open`: the sign of an open `details` element.
    DisclosureOpen,
    /// `disclosure-closed`: the sign of a closed `details` element.
    DisclosureClosed,
    Circle,
    Square,
    Decimal,
    DecimalLeadingZero,
    LowerAlpha,
    UpperAlpha,
    LowerRoman,
    UpperRoman,
    LowerGreek,
    /// A string, which is the whole marker (CSS Lists 3, section 3.1).
    String(crate::counter_names::Name),
    /// A counter style nobody has defined. It counts as `decimal` does
    /// (CSS Counter Styles 3, section 2).
    Unknown(crate::counter_names::Name),
}

impl ListStyleType {
    /// The values that have a number in the C interface, in its order.
    pub const NUMBERED: [Self; 13] = [
        Self::None,
        Self::Disc,
        Self::DisclosureOpen,
        Self::DisclosureClosed,
        Self::Circle,
        Self::Square,
        Self::Decimal,
        Self::DecimalLeadingZero,
        Self::LowerAlpha,
        Self::UpperAlpha,
        Self::LowerRoman,
        Self::UpperRoman,
        Self::LowerGreek,
    ];
}

/// The `list-style-position` property (CSS Lists 3, section 3.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum ListStylePosition {
    /// `outside`: the marker is outside the list item's box.
    Outside,
    /// `inside`: the marker is the first inline content of the item.
    Inside,
}

// ---------------------------------------------------------------------------
// CSS Fonts 4
// ---------------------------------------------------------------------------

/// The `font-palette` property (CSS Fonts 4, section 9.1).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum FontPalette {
    /// `normal`: the font's default palette.
    Normal,
    /// `light`: a palette for light backgrounds.
    Light,
    /// `dark`: a palette for dark backgrounds.
    Dark,
    /// A palette that `@font-palette-values` defines, by its name.
    Custom(String),
}

impl FontPalette {
    /// The property's initial value.
    pub const INITIAL: Self = Self::Normal;

    /// Whether the font's default palette is used.
    pub const fn is_normal(&self) -> bool {
        matches!(self, Self::Normal)
    }
}

impl Default for FontPalette {
    fn default() -> Self {
        Self::INITIAL
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that the listed variants are numbered 0, 1, 2 and so on, which is
    /// how the C ABI numbers them.
    macro_rules! assert_numbered {
        ($($type:ident: $($variant:ident)+;)+) => {$(
            let numbers = [$($type::$variant as u8),+];
            assert!(
                numbers.iter().copied().eq(0..numbers.len() as u8),
                "{}: {numbers:?}",
                stringify!($type),
            );
            assert_eq!(size_of::<$type>(), 1, "{}", stringify!($type));
        )+};
    }

    /// Checks `INITIAL` and `Default` against the initial value that Chromium
    /// 147 reports for the property (`style-facts-v1`).
    macro_rules! assert_initial {
        ($($type:ident: $variant:ident;)+) => {$(
            assert_eq!($type::INITIAL, $type::$variant);
            assert_eq!($type::default(), $type::$variant);
        )+};
    }

    const DISPLAYS: [Display; 21] = [
        Display::None,
        Display::Inline,
        Display::Block,
        Display::Flex,
        Display::Grid,
        Display::InlineBlock,
        Display::InlineFlex,
        Display::InlineGrid,
        Display::FlowRoot,
        Display::Table,
        Display::ListItem,
        Display::Contents,
        Display::InlineTable,
        Display::TableRowGroup,
        Display::TableHeaderGroup,
        Display::TableFooterGroup,
        Display::TableRow,
        Display::TableCell,
        Display::TableColumnGroup,
        Display::TableColumn,
        Display::TableCaption,
    ];

    #[track_caller]
    fn assert_displays(predicate: fn(Display) -> bool, expected: &[Display]) {
        let matching: Vec<_> = DISPLAYS
            .into_iter()
            .filter(|display| predicate(*display))
            .collect();
        assert_eq!(matching, expected);
    }

    #[test]
    fn discriminants_are_the_abi_numbers() {
        assert!(DISPLAYS.into_iter().map(|display| display as u8).eq(0..21));
        assert_eq!(size_of::<Display>(), 1);
        assert_numbered! {
            Visibility: Visible Hidden Collapse;
            Position: Static Relative Absolute Fixed Sticky;
            Float: None Left Right;
            Clear: None Left Right Both;
            BoxSizing: ContentBox BorderBox;
            Overflow: Visible Hidden Scroll Auto Clip;
            OverflowClipBox: ContentBox PaddingBox BorderBox;
            TextOverflow: Clip Ellipsis;
            ScrollbarGutter: Auto Stable StableBothEdges;
            ScrollbarWidth: Auto Thin None;
            Resize: None Both Horizontal Vertical Block Inline;
            BackgroundAttachment: Scroll Fixed Local;
            BackgroundClip: BorderBox PaddingBox ContentBox BorderArea Text;
            BorderStyle: None Hidden Dotted Dashed Solid Double Groove Ridge Inset Outset;
            FlexDirection: Row RowReverse Column ColumnReverse;
            FlexWrap: Nowrap Wrap WrapReverse;
            OverflowAlignment: Default Unsafe Safe;
            ContentPosition: Normal Baseline LastBaseline Center Start End FlexStart FlexEnd Left
                Right;
            ContentDistribution: Default SpaceBetween SpaceAround SpaceEvenly Stretch;
            ItemPosition: Legacy Auto Normal Stretch Baseline LastBaseline Center Start End
                SelfStart SelfEnd FlexStart FlexEnd Left Right;
            BreakValue: Auto Avoid AvoidPage AvoidColumn Page Column Left Right Always;
            BreakInside: Auto Avoid AvoidPage AvoidColumn;
            BoxDecorationBreak: Slice Clone;
            ColumnFill: Balance BalanceAll Auto;
            ColumnSpan: None All;
            ColumnWrap: Auto Wrap NoWrap;
            Direction: Ltr Rtl;
            UnicodeBidi: Normal Embed Override Isolate IsolateOverride Plaintext;
            WritingMode: HorizontalTb VerticalRl VerticalLr SidewaysRl SidewaysLr;
            TextOrientation: Mixed Upright Sideways;
            TextCombineUpright: None All;
            FontOrientation: Horizontal VerticalRotated VerticalMixed VerticalUpright;
            TextTransform: None Capitalize Uppercase Lowercase FullWidth FullSizeKana MathAuto;
            WhiteSpace: Normal Nowrap Pre PreWrap PreLine BreakSpaces;
            TextWrap: Wrap Nowrap Balance Pretty Stable;
            WordBreak: Normal BreakAll KeepAll BreakWord AutoPhrase;
            LineBreak: Auto Loose Normal Strict Anywhere AfterWhiteSpace;
            OverflowWrap: Normal BreakWord Anywhere;
            Hyphens: None Manual Auto;
            TextAlign: Left Right Center Justify Start End;
            TextAlignLast: Auto Start End Left Right Center Justify;
            TextJustify: Auto None InterWord InterCharacter;
            TextDecorationStyle: Solid Double Dotted Dashed Wavy;
            TextDecorationSkipInk: None Auto All;
            TextUnderlinePosition: Auto Under Left Right;
            TextEmphasisFill: Filled Open;
            RubyPosition: Over Under;
            RubyAlign: SpaceAround Center SpaceBetween Start;
        }
    }

    #[test]
    fn initial_values_match_the_recorded_ones() {
        assert_initial! {
            Display: Inline;
            Visibility: Visible;
            Position: Static;
            Float: None;
            Clear: None;
            BoxSizing: ContentBox;
            Overflow: Visible;
            TextOverflow: Clip;
            ScrollbarGutter: Auto;
            ScrollbarWidth: Auto;
            Resize: None;
            BorderStyle: None;
            FlexDirection: Row;
            FlexWrap: Nowrap;
            BreakValue: Auto;
            BreakInside: Auto;
            BoxDecorationBreak: Slice;
            ColumnFill: Balance;
            ColumnSpan: None;
            ColumnWrap: Auto;
            Direction: Ltr;
            UnicodeBidi: Normal;
            WritingMode: HorizontalTb;
            TextOrientation: Mixed;
            TextCombineUpright: None;
            TextTransform: None;
            WhiteSpace: Normal;
            TextWrap: Wrap;
            WordBreak: Normal;
            LineBreak: Auto;
            OverflowWrap: Normal;
            Hyphens: Manual;
            TextAlign: Start;
            TextAlignLast: Auto;
            TextJustify: Auto;
            TextDecorationStyle: Solid;
            TextDecorationSkipInk: Auto;
            TextUnderlinePosition: Auto;
            TextEmphasisMark: None;
            RubyPosition: Over;
            RubyAlign: SpaceAround;
            FontPalette: Normal;
        }
        assert_eq!(
            BackgroundAttachment::default(),
            BackgroundAttachment::Scroll
        );
        assert_eq!(BackgroundClip::default(), BackgroundClip::BorderBox);
        assert_eq!(OverflowClipBox::default(), OverflowClipBox::PaddingBox);
        assert_eq!(LineHeight::default(), LineHeight::Normal);
        assert_eq!(VerticalAlign::default(), VerticalAlign::Baseline);
        assert_eq!(TabSize::default(), TabSize::Spaces(8));
        assert_eq!(
            TextDecorationThickness::default(),
            TextDecorationThickness::Auto
        );
        assert!(TextDecorationLine::default().is_none());
    }

    #[test]
    fn display_outer_types() {
        assert_displays(
            Display::is_block_level,
            &[
                Display::Block,
                Display::Flex,
                Display::Grid,
                Display::FlowRoot,
                Display::Table,
                Display::ListItem,
            ],
        );
        assert_displays(
            Display::is_inline_level,
            &[
                Display::Inline,
                Display::InlineBlock,
                Display::InlineFlex,
                Display::InlineGrid,
                Display::InlineTable,
            ],
        );
    }

    #[test]
    fn display_containers() {
        assert_displays(Display::is_flex, &[Display::Flex, Display::InlineFlex]);
        assert_displays(Display::is_grid, &[Display::Grid, Display::InlineGrid]);
        assert_displays(
            Display::is_table_wrapper,
            &[Display::Table, Display::InlineTable],
        );
    }

    #[test]
    fn captions_are_not_table_internal() {
        assert_displays(
            Display::is_table_internal,
            &[
                Display::TableRowGroup,
                Display::TableHeaderGroup,
                Display::TableFooterGroup,
                Display::TableRow,
                Display::TableCell,
                Display::TableColumnGroup,
                Display::TableColumn,
            ],
        );
    }

    #[test]
    fn displays_that_establish_a_formatting_context() {
        assert_displays(
            Display::is_new_formatting_context,
            &[
                Display::Flex,
                Display::Grid,
                Display::InlineBlock,
                Display::InlineFlex,
                Display::InlineGrid,
                Display::FlowRoot,
                Display::Table,
                Display::InlineTable,
                Display::TableCell,
                Display::TableCaption,
            ],
        );
    }

    #[test]
    fn positioning_schemes() {
        let schemes = [
            (Position::Static, false, false),
            (Position::Relative, true, false),
            (Position::Absolute, true, true),
            (Position::Fixed, true, true),
            (Position::Sticky, true, false),
        ];
        for (position, positioned, absolute) in schemes {
            assert_eq!(position.is_positioned(), positioned, "{position:?}");
            assert_eq!(
                position.is_absolutely_positioned(),
                absolute,
                "{position:?}"
            );
            assert_eq!(position.is_in_flow(), !absolute, "{position:?}");
        }
    }

    #[test]
    fn overflow_clips_and_scrolls() {
        let values = [
            (Overflow::Visible, false, false),
            (Overflow::Hidden, true, false),
            (Overflow::Scroll, true, true),
            (Overflow::Auto, true, true),
            (Overflow::Clip, true, false),
        ];
        for (overflow, clips, scrolls) in values {
            assert_eq!(overflow.is_clipping(), clips, "{overflow:?}");
            assert_eq!(overflow.is_scrollable(), scrolls, "{overflow:?}");
        }
    }

    #[test]
    fn scrollbar_gutter_edges() {
        let values = [
            (ScrollbarGutter::Auto, false, false),
            (ScrollbarGutter::Stable, true, false),
            (ScrollbarGutter::StableBothEdges, true, true),
        ];
        for (gutter, stable, both) in values {
            assert_eq!(gutter.is_stable(), stable, "{gutter:?}");
            assert_eq!(gutter.both_edges(), both, "{gutter:?}");
        }
    }

    #[test]
    fn border_styles_that_draw() {
        assert!(!BorderStyle::None.has_visible_border());
        assert!(!BorderStyle::Hidden.has_visible_border());
        for style in [
            BorderStyle::Dotted,
            BorderStyle::Dashed,
            BorderStyle::Solid,
            BorderStyle::Double,
            BorderStyle::Groove,
            BorderStyle::Ridge,
            BorderStyle::Inset,
            BorderStyle::Outset,
        ] {
            assert!(style.has_visible_border(), "{style:?}");
        }
    }

    #[test]
    fn flex_axes_and_lines() {
        let directions = [
            (FlexDirection::Row, false, false),
            (FlexDirection::RowReverse, false, true),
            (FlexDirection::Column, true, false),
            (FlexDirection::ColumnReverse, true, true),
        ];
        for (direction, column, reverse) in directions {
            assert_eq!(direction.is_column(), column, "{direction:?}");
            assert_eq!(direction.is_reverse(), reverse, "{direction:?}");
        }
        let wraps = [
            (FlexWrap::Nowrap, false, false),
            (FlexWrap::Wrap, true, false),
            (FlexWrap::WrapReverse, true, true),
        ];
        for (wrap, multi_line, reverse) in wraps {
            assert_eq!(wrap.is_wrap(), multi_line, "{wrap:?}");
            assert_eq!(wrap.is_wrap_reverse(), reverse, "{wrap:?}");
        }
    }

    #[test]
    fn content_alignment_constructors() {
        let normal = ContentAlignment::default();
        assert_eq!(normal, ContentAlignment::INITIAL);
        assert_eq!(normal.position, ContentPosition::INITIAL);
        assert_eq!(normal.distribution, ContentDistribution::INITIAL);
        assert_eq!(normal.overflow, OverflowAlignment::INITIAL);
        assert_eq!(
            ContentAlignment::new(ContentPosition::Center),
            ContentAlignment {
                position: ContentPosition::Center,
                ..normal
            }
        );
        assert_eq!(
            ContentAlignment::with_distribution(ContentDistribution::SpaceEvenly),
            ContentAlignment {
                distribution: ContentDistribution::SpaceEvenly,
                ..normal
            }
        );
    }

    #[test]
    fn item_alignment_constructors() {
        assert_eq!(ItemAlignment::INITIAL_ITEMS.position, ItemPosition::Normal);
        assert_eq!(ItemAlignment::INITIAL_SELF.position, ItemPosition::Auto);
        assert_eq!(ItemAlignment::default(), ItemAlignment::INITIAL_ITEMS);
        assert_eq!(
            ItemAlignment::new(ItemPosition::End).overflow,
            OverflowAlignment::Default
        );
        assert_eq!(
            ItemAlignment::with_overflow(ItemPosition::Center, OverflowAlignment::Safe),
            ItemAlignment {
                position: ItemPosition::Center,
                overflow: OverflowAlignment::Safe,
            }
        );
    }

    #[test]
    fn forced_and_avoided_breaks() {
        let values = [
            (BreakValue::Auto, false, false),
            (BreakValue::Avoid, false, true),
            (BreakValue::AvoidPage, false, true),
            (BreakValue::AvoidColumn, false, true),
            (BreakValue::Page, true, false),
            (BreakValue::Column, true, false),
            (BreakValue::Left, true, false),
            (BreakValue::Right, true, false),
            (BreakValue::Always, true, false),
        ];
        for (value, forced, avoid) in values {
            assert_eq!(value.is_forced(), forced, "{value:?}");
            assert_eq!(value.is_avoid(), avoid, "{value:?}");
        }
        assert!(!BreakInside::Auto.is_avoid());
        assert!(BreakInside::Avoid.is_avoid());
        assert!(BreakInside::AvoidPage.is_avoid());
        assert!(BreakInside::AvoidColumn.is_avoid());
    }

    #[test]
    fn page_break_keywords() {
        let keywords = [
            ("auto", BreakValue::Auto),
            ("always", BreakValue::Page),
            ("avoid", BreakValue::Avoid),
            ("left", BreakValue::Left),
            ("right", BreakValue::Right),
            ("column", BreakValue::Auto),
        ];
        for (keyword, value) in keywords {
            assert_eq!(BreakValue::from_legacy_page_break(keyword), value);
        }
        let inside = [
            ("auto", BreakInside::Auto),
            ("avoid", BreakInside::Avoid),
            ("always", BreakInside::Auto),
        ];
        for (keyword, value) in inside {
            assert_eq!(BreakInside::from_legacy_page_break_inside(keyword), value);
        }
    }

    #[test]
    fn writing_modes_give_the_flow_directions() {
        let modes = [
            (WritingMode::HorizontalTb, true, false, false),
            (WritingMode::VerticalRl, false, true, false),
            (WritingMode::VerticalLr, false, false, false),
            (WritingMode::SidewaysRl, false, true, false),
            (WritingMode::SidewaysLr, false, false, true),
        ];
        for (mode, horizontal, flipped_blocks, flipped_lines) in modes {
            assert_eq!(mode.is_horizontal(), horizontal, "{mode:?}");
            assert_eq!(mode.is_vertical(), !horizontal, "{mode:?}");
            for (direction, rtl) in [(Direction::Ltr, false), (Direction::Rtl, true)] {
                let joined =
                    WritingDirectionMode::new(horizontal, flipped_blocks, flipped_lines, rtl);
                assert_eq!(direction.writing_direction(mode), joined, "{mode:?}");
                assert_eq!(mode.to_writing_direction(direction), joined, "{mode:?}");
            }
        }
    }

    #[test]
    fn text_orientation_only_matters_in_vertical_typographic_modes() {
        let orientations = [
            (TextOrientation::Mixed, FontOrientation::VerticalMixed),
            (TextOrientation::Upright, FontOrientation::VerticalUpright),
            (TextOrientation::Sideways, FontOrientation::VerticalRotated),
        ];
        for (text, vertical) in orientations {
            for (mode, expected) in [
                (WritingMode::HorizontalTb, FontOrientation::Horizontal),
                (WritingMode::VerticalRl, vertical),
                (WritingMode::VerticalLr, vertical),
                (WritingMode::SidewaysRl, FontOrientation::VerticalRotated),
                (WritingMode::SidewaysLr, FontOrientation::VerticalRotated),
            ] {
                assert_eq!(font_orientation(mode, text), expected, "{mode:?} {text:?}");
            }
        }
    }

    #[test]
    fn font_orientations_choose_shaping_and_metrics() {
        let orientations = [
            (FontOrientation::Horizontal, false, true),
            (FontOrientation::VerticalRotated, true, true),
            (FontOrientation::VerticalMixed, true, false),
            (FontOrientation::VerticalUpright, true, false),
        ];
        for (orientation, vertical, horizontal_shaping) in orientations {
            assert_eq!(orientation.is_vertical(), vertical);
            assert_eq!(orientation.uses_horizontal_shaping(), horizontal_shaping);
            assert_eq!(orientation.uses_vertical_metrics(), !horizontal_shaping);
        }
    }

    #[test]
    fn a_missing_sink_drops_the_letter_by_its_whole_lines() {
        let sink = |size| InitialLetter { size, sink: None }.effective_sink();
        assert_eq!(sink(3.0), 3.0);
        assert_eq!(sink(2.51), 2.0);
        assert_eq!(sink(1.0), 1.0);
        assert_eq!(sink(0.5), 1.0);
    }

    #[test]
    fn initial_letter_geometry() {
        let dropped = InitialLetter {
            size: 3.0,
            sink: None,
        };
        let sunken = InitialLetter {
            size: 3.0,
            sink: Some(2.0),
        };
        let raised = InitialLetter {
            size: 3.0,
            sink: Some(1.0),
        };
        for (letter, offset, is_raised) in [
            (dropped, 40.0, false),
            (sunken, 20.0, false),
            (raised, 0.0, true),
        ] {
            assert_eq!(letter.compute_height(20.0), 60.0);
            assert_eq!(letter.compute_sink_offset(20.0), offset);
            assert_eq!(letter.is_raised(), is_raised);
        }
    }

    #[test]
    fn text_wrap_strategies() {
        let values = [
            (TextWrap::Wrap, false, false),
            (TextWrap::Nowrap, true, false),
            (TextWrap::Balance, false, true),
            (TextWrap::Pretty, false, true),
            (TextWrap::Stable, false, false),
        ];
        for (wrap, nowrap, scoring) in values {
            assert_eq!(wrap.is_nowrap(), nowrap, "{wrap:?}");
            assert_eq!(wrap.uses_scoring(), scoring, "{wrap:?}");
        }
    }

    #[test]
    fn any_hanging_punctuation_keyword_counts() {
        let none = HangingPunctuation::default();
        assert!(none.is_none());
        for value in [
            HangingPunctuation {
                first: true,
                ..none
            },
            HangingPunctuation { last: true, ..none },
            HangingPunctuation {
                force_end: true,
                ..none
            },
            HangingPunctuation {
                allow_end: true,
                ..none
            },
        ] {
            assert!(!value.is_none(), "{value:?}");
        }
    }

    #[test]
    fn decoration_lines_are_separate_bits() {
        let lines = |line: TextDecorationLine| {
            (
                line.has_underline(),
                line.has_overline(),
                line.has_line_through(),
            )
        };
        assert_eq!(lines(TextDecorationLine::NONE), (false, false, false));
        assert_eq!(lines(TextDecorationLine::UNDERLINE), (true, false, false));
        assert_eq!(lines(TextDecorationLine::OVERLINE), (false, true, false));
        assert_eq!(
            lines(TextDecorationLine::LINE_THROUGH),
            (false, false, true)
        );
        let two = TextDecorationLine(
            TextDecorationLine::UNDERLINE.0 | TextDecorationLine::LINE_THROUGH.0,
        );
        assert_eq!(lines(two), (true, false, true));
        assert!(!two.is_none());
    }

    #[test]
    fn emphasis_mark_characters() {
        let marks = [
            (TextEmphasisMark::Dot, '\u{2022}', '\u{25E6}'),
            (TextEmphasisMark::Circle, '\u{25CF}', '\u{25CB}'),
            (TextEmphasisMark::DoubleCircle, '\u{25C9}', '\u{25CE}'),
            (TextEmphasisMark::Triangle, '\u{25B2}', '\u{25B3}'),
            (TextEmphasisMark::Sesame, '\u{FE45}', '\u{FE46}'),
            (TextEmphasisMark::Custom('x'), 'x', 'x'),
        ];
        for (mark, filled, open) in marks {
            assert_eq!(mark.character(TextEmphasisFill::Filled), Some(filled));
            assert_eq!(mark.character(TextEmphasisFill::Open), Some(open));
        }
        assert_eq!(
            TextEmphasisMark::None.character(TextEmphasisFill::INITIAL),
            None
        );
        assert_eq!(TextEmphasisFill::default(), TextEmphasisFill::Filled);
        assert_eq!(
            TextEmphasisPosition::default(),
            TextEmphasisPosition {
                over: true,
                right: true,
            }
        );
    }

    #[test]
    fn ruby_sides() {
        assert!(RubyPosition::Over.is_over() && !RubyPosition::Over.is_under());
        assert!(RubyPosition::Under.is_under() && !RubyPosition::Under.is_over());
    }

    #[test]
    fn only_the_default_palette_is_normal() {
        assert!(FontPalette::Normal.is_normal());
        for palette in [
            FontPalette::Light,
            FontPalette::Dark,
            FontPalette::Custom("--brand".into()),
        ] {
            assert!(!palette.is_normal(), "{palette:?}");
        }
    }
}
