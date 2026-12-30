//! Flexbox layout algorithm — extracted from Blink's `flex_layout_algorithm.cc`.
//!
//! This module implements the complete CSS Flexbox Level 1 specification,
//! faithfully reimplemented from Blink's source character by character.
//!
//! Source files studied:
//! - `core/layout/flex/flex_layout_algorithm.cc` (3,221 lines)
//! - `core/layout/flex/flex_item.h` (142 lines)
//! - `core/layout/flex/flex_line.h` (119 lines)
//! - `core/layout/flex/line_flexer.cc` (182 lines)
//! - `core/layout/flex/flex_line_breaker.cc` (417 lines)
//! - `core/layout/flex/flex_child_iterator.cc` (36 lines)

mod algorithm;
mod alignment;
pub(crate) mod contribution;
mod inline_axis;
#[allow(dead_code)]
mod intrinsic;
mod item;
mod item_fragments;
mod line;
mod line_breaker;
mod line_flexer;
pub(crate) mod text_run;

pub use algorithm::flex_layout;
pub(crate) use algorithm::{flex_layout_contents, is_blank_text_run};
pub(crate) use inline_axis::InlineAxis;
pub use item::{FlexItem, FlexerState};
pub use line::FlexLine;
