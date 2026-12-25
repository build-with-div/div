//! Typed CSS style properties — extracted from Blink's `ComputedStyle`.
//!
//! Properties are set programmatically through typed Rust APIs. Native literal
//! helpers admit documented value subsets; they do not parse stylesheets.
//! Every enum, every initial value, every type is extracted character-by-character
//! from Blink's generated `computed_style_base.h` and `computed_style_constants.h`.

pub mod decorations;
mod display;
mod animation;
mod animation_value;
mod authored_boxes;
mod backface;
mod authored_style;
mod background_literal;
mod border_literal;
mod clip_path;
mod color;
mod color_function;
mod color_spaces;
mod computed;
pub mod counter_names;
#[cfg(feature = "constructor-tokens")]
#[doc(hidden)]
pub mod constructor_tokens;
#[doc(hidden)]
pub mod container_query;
mod contextual;
mod css_animations;
mod css_math;
mod css_tokens;
mod custom_property;
#[doc(hidden)]
pub mod declaration_block;
mod enums;
mod filter;
pub mod font_face_rule;
mod font_keywords;
mod font_size_keywords;
mod font_types;
mod gradient_literal;
mod grid_shorthands;
mod hsl_color;
mod hue_path;
mod image_url;
mod inline_style;
mod interpolate_css;
mod layout_systems;
mod literals_box;
mod literals_components;
mod literals_misc;
mod mask_literal;
mod logical;
pub mod math;
#[doc(hidden)]
pub mod media_query;
mod property;
#[doc(hidden)]
pub mod registered_property;
mod radius_axes;
pub mod selector;
#[doc(hidden)]
pub mod selector_parser;
mod shadow_literal;
mod shorthand;
mod text_limits_literal;
pub mod stylesheet;
mod stylesheet_ingest;
#[doc(hidden)]
pub mod stylesheet_parser;
mod supports;
mod svg_style;
mod system_colors;
mod transform_composition;
mod transform_literal;
mod typography;
mod ui_properties;
mod value_parts;
mod zoom;
#[doc(hidden)]
pub use stylesheet_ingest::report as sheet_report;
pub use stylesheet_ingest::{DropReport, SheetProblem};
pub use hue_path::{HueDirection, PolarColorSpace};
pub use image_url::{image_for_url, url_of_image};
pub use authored_boxes::any_style_blends;
pub use clip_path::ClipShape;
pub use color_spaces::{parse_css_color_in_space, SpacedColor};
pub use contextual::{ContextualValue, LengthContext};
pub use filter::FilterOperation;
pub use logical::settle as settle_virtual_properties;
pub use ui_properties::*;
pub use zoom::zoomed_length;

pub use animation::*;
pub use animation_value::*;
pub use authored_style::*;
pub use color::{Color, StyleColor};
pub use computed::{
    AspectRatio, BackgroundLayer, BackgroundPosition, BackgroundRepeat, BackgroundSize,
    BlockEllipsis, BorderImage, BorderImageLength, BorderImageRepeat, BoxShadow, ComputedStyle,
    ComputedStyleBuilder, ComputedStyleFields, ConicGradient, CounterOperation, CounterStyle,
    CssImage, CssLinearGradient, GeneratedContentItem, GradientColorSpace, GradientStop,
    GradientStopPosition, ImageResourceId, LineClamp, LinearGradient, LinearGradientStop,
    PositionArea, QuotePair, RadialGradient, RadialGradientShape, RadialGradientSize,
    WebkitBoxOrient,
};
pub use css_animations::*;
pub use custom_property::*;
pub use div_geometry::Length;
pub use enums::*;
pub use decorations::{TextDecoration, TextDecorations};
pub use font_size_keywords::*;
pub use font_types::*;
pub use inline_style::*;
pub use interpolate_css::*;
pub use layout_systems::*;
pub use property::*;
pub use radius_axes::*;
#[doc(hidden)]
pub use shorthand::{expand as expand_declaration, longhand as longhand_named};
pub use shorthand::{Longhands, Shorthand};
pub use svg_style::*;
pub use transform_composition::*;
pub use typography::*;
