//! Typed CSS values, computed styles and property metadata for Div.
//!
//! The property tables are generated from `property-schema.csv` and its
//! companion files by `tools/style/generate_properties.py`.

pub mod advice;
mod anchor_functions;
mod anchor_positioning;
mod animation;
mod animation_value;
mod authored_boxes;
mod authored_style;
mod backface;
mod background_literal;
mod border_literal;
mod clip_path;
mod clip_rect;
mod color;
mod color_function;
mod color_spaces;
mod computed;
#[doc(hidden)]
#[cfg(feature = "constructor-tokens")]
pub mod constructor_tokens;
#[doc(hidden)]
pub mod container_query;
mod contextual;
pub mod counter_names;
mod css_animations;
mod css_math;
mod css_tokens;
mod custom_property;
#[doc(hidden)]
pub mod declaration_block;
pub mod decorations;
mod display;
mod enums;
mod filter;
pub mod font_face_rule;
mod font_keywords;
mod font_size_keywords;
mod font_types;
mod forced_colors;
mod gradient_literal;
mod grid_shorthands;
mod hsl_color;
mod hue_path;
mod image_url;
mod inline_style;
mod interpolate_css;
mod interpolate_effects;
mod layout_systems;
mod literals_box;
mod literals_components;
mod literals_misc;
mod logical;
mod mask_literal;
pub mod math;
#[doc(hidden)]
pub mod media_query;
mod platform_colors;
mod property;
mod radius_axes;
#[doc(hidden)]
pub mod registered_property;
mod scroll_timelines;
pub mod selector;
#[doc(hidden)]
#[cfg(feature = "constructor-tokens")]
pub mod selector_parser;
// The same module without the feature: the engine always needs the parser.
#[doc(hidden)]
#[cfg(not(feature = "constructor-tokens"))]
pub mod selector_parser;
mod shadow_literal;
mod shorthand;
pub mod stylesheet;
mod stylesheet_ingest;
#[doc(hidden)]
#[cfg(feature = "constructor-tokens")]
pub mod stylesheet_parser;
// The same module without the feature: the engine always needs the parser.
#[doc(hidden)]
#[cfg(not(feature = "constructor-tokens"))]
pub mod stylesheet_parser;
mod supports;
mod svg_style;
mod system_colors;
mod text_limits_literal;
mod transform_composition;
mod transform_literal;
mod typography;
mod ui_properties;
mod value_parts;
mod zoom;

pub use anchor_functions::{
    flip_anchor_functions, names_in_functions, AnchorDimension, AnchorQuery, AnchorSide,
};
pub use anchor_positioning::{
    anchor_names, position_try_rule_name, starts_low, AnchorScope, AnchoredBox, AreaAxis,
    AreaKeyword, AreaSpan, PositionArea, PositionTry, PositionTryOrder, PositionVisibility,
    TryTactic,
};
pub use animation::*;
pub use animation_value::*;
pub use authored_boxes::any_style_blends;
pub use authored_style::*;
pub use clip_path::ClipShape;
pub use clip_rect::ClipRect;
pub use color::{Color, StyleColor};
pub use color_spaces::{parse_css_color_in_space, SpacedColor};
pub use computed::{
    AspectRatio, BackgroundLayer, BackgroundPosition, BackgroundRepeat, BackgroundSize,
    BlockEllipsis, BorderImage, BorderImageLength, BorderImageRepeat, BoxShadow, ComputedStyle,
    ComputedStyleBuilder, ComputedStyleFields, ConicGradient, CounterOperation, CounterStyle,
    CssImage, CssLinearGradient, GeneratedContentItem, GradientColorSpace, GradientStop,
    GradientStopPosition, ImageResourceId, LineClamp, LinearGradient, LinearGradientStop,
    QuotePair, RadialGradient, RadialGradientShape, RadialGradientSize, WebkitBoxOrient,
};
pub use contextual::{ContextualValue, LengthContext};
pub use css_animations::*;
pub use custom_property::*;
pub use decorations::{TextDecoration, TextDecorations};
pub use div_geometry::Length;
pub use enums::*;
pub use filter::FilterOperation;
pub use font_size_keywords::*;
pub use font_types::*;
pub use forced_colors::{force_colors, force_effect, forced_color_adjust, ForcedColors};
pub use hue_path::{HueDirection, PolarColorSpace};
pub use image_url::{image_for_url, url_of_image};
pub use inline_style::*;
pub use interpolate_css::*;
pub use layout_systems::*;
pub use logical::settle as settle_virtual_properties;
pub use platform_colors::{ColorPair, PlatformColors, UsedColors};
pub use property::*;
pub use radius_axes::*;
pub use scroll_timelines::{
    AnimationRangeEdge, AnimationTimelineValue, TimelineScope, TimelineScroller,
};
#[doc(hidden)]
pub use shorthand::{expand as expand_declaration, longhand as longhand_named};
pub use shorthand::{Longhands, Shorthand};
#[doc(hidden)]
pub use stylesheet_ingest::report as sheet_report;
pub use stylesheet_ingest::{DropReport, SheetProblem};
pub use svg_style::*;
pub use transform_composition::*;
pub use typography::*;
pub use ui_properties::*;
pub use zoom::zoomed_length;
