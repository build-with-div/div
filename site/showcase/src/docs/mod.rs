//! The docs examples. Each file `<name>.rs` here has `pub fn example()`,
//! and the site shows the whole file next to the image this renderer draws
//! from it (`docs-<name>-light.png`, see `site/src/components/Example.astro`).
//! So every example on the site compiles against the checked-out `divui` and
//! is drawn by it.
//!
//! An example is drawn at the width given here, in a white page with 20px of
//! padding and Geist as the font, and nothing else set; the image is cropped
//! to the example's height. One marked `browser` is drawn with
//! `StylePreset::BROWSER`, and its page says so with
//! `<Example name="…" browser …>`; the others start unstyled.
//! `crates/divui/tests/site_pages.rs` compiles, mounts and checks them all.
// Components are functions with capitalized names.
#![allow(non_snake_case)]

pub struct DocExample {
    pub name: &'static str,
    pub width: f64,
    pub preset: div::StylePreset,
    pub build: fn() -> div::prelude::ViewNode,
}

macro_rules! examples {
    ($($name:ident: $width:literal $($browser:ident)?),* $(,)?) => {
        $(pub mod $name;)*
        pub const EXAMPLES: &[DocExample] = &[
            $(DocExample {
                name: stringify!($name),
                width: $width as f64,
                preset: examples!(@preset $($browser)?),
                build: $name::example,
            },)*
        ];
    };
    (@preset browser) => { div::StylePreset::BROWSER };
    (@preset) => { div::StylePreset::NONE };
}

examples! {
    cc_views: 480,
    cc_styling: 480,
    cc_flex: 480,
    cc_grid: 480,
    cc_fonts: 480,
    cc_events: 480,
    el_no_defaults: 480,
    el_browser_defaults: 480 browser,
    el_div: 480,
    el_lists: 480 browser,
    el_span: 480 browser,
    el_br: 480,
    el_ruby: 480,
    el_table: 480,
    el_img: 480 browser,
    el_button: 480 browser,
    el_input_text: 480 browser,
    el_input_choice: 480 browser,
    el_input_other: 480 browser,
    el_textarea: 480 browser,
    el_select: 480 browser,
    el_meter_progress: 480 browser,
    el_details: 480 browser,
    el_fieldset: 480 browser,
    el_form: 480 browser,
    el_embedded: 480 browser,
}
