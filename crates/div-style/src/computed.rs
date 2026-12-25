//! ComputedStyle — the resolved style for a single element.
//!
//! Extracted from Blink's `ComputedStyle` (core/style/computed_style.h)
//! and the generated `ComputedStyleBase` (computed_style_base.h).
//!
//! Every property here has the exact same initial value as Blink's. Fields
//! that Blink bit-packs are stored as typed enums. Lengths use `div_geometry::Length`.

use div_geometry::{Length, RasterConfiguration};
use std::ops::{Deref, DerefMut};

use crate::color::{Color, StyleColor};
use crate::enums::*;
use crate::font_types::*;
use crate::layout_systems::*;
use crate::typography::*;

/// CSS `aspect-ratio` property — stores the ratio and optional auto flag.
///
/// `aspect-ratio: auto` → `None` at the ComputedStyle level.
/// `aspect-ratio: 16/9` → `Some(AspectRatio { ratio: (16.0, 9.0), auto_flag: false })`.
/// `aspect-ratio: auto 16/9` → `Some(AspectRatio { ratio: (16.0, 9.0), auto_flag: true })`.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct AspectRatio {
    /// Width / height components. E.g., `(16.0, 9.0)` for 16:9.
    pub ratio: (f32, f32),
    /// If true, the intrinsic aspect ratio is preferred over the specified one
    /// (CSS Sizing L3: `aspect-ratio: auto 16/9`).
    pub auto_flag: bool,
}

/// A single box-shadow layer.
///
/// CSS syntax: `[inset?] <offset-x> <offset-y> [<blur-radius>] [<spread-radius>] [<color>]`
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct BoxShadow {
    pub offset_x: f32,
    pub offset_y: f32,
    pub blur_radius: f32,
    pub spread_radius: f32,
    pub color: Color,
    pub inset: bool,
}

/// One item in the computed value of CSS `content`.
///
/// Replaced generated content (`url()`, gradients, and other CSS images) is
/// deliberately not represented here; it remains owned by the image path.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum GeneratedContentItem {
    String(String),
    Attribute(String),
    Counter {
        name: String,
        style: CounterStyle,
    },
    Counters {
        name: String,
        separator: String,
        style: CounterStyle,
    },
    OpenQuote,
    CloseQuote,
    NoOpenQuote,
    NoCloseQuote,
}

/// CSS2 counter styles used by generated-content tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum CounterStyle {
    Decimal,
    DecimalLeadingZero,
    LowerAlpha,
    UpperAlpha,
    LowerRoman,
    UpperRoman,
}

/// One named operation in `counter-reset`, `counter-set`, or
/// `counter-increment`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct CounterOperation {
    pub name: String,
    pub value: i32,
}

/// One nesting-level pair in the inherited CSS `quotes` property.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct QuotePair {
    pub open: String,
    pub close: String,
}

/// Computed modern/compatibility line clamp limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum LineClamp {
    None,
    Auto,
    Lines(u32),
    /// An authored count requiring a vertical legacy box.
    LegacyLines(u32),
}

/// The marker appended at a line-clamp point.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum BlockEllipsis {
    Auto,
    NoEllipsis,
    String(String),
}

/// Legacy WebKit box orientation. It is consumed only to activate the
/// `-webkit-line-clamp` compatibility layout, not as old-flexbox support.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum WebkitBoxOrient {
    Horizontal,
    Vertical,
}

/// The subset of CSS `position-area` alignment areas represented by layout.
/// Each value identifies an edge/corner outside the anchor's border box, or
/// its center area. `None` is the initial value and disables anchor-area
/// positioning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum PositionArea {
    None,
    TopLeft,
    TopCenter,
    TopRight,
    LeftCenter,
    Center,
    RightCenter,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

/// A resolved color stop in a CSS linear gradient.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum GradientStopPosition {
    Auto,
    Percent(f32),
    Px(f32),
    Calc {
        percent: f32,
        px: f32,
    },
    /// A standalone CSS color-hint position between adjacent color stops.
    HintPercent(f32),
    HintPx(f32),
    HintCalc {
        percent: f32,
        px: f32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct LinearGradientStop {
    pub color: Color,
    pub position: GradientStopPosition,
}

/// The single linear background-image layer currently consumed by paint.
/// Angles use CSS conventions: 0deg points up and 90deg points right.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct LinearGradient {
    pub angle_degrees: f32,
    /// Whether this image was authored with `repeating-linear-gradient()`.
    pub repeating: bool,
    pub stops: Vec<LinearGradientStop>,
}

/// Stable handle to an encoded image resource owned by the document.
///
/// Keeping this handle in computed style avoids leaking Skia types into style
/// or layout and makes generated documents deterministic and self-contained.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ImageResourceId(pub u32);

impl ImageResourceId {
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// A resolved stop used by the production background-image model.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct GradientStop {
    pub color: StyleColor,
    pub position: GradientStopPosition,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum GradientColorSpace {
    Srgb,
    Hsl,
    Oklch,
    Oklab,
    SrgbLinear,
    Hwb,
    Lab,
    Lch,
    Around(crate::PolarColorSpace, crate::HueDirection),
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct CssLinearGradient {
    pub angle_degrees: f32,
    /// Normalized keyword direction for `to <corner>`. Corner keywords are
    /// aspect-ratio dependent and therefore cannot be lowered to an angle at
    /// computed-value time.
    pub corner_direction: Option<(f32, f32)>,
    pub repeating: bool,
    pub color_space: GradientColorSpace,
    pub stops: Vec<GradientStop>,
}

/// One component of a CSS background position.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum BackgroundPosition {
    /// Percentage of the remaining space (`0%`, `50%`, `100%`).
    Percent(f32),
    /// Fixed/calculated offset from the start edge.
    Length(Length),
    /// Offset from a named edge. Percentages are relative to the positioning
    /// area, as required by the four-value background-position syntax.
    Edge { end: bool, offset: Length },
}

impl BackgroundPosition {
    pub const fn start() -> Self {
        Self::Percent(0.0)
    }

    pub const fn center() -> Self {
        Self::Percent(50.0)
    }
}

/// Per-axis background tiling mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum BackgroundRepeat {
    Repeat,
    NoRepeat,
    Round,
    Space,
}

/// CSS background-size for one image layer.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum BackgroundSize {
    Auto,
    Explicit(Length, Length),
    Cover,
    Contain,
}

/// Radial-gradient shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum RadialGradientShape {
    Circle,
    Ellipse,
}

/// Radial-gradient extent or explicit radii.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum RadialGradientSize {
    ClosestSide,
    ClosestCorner,
    FarthestSide,
    FarthestCorner,
    Explicit(Length, Length),
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct RadialGradient {
    pub repeating: bool,
    pub color_space: GradientColorSpace,
    pub shape: RadialGradientShape,
    pub size: RadialGradientSize,
    pub center_x: BackgroundPosition,
    pub center_y: BackgroundPosition,
    pub stops: Vec<GradientStop>,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct ConicGradient {
    /// CSS angle: 0deg points up and positive angles turn clockwise.
    pub from_degrees: f32,
    pub center_x: BackgroundPosition,
    pub center_y: BackgroundPosition,
    pub repeating: bool,
    pub color_space: GradientColorSpace,
    pub stops: Vec<GradientStop>,
}

/// Paintable CSS image independent of the raster backend.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum CssImage {
    #[cfg_attr(feature = "constructor-tokens", constructor_tokens(unsupported))]
    Raster(ImageResourceId),
    LinearGradient(CssLinearGradient),
    RadialGradient(RadialGradient),
    ConicGradient(ConicGradient),
}

/// One comma-separated CSS background layer. Layers remain in author order;
/// paint traverses them back-to-front.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct BackgroundLayer {
    pub image: CssImage,
    pub repeat_x: BackgroundRepeat,
    pub repeat_y: BackgroundRepeat,
    pub position_x: BackgroundPosition,
    pub position_y: BackgroundPosition,
    pub size: BackgroundSize,
    pub origin: BackgroundClip,
    pub clip: BackgroundClip,
    pub attachment: BackgroundAttachment,
}

impl BackgroundLayer {
    pub fn new(image: CssImage) -> Self {
        Self {
            image,
            repeat_x: BackgroundRepeat::Repeat,
            repeat_y: BackgroundRepeat::Repeat,
            position_x: BackgroundPosition::start(),
            position_y: BackgroundPosition::start(),
            size: BackgroundSize::Auto,
            origin: BackgroundClip::PaddingBox,
            clip: BackgroundClip::BorderBox,
            attachment: BackgroundAttachment::Scroll,
        }
    }
}

/// Number, length/percentage, or `auto` component used by border-image.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum BorderImageLength {
    Number(f32),
    Length(Length),
    Auto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum BorderImageRepeat {
    Stretch,
    Repeat,
    Round,
    Space,
}

/// Computed nine-slice border-image metadata.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct BorderImage {
    pub source: CssImage,
    pub slice: [BorderImageLength; 4],
    pub fill: bool,
    pub width: [BorderImageLength; 4],
    pub outset: [BorderImageLength; 4],
    pub repeat_x: BorderImageRepeat,
    pub repeat_y: BorderImageRepeat,
}

/// The complete resolved style for an element.
///
/// Mirrors Blink's `ComputedStyle`. Only the properties needed for SP9
/// (block layout + box painting) are included. More will be added in later SPs.
///
/// All initial values match Blink's `computed_style_initial_values.h`.
#[derive(Debug, Clone, PartialEq)]
pub struct ComputedStyle {
    pub(crate) fields: ComputedStyleFields,
}

/// Publicly readable storage reached only through [`ComputedStyle`]'s
/// immutable `Deref`. A mutable view is intentionally never implemented.
/// Author changes are applied by the schema-validated style boundary.
#[doc(hidden)]
#[derive(Debug, Clone, PartialEq)]
pub struct ComputedStyleFields {
    /// Engine-owned raster context; never an author declaration.
    pub raster_configuration: RasterConfiguration,
    /// Device scale used only for physical strike and snapping selection.
    pub device_scale_factor: f64,
    // ── Display & Positioning (bit-packed in Blink) ──────────────────
    /// CSS `display`. Initial: `inline` (Blink's `EDisplay::kInline`).
    pub display: Display,

    /// Whether a list-item's inner display type is `flow-root`.
    ///
    /// `display: flow-root list-item` still generates a list-item principal
    /// box and marker, but unlike the ordinary `list-item` value its contents
    /// establish an independent block formatting context.
    pub list_item_is_flow_root: bool,

    /// `display` before blockification (CSS Display 3 §2.7), where
    /// blockification changed it. An absolutely positioned box still finds
    /// its static position as the box it would have been in flow, which may
    /// be inline-level.
    pub original_display: Option<Display>,

    /// CSS `list-style-position`. Initial: `outside`.
    pub list_style_position: ListStylePosition,

    /// CSS `list-style-type`. Initial: `disc` for the list-item subset.
    pub list_style_type: ListStyleType,

    /// CSS `position`. Initial: `static`.
    pub position: Position,

    /// CSS `anchor-name`. Initial: `none`.
    pub anchor_name: Option<String>,

    /// CSS `position-anchor`. Initial: `auto`.
    pub position_anchor: Option<String>,

    /// CSS `position-area`. Initial: `none`.
    pub position_area: PositionArea,

    /// Whether transform-like properties establish a containing block for
    /// positioned descendants. Set for `will-change: transform` in ported WPTs.
    pub establishes_transform_containing_block: bool,

    /// Whether `will-change: transform` requested a pre-promoted compositing
    /// layer, independently of an authored non-identity transform.
    pub will_change_transform: bool,

    /// CSS `float`. Initial: `none`.
    pub float: Float,

    /// CSS `clear`. Initial: `none`.
    pub clear: Clear,

    /// CSS `overflow-x`. Initial: `visible`.
    pub overflow_x: Overflow,

    /// CSS `overflow-y`. Initial: `visible`.
    pub overflow_y: Overflow,

    /// CSS `resize`. Initial: `none`.
    pub resize: Resize,

    /// CSS `scrollbar-width`. Initial: `auto`.
    pub scrollbar_width: ScrollbarWidth,

    /// CSS `scrollbar-gutter`. Initial: `auto`.
    pub scrollbar_gutter: ScrollbarGutter,

    /// CSS `overflow-clip-margin`. Initial: `0.0` (px).
    /// Specifies how far content may overflow before being clipped when
    /// `overflow: clip` is used. Only applies to `overflow: clip`.
    pub overflow_clip_margin: f32,

    /// CSS `overflow-clip-margin` visual-box reference.
    /// Determines which box edge the clip margin expands from.
    /// Initial: `padding-box` (CSS Overflow 3 §3).
    pub overflow_clip_box: OverflowClipBox,

    /// CSS `scrollbar-color` thumb color. Initial: `auto`.
    pub scrollbar_thumb_color: Option<Color>,

    /// CSS `scrollbar-color` track color. Initial: `auto`.
    pub scrollbar_track_color: Option<Color>,

    /// CSS `box-sizing`. Initial: `content-box`.
    pub box_sizing: BoxSizing,

    /// CSS `visibility`. Initial: `visible`. Inherited.
    pub visibility: Visibility,

    /// CSS `pointer-events`. Initial: `auto`. Inherited.
    pub pointer_events: crate::PointerEvents,

    /// CSS `direction`. Initial: `ltr`. Inherited.
    pub direction: Direction,

    // ── Sizing (stored as Length in Blink's box_data_) ───────────────
    /// CSS `width`. Initial: `auto`.
    pub width: Length,

    /// CSS `height`. Initial: `auto`.
    pub height: Length,

    /// CSS `min-width`. Initial: `auto` (Blink uses auto for min-*).
    pub min_width: Length,

    /// CSS `min-height`. Initial: `auto`.
    pub min_height: Length,

    /// CSS `max-width`. Initial: `none` (NOT auto — Blink uses Length::None).
    pub max_width: Length,

    /// CSS `max-height`. Initial: `none`.
    pub max_height: Length,

    // ── Margins (stored as Length in Blink's box_data_) ──────────────
    /// CSS `margin-top`. Initial: `0px`. Can be `auto`.
    pub margin_top: Length,
    pub margin_right: Length,
    pub margin_bottom: Length,
    pub margin_left: Length,

    // ── Inset properties (position offsets) ──────────────────────────
    // Blink: stored in `surround_data_` as Length values.
    // Initial value is `auto` for all four (CSS 2.1 §9.3.2).
    /// CSS `top`. Initial: `auto`. Used with positioned elements.
    pub top: Length,

    /// CSS `right`. Initial: `auto`.
    pub right: Length,

    /// CSS `bottom`. Initial: `auto`.
    pub bottom: Length,

    /// CSS `left`. Initial: `auto`.
    pub left: Length,

    // ── Padding (stored as Length in Blink's box_data_) ──────────────
    // Padding cannot be auto or negative per CSS spec.
    /// CSS `padding-top`. Initial: `0px`.
    pub padding_top: Length,
    pub padding_right: Length,
    pub padding_bottom: Length,
    pub padding_left: Length,

    // ── Border widths (pre-resolved integers in Blink) ───────────────
    // Blink stores border widths as `int` (32-bit), already resolved to pixels.
    // The initial computed value is 3px (medium), but since initial border-style
    // is `none`, the used value is 0. We store the resolved int.
    /// Border width in pixels. Blink initial: 3 (but used as 0 when style=none).
    pub border_top_width: i32,
    pub border_right_width: i32,
    pub border_bottom_width: i32,
    pub border_left_width: i32,
    /// The widths before they were rounded to whole CSS pixels, in the order
    /// top, right, bottom, left, outline and column rule. `None` when the
    /// width was whole. The root zoom multiplies these, so that a line is
    /// rounded once, in device pixels.
    pub line_width_fractions: [Option<f32>; 6],

    // ── Border styles ────────────────────────────────────────────────
    pub border_top_style: BorderStyle,
    pub border_right_style: BorderStyle,
    pub border_bottom_style: BorderStyle,
    pub border_left_style: BorderStyle,

    // ── Border colors (StyleColor — defaults to currentColor) ────────
    pub border_top_color: StyleColor,
    pub border_right_color: StyleColor,
    pub border_bottom_color: StyleColor,
    pub border_left_color: StyleColor,

    // ── Outline (Blink: OutlineValue in surround_data_) ─────────────
    // Outline is drawn outside the border box. Does NOT affect layout.
    /// CSS `outline-width`. Initial: `3` (medium = 3px, same as border).
    pub outline_width: i32,

    /// CSS `outline-style`. Initial: `none`.
    pub outline_style: BorderStyle,

    /// CSS `outline-color`. Initial: `currentColor`.
    pub outline_color: StyleColor,

    /// CSS `outline-offset`. Initial: `0`.
    pub outline_offset: i32,

    // ── Border radii (Blink: LengthSize stored in SurroundData) ─────
    // Each corner stores horizontal and vertical radii as `f32` values. A
    // corresponding flag below records percentage components so paint can
    // resolve them against the used border-box dimensions after layout.
    // Initial value: `0.0` (no rounding).
    /// CSS `border-top-left-radius`. Initial: `0.0`.
    pub border_top_left_radius: (f32, f32),
    /// CSS `border-top-right-radius`. Initial: `0.0`.
    pub border_top_right_radius: (f32, f32),
    /// CSS `border-bottom-right-radius`. Initial: `0.0`.
    pub border_bottom_right_radius: (f32, f32),
    /// CSS `border-bottom-left-radius`. Initial: `0.0`.
    pub border_bottom_left_radius: (f32, f32),
    /// Whether each stored radius component is a percentage rather than px.
    /// Corner order: top-left, top-right, bottom-right, bottom-left.
    pub border_radius_percent: [(bool, bool); 4],
    /// Resolved native length pairs retain Fixed/Percent/Calculated source kind.
    pub border_radius_lengths: [Option<(Length, Length)>; 4],

    // ── Colors ───────────────────────────────────────────────────────
    /// CSS `background-color`. Initial: `transparent`.
    pub background_color: Color,
    /// Keeps an authored background currentcolor dependency while the existing
    /// background Color field exposes the final used color.
    pub background_current_color: bool,

    /// First CSS linear-gradient background-image layer. Initial: `none`.
    pub background_linear_gradient: Option<LinearGradient>,

    /// Complete comma-separated background-image list. Empty keeps the
    /// historical `background_linear_gradient` compatibility path active.
    pub background_layers: Vec<BackgroundLayer>,

    /// CSS mask image layers. The image alpha is composited with the entire
    /// element subtree after ordinary background/content painting.
    pub mask_layers: Vec<BackgroundLayer>,

    /// CSS `background-clip`. Initial: `border-box`.
    pub background_clip: BackgroundClip,

    /// CSS `background-attachment`. Initial: `scroll`.
    pub background_attachment: BackgroundAttachment,

    /// CSS border-image metadata. Initial: none.
    pub border_image: Option<BorderImage>,

    /// CSS `color` (inherited). Initial: `black` (CanvasText in Blink,
    /// but we use black for simplicity — matches most user agents).
    pub color: Color,
    /// CSS `-webkit-text-fill-color` (inherited). Initial: currentcolor.
    pub text_fill_color: StyleColor,

    /// CSS `opacity`. Initial: `1.0`.
    pub opacity: f32,

    // ── Box shadows ─────────────────────────────────────────────────
    /// CSS `box-shadow`. Initial: `none` (empty vec).
    pub box_shadow: Vec<BoxShadow>,

    // ── Z-index ──────────────────────────────────────────────────────
    /// CSS `z-index`. `None` means `auto` (no stacking context).
    /// Blink stores this as `int` with a separate `HasAutoZIndex()` flag.
    pub z_index: Option<i32>,

    // ── Flexbox properties ───────────────────────────────────────────
    // Source: Blink css_properties.json5 + computed_style_base.h
    /// CSS `flex-direction`. Initial: `row`. Container property.
    pub flex_direction: FlexDirection,

    /// CSS `flex-wrap`. Initial: `nowrap`. Container property.
    pub flex_wrap: FlexWrap,

    /// CSS `justify-content`. Initial: `normal`. Container property.
    /// In flex context, `normal` behaves like `flex-start`.
    pub justify_content: ContentAlignment,

    /// CSS `align-items`. Initial: `normal`. Container property.
    /// In flex context, `normal` behaves like `stretch`.
    pub align_items: ItemAlignment,

    /// CSS `align-content`. Initial: `normal`. Container property.
    /// In flex context, `normal` behaves like `stretch` for multi-line.
    pub align_content: ContentAlignment,

    /// CSS `row-gap`. `None` means `normal` (0px for flex).
    pub row_gap: Option<Length>,

    /// CSS `column-gap`. `None` means `normal` (0px for flex).
    pub column_gap: Option<Length>,

    /// CSS `flex-grow`. Initial: `0`. Item property.
    pub flex_grow: f32,

    /// CSS `flex-shrink`. Initial: `1`. Item property.
    pub flex_shrink: f32,

    /// CSS `flex-basis`. Initial: `auto`. Item property.
    pub flex_basis: Length,

    /// CSS `align-self`. Initial: `auto` (inherits from `align-items`).
    pub align_self: ItemAlignment,

    /// CSS `order`. Initial: `0`. Item property.
    pub order: i32,

    // ── Tables ───────────────────────────────────────────────────────
    /// CSS `table-layout`. Initial: `auto`.
    pub table_layout: TableLayout,
    /// CSS `border-collapse`. Initial: `separate`.
    pub border_collapse: BorderCollapse,
    /// CSS `border-spacing`, in inline/block table axes.
    pub border_spacing: (Length, Length),
    /// CSS `caption-side`. Initial: `top`.
    pub caption_side: CaptionSide,
    /// CSS `empty-cells`. Initial: `show`.
    pub empty_cells: EmptyCells,

    // ── Grid ─────────────────────────────────────────────────────────
    pub grid_template_columns: GridTrackList,
    pub grid_template_rows: GridTrackList,
    pub grid_auto_columns: Vec<GridTrackSize>,
    pub grid_auto_rows: Vec<GridTrackSize>,
    pub grid_auto_flow: GridAutoFlow,
    pub grid_column: GridPlacement,
    pub grid_row: GridPlacement,
    pub grid_template_areas: GridTemplateAreas,
    /// Grid's `justify-items`; flex does not consume this property.
    pub justify_items: ItemAlignment,
    /// Grid's `justify-self`; flex does not consume this property.
    pub justify_self: ItemAlignment,
    /// CSS `margin-trim` edge set.
    pub margin_trim: MarginTrim,

    // ── Containment and static container queries ─────────────────────
    pub contain: Containment,
    pub content_visibility: ContentVisibility,
    pub contain_intrinsic_width: ContainIntrinsicLength,
    pub contain_intrinsic_height: ContainIntrinsicLength,
    pub container_type: ContainerType,
    pub container_names: Vec<String>,
    pub scroll_marker_group: ScrollMarkerGroup,
    pub scroll_target_group: ScrollTargetGroup,
    pub scroll_snap_align: ScrollSnapAlign,
    pub scroll_snap_axis: ScrollSnapAxis,
    pub scroll_snap_strictness: ScrollSnapStrictness,
    pub scroll_snap_stop: ScrollSnapStop,
    /// Optional logical overrides; the compatibility align value applies to
    /// both axes when the corresponding override is absent.
    pub scroll_snap_align_block: Option<ScrollSnapAlign>,
    pub scroll_snap_align_inline: Option<ScrollSnapAlign>,
    pub scroll_padding_top: Length,
    pub scroll_padding_right: Length,
    pub scroll_padding_bottom: Length,
    pub scroll_padding_left: Length,
    pub scroll_margin_top: Length,
    pub scroll_margin_right: Length,
    pub scroll_margin_bottom: Length,
    pub scroll_margin_left: Length,

    // ── Replaced content and deterministic effects ───────────────────
    pub object_fit: ObjectFit,
    pub object_position: ObjectPosition,
    pub transform: Transform2D,
    /// Owned native transform source. `None` preserves legacy callers which
    /// write the existing affine `transform` field directly.
    pub native_transform: Option<crate::TransformList>,
    /// Full constant transform when independent of the reference box. Used
    /// fragment matrices are finalized after layout, including deferred lists.
    pub transform_matrix: Option<crate::TransformMatrix>,
    pub transform_origin: (Length, Length),
    /// Deterministic CSS filter functions represented by the paint backend.
    pub filter_blur: f32,
    pub filter_grayscale: f32,
    pub mask_images: Vec<Option<CssImage>>,
    pub mask_positions: Vec<(BackgroundPosition, BackgroundPosition)>,
    pub mask_sizes: Vec<BackgroundSize>,
    pub mask_repeats: Vec<(BackgroundRepeat, BackgroundRepeat)>,
    pub mask_origins: Vec<BackgroundClip>,
    pub mask_clips: Vec<BackgroundClip>,
    pub mask_composites: Vec<crate::MaskComposite>,
    pub background_blend_modes: Vec<crate::BlendMode>,
    pub perspective: Length,
    pub perspective_origin: (Length, Length),
    pub transform_style: crate::TransformStyle,
    pub transform_box: crate::TransformBox,
    pub backface_visibility: crate::BackfaceVisibility,
    pub zoom: f32,
    pub field_sizing: crate::FieldSizing,
    pub print_color_adjust: crate::PrintColorAdjust,
    pub text_stroke_width: Length,
    pub text_stroke_color: StyleColor,
    pub background_images: Vec<Option<CssImage>>,
    pub webkit_box_display: bool,
    pub background_position_x: Vec<BackgroundPosition>,
    pub background_position_y: Vec<BackgroundPosition>,
    pub background_sizes: Vec<BackgroundSize>,
    pub background_repeats: Vec<(BackgroundRepeat, BackgroundRepeat)>,
    pub background_origins: Vec<BackgroundClip>,
    pub background_clips: Vec<BackgroundClip>,
    pub background_attachments: Vec<BackgroundAttachment>,
    pub filter: Vec<crate::FilterOperation>,
    pub backdrop_filter: Vec<crate::FilterOperation>,
    pub translate: Option<crate::Translate>,
    pub rotate: Option<crate::Rotate>,
    pub scale: Option<crate::Scale>,
    pub mix_blend_mode: crate::BlendMode,
    pub isolation: crate::Isolation,
    pub will_change: Vec<String>,
    pub user_select: crate::UserSelect,
    pub touch_action: crate::TouchAction,
    pub appearance: crate::Appearance,
    pub color_scheme: crate::ColorScheme,
    pub image_rendering: crate::ImageRendering,
    pub caret_color: Option<StyleColor>,
    pub accent_color: Option<StyleColor>,
    pub scroll_behavior: crate::ScrollBehavior,
    pub overscroll_behavior_x: crate::OverscrollBehavior,
    pub overscroll_behavior_y: crate::OverscrollBehavior,
    pub tap_highlight_color: Option<StyleColor>,
    /// CSS basic-shape `clip-path: inset(top right bottom left)`.
    pub clip_path_inset: Option<[Length; 4]>,
    pub shape_outside: ShapeOutside,
    pub shape_margin: Length,
    pub shape_image_threshold: f32,
    pub animation_snapshot: Option<AnimationSnapshot>,

    // ── Text & Font properties ───────────────────────────────────────
    /// CSS `text-align`. Initial: `start`. Inherited.
    pub text_align: TextAlign,

    /// CSS `white-space`. Initial: `normal`. Inherited.
    pub white_space: WhiteSpace,

    // ── Font Properties ──────────────────────────────────────────────
    /// CSS `font-family`. Initial: platform-dependent (we use sans-serif).
    pub font_family: FontFamilyList,

    /// CSS `font-size`. Initial: `medium` (16px). Inherited.
    pub font_size: f32,

    /// CSS `font-weight`. Initial: `normal` (400). Inherited.
    pub font_weight: FontWeight,

    /// CSS `font-style`. Initial: `normal`. Inherited.
    pub font_style: FontStyleEnum,

    /// CSS `font-stretch`. Initial: `normal` (100%). Inherited.
    pub font_stretch: FontStretch,

    /// CSS `font-kerning`. Initial: `auto`. Inherited.
    pub font_kerning: FontKerning,

    /// Internal marker for text supplied by a platform-native control.
    ///
    /// Native widget labels use the platform font raster/advance policy even
    /// when the deterministic WPT harness selects aliased author text.
    pub native_control_text: bool,

    /// Internal marker for text inside a statically lowered nested browsing
    /// context. Such text uses Chromium's regular Fontations outline policy
    /// and does not inherit the outer deterministic Ahem harness.
    pub embedded_document_text: bool,

    /// Internal compatibility metric for authored HTML button labels. The
    /// Linux native control keeps 13.333px vertical metrics while rounding a
    /// deterministic Ahem advance cell to 13px.
    pub native_button_text_metrics: bool,

    /// CSS `font-variant-caps`. Initial: `normal`. Inherited.
    pub font_variant_caps: FontVariantCaps,

    /// CSS `font-variant-ligatures`. Initial: `normal`. Inherited.
    pub font_variant_ligatures: FontVariantLigatures,

    /// CSS `font-variant-numeric`. Initial: `normal`. Inherited.
    pub font_variant_numeric: FontVariantNumeric,

    /// CSS `font-variant-east-asian`. Initial: `normal`. Inherited.
    pub font_variant_east_asian: FontVariantEastAsian,

    /// CSS `font-variant-position`. Initial: `normal`. Inherited.
    pub font_variant_position: FontVariantPosition,

    /// CSS `font-variant-alternates`. Initial: `normal`. Inherited.
    pub font_variant_alternates: FontVariantAlternates,

    /// CSS `font-variant-emoji`. Initial: `normal`. Inherited.
    pub font_variant_emoji: FontVariantEmoji,

    /// CSS `font-size-adjust`. Initial: `none`.
    pub font_size_adjust: FontSizeAdjust,

    /// CSS `font-optical-sizing`. Initial: `auto`. Inherited.
    pub font_optical_sizing: FontOpticalSizing,

    /// CSS `font-synthesis-weight`. Initial: `auto`. Inherited.
    pub font_synthesis_weight: FontSynthesis,

    /// CSS `font-synthesis-style`. Initial: `auto`. Inherited.
    pub font_synthesis_style: FontSynthesis,

    /// CSS `font-synthesis-small-caps`. Initial: `auto`. Inherited.
    pub font_synthesis_small_caps: FontSynthesis,

    /// CSS Fonts 4 `font-synthesis-position`. Initial: `auto`. Inherited.
    pub font_synthesis_position: FontSynthesis,

    /// CSS `font-feature-settings`. Initial: `normal` (empty). Inherited.
    pub font_feature_settings: Vec<FontFeature>,

    /// CSS `font-variation-settings`. Initial: `normal` (empty). Inherited.
    pub font_variation_settings: Vec<FontVariation>,

    /// CSS `font-language-override`. Initial: `normal`. Inherited.
    pub font_language_override: FontLanguageOverride,

    // ── Line Height ──────────────────────────────────────────────────
    /// CSS `line-height`. Initial: `normal`. Inherited.
    pub line_height: LineHeight,

    // ── Text Spacing ─────────────────────────────────────────────────
    /// CSS `letter-spacing`. Initial: `normal` (0). Inherited.
    pub letter_spacing: f32,

    /// CSS `word-spacing`. Initial: `normal` (0). Inherited.
    pub word_spacing: f32,

    /// CSS `text-indent`. Initial: `0`. Inherited.
    pub text_indent: Length,

    // ── Text Layout ──────────────────────────────────────────────────
    /// CSS `text-align-last`. Initial: `auto`. Inherited.
    pub text_align_last: TextAlignLast,

    /// CSS `text-justify`. Initial: `auto`. Inherited.
    pub text_justify: TextJustify,

    /// CSS `word-break`. Initial: `normal`. Inherited.
    pub word_break: WordBreak,

    /// CSS `overflow-wrap`. Initial: `normal`. Inherited.
    pub overflow_wrap: OverflowWrap,

    /// CSS `line-break`. Initial: `auto`. Inherited.
    /// Controls line breaking rules for CJK text.
    /// CSS Text Module Level 3 §5.2.
    pub line_break: LineBreak,

    /// CSS `hyphens`. Initial: `manual`. Inherited.
    pub hyphens: Hyphens,

    /// CSS `hyphenate-limit-chars`. Initial: `(5, 2, 2)`. Inherited.
    ///
    /// Controls minimum character counts for hyphenation:
    /// `(min_word, min_prefix, min_suffix)`
    ///
    /// Blink defaults from `third_party/blink/renderer/core/style/computed_style.h`:
    /// - min_word = 5 (minimum word length to hyphenate)
    /// - min_prefix = 2 (minimum characters before hyphen)
    /// - min_suffix = 2 (minimum characters after hyphen)
    pub hyphenate_limit_chars: (u8, u8, u8),

    /// CSS `hyphenate-character`. `None` is the UA-selected `auto` glyph.
    pub hyphenate_character: Option<String>,

    /// CSS Text 4 whitespace longhands. `white_space` is retained as the
    /// renderer's normalized compatibility representation.
    pub white_space_collapse: WhiteSpaceCollapse,
    pub text_wrap_mode: TextWrapMode,
    pub text_wrap_style: TextWrapStyle,
    pub text_autospace: TextAutospace,
    pub text_spacing_trim: TextSpacingTrim,

    // ── Text Decoration ──────────────────────────────────────────────
    /// CSS `text-decoration-line`. Initial: `none`.
    pub text_decoration_line: TextDecorationLine,

    /// CSS `text-decoration-style`. Initial: `solid`.
    pub text_decoration_style: TextDecorationStyle,

    /// CSS `text-decoration-color`. Initial: `currentColor`.
    pub text_decoration_color: StyleColor,

    /// CSS `text-decoration-thickness`. Initial: `auto`.
    pub text_decoration_thickness: TextDecorationThickness,

    /// CSS `text-underline-offset`. Initial: `auto`.
    pub text_underline_offset: Length,

    /// CSS `text-underline-position`. Initial: `auto`. Inherited.
    pub text_underline_position: TextUnderlinePosition,

    /// CSS `text-decoration-skip-ink`. Initial: `auto`. Inherited.
    pub text_decoration_skip_ink: TextDecorationSkipInk,

    // ── Text Transform ───────────────────────────────────────────────
    /// CSS `text-transform`. Initial: `none`. Inherited.
    pub text_transform: TextTransform,

    /// CSS `text-overflow`. Initial: `clip`.
    pub text_overflow: TextOverflow,

    /// CSS `text-size-adjust`. Initial: `auto`. Inherited.
    pub text_size_adjust: TextSizeAdjust,

    // ── Generated content and counters ──────────────────────────────
    /// Computed CSS `content`; `None` represents `normal`/`none`.
    pub content: Option<Vec<GeneratedContentItem>>,
    pub counter_reset: Vec<CounterOperation>,
    pub counter_set: Vec<CounterOperation>,
    pub counter_increment: Vec<CounterOperation>,
    /// Inherited quote pairs. Empty means the locale-independent CSS default.
    pub quotes: Vec<QuotePair>,

    // ── Line clamping ───────────────────────────────────────────────
    pub line_clamp: LineClamp,
    pub(crate) legacy_line_clamp_lines: Option<u32>,
    pub block_ellipsis: BlockEllipsis,
    pub webkit_box_orient: WebkitBoxOrient,
    /// Whether the authored display was `-webkit-box`/`-webkit-inline-box`.
    pub legacy_webkit_box: bool,
    /// Whether `line_clamp` came from the legacy `-webkit-line-clamp`
    /// property. It only activates on a vertical legacy WebKit box.
    pub legacy_webkit_line_clamp: bool,

    // ── Vertical Alignment ───────────────────────────────────────────
    /// CSS `vertical-align`. Initial: `baseline`.
    pub vertical_align: VerticalAlign,

    // ── Writing & Bidi ───────────────────────────────────────────────
    /// CSS `unicode-bidi`. Initial: `normal`.
    pub unicode_bidi: UnicodeBidi,

    /// CSS `writing-mode`. Initial: `horizontal-tb`. Inherited.
    pub writing_mode: WritingMode,

    /// CSS `text-orientation`. Initial: `mixed`. Inherited.
    pub text_orientation: TextOrientation,

    // ── Text Rendering ───────────────────────────────────────────────
    /// CSS `text-rendering`. Initial: `auto`. Inherited.
    pub text_rendering: TextRendering,

    /// CSS `-webkit-font-smoothing`. Initial: `auto`. Inherited.
    pub font_smoothing: FontSmoothing,

    // ── Text Shadow ──────────────────────────────────────────────────
    /// CSS `text-shadow`. Initial: `none` (empty). Inherited.
    pub text_shadow: Vec<TextShadow>,

    // ── Hanging Punctuation ─────────────────────────────────────────
    /// CSS `hanging-punctuation`. Initial: `none`. Inherited.
    /// NOTE: Stored for spec compliance; not applied during layout
    /// (matching Chromium, which does not implement this property).
    pub hanging_punctuation: HangingPunctuation,

    // ── Text Emphasis ────────────────────────────────────────────────
    /// CSS `text-emphasis-style` mark shape. Initial: `none`. Inherited.
    pub text_emphasis_mark: TextEmphasisMark,

    /// CSS `text-emphasis-style` fill mode. Initial: `filled`. Inherited.
    pub text_emphasis_fill: TextEmphasisFill,

    /// CSS `text-emphasis-position`. Initial: `over right`. Inherited.
    pub text_emphasis_position: TextEmphasisPosition,

    /// CSS `text-emphasis-color`. Initial: `currentColor`. Inherited.
    pub text_emphasis_color: StyleColor,

    // ── Text Combine ─────────────────────────────────────────────────
    /// CSS `text-combine-upright`. Initial: `none`.
    pub text_combine_upright: TextCombineUpright,

    // ── Ruby Annotation ─────────────────────────────────────────────
    /// CSS `ruby-position`. Initial: `over`. Inherited.
    /// Determines where annotation text is placed relative to base text.
    pub ruby_position: RubyPosition,

    /// CSS `ruby-align`. Initial: `space-around`. Inherited.
    /// Controls how annotation content is distributed within its box.
    pub ruby_align: RubyAlign,

    /// CSS Ruby `ruby-overhang`. Initial: `auto`. Inherited.
    pub ruby_overhang: RubyOverhang,

    // ── Tab Size ─────────────────────────────────────────────────────
    /// CSS `tab-size`. Initial: `8`. Inherited.
    pub tab_size: TabSize,

    // ── Font Palette ─────────────────────────────────────────────────
    /// CSS `font-palette`. Initial: `normal`.
    /// Controls which color palette is used for COLR/CPAL color fonts.
    pub font_palette: FontPalette,

    // ── Locale ───────────────────────────────────────────────────────
    /// BCP 47 locale derived from the `lang` HTML attribute.
    /// Used for locale-dependent shaping (e.g., CJK font selection).
    pub locale: Option<String>,

    // ── Fragmentation ───────────────────────────────────────────────
    /// CSS `orphans`. Initial: `2`. Inherited.
    /// Minimum number of lines in a block container that must be left
    /// at the bottom of a fragmentainer (before a fragmentation break).
    ///
    /// CSS Break 3 §4.1. Blink: `ComputedStyle::Orphans()`.
    pub orphans: u32,

    /// CSS `widows`. Initial: `2`. Inherited.
    /// Minimum number of lines in a block container that must be left
    /// at the top of a fragmentainer (after a fragmentation break).
    ///
    /// CSS Break 3 §4.1. Blink: `ComputedStyle::Widows()`.
    pub widows: u32,

    /// CSS `break-before`. Initial: `auto`.
    /// Controls forced/avoided breaks before this box.
    pub break_before: BreakValue,

    /// CSS `break-after`. Initial: `auto`.
    /// Controls forced/avoided breaks after this box.
    pub break_after: BreakValue,

    /// CSS `break-inside`. Initial: `auto`.
    /// Controls whether breaks are allowed inside this box.
    pub break_inside: BreakInside,

    /// CSS `box-decoration-break`. Initial: `slice`.
    /// Controls whether inline decorations (border, padding, background)
    /// are sliced or cloned at fragment boundaries.
    ///
    /// Blink: `BoxDecorationBreak()` in `ComputedStyle`.
    pub box_decoration_break: BoxDecorationBreak,

    // ── Multi-column Layout (CSS Multicol Level 1) ──────────────────
    /// CSS `column-count`. `None` = `auto` (no explicit count).
    pub column_count: Option<u32>,

    /// CSS `column-width`. `None` = `auto` (no explicit width).
    pub column_width: Option<Length>,

    /// CSS `column-height`. `None` = `auto` (no explicit fragmentainer height).
    pub column_height: Option<Length>,

    /// CSS `column-fill`. Initial: `balance`.
    pub column_fill: ColumnFill,

    /// CSS `column-wrap`. Initial: `wrap`.
    pub column_wrap: ColumnWrap,

    /// CSS `column-span`. Initial: `none`.
    pub column_span: ColumnSpan,

    /// CSS `column-rule-width`. Initial: `medium` (3px, matching border).
    pub column_rule_width: i32,

    /// CSS `column-rule-style`. Initial: `none`.
    pub column_rule_style: BorderStyle,

    /// CSS `column-rule-color`. Initial: `currentColor`.
    pub column_rule_color: StyleColor,

    // ── Aspect Ratio (CSS Sizing Level 3) ────────────────────────────
    /// CSS `aspect-ratio`. Initial: `auto` (None).
    /// Stores `(width, height)` ratio and an auto flag for
    /// `aspect-ratio: auto 16/9`.
    pub aspect_ratio: Option<AspectRatio>,

    // ── First-Line Pseudo (CSS 2.1 §5.12.1) ─────────────────────────
    /// Alternate style for `::first-line` pseudo-element.
    /// When `Some`, the first line of the block container uses this
    /// style for text-related properties (font, color, text-decoration, etc.).
    /// Blink: `HighlightPseudoStyle(kPseudoIdFirstLine)` in style_adjuster.cc.
    pub first_line_style: Option<Box<ComputedStyle>>,

    /// Alternate style for the `::first-letter` pseudo-element.
    pub first_letter_style: Option<Box<ComputedStyle>>,

    /// Alternate styles for generated list markers and form placeholders.
    pub marker_style: Option<Box<ComputedStyle>>,
    pub placeholder_style: Option<Box<ComputedStyle>>,

    /// Internal computed-style marker carried by the extracted first-letter
    /// text fragment so paint can draw its pseudo box decorations.
    pub is_first_letter_pseudo: bool,

    // ── Text Wrap (CSS Text Level 4) ─────────────────────────────────
    /// CSS `text-wrap`. Initial: `wrap`. Inherited.
    /// Controls paragraph-level line breaking strategy.
    pub text_wrap: TextWrap,

    // ── Initial Letter (CSS Inline Level 3 §5) ──────────────────────
    /// CSS `initial-letter`. Initial: `None` (normal).
    /// When `Some`, the first letter is sized/sunk as a drop-cap or raised cap.
    pub initial_letter: Option<InitialLetter>,

    /// CSS Inline `text-box-edge` and `text-box-trim`.
    pub text_box_edge: TextBoxEdge,
    pub text_box_trim: TextBoxTrim,
    /// CSS `fill`. Initial: `black`.
    pub fill: crate::SvgPaintValue,
    /// CSS `stroke`. Initial: `none`.
    pub stroke: crate::SvgPaintValue,
    /// CSS `fill-opacity`. Initial: `1`.
    pub fill_opacity: f32,
    /// CSS `stroke-opacity`. Initial: `1`.
    pub stroke_opacity: f32,
    /// CSS `fill-rule`. Initial: `nonzero`.
    pub fill_rule: crate::SvgFillRule,
    /// CSS `clip-rule`. Initial: `nonzero`.
    pub clip_rule: crate::SvgFillRule,
    /// CSS `stroke-width`. Initial: `1px`.
    pub stroke_width: Length,
    /// CSS `stroke-linecap`. Initial: `butt`.
    pub stroke_linecap: crate::SvgLineCap,
    /// CSS `stroke-linejoin`. Initial: `miter`.
    pub stroke_linejoin: crate::SvgLineJoin,
    /// CSS `stroke-miterlimit`. Initial: `4`.
    pub stroke_miterlimit: f32,
    /// CSS `stroke-dasharray`. Initial: `none`.
    pub stroke_dasharray: crate::SvgDashArray,
    /// CSS `stroke-dashoffset`. Initial: `0px`.
    pub stroke_dashoffset: Length,
    /// CSS `paint-order`. Initial: `normal`.
    pub paint_order: crate::SvgPaintOrder,
    /// CSS `vector-effect`. Initial: `none`.
    pub vector_effect: crate::SvgVectorEffect,
    /// CSS `shape-rendering`. Initial: `auto`.
    pub shape_rendering: crate::SvgShapeRendering,
    /// CSS `x`. Initial: `0px`.
    pub svg_x: Length,
    /// CSS `y`. Initial: `0px`.
    pub svg_y: Length,
    /// CSS `cx`. Initial: `0px`.
    pub svg_cx: Length,
    /// CSS `cy`. Initial: `0px`.
    pub svg_cy: Length,
    /// CSS `r`. Initial: `0px`.
    pub svg_r: Length,
    /// CSS `rx`. Initial: `auto`.
    pub svg_rx: Length,
    /// CSS `ry`. Initial: `auto`.
    pub svg_ry: Length,
    /// CSS `stop-color`. Initial: `black`.
    pub stop_color: StyleColor,
    /// CSS `stop-opacity`. Initial: `1`.
    pub stop_opacity: f32,
    /// CSS `text-anchor`. Initial: `start`.
    pub text_anchor: crate::SvgTextAnchor,
    /// CSS `dominant-baseline`. Initial: `auto`.
    pub dominant_baseline: crate::SvgDominantBaseline,
    /// CSS `clip-path`. Initial: `none`.
    pub clip_path: crate::SvgReference,
    /// CSS `mask-image`. Initial: `none`.
    pub mask_image: crate::SvgReference,
    /// CSS `mask-type`. Initial: `luminance`.
    pub mask_type: crate::SvgMaskType,
    /// CSS `marker-start`. Initial: `none`.
    pub marker_start: crate::SvgReference,
    /// CSS `marker-mid`. Initial: `none`.
    pub marker_mid: crate::SvgReference,
    /// CSS `marker-end`. Initial: `none`.
    pub marker_end: crate::SvgReference,
    pub custom_properties: crate::CustomProperties,
    pub font_size_basis: crate::FontSizeBasis,
    /// `outline-style: auto`, the browser's focus ring; `outline_style` is then solid.
    pub outline_auto: bool,
    /// Whether the browser draws this form control's frame: no author sets
    /// its background or border.
    pub native_frame: bool,
    /// The decorations ancestors and this element draw on its text.
    pub decorations: crate::TextDecorations,
    pub transition_property: crate::AnimationList<crate::TransitionTarget>,
    pub transition_duration: crate::AnimationList<crate::AnimationTime>,
    pub transition_timing_function: crate::AnimationList<crate::Easing>,
    pub transition_delay: crate::AnimationList<crate::AnimationTime>,
    pub transition_behavior: crate::AnimationList<crate::TransitionBehavior>,
    pub animation_name: crate::AnimationList<crate::AnimationName>,
    pub animation_duration: crate::AnimationList<crate::AnimationTime>,
    pub animation_timing_function: crate::AnimationList<crate::Easing>,
    pub animation_delay: crate::AnimationList<crate::AnimationTime>,
    pub animation_iteration_count: crate::AnimationList<crate::IterationCount>,
    pub animation_direction: crate::AnimationList<crate::PlaybackDirection>,
    pub animation_fill_mode: crate::AnimationList<crate::FillMode>,
    pub animation_play_state: crate::AnimationList<crate::PlayState>,
    pub animation_composition: crate::AnimationList<crate::CompositeOperation>,
}

impl ComputedStyleFields {
    /// A specified transform creates transform policy even when its used
    /// matrix is identity. Direct legacy affine callers keep their old view.
    #[inline]
    pub fn has_transform(&self) -> bool {
        self.native_transform
            .as_ref()
            .map_or(self.transform != Transform2D::IDENTITY, |list| {
                !list.0.is_empty()
            })
    }

    #[inline]
    pub fn has_transform_containing_block(&self) -> bool {
        self.establishes_transform_containing_block || self.has_transform()
    }

    /// Evaluate the retained native operation list with the actual used box.
    #[doc(hidden)]
    pub fn transform_for_reference_box(&self, width: f64, height: f64) -> crate::TransformMatrix {
        self.native_transform.as_ref().map_or_else(
            || crate::TransformMatrix::from_affine(self.transform),
            |list| crate::transform_list_matrix(list, (width, height)),
        )
    }
    /// Compose nested derived-style setup while the DOM owns the only mutable
    /// borrow. This cannot be used to obtain or retain a mutable snapshot.
    #[doc(hidden)]
    pub fn update_derived(&mut self, update: impl FnOnce(&mut Self)) {
        update(self);
    }
}

/// Mutable working copy for style resolution and layout normalization.
/// It is a distinct type, so a mutable reference to a computed snapshot can
/// never escape. Call [`ComputedStyleBuilder::build`] to freeze the result.
#[derive(Debug, Clone)]
pub struct ComputedStyleBuilder {
    fields: ComputedStyleFields,
}

impl From<&ComputedStyle> for ComputedStyleBuilder {
    fn from(style: &ComputedStyle) -> Self {
        Self {
            fields: style.fields.clone(),
        }
    }
}

impl Deref for ComputedStyleBuilder {
    type Target = ComputedStyleFields;

    fn deref(&self) -> &Self::Target {
        &self.fields
    }
}

impl DerefMut for ComputedStyleBuilder {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.fields
    }
}

impl ComputedStyleBuilder {
    pub fn build(self) -> ComputedStyle {
        ComputedStyle {
            fields: self.fields,
        }
    }
}

impl ComputedStyle {
    #[doc(hidden)]
    pub fn set_raster_context(
        &mut self,
        raster_configuration: RasterConfiguration,
        device_scale_factor: f64,
    ) {
        self.update_derived(|style| {
            style.raster_configuration = raster_configuration;
            style.device_scale_factor = device_scale_factor;
        });
    }

    /// Apply an internal, derived-style adjustment without exposing a mutable
    /// computed-style reference to callers. Author declarations must use the
    /// generated property API; this hook is reserved for layout/style
    /// normalization of detached snapshots.
    #[doc(hidden)]
    pub fn update_derived(&mut self, update: impl FnOnce(&mut ComputedStyleFields)) {
        update(&mut self.fields);
    }

    /// Clone this snapshot and apply an internal derived-style adjustment.
    #[doc(hidden)]
    pub fn derive(&self, update: impl FnOnce(&mut ComputedStyleFields)) -> Self {
        let mut result = self.clone();
        result.update_derived(update);
        result
    }

    /// Create a style with all initial values matching Blink's defaults.
    pub fn initial() -> Self {
        Self {
            fields: ComputedStyleFields {
                raster_configuration: RasterConfiguration::default(),
                device_scale_factor: 1.0,
                display: Display::INITIAL, // inline
                list_item_is_flow_root: false,
                original_display: None,
                list_style_position: ListStylePosition::Outside,
                list_style_type: ListStyleType::Disc,
                position: Position::INITIAL, // static
                anchor_name: None,
                position_anchor: None,
                position_area: PositionArea::None,
                establishes_transform_containing_block: false,
                will_change_transform: false,
                float: Float::INITIAL,         // none
                clear: Clear::INITIAL,         // none
                overflow_x: Overflow::INITIAL, // visible
                overflow_y: Overflow::INITIAL, // visible
                resize: Resize::INITIAL,
                scrollbar_width: ScrollbarWidth::INITIAL,
                scrollbar_gutter: ScrollbarGutter::INITIAL,
                overflow_clip_margin: 0.0,
                overflow_clip_box: OverflowClipBox::default(),
                scrollbar_thumb_color: None,
                scrollbar_track_color: None,
                box_sizing: BoxSizing::INITIAL,  // content-box
                visibility: Visibility::INITIAL, // visible
                pointer_events: crate::PointerEvents::Auto,
                direction: Direction::INITIAL, // ltr

                width: Length::auto(),
                height: Length::auto(),
                min_width: Length::auto(),
                min_height: Length::auto(),
                max_width: Length::none(),  // NOT auto — Blink uses kNone
                max_height: Length::none(), // NOT auto

                margin_top: Length::zero(),
                margin_right: Length::zero(),
                margin_bottom: Length::zero(),
                margin_left: Length::zero(),

                top: Length::auto(),
                right: Length::auto(),
                bottom: Length::auto(),
                left: Length::auto(),

                padding_top: Length::zero(),
                padding_right: Length::zero(),
                padding_bottom: Length::zero(),
                padding_left: Length::zero(),

                // Blink initial border width is 3 (medium), but since border-style
                // defaults to none, the used width is 0. We store 3 to match Blink's
                // computed value; the layout/paint code checks border-style.fields.
                border_top_width: 3,
                border_right_width: 3,
                border_bottom_width: 3,
                border_left_width: 3,

                border_top_style: BorderStyle::INITIAL, // none
                border_right_style: BorderStyle::INITIAL,
                border_bottom_style: BorderStyle::INITIAL,
                border_left_style: BorderStyle::INITIAL,

                border_top_color: StyleColor::default(), // currentColor
                border_right_color: StyleColor::default(),
                border_bottom_color: StyleColor::default(),
                border_left_color: StyleColor::default(),

                outline_width: 3,                     // medium (3px)
                outline_style: BorderStyle::INITIAL,  // none
                outline_color: StyleColor::default(), // currentColor
                outline_offset: 0,

                border_top_left_radius: (0.0, 0.0),
                border_top_right_radius: (0.0, 0.0),
                border_bottom_right_radius: (0.0, 0.0),
                border_bottom_left_radius: (0.0, 0.0),
                border_radius_percent: [(false, false); 4],
                border_radius_lengths: [None; 4],
                line_width_fractions: [None; 6],

                background_color: Color::TRANSPARENT,
                background_current_color: false,
                background_linear_gradient: None,
                background_layers: Vec::new(),
                mask_layers: Vec::new(),
                background_clip: BackgroundClip::BorderBox,
                background_attachment: BackgroundAttachment::Scroll,
                border_image: None,
                color: Color::BLACK,
                text_fill_color: StyleColor::CurrentColor,
                opacity: 1.0,
                box_shadow: Vec::new(),
                z_index: None, // auto

                // Flexbox — container properties
                flex_direction: FlexDirection::INITIAL, // row
                flex_wrap: FlexWrap::INITIAL,           // nowrap
                justify_content: ContentAlignment::INITIAL, // normal
                align_items: ItemAlignment::INITIAL_ITEMS, // normal (→ stretch in flex)
                align_content: ContentAlignment::INITIAL, // normal
                row_gap: None,                          // normal = 0px for flex
                column_gap: None,                       // normal = 0px for flex

                // Flexbox — item properties
                flex_grow: 0.0,
                flex_shrink: 1.0,
                flex_basis: Length::auto(),
                align_self: ItemAlignment::INITIAL_SELF, // auto (→ inherits align-items)
                order: 0,

                // Tables
                table_layout: TableLayout::Auto,
                border_collapse: BorderCollapse::Separate,
                // CSS Tables initial value. HTML's 2px spacing is a UA rule for
                // semantic <table> elements, not the computed-style initial.
                border_spacing: (Length::zero(), Length::zero()),
                caption_side: CaptionSide::Top,
                empty_cells: EmptyCells::Show,

                // Grid
                grid_template_columns: GridTrackList::None,
                grid_template_rows: GridTrackList::None,
                grid_auto_columns: vec![GridTrackSize::auto()],
                grid_auto_rows: vec![GridTrackSize::auto()],
                grid_auto_flow: GridAutoFlow::default(),
                grid_column: GridPlacement::default(),
                grid_row: GridPlacement::default(),
                grid_template_areas: GridTemplateAreas::default(),
                justify_items: ItemAlignment::INITIAL_ITEMS,
                justify_self: ItemAlignment::INITIAL_SELF,
                margin_trim: MarginTrim::NONE,

                // Containment and static container queries
                contain: Containment::NONE,
                content_visibility: ContentVisibility::Visible,
                contain_intrinsic_width: ContainIntrinsicLength::NONE,
                contain_intrinsic_height: ContainIntrinsicLength::NONE,
                container_type: ContainerType::Normal,
                container_names: Vec::new(),
                scroll_marker_group: ScrollMarkerGroup::None,
                scroll_target_group: ScrollTargetGroup::None,
                scroll_snap_align: ScrollSnapAlign::None,
                scroll_snap_axis: ScrollSnapAxis::None,
                scroll_snap_strictness: ScrollSnapStrictness::Mandatory,
                scroll_snap_stop: ScrollSnapStop::Normal,
                scroll_snap_align_block: None,
                scroll_snap_align_inline: None,
                scroll_padding_top: Length::auto(),
                scroll_padding_right: Length::auto(),
                scroll_padding_bottom: Length::auto(),
                scroll_padding_left: Length::auto(),
                scroll_margin_top: Length::px(0.0),
                scroll_margin_right: Length::px(0.0),
                scroll_margin_bottom: Length::px(0.0),
                scroll_margin_left: Length::px(0.0),

                // Replaced content and deterministic effects
                object_fit: ObjectFit::Fill,
                object_position: ObjectPosition::default(),
                transform: Transform2D::IDENTITY,
                native_transform: None,
                transform_matrix: None,
                transform_origin: (Length::percent(50.0), Length::percent(50.0)),
                filter_blur: 0.0,
                filter_grayscale: 0.0,
                mask_images: Vec::new(),
                mask_positions: Vec::new(),
                mask_sizes: Vec::new(),
                mask_repeats: Vec::new(),
                mask_origins: Vec::new(),
                mask_clips: Vec::new(),
                mask_composites: Vec::new(),
                background_blend_modes: Vec::new(),
                perspective: Length::none(),
                perspective_origin: (Length::percent(50.0), Length::percent(50.0)),
                transform_style: crate::TransformStyle::Flat,
                transform_box: crate::TransformBox::ViewBox,
                backface_visibility: crate::BackfaceVisibility::Visible,
                zoom: 1.0,
                field_sizing: crate::FieldSizing::Fixed,
                print_color_adjust: crate::PrintColorAdjust::Economy,
                text_stroke_width: Length::zero(),
                text_stroke_color: StyleColor::CurrentColor,
                background_images: Vec::new(),
                webkit_box_display: false,
                background_position_x: Vec::new(),
                background_position_y: Vec::new(),
                background_sizes: Vec::new(),
                background_repeats: Vec::new(),
                background_origins: Vec::new(),
                background_clips: Vec::new(),
                background_attachments: Vec::new(),
                filter: Vec::new(),
                backdrop_filter: Vec::new(),
                translate: None,
                rotate: None,
                scale: None,
                mix_blend_mode: crate::BlendMode::Normal,
                isolation: crate::Isolation::Auto,
                will_change: Vec::new(),
                user_select: crate::UserSelect::Auto,
                touch_action: crate::TouchAction::default(),
                appearance: crate::Appearance::None,
                color_scheme: crate::ColorScheme::default(),
                image_rendering: crate::ImageRendering::Auto,
                caret_color: None,
                accent_color: None,
                scroll_behavior: crate::ScrollBehavior::Auto,
                overscroll_behavior_x: crate::OverscrollBehavior::Auto,
                overscroll_behavior_y: crate::OverscrollBehavior::Auto,
                tap_highlight_color: None,
                clip_path_inset: None,
                shape_outside: ShapeOutside::None,
                shape_margin: Length::zero(),
                shape_image_threshold: 0.0,
                animation_snapshot: None,

                // Text & Font — inherited text properties
                text_align: TextAlign::INITIAL,   // start
                white_space: WhiteSpace::INITIAL, // normal

                // Font properties
                font_family: FontFamilyList::default(), // sans-serif
                font_size: 16.0,                        // CSS medium
                font_weight: FontWeight::NORMAL,        // 400
                font_style: FontStyleEnum::Normal,
                font_stretch: FontStretch::NORMAL, // 100%
                font_kerning: FontKerning::Auto,
                native_control_text: false,
                embedded_document_text: false,
                native_button_text_metrics: false,
                font_variant_caps: FontVariantCaps::Normal,
                font_variant_ligatures: FontVariantLigatures::NORMAL,
                font_variant_numeric: FontVariantNumeric::NORMAL,
                font_variant_east_asian: FontVariantEastAsian::NORMAL,
                font_variant_position: FontVariantPosition::Normal,
                font_variant_alternates: FontVariantAlternates::Normal,
                font_variant_emoji: FontVariantEmoji::Normal,
                font_size_adjust: FontSizeAdjust::None,
                font_optical_sizing: FontOpticalSizing::Auto,
                font_synthesis_weight: FontSynthesis::Auto,
                font_synthesis_style: FontSynthesis::Auto,
                font_synthesis_small_caps: FontSynthesis::Auto,
                font_synthesis_position: FontSynthesis::Auto,
                font_feature_settings: Vec::new(),
                font_variation_settings: Vec::new(),
                font_language_override: FontLanguageOverride::NORMAL,

                // Line height
                line_height: LineHeight::Normal,

                // Text spacing
                letter_spacing: 0.0,
                word_spacing: 0.0,
                text_indent: Length::zero(),

                // Text layout
                text_align_last: TextAlignLast::INITIAL, // auto
                text_justify: TextJustify::INITIAL,      // auto
                word_break: WordBreak::INITIAL,          // normal
                overflow_wrap: OverflowWrap::INITIAL,    // normal
                line_break: LineBreak::INITIAL,          // auto
                hyphens: Hyphens::INITIAL,               // manual
                hyphenate_limit_chars: (5, 2, 2),        // Blink defaults
                hyphenate_character: None,
                white_space_collapse: WhiteSpaceCollapse::Collapse,
                text_wrap_mode: TextWrapMode::Wrap,
                text_wrap_style: TextWrapStyle::Auto,
                text_autospace: TextAutospace::Normal,
                text_spacing_trim: TextSpacingTrim::Normal,

                // Text decoration
                text_decoration_line: TextDecorationLine::NONE,
                text_decoration_style: TextDecorationStyle::INITIAL, // solid
                text_decoration_color: StyleColor::CurrentColor,
                text_decoration_thickness: TextDecorationThickness::Auto,
                text_underline_offset: Length::auto(),
                text_underline_position: TextUnderlinePosition::INITIAL, // auto
                text_decoration_skip_ink: TextDecorationSkipInk::INITIAL, // auto

                // Text transform
                text_transform: TextTransform::INITIAL, // none
                text_overflow: TextOverflow::INITIAL,   // clip
                text_size_adjust: TextSizeAdjust::Auto,
                content: None,
                counter_reset: Vec::new(),
                counter_set: Vec::new(),
                counter_increment: Vec::new(),
                quotes: Vec::new(),
                line_clamp: LineClamp::None,
                legacy_line_clamp_lines: None,
                block_ellipsis: BlockEllipsis::Auto,
                webkit_box_orient: WebkitBoxOrient::Horizontal,
                legacy_webkit_box: false,
                legacy_webkit_line_clamp: false,

                // Vertical alignment
                vertical_align: VerticalAlign::Baseline,

                // Writing & bidi
                unicode_bidi: UnicodeBidi::INITIAL, // normal
                writing_mode: WritingMode::INITIAL, // horizontal-tb
                text_orientation: TextOrientation::INITIAL, // mixed

                // Text rendering
                text_rendering: TextRendering::Auto,
                font_smoothing: FontSmoothing::Auto,

                // Text shadow
                text_shadow: Vec::new(),

                // Hanging punctuation
                hanging_punctuation: HangingPunctuation::NONE,

                // Text emphasis
                text_emphasis_mark: TextEmphasisMark::INITIAL, // none
                text_emphasis_fill: TextEmphasisFill::INITIAL, // filled
                text_emphasis_position: TextEmphasisPosition::INITIAL, // over right
                text_emphasis_color: StyleColor::CurrentColor,
                text_combine_upright: TextCombineUpright::INITIAL, // none

                // Ruby annotation
                ruby_position: RubyPosition::INITIAL, // over
                ruby_align: RubyAlign::INITIAL,       // space-around
                ruby_overhang: RubyOverhang::Auto,

                // Tab size
                tab_size: TabSize::Spaces(8),

                // Font palette
                font_palette: FontPalette::INITIAL, // normal

                // Locale
                locale: None,

                // Fragmentation
                orphans: 2,                                        // CSS initial
                widows: 2,                                         // CSS initial
                break_before: BreakValue::INITIAL,                 // auto
                break_after: BreakValue::INITIAL,                  // auto
                break_inside: BreakInside::INITIAL,                // auto
                box_decoration_break: BoxDecorationBreak::INITIAL, // slice

                // Multi-column layout
                column_count: None,                       // auto
                column_width: None,                       // auto
                column_height: None,                      // auto
                column_fill: ColumnFill::INITIAL,         // balance
                column_wrap: ColumnWrap::INITIAL,         // wrap
                column_span: ColumnSpan::INITIAL,         // none
                column_rule_width: 3,                     // medium (3px)
                column_rule_style: BorderStyle::INITIAL,  // none
                column_rule_color: StyleColor::default(), // currentColor

                // Aspect ratio
                aspect_ratio: None, // auto (no specified ratio)

                // First-line pseudo
                first_line_style: None,   // no ::first-line
                first_letter_style: None, // no ::first-letter
                marker_style: None,       // no ::marker
                placeholder_style: None,  // no ::placeholder
                is_first_letter_pseudo: false,

                // Text wrap
                text_wrap: TextWrap::INITIAL, // wrap

                // Initial letter
                initial_letter: None, // normal (no drop-cap)
                text_box_edge: TextBoxEdge::default(),
                text_box_trim: TextBoxTrim::None,
                fill: crate::SvgPaintValue::BLACK,
                stroke: crate::SvgPaintValue::None,
                fill_opacity: 1.0,
                stroke_opacity: 1.0,
                fill_rule: crate::SvgFillRule::NonZero,
                clip_rule: crate::SvgFillRule::NonZero,
                stroke_width: Length::px(1.0),
                stroke_linecap: crate::SvgLineCap::Butt,
                stroke_linejoin: crate::SvgLineJoin::Miter,
                stroke_miterlimit: 4.0,
                stroke_dasharray: crate::SvgDashArray(Vec::new()),
                stroke_dashoffset: Length::px(0.0),
                paint_order: crate::SvgPaintOrder::NORMAL,
                vector_effect: crate::SvgVectorEffect::None,
                shape_rendering: crate::SvgShapeRendering::Auto,
                svg_x: Length::px(0.0),
                svg_y: Length::px(0.0),
                svg_cx: Length::px(0.0),
                svg_cy: Length::px(0.0),
                svg_r: Length::px(0.0),
                svg_rx: Length::auto(),
                svg_ry: Length::auto(),
                stop_color: StyleColor::Resolved(Color::BLACK),
                stop_opacity: 1.0,
                text_anchor: crate::SvgTextAnchor::Start,
                dominant_baseline: crate::SvgDominantBaseline::Auto,
                clip_path: crate::SvgReference::None,
                mask_image: crate::SvgReference::None,
                mask_type: crate::SvgMaskType::Luminance,
                marker_start: crate::SvgReference::None,
                marker_mid: crate::SvgReference::None,
                marker_end: crate::SvgReference::None,
                custom_properties: crate::CustomProperties::NONE,
                font_size_basis: crate::FontSizeBasis::INITIAL,
                outline_auto: false,
                native_frame: false,
                decorations: None,
                transition_property: Default::default(),
                transition_duration: Default::default(),
                transition_timing_function: Default::default(),
                transition_delay: Default::default(),
                transition_behavior: Default::default(),
                animation_name: Default::default(),
                animation_duration: Default::default(),
                animation_timing_function: Default::default(),
                animation_delay: Default::default(),
                animation_iteration_count: Default::default(),
                animation_direction: Default::default(),
                animation_fill_mode: Default::default(),
                animation_play_state: Default::default(),
                animation_composition: Default::default(),
            },
        }
    }

    /// Initial style for the engine-owned viewport root.
    pub fn for_viewport() -> Self {
        let mut style = Self::initial();
        style.fields.display = Display::Block;
        style
    }

    /// Initial pseudo-element style with the inherited properties copied from
    /// its originating element. Generated builders have no runtime cascade,
    /// so they use this boundary before applying pseudo declarations.
    pub fn for_pseudo(origin: &Self) -> Self {
        let mut style = Self::initial();
        style.fields.raster_configuration = origin.raster_configuration;
        style.fields.device_scale_factor = origin.device_scale_factor;
        style.fields.color = origin.color;
        style.fields.visibility = origin.visibility;
        style.fields.border_collapse = origin.border_collapse;
        style.fields.pointer_events = origin.pointer_events;
        style.fields.direction = origin.direction;
        style.fields.font_family = origin.font_family.clone();
        style.fields.font_size = origin.font_size;
        style.fields.font_weight = origin.font_weight;
        style.fields.font_style = origin.font_style;
        style.fields.font_stretch = origin.font_stretch;
        style.fields.font_kerning = origin.font_kerning;
        style.fields.native_control_text = origin.native_control_text;
        style.fields.embedded_document_text = origin.embedded_document_text;
        style.fields.native_button_text_metrics = origin.native_button_text_metrics;
        style.fields.font_variant_caps = origin.font_variant_caps;
        style.fields.font_variant_ligatures = origin.font_variant_ligatures;
        style.fields.font_variant_numeric = origin.font_variant_numeric;
        style.fields.font_variant_east_asian = origin.font_variant_east_asian;
        style.fields.font_variant_position = origin.font_variant_position;
        style.fields.font_variant_alternates = origin.font_variant_alternates;
        style.fields.font_variant_emoji = origin.font_variant_emoji;
        style.fields.font_size_adjust = origin.font_size_adjust;
        style.fields.font_optical_sizing = origin.font_optical_sizing;
        style.fields.font_synthesis_weight = origin.font_synthesis_weight;
        style.fields.font_synthesis_style = origin.font_synthesis_style;
        style.fields.font_synthesis_small_caps = origin.font_synthesis_small_caps;
        style.fields.font_synthesis_position = origin.font_synthesis_position;
        style.fields.font_feature_settings = origin.font_feature_settings.clone();
        style.fields.font_variation_settings = origin.font_variation_settings.clone();
        style.fields.font_language_override = origin.font_language_override;
        style.fields.line_height = origin.line_height;
        style.fields.letter_spacing = origin.letter_spacing;
        style.fields.word_spacing = origin.word_spacing;
        style.fields.text_align = origin.text_align;
        style.fields.white_space = origin.white_space;
        style.fields.text_align_last = origin.text_align_last;
        style.fields.text_justify = origin.text_justify;
        style.fields.word_break = origin.word_break;
        style.fields.overflow_wrap = origin.overflow_wrap;
        style.fields.line_break = origin.line_break;
        style.fields.hyphens = origin.hyphens;
        style.fields.hyphenate_limit_chars = origin.hyphenate_limit_chars;
        style.fields.hyphenate_character = origin.hyphenate_character.clone();
        style.fields.white_space_collapse = origin.white_space_collapse;
        style.fields.text_wrap_mode = origin.text_wrap_mode;
        style.fields.text_wrap_style = origin.text_wrap_style;
        style.fields.text_autospace = origin.text_autospace;
        style.fields.text_spacing_trim = origin.text_spacing_trim;
        style.fields.text_transform = origin.text_transform;
        style.fields.text_underline_position = origin.text_underline_position;
        style.fields.text_decoration_skip_ink = origin.text_decoration_skip_ink;
        style.fields.unicode_bidi = origin.unicode_bidi;
        style.fields.writing_mode = origin.writing_mode;
        style.fields.text_orientation = origin.text_orientation;
        style.fields.text_rendering = origin.text_rendering;
        style.fields.font_smoothing = origin.font_smoothing;
        style.fields.text_size_adjust = origin.text_size_adjust;
        style.fields.text_shadow = origin.text_shadow.clone();
        style.fields.quotes = origin.quotes.clone();
        style.fields.text_emphasis_mark = origin.text_emphasis_mark;
        style.fields.text_emphasis_fill = origin.text_emphasis_fill;
        style.fields.text_emphasis_position = origin.text_emphasis_position;
        style.fields.text_emphasis_color = origin.text_emphasis_color;
        style.fields.text_fill_color = origin.text_fill_color;
        style.fields.text_combine_upright = origin.text_combine_upright;
        style.fields.ruby_position = origin.ruby_position;
        style.fields.ruby_align = origin.ruby_align;
        style.fields.ruby_overhang = origin.ruby_overhang;
        style.fields.tab_size = origin.tab_size;
        style.fields.font_palette = origin.font_palette.clone();
        style.fields.locale = origin.locale.clone();
        style.fields.orphans = origin.orphans;
        style.fields.widows = origin.widows;
        style.fields.text_wrap = origin.text_wrap;
        style
    }

    /// Initial anonymous-box style with inherited properties copied from its
    /// parent formatting box. Anonymous table wrappers participate in the
    /// computed-value inheritance chain even though they have no DOM node on
    /// which the generated porter can materialize the cascade.
    pub fn for_anonymous_box(parent: &Self) -> Self {
        Self::for_pseudo(parent)
    }

    /// Resolve inherited/currentcolor text fill against the final own color.
    pub fn effective_text_fill_color(&self) -> Color {
        self.text_fill_color.resolve(&self.color)
    }

    /// Publish dependent ordinary colors after the own color cascade/effect stack.
    pub fn resolve_current_color_dependencies(&mut self) {
        if self.fields.background_current_color {
            self.fields.background_color = self.fields.color;
        }
    }

    /// Resolve retained corner source lengths against the actual physical box.
    /// This does not apply the shared CSS overlap reduction or raster scale.
    /// Explicit numeric/flag transports retain their established meaning.
    #[doc(hidden)]
    pub fn border_radii_for_box(&self, size: (f32, f32)) -> [(f32, f32); 4] {
        let numeric = [
            self.fields.border_top_left_radius,
            self.fields.border_top_right_radius,
            self.fields.border_bottom_right_radius,
            self.fields.border_bottom_left_radius,
        ];
        let resolve = |length: Length, basis: f32| {
            if let Some(tree) = length.tree() {
                return tree.evaluate(basis);
            }
            // Pinned .50 FloatValueForLength distinguishes Percent from Calc.
            if length.is_calculated() {
                length.calc_offset() + (length.value() / 100.0) * basis
            } else if length.is_percent() {
                basis * length.value() / 100.0
            } else {
                length.value()
            }
        };
        std::array::from_fn(|index| {
            let (x, y) = if let Some((x, y)) = self.fields.border_radius_lengths[index] {
                (resolve(x, size.0), resolve(y, size.1))
            } else {
                let flags = self.fields.border_radius_percent[index];
                (
                    if flags.0 {
                        size.0 * numeric[index].0 / 100.0
                    } else {
                        numeric[index].0
                    },
                    if flags.1 {
                        size.1 * numeric[index].1 / 100.0
                    } else {
                        numeric[index].1
                    },
                )
            };
            (x.max(0.0), y.max(0.0))
        })
    }

    // ── Convenience: effective border width (0 if style is none/hidden) ──

    /// Effective border-top-width: 0 if border-style is none/hidden.
    /// This matches Blink's "used value" computation.
    #[inline]
    pub fn effective_border_top(&self) -> i32 {
        if self.border_top_style.has_visible_border() {
            self.border_top_width
        } else {
            0
        }
    }

    #[inline]
    pub fn effective_border_right(&self) -> i32 {
        if self.border_right_style.has_visible_border() {
            self.border_right_width
        } else {
            0
        }
    }

    #[inline]
    pub fn effective_border_bottom(&self) -> i32 {
        if self.border_bottom_style.has_visible_border() {
            self.border_bottom_width
        } else {
            0
        }
    }

    #[inline]
    pub fn effective_border_left(&self) -> i32 {
        if self.border_left_style.has_visible_border() {
            self.border_left_width
        } else {
            0
        }
    }

    /// Effective outline width: 0 if outline-style is none/hidden.
    #[inline]
    pub fn effective_outline_width(&self) -> i32 {
        if self.outline_style.has_visible_border() {
            self.outline_width
        } else {
            0
        }
    }

    /// True if this element has a visible outline.
    #[inline]
    pub fn has_outline(&self) -> bool {
        self.effective_outline_width() > 0
    }

    /// True if this element establishes a new formatting context.
    /// Mirrors Blink's `CreatesNewFormattingContext()`.
    pub fn creates_new_formatting_context(&self) -> bool {
        // Flex/grid containers, inline-block, flow-root, overflow != visible,
        // absolutely positioned, floated — all create new BFC.
        // Per CSS Overflow 3: overflow:clip does NOT establish a BFC.
        self.display.is_new_formatting_context()
            || (self.display == Display::ListItem && self.list_item_is_flow_root)
            || self.has_layout_containment()
            || self.position.is_absolutely_positioned()
            || self.float != Float::None
            || self.is_scroll_container()
    }

    /// Size containment in the element's logical inline axis. A size query
    /// container establishes the same containment even when `contain` does
    /// not spell it out explicitly.
    #[inline]
    pub fn has_inline_size_containment(&self) -> bool {
        self.contain.contains(Containment::SIZE)
            || self.contain.contains(Containment::INLINE_SIZE)
            || matches!(
                self.container_type,
                ContainerType::InlineSize | ContainerType::Size
            )
    }

    /// Size containment in the element's logical block axis.
    #[inline]
    pub fn has_block_size_containment(&self) -> bool {
        self.contain.contains(Containment::SIZE) || self.container_type == ContainerType::Size
    }

    /// Layout containment, including the implicit containment established by
    /// size query containers.
    #[inline]
    pub fn has_layout_containment(&self) -> bool {
        self.contain.contains(Containment::LAYOUT)
            || self.contain.contains(Containment::PAINT)
            || self.container_type != ContainerType::Normal
    }

    #[inline]
    pub fn has_paint_containment(&self) -> bool {
        self.contain.contains(Containment::PAINT)
    }

    /// True if this element is in the normal flow (not floated, not abs-pos).
    #[inline]
    pub fn is_in_flow(&self) -> bool {
        self.position.is_in_flow() && self.float == Float::None
    }

    /// `display` as specified, before blockification (CSS Display 3 §2.7).
    #[inline]
    pub fn display_before_blockification(&self) -> Display {
        self.original_display.unwrap_or(self.display)
    }

    /// True if this element participates in its parent's layout.
    #[inline]
    pub fn is_out_of_flow(&self) -> bool {
        self.position.is_absolutely_positioned() || self.float != Float::None
    }

    /// True if any border-radius corner is non-zero.
    #[inline]
    pub fn has_border_radius(&self) -> bool {
        // A calculated source may project to zero legacy numbers while still
        // producing a nonzero radius on the actual reference box.
        let source_nonzero = |length: Length| {
            length.value() != 0.0 || (length.is_calculated() && length.calc_offset() != 0.0)
        };
        if self
            .border_radius_lengths
            .iter()
            .flatten()
            .any(|&(x, y)| source_nonzero(x) || source_nonzero(y))
        {
            return true;
        }
        self.border_top_left_radius != (0.0, 0.0)
            || self.border_top_right_radius != (0.0, 0.0)
            || self.border_bottom_right_radius != (0.0, 0.0)
            || self.border_bottom_left_radius != (0.0, 0.0)
    }

    /// Chromium: `IsScrollContainer()` — true when overflow creates a scroll
    /// container (overflow is not visible/clip on either axis, i.e., auto or
    /// scroll). Used for automatic minimum size with aspect-ratio.
    pub fn is_scroll_container(&self) -> bool {
        // Per CSS Overflow 3, overflow: hidden/scroll/auto all create a scroll
        // container.  overflow: clip does NOT.
        self.overflow_x != Overflow::Visible && self.overflow_x != Overflow::Clip
            || self.overflow_y != Overflow::Visible && self.overflow_y != Overflow::Clip
    }
}

impl Default for ComputedStyle {
    fn default() -> Self {
        Self::initial()
    }
}

impl Deref for ComputedStyle {
    type Target = ComputedStyleFields;

    fn deref(&self) -> &Self::Target {
        &self.fields
    }
}

include!("generated_computed_accessors.rs");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_values_match_blink() {
        let s = ComputedStyle::initial();

        // Display
        assert_eq!(s.display, Display::Inline);
        assert_eq!(s.position, Position::Static);
        assert_eq!(s.float, Float::None);
        assert_eq!(s.clear, Clear::None);

        // Sizing
        assert!(s.width.is_auto());
        assert!(s.height.is_auto());
        assert!(s.min_width.is_auto());
        assert!(s.max_width.is_none()); // NOT auto
        assert!(s.max_height.is_none());

        // Box model
        assert_eq!(s.box_sizing, BoxSizing::ContentBox);
        assert_eq!(s.margin_top, Length::zero());
        assert_eq!(s.padding_top, Length::zero());

        // Borders — computed width is 3 (medium), but used is 0 since style=none
        assert_eq!(s.border_top_width, 3);
        assert_eq!(s.border_top_style, BorderStyle::None);
        assert_eq!(s.effective_border_top(), 0);

        // Colors
        assert!(s.background_color.is_transparent());
        assert_eq!(s.color, Color::BLACK);
        assert_eq!(s.opacity, 1.0);

        // Z-index
        assert_eq!(s.z_index, None); // auto

        // Overflow
        assert_eq!(s.overflow_x, Overflow::Visible);
        assert_eq!(s.overflow_clip_margin, 0.0);
        assert_eq!(s.scrollbar_thumb_color, None);
        assert_eq!(s.scrollbar_track_color, None);

        // Flexbox — container properties
        assert_eq!(s.flex_direction, FlexDirection::Row);
        assert_eq!(s.flex_wrap, FlexWrap::Nowrap);
        assert_eq!(s.justify_content, ContentAlignment::INITIAL);
        assert_eq!(s.align_items, ItemAlignment::INITIAL_ITEMS);
        assert_eq!(s.align_content, ContentAlignment::INITIAL);
        assert!(s.row_gap.is_none());
        assert!(s.column_gap.is_none());

        // Flexbox — item properties
        assert_eq!(s.flex_grow, 0.0);
        assert_eq!(s.flex_shrink, 1.0);
        assert!(s.flex_basis.is_auto());
        assert_eq!(s.align_self, ItemAlignment::INITIAL_SELF);
        assert_eq!(s.order, 0);

        // Table, Grid and containment
        assert_eq!(s.table_layout, TableLayout::Auto);
        assert_eq!(s.border_collapse, BorderCollapse::Separate);
        assert!(matches!(s.grid_template_columns, GridTrackList::None));
        assert!(matches!(s.grid_template_rows, GridTrackList::None));
        assert_eq!(s.contain, Containment::NONE);
        assert_eq!(s.content_visibility, ContentVisibility::Visible);
        assert_eq!(s.container_type, ContainerType::Normal);
        assert_eq!(s.scroll_marker_group, ScrollMarkerGroup::None);
        assert_eq!(s.scroll_target_group, ScrollTargetGroup::None);
        assert_eq!(s.object_fit, ObjectFit::Fill);
        assert_eq!(s.transform, Transform2D::IDENTITY);
    }

    #[test]
    fn formatting_context_detection() {
        let mut s = ComputedStyle::initial();

        // Default inline does NOT create new FC
        assert!(!s.creates_new_formatting_context());

        // Flex creates new FC
        s.fields.display = Display::Flex;
        assert!(s.creates_new_formatting_context());

        // Absolutely positioned creates new FC
        let mut s2 = ComputedStyle::initial();
        s2.fields.position = Position::Absolute;
        assert!(s2.creates_new_formatting_context());

        // Overflow hidden creates new FC
        let mut s3 = ComputedStyle::initial();
        s3.fields.overflow_x = Overflow::Hidden;
        assert!(s3.creates_new_formatting_context());
    }

    #[test]
    fn in_flow_detection() {
        let mut s = ComputedStyle::initial();
        assert!(s.is_in_flow());

        s.fields.position = Position::Absolute;
        assert!(!s.is_in_flow());
        assert!(s.is_out_of_flow());
    }

    #[test]
    fn hanging_punctuation_initial_value() {
        let s = ComputedStyle::initial();
        assert_eq!(s.hanging_punctuation, HangingPunctuation::NONE);
        assert!(s.hanging_punctuation.is_none());
    }

    #[test]
    fn hanging_punctuation_none_is_default() {
        let hp = HangingPunctuation::default();
        assert!(hp.is_none());
        assert!(!hp.first);
        assert!(!hp.last);
        assert!(!hp.force_end);
        assert!(!hp.allow_end);
    }

    #[test]
    fn hanging_punctuation_first() {
        let hp = HangingPunctuation {
            first: true,
            ..HangingPunctuation::NONE
        };
        assert!(!hp.is_none());
        assert!(hp.first);
    }

    #[test]
    fn hanging_punctuation_last() {
        let hp = HangingPunctuation {
            last: true,
            ..HangingPunctuation::NONE
        };
        assert!(!hp.is_none());
        assert!(hp.last);
    }

    #[test]
    fn hanging_punctuation_force_end() {
        let hp = HangingPunctuation {
            force_end: true,
            ..HangingPunctuation::NONE
        };
        assert!(!hp.is_none());
        assert!(hp.force_end);
        assert!(!hp.allow_end);
    }

    #[test]
    fn hanging_punctuation_allow_end() {
        let hp = HangingPunctuation {
            allow_end: true,
            ..HangingPunctuation::NONE
        };
        assert!(!hp.is_none());
        assert!(hp.allow_end);
        assert!(!hp.force_end);
    }

    #[test]
    fn hanging_punctuation_combined() {
        let hp = HangingPunctuation {
            first: true,
            last: true,
            force_end: true,
            allow_end: false,
        };
        assert!(!hp.is_none());
        assert!(hp.first);
        assert!(hp.last);
        assert!(hp.force_end);
    }

    #[test]
    fn hanging_punctuation_equality() {
        let a = HangingPunctuation {
            first: true,
            last: false,
            force_end: false,
            allow_end: false,
        };
        let b = HangingPunctuation {
            first: true,
            last: false,
            force_end: false,
            allow_end: false,
        };
        let c = HangingPunctuation {
            first: false,
            last: true,
            force_end: false,
            allow_end: false,
        };
        assert_eq!(a, b);
        assert_ne!(a, c);
    }

    #[test]
    fn hanging_punctuation_stored_on_style() {
        let mut s = ComputedStyle::initial();
        s.fields.hanging_punctuation = HangingPunctuation {
            first: true,
            last: true,
            force_end: false,
            allow_end: true,
        };
        assert!(s.hanging_punctuation.first);
        assert!(s.hanging_punctuation.last);
        assert!(!s.hanging_punctuation.force_end);
        assert!(s.hanging_punctuation.allow_end);
        assert!(!s.hanging_punctuation.is_none());
    }

    // ── Text Emphasis ──────────────────────────────────────────────

    #[test]
    fn text_emphasis_initial_values() {
        let s = ComputedStyle::initial();
        assert_eq!(s.text_emphasis_mark, TextEmphasisMark::None);
        assert_eq!(s.text_emphasis_fill, TextEmphasisFill::Filled);
        assert_eq!(s.text_emphasis_position, TextEmphasisPosition::INITIAL);
        assert!(s.text_emphasis_position.over);
        assert!(s.text_emphasis_position.right);
        assert_eq!(s.text_emphasis_color, StyleColor::CurrentColor);
    }

    #[test]
    fn text_emphasis_mark_set_dot() {
        let mut s = ComputedStyle::initial();
        s.fields.text_emphasis_mark = TextEmphasisMark::Dot;
        assert_eq!(s.text_emphasis_mark, TextEmphasisMark::Dot);
    }

    #[test]
    fn text_emphasis_fill_open() {
        let mut s = ComputedStyle::initial();
        s.fields.text_emphasis_fill = TextEmphasisFill::Open;
        assert_eq!(s.text_emphasis_fill, TextEmphasisFill::Open);
    }

    #[test]
    fn text_emphasis_position_under_left() {
        let mut s = ComputedStyle::initial();
        s.fields.text_emphasis_position = TextEmphasisPosition {
            over: false,
            right: false,
        };
        assert!(!s.text_emphasis_position.over);
        assert!(!s.text_emphasis_position.right);
    }

    #[test]
    fn text_emphasis_color_custom() {
        let mut s = ComputedStyle::initial();
        let red = Color::from_rgba8(255, 0, 0, 255);
        s.fields.text_emphasis_color = StyleColor::Resolved(red);
        match s.text_emphasis_color {
            StyleColor::Resolved(c) => assert_eq!(c, Color::from_rgba8(255, 0, 0, 255)),
            _ => panic!("expected Resolved color"),
        }
    }

    #[test]
    fn text_emphasis_custom_char() {
        let mut s = ComputedStyle::initial();
        s.fields.text_emphasis_mark = TextEmphasisMark::Custom('★');
        assert_eq!(s.text_emphasis_mark, TextEmphasisMark::Custom('★'));
    }

    // ── Text Combine Upright ───────────────────────────────────────

    #[test]
    fn text_combine_upright_initial() {
        let s = ComputedStyle::initial();
        assert_eq!(s.text_combine_upright, TextCombineUpright::None);
    }

    #[test]
    fn text_combine_upright_all() {
        let mut s = ComputedStyle::initial();
        s.fields.text_combine_upright = TextCombineUpright::All;
        assert_eq!(s.text_combine_upright, TextCombineUpright::All);
    }

    #[test]
    fn text_combine_upright_default_trait() {
        assert_eq!(TextCombineUpright::default(), TextCombineUpright::None);
    }
}
