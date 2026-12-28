//! The bodies of the fuzz targets that read text, files or a sequence of
//! operations. `fuzz_targets/` hands each one libFuzzer's bytes, and
//! `seeds.rs` replays the seeds without libFuzzer.
//!
//! A body may only panic for a defect: a refused input is an ordinary
//! outcome. Every body bounds its own work, so that a slow input is a defect
//! too.

mod css;
mod dom;
mod ffi;
mod files;
mod html;
mod input;
#[cfg(test)]
mod random;
#[cfg(test)]
mod seeds;
mod svg;
mod svg_tree;
mod text;

pub use css::{colors_and_gradients, css_values, selectors, stylesheets};
pub use dom::dom_layout;
pub use ffi::ffi_calls;
pub use files::{font_files, image_files, svg_files};
pub use html::html_elements;
pub use svg::svg_path_data;
pub use svg_tree::svg_tree;
pub use text::text_editing;

/// The targets of `targets.txt`, by name.
pub fn target(name: &str) -> Option<fn(&[u8])> {
    Some(match name {
        "colors_and_gradients" => colors_and_gradients,
        "css_values" => css_values,
        "dom_layout" => dom_layout,
        "ffi_calls" => ffi_calls,
        "font_files" => font_files,
        "html_elements" => html_elements,
        "image_files" => image_files,
        "selectors" => selectors,
        "stylesheets" => stylesheets,
        "svg_files" => svg_files,
        "svg_path_data" => svg_path_data,
        "svg_tree" => svg_tree,
        "text_editing" => text_editing,
        _ => return None,
    })
}
