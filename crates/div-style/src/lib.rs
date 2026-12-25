//! Typed CSS style properties — extracted from Blink's `ComputedStyle`.
//!
//! Properties are set programmatically through typed Rust APIs. Native literal
//! helpers admit documented value subsets; they do not parse stylesheets.
//! Every enum, every initial value, every type is extracted character-by-character
//! from Blink's generated `computed_style_base.h` and `computed_style_constants.h`.

pub mod decorations;
mod animation;
mod animation_value;
mod authored_style;
mod background_literal;
mod border_literal;
mod color;
mod color_function;
mod css_animations;
mod computed;
#[cfg(feature = "constructor-tokens")]
#[doc(hidden)]
pub mod constructor_tokens;
mod css_tokens;
mod custom_property;
#[doc(hidden)]
pub mod declaration_block;
mod enums;
mod font_keywords;
mod font_size_keywords;
mod font_types;
mod hsl_color;
mod inline_style;
mod interpolate_css;
mod layout_systems;
mod literals_box;
mod literals_misc;
pub mod math;
#[doc(hidden)]
pub mod media_query;
mod property;
mod radius_axes;
pub mod selector;
#[cfg(feature = "constructor-tokens")]
#[doc(hidden)]
pub mod selector_parser;
mod shorthand;
pub mod stylesheet;
#[cfg(feature = "constructor-tokens")]
#[doc(hidden)]
pub mod stylesheet_parser;
mod svg_style;
mod transform_composition;
mod transform_literal;
mod typography;
mod zoom;
pub use zoom::zoomed_length;

pub use animation::*;
pub use animation_value::*;
pub use authored_style::*;
pub use css_animations::*;
pub use interpolate_css::*;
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
pub use custom_property::*;
pub use div_geometry::Length;
pub use enums::*;
pub use decorations::{TextDecoration, TextDecorations};
pub use font_size_keywords::*;
pub use font_types::*;
pub use inline_style::*;
pub use layout_systems::*;
pub use property::*;
pub use radius_axes::*;
#[doc(hidden)]
pub use shorthand::{expand as expand_declaration, longhand as longhand_named};
pub use shorthand::{Longhands, Shorthand};
pub use svg_style::*;
pub use transform_composition::*;
pub use typography::*;
