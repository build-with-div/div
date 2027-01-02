//! Computed style: the values layout, paint and the engine read for one box.
//!
//! [`ComputedStyle`] holds one computed value per supported property, the
//! renderer state that no property sets, and the predicates that several
//! consumers derive from those values. Initial values follow the property
//! definition tables of the CSS specifications.

use std::ops::{Deref, DerefMut};
use std::sync::{Arc, OnceLock};

use div_geometry::{Length, RasterConfiguration};

use crate::{
    transform_length_for_reference_box, transform_list_matrix, AnimationSnapshot,
    BackgroundAttachment, BackgroundClip, BorderCollapse, BorderStyle, BoxDecorationBreak,
    BoxSizing, BreakInside, BreakValue, CaptionSide, Clear, Color, ColumnFill, ColumnSpan,
    ColumnWrap, ContainIntrinsicLength, ContainerType, Containment, ContentAlignment,
    ContentVisibility, Direction, Display, EmptyCells, FlexDirection, FlexWrap, Float,
    FontFamilyList, FontFeature, FontKerning, FontLanguageOverride, FontOpticalSizing, FontPalette,
    FontSizeAdjust, FontSmoothing, FontStretch, FontStyleEnum, FontSynthesis,
    FontVariantAlternates, FontVariantCaps, FontVariantEastAsian, FontVariantEmoji,
    FontVariantLigatures, FontVariantNumeric, FontVariantPosition, FontVariation, FontWeight,
    GridAutoFlow, GridPlacement, GridTemplateAreas, GridTrackList, GridTrackSize,
    HangingPunctuation, Hyphens, InitialLetter, ItemAlignment, LineBreak, LineHeight,
    ListStylePosition, ListStyleType, MarginTrim, ObjectFit, ObjectPosition, Overflow,
    OverflowClipBox, OverflowWrap, PointerEvents, Position, Resize, RubyAlign, RubyOverhang,
    RubyPosition, ScrollMarkerGroup, ScrollSnapAlign, ScrollSnapAxis, ScrollSnapStop,
    ScrollSnapStrictness, ScrollTargetGroup, ScrollbarGutter, ScrollbarWidth, ShapeOutside,
    StyleColor, TabSize, TableLayout, TextAlign, TextAlignLast, TextAutospace, TextBoxEdge,
    TextBoxTrim, TextCombineUpright, TextDecorationLine, TextDecorationSkipInk,
    TextDecorationStyle, TextDecorationThickness, TextEmphasisFill, TextEmphasisMark,
    TextEmphasisPosition, TextJustify, TextOrientation, TextOverflow, TextRendering, TextShadow,
    TextSizeAdjust, TextSpacingTrim, TextTransform, TextUnderlinePosition, TextWrap, TextWrapMode,
    TextWrapStyle, Transform2D, TransformList, UnicodeBidi, VerticalAlign, Visibility, WhiteSpace,
    WhiteSpaceCollapse, WordBreak, WritingMode,
};

/// A preferred aspect ratio (CSS Box Sizing Level 4, §4 "Aspect Ratios").
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct AspectRatio {
    /// Width and height of the ratio.
    pub ratio: (f32, f32),
    /// The `auto` keyword was given with the ratio, so a replaced element
    /// prefers its natural ratio.
    pub auto_flag: bool,
}

/// One shadow of `box-shadow` (CSS Backgrounds Level 3, §6.1), in CSS pixels.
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
    /// Draw the shadow inside the padding box.
    pub inset: bool,
}

/// One item of a generated box's `content` list.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum GeneratedContentItem {
    String(String),
    /// The value of the named attribute on the originating element.
    Attribute(String),
    /// The innermost counter of this name (CSS Lists Level 3, §4.7).
    Counter {
        name: String,
        style: CounterStyle,
    },
    /// Every counter of this name, outermost first (CSS Lists Level 3, §4.7).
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

/// The representation of a counter's value: predefined styles of CSS Counter
/// Styles Level 3.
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

/// One counter of `counter-reset`, `counter-set` or `counter-increment`
/// (CSS Lists Level 3, §4).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct CounterOperation {
    pub name: String,
    pub value: i32,
}

/// The quotation marks of one nesting level of `quotes` (CSS Generated
/// Content Level 3).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct QuotePair {
    pub open: String,
    pub close: String,
}

/// Where a block container stops showing its lines (`line-clamp`, CSS
/// Overflow Level 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum LineClamp {
    None,
    /// Clamp at the box's own block size.
    Auto,
    /// Clamp after this many lines.
    Lines(u32),
    /// An authored count requiring a vertical legacy box.
    LegacyLines(u32),
}

/// The marker shown at the end of the last line before a clamp
/// (`block-ellipsis`, CSS Overflow Level 4).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum BlockEllipsis {
    /// The ellipsis character.
    Auto,
    NoEllipsis,
    String(String),
}

/// The axis along which a legacy `-webkit-box` lays out its children.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum WebkitBoxOrient {
    Horizontal,
    Vertical,
}

/// Where a colour stop or a transition hint lies on a gradient line
/// (CSS Images Level 3, §3.4 "Defining Gradient Color").
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum GradientStopPosition {
    /// No position was given: the gradient spaces the stop evenly.
    Auto,
    Percent(f32),
    Px(f32),
    /// `calc()` of a percentage of the gradient line and CSS pixels.
    Calc {
        percent: f32,
        px: f32,
    },
    HintPercent(f32),
    HintPx(f32),
    HintCalc {
        percent: f32,
        px: f32,
    },
}

/// A colour stop with a resolved colour.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct LinearGradientStop {
    pub color: Color,
    pub position: GradientStopPosition,
}

/// A linear gradient given by its angle and resolved colours.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct LinearGradient {
    /// Angle of the gradient line: 0 points up and angles grow clockwise.
    pub angle_degrees: f32,
    pub repeating: bool,
    pub stops: Vec<LinearGradientStop>,
}

/// Identifies an image that the document owns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ImageResourceId(pub u32);

impl ImageResourceId {
    /// The image at this position in the document's table.
    pub const fn new(index: u32) -> Self {
        Self(index)
    }

    /// The position of the image in the document's table.
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// A colour stop that may name `currentcolor`.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct GradientStop {
    pub color: StyleColor,
    pub position: GradientStopPosition,
}

/// The colour space a gradient interpolates in (CSS Color Level 4, §13
/// "Color Interpolation").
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

/// `linear-gradient()` and `repeating-linear-gradient()` (CSS Images
/// Level 3, §3.1 and §3.3).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct CssLinearGradient {
    /// Angle of the gradient line: 0 points up and angles grow clockwise.
    pub angle_degrees: f32,
    /// Horizontal and vertical sign of a `to <corner>` direction, with
    /// positive values to the right and to the bottom. It replaces the angle,
    /// because the angle to a corner depends on the box.
    pub corner_direction: Option<(f32, f32)>,
    pub repeating: bool,
    pub color_space: GradientColorSpace,
    pub stops: Vec<GradientStop>,
}

/// One axis of a `<position>` (CSS Backgrounds Level 3, §2.6).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum BackgroundPosition {
    /// Percentage of the positioning area less the image size.
    Percent(f32),
    /// Distance from the start edge of the positioning area.
    Length(Length),
    /// Distance from a named edge: the right or bottom one when `end`.
    Edge { end: bool, offset: Length },
}

impl BackgroundPosition {
    /// `0%`, the initial value of `background-position`.
    pub const fn start() -> Self {
        Self::Percent(0.0)
    }

    /// `50%`, which `center` stands for.
    pub const fn center() -> Self {
        Self::Percent(50.0)
    }
}

/// How an image tiles along one axis (CSS Backgrounds Level 3, §2.4).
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

/// The size of a background image (CSS Backgrounds Level 3, §2.9).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum BackgroundSize {
    Auto,
    /// Width and height, each of which may be `auto`.
    Explicit(Length, Length),
    Cover,
    Contain,
}

/// The ending shape of a radial gradient (CSS Images Level 3, §3.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum RadialGradientShape {
    Circle,
    Ellipse,
}

/// The size of a radial gradient's ending shape (CSS Images Level 3, §3.2).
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
    /// Horizontal and vertical radius.
    Explicit(Length, Length),
}

/// `radial-gradient()` and `repeating-radial-gradient()` (CSS Images
/// Level 3, §3.2 and §3.3).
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

/// A conic gradient (CSS Images Level 4). Its stop positions are percentages
/// of one turn.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct ConicGradient {
    /// Angle at which the first stop lies: 0 points up.
    pub from_degrees: f32,
    pub center_x: BackgroundPosition,
    pub center_y: BackgroundPosition,
    pub repeating: bool,
    pub color_space: GradientColorSpace,
    pub stops: Vec<GradientStop>,
}

/// An `<image>` value (CSS Images Level 3, §2).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum CssImage {
    /// An image from the document's table. It exists only at run time.
    #[cfg_attr(feature = "constructor-tokens", constructor_tokens(unsupported))]
    Raster(ImageResourceId),
    LinearGradient(CssLinearGradient),
    RadialGradient(RadialGradient),
    ConicGradient(ConicGradient),
}

/// One layer of a background or a mask (CSS Backgrounds Level 3, §2.1
/// "Layering Multiple Background Images").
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
    /// The box that `position_x` and `position_y` refer to.
    pub origin: BackgroundClip,
    pub clip: BackgroundClip,
    pub attachment: BackgroundAttachment,
}

impl BackgroundLayer {
    /// A layer that shows `image` with the initial value of every other
    /// background property (CSS Backgrounds Level 3, §2.4 to §2.9).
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

/// One edge of a border image's slice, width or outset (CSS Backgrounds
/// Level 3, §5.2 to §5.4).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum BorderImageLength {
    /// Image pixels for a slice, a multiple of the border width otherwise.
    Number(f32),
    Length(Length),
    Auto,
}

/// How a border image fills an edge (CSS Backgrounds Level 3, §5.5).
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

/// The `border-image` properties (CSS Backgrounds Level 3, §5). Edges are in
/// the order top, right, bottom, left.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct BorderImage {
    pub source: CssImage,
    pub slice: [BorderImageLength; 4],
    /// Also draw the middle part of the image.
    pub fill: bool,
    pub width: [BorderImageLength; 4],
    pub outset: [BorderImageLength; 4],
    pub repeat_x: BorderImageRepeat,
    pub repeat_y: BorderImageRepeat,
}

/// Copy-on-write storage for the values of a style. Styles are cloned for
/// every fragment and text run and rarely change afterwards, so clones share
/// one allocation until one of them is written.
#[derive(Clone, PartialEq)]
pub(crate) struct SharedFields(Arc<ComputedStyleFields>);

impl Deref for SharedFields {
    type Target = ComputedStyleFields;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for SharedFields {
    fn deref_mut(&mut self) -> &mut Self::Target {
        Arc::make_mut(&mut self.0)
    }
}

impl std::fmt::Debug for SharedFields {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(formatter)
    }
}

/// The computed style of one box.
///
/// A snapshot is read through its accessors or through
/// [`ComputedStyleFields`]. New snapshots come from [`Self::derive`], from a
/// [`ComputedStyleBuilder`] or from the engine's cascade.
#[derive(Debug, Clone, PartialEq)]
pub struct ComputedStyle {
    pub(crate) fields: SharedFields,
}

/// The values of a [`ComputedStyle`]: one field per modeled longhand, and
/// the renderer state listed in `internal-style-fields.csv`.
#[derive(Debug, Clone, PartialEq)]
pub struct ComputedStyleFields {
    pub raster_configuration: RasterConfiguration,
    pub device_scale_factor: f64,
    pub display: Display,
    pub list_item_is_flow_root: bool,
    /// `display` before blockification (CSS Display 3 §2.7), where
    /// blockification changed it. An absolutely positioned box still finds
    /// its static position as the box it would have been in flow, which may
    /// be inline-level.
    pub original_display: Option<Display>,
    pub list_style_position: ListStylePosition,
    pub list_style_type: ListStyleType,
    pub position: Position,
    pub anchor_name: Option<String>,
    pub position_anchor: Option<String>,
    pub position_area: crate::PositionArea,
    pub establishes_transform_containing_block: bool,
    pub will_change_transform: bool,
    pub float: Float,
    pub clear: Clear,
    pub overflow_x: Overflow,
    pub overflow_y: Overflow,
    pub resize: Resize,
    pub scrollbar_width: ScrollbarWidth,
    pub scrollbar_gutter: ScrollbarGutter,
    pub overflow_clip_margin: f32,
    pub overflow_clip_box: OverflowClipBox,
    pub scrollbar_thumb_color: Option<Color>,
    pub scrollbar_track_color: Option<Color>,
    pub box_sizing: BoxSizing,
    pub visibility: Visibility,
    pub pointer_events: PointerEvents,
    pub direction: Direction,
    pub width: Length,
    pub height: Length,
    pub min_width: Length,
    pub min_height: Length,
    pub max_width: Length,
    pub max_height: Length,
    pub margin_top: Length,
    pub margin_right: Length,
    pub margin_bottom: Length,
    pub margin_left: Length,
    pub top: Length,
    pub right: Length,
    pub bottom: Length,
    pub left: Length,
    pub padding_top: Length,
    pub padding_right: Length,
    pub padding_bottom: Length,
    pub padding_left: Length,
    pub border_top_width: i32,
    pub border_right_width: i32,
    pub border_bottom_width: i32,
    pub border_left_width: i32,
    /// The widths before they were rounded to whole CSS pixels, in the order
    /// top, right, bottom, left, outline and column rule. `None` when the
    /// width was whole. The root zoom multiplies these, so that a line is
    /// rounded once, in device pixels.
    pub line_width_fractions: [Option<f32>; 6],
    pub border_top_style: BorderStyle,
    pub border_right_style: BorderStyle,
    pub border_bottom_style: BorderStyle,
    pub border_left_style: BorderStyle,
    pub border_top_color: StyleColor,
    pub border_right_color: StyleColor,
    pub border_bottom_color: StyleColor,
    pub border_left_color: StyleColor,
    pub outline_width: i32,
    pub outline_style: BorderStyle,
    pub outline_color: StyleColor,
    pub outline_offset: i32,
    pub border_top_left_radius: (f32, f32),
    pub border_top_right_radius: (f32, f32),
    pub border_bottom_right_radius: (f32, f32),
    pub border_bottom_left_radius: (f32, f32),
    pub border_radius_percent: [(bool, bool); 4],
    pub border_radius_lengths: [Option<(Length, Length)>; 4],
    pub background_color: Color,
    pub background_current_color: bool,
    pub background_linear_gradient: Option<LinearGradient>,
    pub background_layers: Vec<BackgroundLayer>,
    pub mask_layers: Vec<BackgroundLayer>,
    pub background_clip: BackgroundClip,
    pub background_attachment: BackgroundAttachment,
    pub border_image: Option<BorderImage>,
    pub color: Color,
    pub text_fill_color: StyleColor,
    pub opacity: f32,
    pub box_shadow: Vec<BoxShadow>,
    pub z_index: Option<i32>,
    pub flex_direction: FlexDirection,
    pub flex_wrap: FlexWrap,
    pub justify_content: ContentAlignment,
    pub align_items: ItemAlignment,
    pub align_content: ContentAlignment,
    pub row_gap: Option<Length>,
    pub column_gap: Option<Length>,
    pub flex_grow: f32,
    pub flex_shrink: f32,
    pub flex_basis: Length,
    pub align_self: ItemAlignment,
    pub order: i32,
    pub table_layout: TableLayout,
    pub border_collapse: BorderCollapse,
    pub border_spacing: (Length, Length),
    pub caption_side: CaptionSide,
    pub empty_cells: EmptyCells,
    pub grid_template_columns: GridTrackList,
    pub grid_template_rows: GridTrackList,
    pub grid_auto_columns: Vec<GridTrackSize>,
    pub grid_auto_rows: Vec<GridTrackSize>,
    pub grid_auto_flow: GridAutoFlow,
    pub grid_column: GridPlacement,
    pub grid_row: GridPlacement,
    pub grid_template_areas: GridTemplateAreas,
    pub justify_items: ItemAlignment,
    pub justify_self: ItemAlignment,
    pub margin_trim: MarginTrim,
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
    pub object_fit: ObjectFit,
    pub object_position: ObjectPosition,
    pub transform: Transform2D,
    pub native_transform: Option<TransformList>,
    pub transform_matrix: Option<crate::TransformMatrix>,
    pub own_transform: Option<TransformList>,
    pub transform_origin: (Length, Length),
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
    pub forced_color_adjust: crate::ForcedColorAdjust,
    pub page_color: Color,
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
    pub clip_path_inset: Option<[Length; 4]>,
    pub shape_outside: ShapeOutside,
    pub shape_margin: Length,
    pub shape_image_threshold: f32,
    pub animation_snapshot: Option<AnimationSnapshot>,
    /// A transform effect is in its active interval.
    pub active_transform_animation: bool,
    /// An opacity effect is in its active interval.
    pub active_opacity_animation: bool,
    pub text_align: TextAlign,
    pub white_space: WhiteSpace,
    pub font_family: FontFamilyList,
    pub font_size: f32,
    pub font_weight: FontWeight,
    pub font_style: FontStyleEnum,
    pub font_stretch: FontStretch,
    pub font_kerning: FontKerning,
    pub native_control_text: bool,
    pub embedded_document_text: bool,
    pub native_button_text_metrics: bool,
    pub font_variant_caps: FontVariantCaps,
    pub font_variant_ligatures: FontVariantLigatures,
    pub font_variant_numeric: FontVariantNumeric,
    pub font_variant_east_asian: FontVariantEastAsian,
    pub font_variant_position: FontVariantPosition,
    pub font_variant_alternates: FontVariantAlternates,
    pub font_variant_emoji: FontVariantEmoji,
    pub font_size_adjust: FontSizeAdjust,
    pub font_optical_sizing: FontOpticalSizing,
    pub font_synthesis_weight: FontSynthesis,
    pub font_synthesis_style: FontSynthesis,
    pub font_synthesis_small_caps: FontSynthesis,
    pub font_synthesis_position: FontSynthesis,
    pub font_feature_settings: Vec<FontFeature>,
    pub font_variation_settings: Vec<FontVariation>,
    pub font_language_override: FontLanguageOverride,
    pub line_height: LineHeight,
    pub letter_spacing: f32,
    pub word_spacing: f32,
    pub text_indent: Length,
    pub text_align_last: TextAlignLast,
    pub text_justify: TextJustify,
    pub word_break: WordBreak,
    pub overflow_wrap: OverflowWrap,
    pub line_break: LineBreak,
    pub hyphens: Hyphens,
    pub hyphenate_limit_chars: (u8, u8, u8),
    pub hyphenate_character: Option<String>,
    pub white_space_collapse: WhiteSpaceCollapse,
    pub text_wrap_mode: TextWrapMode,
    pub text_wrap_style: TextWrapStyle,
    pub text_autospace: TextAutospace,
    pub text_spacing_trim: TextSpacingTrim,
    pub text_decoration_line: TextDecorationLine,
    pub text_decoration_style: TextDecorationStyle,
    pub text_decoration_color: StyleColor,
    pub text_decoration_thickness: TextDecorationThickness,
    pub text_underline_offset: Length,
    pub text_underline_position: TextUnderlinePosition,
    pub text_decoration_skip_ink: TextDecorationSkipInk,
    pub text_transform: TextTransform,
    pub text_overflow: TextOverflow,
    pub text_size_adjust: TextSizeAdjust,
    pub content: Option<Vec<GeneratedContentItem>>,
    pub counter_reset: Vec<CounterOperation>,
    pub counter_set: Vec<CounterOperation>,
    pub counter_increment: Vec<CounterOperation>,
    pub quotes: Vec<QuotePair>,
    pub line_clamp: LineClamp,
    pub block_ellipsis: BlockEllipsis,
    pub webkit_box_orient: WebkitBoxOrient,
    pub legacy_webkit_box: bool,
    pub legacy_webkit_line_clamp: bool,
    pub vertical_align: VerticalAlign,
    pub unicode_bidi: UnicodeBidi,
    pub writing_mode: WritingMode,
    pub text_orientation: TextOrientation,
    pub text_rendering: TextRendering,
    pub font_smoothing: FontSmoothing,
    pub text_shadow: Vec<TextShadow>,
    pub hanging_punctuation: HangingPunctuation,
    pub text_emphasis_mark: TextEmphasisMark,
    pub text_emphasis_fill: TextEmphasisFill,
    pub text_emphasis_position: TextEmphasisPosition,
    pub text_emphasis_color: StyleColor,
    pub text_combine_upright: TextCombineUpright,
    pub ruby_position: RubyPosition,
    pub ruby_align: RubyAlign,
    pub ruby_overhang: RubyOverhang,
    pub tab_size: TabSize,
    pub font_palette: FontPalette,
    pub locale: Option<String>,
    pub orphans: u32,
    pub widows: u32,
    pub break_before: BreakValue,
    pub break_after: BreakValue,
    pub break_inside: BreakInside,
    pub box_decoration_break: BoxDecorationBreak,
    pub column_count: Option<u32>,
    pub column_width: Option<Length>,
    pub column_height: Option<Length>,
    pub column_fill: ColumnFill,
    pub column_wrap: ColumnWrap,
    pub column_span: ColumnSpan,
    pub column_rule_width: i32,
    pub column_rule_style: BorderStyle,
    pub column_rule_color: StyleColor,
    pub aspect_ratio: Option<AspectRatio>,
    pub first_line_style: Option<Box<ComputedStyle>>,
    pub first_letter_style: Option<Box<ComputedStyle>>,
    pub marker_style: Option<Box<ComputedStyle>>,
    pub placeholder_style: Option<Box<ComputedStyle>>,
    pub is_first_letter_pseudo: bool,
    pub text_wrap: TextWrap,
    pub initial_letter: Option<InitialLetter>,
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
    /// The width and height of the nearest query containers for lengths in
    /// the children's styles, in CSS pixels; `None` without a container.
    pub container_axes: [Option<f32>; 2],
    /// The box's place against its anchor (CSS Anchor Positioning 1).
    pub anchored: Option<std::sync::Arc<crate::AnchoredBox>>,
    pub position_try_fallbacks: Vec<crate::PositionTry>,
    pub position_try_order: crate::PositionTryOrder,
    pub position_visibility: crate::PositionVisibility,
    pub anchor_scope: crate::AnchorScope,
    pub transition_property: crate::AnimationList<crate::TransitionTarget>,
    pub transition_duration: crate::AnimationList<crate::AnimationTime>,
    pub transition_timing_function: crate::AnimationList<crate::Easing>,
    pub transition_delay: crate::AnimationList<crate::AnimationTime>,
    pub transition_behavior: crate::AnimationList<crate::TransitionBehavior>,
    pub animation_name: crate::AnimationList<crate::AnimationName>,
    pub animation_duration: crate::AnimationList<crate::AnimationDuration>,
    pub animation_timing_function: crate::AnimationList<crate::Easing>,
    pub animation_delay: crate::AnimationList<crate::AnimationTime>,
    pub animation_iteration_count: crate::AnimationList<crate::IterationCount>,
    pub animation_direction: crate::AnimationList<crate::PlaybackDirection>,
    pub animation_fill_mode: crate::AnimationList<crate::FillMode>,
    pub animation_play_state: crate::AnimationList<crate::PlayState>,
    pub animation_composition: crate::AnimationList<crate::CompositeOperation>,
    pub animation_timeline: crate::AnimationList<crate::AnimationTimelineValue>,
    pub animation_range_start: crate::AnimationList<crate::AnimationRangeEdge>,
    pub animation_range_end: crate::AnimationList<crate::AnimationRangeEdge>,
    pub scroll_timeline_name: crate::AnimationList<crate::AnimationName>,
    pub scroll_timeline_axis: crate::AnimationList<crate::TimelineAxis>,
    pub view_timeline_name: crate::AnimationList<crate::AnimationName>,
    pub view_timeline_axis: crate::AnimationList<crate::TimelineAxis>,
    pub view_timeline_inset: crate::AnimationList<crate::ViewTimelineInset>,
    pub timeline_scope: crate::TimelineScope,
    /// `clip`; read it with [`ComputedStyle::clip_rect`].
    pub clip: Option<crate::ClipRect>,
}

impl ComputedStyleFields {
    /// The initial value of every property (the "Initial" line of its
    /// definition table) and the neutral value of the renderer state.
    fn initial() -> Self {
        let auto = Length::auto();
        let zero = Length::zero();
        let current_color = StyleColor::CurrentColor;
        Self {
            raster_configuration: RasterConfiguration::default(),
            device_scale_factor: 1.0,
            display: Display::Inline,
            list_item_is_flow_root: false,
            original_display: None,
            list_style_position: ListStylePosition::Outside,
            list_style_type: ListStyleType::Disc,
            position: Position::Static,
            anchor_name: None,
            position_anchor: None,
            position_area: crate::PositionArea::None,
            establishes_transform_containing_block: false,
            will_change_transform: false,
            float: Float::None,
            clear: Clear::None,
            overflow_x: Overflow::Visible,
            overflow_y: Overflow::Visible,
            resize: Resize::INITIAL,
            scrollbar_width: ScrollbarWidth::INITIAL,
            scrollbar_gutter: ScrollbarGutter::INITIAL,
            overflow_clip_margin: 0.0,
            overflow_clip_box: OverflowClipBox::PaddingBox,
            scrollbar_thumb_color: None,
            scrollbar_track_color: None,
            box_sizing: BoxSizing::ContentBox,
            visibility: Visibility::Visible,
            pointer_events: PointerEvents::Auto,
            direction: Direction::Ltr,
            width: auto,
            height: auto,
            min_width: auto,
            min_height: auto,
            max_width: Length::none(),
            max_height: Length::none(),
            margin_top: zero,
            margin_right: zero,
            margin_bottom: zero,
            margin_left: zero,
            top: auto,
            right: auto,
            bottom: auto,
            left: auto,
            padding_top: zero,
            padding_right: zero,
            padding_bottom: zero,
            padding_left: zero,
            // `medium`, which computes to 0 while the border style is none.
            border_top_width: MEDIUM_LINE_WIDTH,
            border_right_width: MEDIUM_LINE_WIDTH,
            border_bottom_width: MEDIUM_LINE_WIDTH,
            border_left_width: MEDIUM_LINE_WIDTH,
            border_top_style: BorderStyle::None,
            border_right_style: BorderStyle::None,
            border_bottom_style: BorderStyle::None,
            border_left_style: BorderStyle::None,
            border_top_color: current_color,
            border_right_color: current_color,
            border_bottom_color: current_color,
            border_left_color: current_color,
            outline_width: MEDIUM_LINE_WIDTH,
            outline_style: BorderStyle::None,
            outline_color: current_color,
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
            text_fill_color: current_color,
            opacity: 1.0,
            box_shadow: Vec::new(),
            z_index: None,
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Nowrap,
            justify_content: ContentAlignment::INITIAL,
            align_items: ItemAlignment::INITIAL_ITEMS,
            align_content: ContentAlignment::INITIAL,
            row_gap: None,
            column_gap: None,
            flex_grow: 0.0,
            flex_shrink: 1.0,
            flex_basis: auto,
            align_self: ItemAlignment::INITIAL_SELF,
            order: 0,
            table_layout: TableLayout::Auto,
            border_collapse: BorderCollapse::Separate,
            border_spacing: (zero, zero),
            caption_side: CaptionSide::Top,
            empty_cells: EmptyCells::Show,
            grid_template_columns: GridTrackList::default(),
            grid_template_rows: GridTrackList::default(),
            grid_auto_columns: vec![GridTrackSize::auto()],
            grid_auto_rows: vec![GridTrackSize::auto()],
            grid_auto_flow: GridAutoFlow::default(),
            grid_column: GridPlacement::default(),
            grid_row: GridPlacement::default(),
            grid_template_areas: GridTemplateAreas::default(),
            justify_items: ItemAlignment::INITIAL_ITEMS,
            justify_self: ItemAlignment::INITIAL_SELF,
            margin_trim: MarginTrim::default(),
            contain: Containment::NONE,
            content_visibility: ContentVisibility::Visible,
            contain_intrinsic_width: ContainIntrinsicLength::default(),
            contain_intrinsic_height: ContainIntrinsicLength::default(),
            container_type: ContainerType::Normal,
            container_names: Vec::new(),
            scroll_marker_group: ScrollMarkerGroup::default(),
            scroll_target_group: ScrollTargetGroup::default(),
            scroll_snap_align: ScrollSnapAlign::None,
            scroll_snap_axis: ScrollSnapAxis::None,
            scroll_snap_strictness: ScrollSnapStrictness::default(),
            scroll_snap_stop: ScrollSnapStop::Normal,
            scroll_snap_align_block: None,
            scroll_snap_align_inline: None,
            scroll_padding_top: auto,
            scroll_padding_right: auto,
            scroll_padding_bottom: auto,
            scroll_padding_left: auto,
            scroll_margin_top: zero,
            scroll_margin_right: zero,
            scroll_margin_bottom: zero,
            scroll_margin_left: zero,
            object_fit: ObjectFit::Fill,
            object_position: ObjectPosition::default(),
            transform: Transform2D::IDENTITY,
            native_transform: None,
            transform_matrix: None,
            own_transform: None,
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
            forced_color_adjust: crate::ForcedColorAdjust::Auto,
            page_color: Color::BLACK,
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
            shape_outside: ShapeOutside::default(),
            shape_margin: zero,
            shape_image_threshold: 0.0,
            animation_snapshot: None,
            active_transform_animation: false,
            active_opacity_animation: false,
            text_align: TextAlign::Start,
            white_space: WhiteSpace::Normal,
            font_family: FontFamilyList::default(),
            font_size: 16.0,
            font_weight: FontWeight::NORMAL,
            font_style: FontStyleEnum::default(),
            font_stretch: FontStretch::default(),
            font_kerning: FontKerning::default(),
            native_control_text: false,
            embedded_document_text: false,
            native_button_text_metrics: false,
            font_variant_caps: FontVariantCaps::default(),
            font_variant_ligatures: FontVariantLigatures::default(),
            font_variant_numeric: FontVariantNumeric::default(),
            font_variant_east_asian: FontVariantEastAsian::default(),
            font_variant_position: FontVariantPosition::default(),
            font_variant_alternates: FontVariantAlternates::default(),
            font_variant_emoji: FontVariantEmoji::default(),
            font_size_adjust: FontSizeAdjust::default(),
            font_optical_sizing: FontOpticalSizing::default(),
            font_synthesis_weight: FontSynthesis::default(),
            font_synthesis_style: FontSynthesis::default(),
            font_synthesis_small_caps: FontSynthesis::default(),
            font_synthesis_position: FontSynthesis::default(),
            font_feature_settings: Vec::new(),
            font_variation_settings: Vec::new(),
            font_language_override: FontLanguageOverride::default(),
            line_height: LineHeight::Normal,
            letter_spacing: 0.0,
            word_spacing: 0.0,
            text_indent: zero,
            text_align_last: TextAlignLast::INITIAL,
            text_justify: TextJustify::INITIAL,
            word_break: WordBreak::INITIAL,
            overflow_wrap: OverflowWrap::INITIAL,
            line_break: LineBreak::INITIAL,
            hyphens: Hyphens::INITIAL,
            hyphenate_limit_chars: (5, 2, 2),
            hyphenate_character: None,
            white_space_collapse: WhiteSpaceCollapse::default(),
            text_wrap_mode: TextWrapMode::default(),
            text_wrap_style: TextWrapStyle::default(),
            text_autospace: TextAutospace::NoAutospace,
            text_spacing_trim: TextSpacingTrim::default(),
            text_decoration_line: TextDecorationLine::default(),
            text_decoration_style: TextDecorationStyle::INITIAL,
            text_decoration_color: current_color,
            text_decoration_thickness: TextDecorationThickness::default(),
            text_underline_offset: auto,
            text_underline_position: TextUnderlinePosition::INITIAL,
            text_decoration_skip_ink: TextDecorationSkipInk::INITIAL,
            text_transform: TextTransform::INITIAL,
            text_overflow: TextOverflow::INITIAL,
            text_size_adjust: TextSizeAdjust::default(),
            content: None,
            counter_reset: Vec::new(),
            counter_set: Vec::new(),
            counter_increment: Vec::new(),
            quotes: Vec::new(),
            line_clamp: LineClamp::None,
            block_ellipsis: BlockEllipsis::Auto,
            webkit_box_orient: WebkitBoxOrient::Horizontal,
            legacy_webkit_box: false,
            legacy_webkit_line_clamp: false,
            vertical_align: VerticalAlign::default(),
            unicode_bidi: UnicodeBidi::INITIAL,
            writing_mode: WritingMode::INITIAL,
            text_orientation: TextOrientation::INITIAL,
            text_rendering: TextRendering::default(),
            font_smoothing: FontSmoothing::default(),
            text_shadow: Vec::new(),
            hanging_punctuation: HangingPunctuation::default(),
            text_emphasis_mark: TextEmphasisMark::INITIAL,
            text_emphasis_fill: TextEmphasisFill::INITIAL,
            text_emphasis_position: TextEmphasisPosition::INITIAL,
            text_emphasis_color: current_color,
            text_combine_upright: TextCombineUpright::INITIAL,
            ruby_position: RubyPosition::Over,
            ruby_align: RubyAlign::INITIAL,
            ruby_overhang: RubyOverhang::default(),
            tab_size: TabSize::default(),
            font_palette: FontPalette::default(),
            locale: None,
            orphans: 2,
            widows: 2,
            break_before: BreakValue::Auto,
            break_after: BreakValue::Auto,
            break_inside: BreakInside::Auto,
            box_decoration_break: BoxDecorationBreak::Slice,
            column_count: None,
            column_width: None,
            column_height: None,
            column_fill: ColumnFill::Balance,
            column_wrap: ColumnWrap::Auto,
            column_span: ColumnSpan::None,
            column_rule_width: MEDIUM_LINE_WIDTH,
            column_rule_style: BorderStyle::None,
            column_rule_color: current_color,
            aspect_ratio: None,
            first_line_style: None,
            first_letter_style: None,
            marker_style: None,
            placeholder_style: None,
            is_first_letter_pseudo: false,
            text_wrap: TextWrap::default(),
            initial_letter: None,
            text_box_edge: TextBoxEdge::default(),
            text_box_trim: TextBoxTrim::default(),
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
            container_axes: [None; 2],
            anchored: None,
            position_try_fallbacks: Vec::new(),
            position_try_order: crate::PositionTryOrder::Normal,
            position_visibility: crate::PositionVisibility::INITIAL,
            anchor_scope: crate::AnchorScope::None,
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
            animation_timeline: Default::default(),
            animation_range_start: Default::default(),
            animation_range_end: Default::default(),
            scroll_timeline_name: Default::default(),
            scroll_timeline_axis: Default::default(),
            view_timeline_name: Default::default(),
            view_timeline_axis: Default::default(),
            view_timeline_inset: Default::default(),
            timeline_scope: Default::default(),
            clip: None,
        }
    }

    /// Whether a transform applies, even one that computes to the identity.
    /// `none` and an empty list do not (CSS Transforms Level 1, §3). Without a
    /// list, a matrix or an affine transform given in its place counts.
    pub fn has_transform(&self) -> bool {
        match &self.native_transform {
            Some(list) => !list.0.is_empty(),
            None => self.transform_matrix.is_some() || self.transform != Transform2D::IDENTITY,
        }
    }

    /// Whether the box is the containing block of its fixed descendants
    /// because of a transform or a property that acts like one.
    pub fn has_transform_containing_block(&self) -> bool {
        self.establishes_transform_containing_block || self.has_transform()
    }

    /// The transform of a reference box of the given size, about its top left
    /// corner. The caller applies `transform-origin`.
    pub fn transform_for_reference_box(&self, width: f64, height: f64) -> crate::TransformMatrix {
        match (&self.native_transform, self.transform_matrix) {
            (Some(list), _) => transform_list_matrix(list, (width, height)),
            (None, Some(matrix)) => matrix,
            (None, None) => crate::TransformMatrix::from_affine(self.transform),
        }
    }

    /// Change several values in one step.
    pub fn update_derived(&mut self, update: impl FnOnce(&mut Self)) {
        update(self);
    }

    /// Each corner's numeric radii, percentage flags and source lengths, in
    /// the order of the `border-radius` shorthand.
    fn corner_radii(&self) -> [CornerRadius; 4] {
        let numbers = [
            self.border_top_left_radius,
            self.border_top_right_radius,
            self.border_bottom_right_radius,
            self.border_bottom_left_radius,
        ];
        std::array::from_fn(|corner| {
            self.border_radius_lengths[corner].unwrap_or_else(|| {
                let (horizontal, vertical) = numbers[corner];
                let (horizontal_percent, vertical_percent) = self.border_radius_percent[corner];
                (
                    radius_length(horizontal, horizontal_percent),
                    radius_length(vertical, vertical_percent),
                )
            })
        })
    }
}

/// `medium` as a line width (CSS Backgrounds Level 3, §3.3).
const MEDIUM_LINE_WIDTH: i32 = 3;

/// Horizontal and vertical radius of one corner.
type CornerRadius = (Length, Length);

fn radius_length(value: f32, is_percent: bool) -> Length {
    if is_percent {
        Length::percent(value)
    } else {
        Length::px(value)
    }
}

/// The length of a radius on a reference box side of the given size.
fn used_radius(radius: Length, reference: f32) -> f32 {
    match radius.tree() {
        Some(tree) => tree.evaluate(reference),
        None => transform_length_for_reference_box(radius, reference),
    }
}

/// Whether some reference size gives the radius a positive length. A math
/// function that does not reduce to a sum counts as one that may.
fn can_be_positive(radius: Length) -> bool {
    if radius.tree().is_some() {
        true
    } else if radius.is_calculated() {
        radius.value() > 0.0 || radius.calc_offset() > 0.0
    } else {
        radius.value() > 0.0
    }
}

/// A mutable style that [`Self::build`] turns back into a snapshot.
#[derive(Debug, Clone)]
pub struct ComputedStyleBuilder {
    style: ComputedStyle,
}

impl From<&ComputedStyle> for ComputedStyleBuilder {
    fn from(style: &ComputedStyle) -> Self {
        Self {
            style: style.clone(),
        }
    }
}

impl Deref for ComputedStyleBuilder {
    type Target = ComputedStyleFields;

    fn deref(&self) -> &Self::Target {
        &self.style.fields
    }
}

impl DerefMut for ComputedStyleBuilder {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.style.fields
    }
}

impl ComputedStyleBuilder {
    /// Finish the style with the values set so far.
    pub fn build(self) -> ComputedStyle {
        self.style
    }
}

include!("generated_computed_accessors.rs");

impl ComputedStyle {
    /// What `em` stands for, in CSS pixels. It differs from `font_size` only
    /// for small text on macOS ([`FontSizeBasis::raise`](crate::FontSizeBasis::raise)).
    pub fn em_size(&self) -> f32 {
        self.font_size_basis.em_size(self.font_size)
    }

    /// Every property at its initial value (CSS Cascading and Inheritance
    /// Level 5, §7.1 "Initial Values").
    pub fn initial() -> Self {
        static INITIAL: OnceLock<ComputedStyle> = OnceLock::new();
        INITIAL
            .get_or_init(|| Self {
                fields: SharedFields(Arc::new(ComputedStyleFields::initial())),
            })
            .clone()
    }

    /// The style of the box that stands for the viewport: initial values on a
    /// block box.
    pub fn for_viewport() -> Self {
        Self::initial().derive(|style| style.display = Display::Block)
    }

    /// The style a pseudo-element of `origin` starts from: it inherits from
    /// its originating element (CSS Pseudo-Elements Level 4, §4).
    pub fn for_pseudo(origin: &ComputedStyle) -> Self {
        Self::inheriting_from(origin)
    }

    /// The style of an anonymous box inside `parent`: inherited properties
    /// come from the enclosing box and all others are initial (CSS 2.2,
    /// §9.2.1.1 "Anonymous block boxes").
    pub fn for_anonymous_box(parent: &ComputedStyle) -> Self {
        Self::inheriting_from(parent)
    }

    /// Initial values, the inherited properties of `parent`, its custom
    /// properties, and the raster state that belongs to the surface and to
    /// the text drawn on it.
    fn inheriting_from(parent: &ComputedStyle) -> Self {
        let mut style = Self::initial();
        style.inherit_properties_from(parent);
        style.set_raster_context(parent.raster_configuration, parent.device_scale_factor);
        let fields = &mut *style.fields;
        fields.custom_properties = parent.custom_properties.clone();
        fields.native_control_text = parent.native_control_text;
        fields.embedded_document_text = parent.embedded_document_text;
        fields.native_button_text_metrics = parent.native_button_text_metrics;
        style
    }

    /// A copy of this style with `update` applied.
    pub fn derive(&self, update: impl FnOnce(&mut ComputedStyleFields)) -> ComputedStyle {
        let mut style = self.clone();
        style.update_derived(update);
        style
    }

    /// Change several values in one step.
    pub fn update_derived(&mut self, update: impl FnOnce(&mut ComputedStyleFields)) {
        update(&mut self.fields);
    }

    /// Record the surface the style is laid out and painted for.
    pub fn set_raster_context(
        &mut self,
        raster_configuration: RasterConfiguration,
        device_scale_factor: f64,
    ) {
        // Leave a shared style shared if the surface is unchanged.
        if self.fields.raster_configuration != raster_configuration
            || self.fields.device_scale_factor.to_bits() != device_scale_factor.to_bits()
        {
            self.fields.raster_configuration = raster_configuration;
            self.fields.device_scale_factor = device_scale_factor;
        }
    }

    /// Bring values that were computed from `color` up to date with it.
    /// `currentcolor` is the element's own `color` (CSS Color Level 4,
    /// §6.4 "The currentcolor keyword").
    pub fn resolve_current_color_dependencies(&mut self) {
        if self.background_current_color && self.background_color != self.color {
            self.fields.background_color = self.fields.color;
        }
    }

    /// The colour glyphs are filled with.
    pub fn effective_text_fill_color(&self) -> Color {
        self.text_fill_color.resolve(&self.color)
    }

    /// Computed width of the top border: 0 when its style is `none` or
    /// `hidden` (CSS Backgrounds Level 3, §3.3 "Line Thickness"). The field
    /// keeps the width without that rule, so it starts at `medium`.
    pub fn effective_border_top(&self) -> i32 {
        visible_line_width(self.border_top_width, self.border_top_style)
    }

    /// Computed width of the right border, as for the top one.
    pub fn effective_border_right(&self) -> i32 {
        visible_line_width(self.border_right_width, self.border_right_style)
    }

    /// Computed width of the bottom border, as for the top one.
    pub fn effective_border_bottom(&self) -> i32 {
        visible_line_width(self.border_bottom_width, self.border_bottom_style)
    }

    /// Computed width of the left border, as for the top one.
    pub fn effective_border_left(&self) -> i32 {
        visible_line_width(self.border_left_width, self.border_left_style)
    }

    /// Used width of the outline: 0 when its style draws nothing (CSS Basic
    /// User Interface Level 4, §3.2 "Outline Thickness").
    pub fn effective_outline_width(&self) -> i32 {
        visible_line_width(self.outline_width, self.outline_style)
    }

    /// Whether an outline is drawn (CSS Basic User Interface Level 4, §3.2).
    pub fn has_outline(&self) -> bool {
        self.effective_outline_width() > 0
    }

    /// Radii of the four corners of a border box of the given width and
    /// height, clockwise from the top left. Percentages refer to the matching
    /// dimension (CSS Backgrounds Level 3, §4.1). The caller scales radii
    /// that overlap.
    pub fn border_radii_for_box(&self, (width, height): (f32, f32)) -> [(f32, f32); 4] {
        self.corner_radii().map(|(horizontal, vertical)| {
            (
                used_radius(horizontal, width).max(0.0),
                used_radius(vertical, height).max(0.0),
            )
        })
    }

    /// Whether a radius may be other than zero on either axis of a corner.
    /// Such a corner is still square when its other radius is zero (CSS
    /// Backgrounds Level 3, §4.1), so this answer can be true for a box that
    /// paints square, but never false for one that paints rounded.
    pub fn has_border_radius(&self) -> bool {
        self.corner_radii()
            .into_iter()
            .any(|(horizontal, vertical)| can_be_positive(horizontal) || can_be_positive(vertical))
    }

    /// Whether the box starts a formatting context for its contents (CSS
    /// Display Level 3, §2.1 and glossary; CSS 2.2, §9.4.1). Multi-column
    /// containers are found by their callers.
    pub fn creates_new_formatting_context(&self) -> bool {
        self.display.is_new_formatting_context()
            || (self.display == Display::ListItem && self.list_item_is_flow_root)
            || self.is_out_of_flow()
            || self.is_scroll_container()
            || self.has_layout_containment()
    }

    /// Whether the content does not affect the inline size of the box (CSS
    /// Containment Level 2, §3.1).
    pub fn has_inline_size_containment(&self) -> bool {
        self.contain.has_size_containment()
            || self.container_type != ContainerType::Normal
            || self.content_visibility == ContentVisibility::Hidden
    }

    /// Whether the content does not affect the block size of the box (CSS
    /// Containment Level 2, §3.1).
    pub fn has_block_size_containment(&self) -> bool {
        self.contain.contains(Containment::SIZE)
            || self.container_type == ContainerType::Size
            || self.content_visibility == ContentVisibility::Hidden
    }

    /// Whether the box contains the layout of its contents. Paint containment
    /// counts too: both make the box a containing block and a formatting
    /// context (CSS Containment Level 2, §3.2 and §3.4).
    pub fn has_layout_containment(&self) -> bool {
        self.contain.contains(Containment::LAYOUT)
            || self.container_type != ContainerType::Normal
            || self.has_paint_containment()
    }

    /// Whether the contents are clipped to the box (CSS Containment Level 2,
    /// §3.4 and §4 "content-visibility").
    pub fn has_paint_containment(&self) -> bool {
        self.contain.contains(Containment::PAINT)
            || self.content_visibility != ContentVisibility::Visible
    }

    /// Whether the box takes part in its parent's flow.
    pub fn is_in_flow(&self) -> bool {
        !self.is_out_of_flow()
    }

    /// `display` as specified, before blockification (CSS Display 3 §2.7).
    #[inline]
    pub fn display_before_blockification(&self) -> Display {
        self.original_display.unwrap_or(self.display)
    }

    /// Whether the box is floated or absolutely positioned (CSS Display
    /// Level 3, glossary "out-of-flow").
    pub fn is_out_of_flow(&self) -> bool {
        self.position.is_absolutely_positioned() || self.float != Float::None
    }

    /// Whether the box has a scrollport. `hidden` gives it one, although the
    /// user cannot scroll it; `clip` does not (CSS Overflow Level 3, §3.1).
    /// This reads the computed values only: the caller checks that `overflow`
    /// applies to the box, which it does not for an inline box.
    pub fn is_scroll_container(&self) -> bool {
        [self.overflow_x, self.overflow_y].iter().any(|overflow| {
            matches!(
                overflow,
                Overflow::Hidden | Overflow::Scroll | Overflow::Auto
            )
        })
    }
}

fn visible_line_width(width: i32, style: BorderStyle) -> i32 {
    if style.has_visible_border() {
        width
    } else {
        0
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        apply_to_computed, parse_literal, value_from_computed, CustomPropertyName, StyleValue,
        TransformOperation, PROPERTY_METADATA,
    };

    fn styled(update: impl FnOnce(&mut ComputedStyleFields)) -> ComputedStyle {
        ComputedStyle::initial().derive(update)
    }

    #[test]
    fn schema_initial_texts_describe_the_initial_style() {
        let initial = ComputedStyle::initial();
        let mut compared = 0;
        for metadata in PROPERTY_METADATA {
            // The mark of a row without an initial text. It is no value, but
            // some grammars, such as that of a grid line, read any name.
            if metadata.initial == "renderer-initial" {
                continue;
            }
            let Ok(value) = parse_literal(metadata.property, metadata.initial) else {
                continue;
            };
            // The border shorthands resolve their colour when they are read.
            if matches!(value, StyleValue::Border(_)) {
                continue;
            }
            // The text reads as the keyword `initial`, which only the cascade
            // resolves: `auto` of `z-index` has no typed form.
            if value == StyleValue::Wide(crate::CssWideKeyword::Initial) {
                assert_eq!(metadata.property, crate::StyleProperty::ZIndex);
                assert_eq!(initial.z_index, None);
                continue;
            }
            let mut style = ComputedStyle::initial();
            apply_to_computed(&mut style, metadata.property, &value, (320.0, 240.0)).unwrap();
            assert_eq!(
                value_from_computed(&style, metadata.property),
                value_from_computed(&initial, metadata.property),
                "{}",
                metadata.css_name
            );
            compared += 1;
        }
        assert!(compared > 150, "only {compared} initial values were read");
    }

    #[test]
    fn initial_values_follow_the_property_definitions() {
        let style = ComputedStyle::initial();
        assert_eq!(style, ComputedStyle::default());
        assert_eq!(style.display, Display::Inline);
        assert_eq!(style.position, Position::Static);
        assert!(style.width.is_auto() && style.min_width.is_auto());
        assert!(style.max_height.is_none());
        assert_eq!(style.margin_top, Length::zero());
        assert_eq!(
            [
                style.border_top_width,
                style.border_right_width,
                style.border_bottom_width,
                style.border_left_width,
            ],
            [3; 4]
        );
        assert_eq!(style.effective_border_top(), 0);
        assert_eq!(
            style.scroll_snap_strictness,
            ScrollSnapStrictness::Mandatory
        );
        assert_eq!(style.outline_width, 3);
        assert_eq!(style.column_rule_width, 3);
        assert_eq!(style.border_top_color, StyleColor::CurrentColor);
        assert_eq!(style.background_color, Color::TRANSPARENT);
        assert_eq!(style.color, Color::BLACK);
        assert_eq!(style.opacity, 1.0);
        assert_eq!((style.flex_grow, style.flex_shrink), (0.0, 1.0));
        assert_eq!(style.font_size, 16.0);
        assert_eq!((style.orphans, style.widows), (2, 2));
        assert_eq!(style.hyphenate_limit_chars, (5, 2, 2));
        assert_eq!(style.text_autospace, TextAutospace::NoAutospace);
        assert!(style.text_underline_offset.is_auto());
        assert_eq!(
            style.transform_origin,
            (Length::percent(50.0), Length::percent(50.0))
        );
        assert_eq!(style.device_scale_factor, 1.0);
    }

    #[test]
    fn the_viewport_style_only_changes_display() {
        let viewport = ComputedStyle::for_viewport();
        assert_eq!(viewport.display, Display::Block);
        assert_eq!(
            viewport.derive(|style| style.display = Display::Inline),
            ComputedStyle::initial()
        );
    }

    #[test]
    fn generated_boxes_take_inherited_values_and_text_context_only() {
        let name = CustomPropertyName::new("--gap").unwrap();
        let mut parent = styled(|style| {
            style.color = Color::RED;
            style.font_size = 24.0;
            style.locale = Some("ja".to_string());
            style.display = Display::Flex;
            style.width = Length::px(10.0);
            style.margin_left = Length::px(4.0);
            style.float = Float::Left;
            style.legacy_webkit_box = true;
            style.native_control_text = true;
            style.embedded_document_text = true;
            style.native_button_text_metrics = true;
            style.first_line_style = Some(Box::new(ComputedStyle::initial()));
        });
        parent.set_raster_context(RasterConfiguration::default(), 1.5);
        let custom = parent
            .custom_properties
            .with_changes([(name, Some(crate::CustomValue::new("4px")))]);
        parent.update_derived(|style| style.custom_properties = custom);

        for style in [
            ComputedStyle::for_pseudo(&parent),
            ComputedStyle::for_anonymous_box(&parent),
        ] {
            assert_eq!(style.color, Color::RED);
            assert_eq!(style.font_size, 24.0);
            assert_eq!(style.locale.as_deref(), Some("ja"));
            assert_eq!(style.custom_properties, parent.custom_properties);
            assert_eq!(style.device_scale_factor, 1.5);
            assert!(style.native_control_text);
            assert!(style.embedded_document_text);
            assert!(style.native_button_text_metrics);
            assert_eq!(style.display, Display::Inline);
            assert!(style.width.is_auto());
            assert_eq!(style.margin_left, Length::zero());
            assert_eq!(style.float, Float::None);
            assert!(!style.legacy_webkit_box);
            assert!(style.first_line_style.is_none());
        }
    }

    #[test]
    fn clones_share_storage_until_one_changes() {
        let original = styled(|style| style.z_index = Some(1));
        let mut copy = original.clone();
        assert!(Arc::ptr_eq(&original.fields.0, &copy.fields.0));
        copy.update_derived(|style| style.z_index = Some(2));
        assert!(!Arc::ptr_eq(&original.fields.0, &copy.fields.0));
        assert_eq!((original.z_index, copy.z_index), (Some(1), Some(2)));
        assert_ne!(original, copy);
    }

    #[test]
    fn a_builder_starts_from_its_source_and_leaves_it_alone() {
        let source = styled(|style| style.order = 3);
        let mut builder = ComputedStyleBuilder::from(&source);
        assert_eq!(builder.order, 3);
        builder.height = Length::px(5.0);
        builder.update_derived(|style| style.order += 1);
        let built = builder.build();
        assert_eq!((built.order, built.height), (4, Length::px(5.0)));
        assert_eq!(source, styled(|style| style.order = 3));
    }

    #[test]
    fn a_currentcolor_background_follows_color() {
        let mut style = styled(|style| {
            style.color = Color::RED;
            style.background_color = Color::BLUE;
        });
        style.resolve_current_color_dependencies();
        assert_eq!(style.background_color, Color::BLUE);
        style.update_derived(|style| style.background_current_color = true);
        style.resolve_current_color_dependencies();
        assert_eq!(style.background_color, Color::RED);
    }

    #[test]
    fn text_is_filled_with_color_unless_a_fill_is_given() {
        let mut style = styled(|style| style.color = Color::RED);
        assert_eq!(style.effective_text_fill_color(), Color::RED);
        style.update_derived(|style| style.text_fill_color = Color::BLUE.into());
        assert_eq!(style.effective_text_fill_color(), Color::BLUE);
    }

    #[test]
    fn a_line_without_a_visible_style_has_no_used_width() {
        let widths = |border_style| {
            let style = styled(|style| {
                style.border_top_width = 1;
                style.border_right_width = 2;
                style.border_bottom_width = 3;
                style.border_left_width = 4;
                style.outline_width = 5;
                style.border_top_style = border_style;
                style.border_right_style = border_style;
                style.border_bottom_style = border_style;
                style.border_left_style = border_style;
                style.outline_style = border_style;
            });
            [
                style.effective_border_top(),
                style.effective_border_right(),
                style.effective_border_bottom(),
                style.effective_border_left(),
                style.effective_outline_width(),
            ]
        };
        assert_eq!(widths(BorderStyle::None), [0; 5]);
        assert_eq!(widths(BorderStyle::Hidden), [0; 5]);
        assert_eq!(widths(BorderStyle::Solid), [1, 2, 3, 4, 5]);

        let only_a_style = styled(|style| style.border_left_style = BorderStyle::Solid);
        assert_eq!(only_a_style.effective_border_left(), 3);
        assert_eq!(only_a_style.effective_border_right(), 0);
    }

    #[test]
    fn an_outline_needs_a_width_and_a_visible_style() {
        assert!(!ComputedStyle::initial().has_outline());
        assert!(styled(|style| style.outline_style = BorderStyle::Dashed).has_outline());
        assert!(!styled(|style| {
            style.outline_style = BorderStyle::Dashed;
            style.outline_width = 0;
        })
        .has_outline());
    }

    #[test]
    fn radius_percentages_refer_to_the_matching_dimension() {
        let style = styled(|style| {
            style.border_top_left_radius = (25.0, 25.0);
            style.border_radius_percent[0] = (true, true);
            style.border_top_right_radius = (10.0, 50.0);
            style.border_radius_percent[1] = (false, true);
            style.border_bottom_right_radius = (-1.0, 8.0);
            style.border_radius_lengths[3] =
                Some((Length::calc_percent_px(25.0, 5.0), Length::percent(25.0)));
        });
        assert_eq!(
            style.border_radii_for_box((100.0, 80.0)),
            [(25.0, 20.0), (10.0, 40.0), (0.0, 8.0), (30.0, 20.0)]
        );
    }

    #[test]
    fn one_positive_radius_axis_counts_as_a_border_radius() {
        let with_radius = |radius| styled(|style| style.border_bottom_left_radius = radius);
        assert!(!ComputedStyle::initial().has_border_radius());
        assert!(!with_radius((-1.0, 0.0)).has_border_radius());
        assert!(with_radius((5.0, 0.0)).has_border_radius());
        assert!(with_radius((0.0, 5.0)).has_border_radius());
        assert!(with_radius((5.0, 1.0)).has_border_radius());

        let with_lengths =
            |length| styled(|style| style.border_radius_lengths[2] = Some((length, length)));
        assert!(!with_lengths(Length::percent(0.0)).has_border_radius());
        assert!(with_lengths(Length::percent(10.0)).has_border_radius());
        assert!(with_lengths(Length::calc_percent_px(10.0, -5.0)).has_border_radius());
        assert!(with_lengths(Length::calc_percent_px(-10.0, 5.0)).has_border_radius());
        assert!(!with_lengths(Length::calc_percent_px(-10.0, -5.0)).has_border_radius());
    }

    #[test]
    fn formatting_contexts_come_from_display_flow_overflow_and_containment() {
        let block = |update: fn(&mut ComputedStyleFields)| {
            styled(|style| {
                style.display = Display::Block;
                update(style);
            })
            .creates_new_formatting_context()
        };
        assert!(!block(|_| {}));
        assert!(!block(|style| {
            style.overflow_x = Overflow::Clip;
            style.overflow_y = Overflow::Clip;
        }));
        assert!(!block(|style| style.position = Position::Relative));
        assert!(!block(|style| style.contain = Containment::SIZE));
        assert!(!block(|style| style.display = Display::ListItem));
        assert!(block(|style| style.display = Display::FlowRoot));
        assert!(block(|style| style.overflow_y = Overflow::Hidden));
        assert!(block(|style| style.position = Position::Fixed));
        assert!(block(|style| style.float = Float::Right));
        assert!(block(|style| style.contain = Containment::LAYOUT));
        assert!(block(|style| style.contain = Containment::PAINT));
        assert!(block(|style| {
            style.display = Display::ListItem;
            style.list_item_is_flow_root = true;
        }));
    }

    #[test]
    fn containment_combines_every_property_that_asks_for_it() {
        // Inline size, block size, layout and paint containment.
        let axes = |update: fn(&mut ComputedStyleFields)| {
            let style = styled(update);
            [
                style.has_inline_size_containment(),
                style.has_block_size_containment(),
                style.has_layout_containment(),
                style.has_paint_containment(),
            ]
        };
        assert_eq!(axes(|_| {}), [false; 4]);
        assert_eq!(axes(|style| style.contain = Containment::STRICT), [true; 4]);
        assert_eq!(
            axes(|style| style.contain = Containment::SIZE),
            [true, true, false, false]
        );
        assert_eq!(
            axes(|style| style.contain = Containment::INLINE_SIZE),
            [true, false, false, false]
        );
        assert_eq!(
            axes(|style| style.contain = Containment::LAYOUT),
            [false, false, true, false]
        );
        assert_eq!(
            axes(|style| style.contain = Containment::CONTENT),
            [false, false, true, true]
        );
        assert_eq!(
            axes(|style| style.container_type = ContainerType::InlineSize),
            [true, false, true, false]
        );
        assert_eq!(
            axes(|style| style.container_type = ContainerType::Size),
            [true, true, true, false]
        );
        assert_eq!(
            axes(|style| style.content_visibility = ContentVisibility::Auto),
            [false, false, true, true]
        );
        assert_eq!(
            axes(|style| style.content_visibility = ContentVisibility::Hidden),
            [true; 4]
        );
    }

    #[test]
    fn floats_and_absolutely_positioned_boxes_leave_the_flow() {
        for (position, float, in_flow) in [
            (Position::Static, Float::None, true),
            (Position::Relative, Float::None, true),
            (Position::Sticky, Float::None, true),
            (Position::Absolute, Float::None, false),
            (Position::Fixed, Float::None, false),
            (Position::Static, Float::Left, false),
        ] {
            let style = styled(|style| {
                style.position = position;
                style.float = float;
            });
            assert_eq!(style.is_in_flow(), in_flow, "{position:?} {float:?}");
            assert_eq!(style.is_out_of_flow(), !in_flow, "{position:?} {float:?}");
        }
    }

    #[test]
    fn clipping_without_scrolling_is_not_a_scroll_container() {
        for (overflow, scrolls) in [
            (Overflow::Visible, false),
            (Overflow::Clip, false),
            (Overflow::Hidden, true),
            (Overflow::Scroll, true),
            (Overflow::Auto, true),
        ] {
            assert_eq!(
                styled(|style| style.overflow_x = overflow).is_scroll_container(),
                scrolls,
                "{overflow:?}"
            );
            assert_eq!(
                styled(|style| style.overflow_y = overflow).is_scroll_container(),
                scrolls,
                "{overflow:?}"
            );
        }
    }

    #[test]
    fn hanging_punctuation_starts_at_none_and_keeps_every_edge_apart() {
        let initial = ComputedStyle::initial().hanging_punctuation;
        assert!(initial.is_none());
        assert_eq!(initial, HangingPunctuation::NONE);
        assert_eq!(initial, HangingPunctuation::default());

        let edges: [fn(&mut HangingPunctuation); 4] = [
            |hanging| hanging.first = true,
            |hanging| hanging.last = true,
            |hanging| hanging.force_end = true,
            |hanging| hanging.allow_end = true,
        ];
        let stored = |hanging: HangingPunctuation| {
            let hanging = styled(|style| style.hanging_punctuation = hanging).hanging_punctuation;
            [
                hanging.first,
                hanging.last,
                hanging.force_end,
                hanging.allow_end,
            ]
        };
        for (index, set) in edges.iter().enumerate() {
            let mut hanging = HangingPunctuation::NONE;
            set(&mut hanging);
            assert!(!hanging.is_none());
            assert_ne!(hanging, HangingPunctuation::NONE);
            let mut expected = [false; 4];
            expected[index] = true;
            assert_eq!(stored(hanging), expected);
        }

        let mut both = HangingPunctuation::NONE;
        edges[0](&mut both);
        edges[3](&mut both);
        assert_eq!(stored(both), [true, false, false, true]);
        let parent = styled(|style| style.hanging_punctuation = both);
        assert_eq!(ComputedStyle::for_pseudo(&parent).hanging_punctuation, both);
    }

    #[test]
    fn emphasis_marks_start_absent_and_are_inherited() {
        let initial = ComputedStyle::initial();
        assert_eq!(initial.text_emphasis_mark, TextEmphasisMark::None);
        assert_eq!(initial.text_emphasis_fill, TextEmphasisFill::Filled);
        assert!(initial.text_emphasis_position.over && initial.text_emphasis_position.right);
        assert_eq!(initial.text_emphasis_color, StyleColor::CurrentColor);
        let mark =
            |style: &ComputedStyle| style.text_emphasis_mark.character(style.text_emphasis_fill);
        assert_eq!(mark(&initial), None);

        let parent = styled(|style| {
            style.text_emphasis_mark = TextEmphasisMark::Dot;
            style.text_emphasis_position = TextEmphasisPosition {
                over: false,
                right: false,
            };
            style.text_emphasis_color = Color::BLUE.into();
        });
        assert_eq!(mark(&parent), Some('\u{2022}'));
        let open = parent.derive(|style| style.text_emphasis_fill = TextEmphasisFill::Open);
        assert_eq!(mark(&open), Some('\u{25e6}'));

        let child = ComputedStyle::for_pseudo(&open);
        assert_eq!(mark(&child), Some('\u{25e6}'));
        assert!(!child.text_emphasis_position.over && !child.text_emphasis_position.right);
        assert_eq!(child.text_emphasis_color.resolve(&child.color), Color::BLUE);
        let custom = child.derive(|style| style.text_emphasis_mark = TextEmphasisMark::Custom('x'));
        assert_eq!(mark(&custom), Some('x'));
    }

    #[test]
    fn upright_combination_starts_at_none_and_is_inherited() {
        let initial = ComputedStyle::initial();
        assert_eq!(initial.text_combine_upright, TextCombineUpright::None);
        assert_eq!(TextCombineUpright::default(), TextCombineUpright::INITIAL);
        let parent = initial.derive(|style| style.text_combine_upright = TextCombineUpright::All);
        assert_eq!(parent.text_combine_upright, TextCombineUpright::All);
        assert_eq!(
            ComputedStyle::for_anonymous_box(&parent).text_combine_upright,
            TextCombineUpright::All
        );
    }

    #[test]
    fn a_transform_list_applies_even_when_it_computes_to_the_identity() {
        let identity = TransformOperation::Matrix(Transform2D::IDENTITY);
        assert!(!ComputedStyle::initial().has_transform());
        assert!(
            !styled(|style| style.native_transform = Some(TransformList::default()))
                .has_transform()
        );
        let style = styled(|style| style.native_transform = Some(TransformList(vec![identity])));
        assert!(style.has_transform());
        assert!(style.has_transform_containing_block());

        let flagged = styled(|style| style.establishes_transform_containing_block = true);
        assert!(!flagged.has_transform());
        assert!(flagged.has_transform_containing_block());
    }

    #[test]
    fn a_matrix_given_alone_makes_a_containing_block_for_fixed_boxes() {
        let identity = crate::TransformMatrix::IDENTITY;
        // `translateZ(5px)`; the matrix is stored column by column.
        let mut raised = identity;
        raised.0[14] = 5.0;
        for matrix in [raised, identity] {
            let mut style = styled(|style| style.transform_matrix = Some(matrix));
            assert_eq!(style.transform, Transform2D::IDENTITY);
            assert_eq!(style.transform_for_reference_box(10.0, 10.0), matrix);
            assert!(style.has_transform());
            assert!(style.has_transform_containing_block());
            style.update_derived(|style| style.native_transform = Some(TransformList::default()));
            assert!(!style.has_transform());
            assert!(!style.has_transform_containing_block());
        }
    }

    #[test]
    fn the_authored_list_wins_over_the_matrix_and_the_affine_transform() {
        let shift = |e| Transform2D {
            e,
            ..Transform2D::IDENTITY
        };
        let matrix = |e| crate::TransformMatrix::from_affine(shift(e));
        let mut style = styled(|style| style.transform = shift(1.0));
        assert!(style.has_transform());
        assert_eq!(style.transform_for_reference_box(10.0, 10.0), matrix(1.0));
        style.update_derived(|style| style.transform_matrix = Some(matrix(2.0)));
        assert_eq!(style.transform_for_reference_box(10.0, 10.0), matrix(2.0));
        style.update_derived(|style| {
            style.native_transform =
                Some(TransformList(vec![TransformOperation::Matrix(shift(3.0))]));
        });
        assert_eq!(style.transform_for_reference_box(10.0, 10.0), matrix(3.0));
    }

    #[test]
    fn a_background_layer_starts_with_the_initial_background_values() {
        let layer = BackgroundLayer::new(CssImage::Raster(ImageResourceId::new(7)));
        assert_eq!(layer.image, CssImage::Raster(ImageResourceId(7)));
        assert_eq!(
            (layer.repeat_x, layer.repeat_y),
            (BackgroundRepeat::Repeat, BackgroundRepeat::Repeat)
        );
        assert_eq!(layer.position_x, BackgroundPosition::Percent(0.0));
        assert_eq!(layer.position_y, BackgroundPosition::Percent(0.0));
        assert_eq!(layer.size, BackgroundSize::Auto);
        assert_eq!(layer.origin, BackgroundClip::PaddingBox);
        assert_eq!(layer.clip, BackgroundClip::BorderBox);
        assert_eq!(layer.attachment, BackgroundAttachment::Scroll);
        assert_eq!(
            BackgroundPosition::center(),
            BackgroundPosition::Percent(50.0)
        );
        assert_eq!(ImageResourceId::new(7).index(), 7);
    }
}
