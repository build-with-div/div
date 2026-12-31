//! The style a shadcn/ui page starts with: the browser's, the theme's
//! variables and Tailwind's reset.

use std::sync::LazyLock;

use div::{stylesheet, StylePreset, StyleSheet};

stylesheet!(theme_sheet, "src/theme.css");
stylesheet!(base_sheet, "src/base.css");

static BASE: [&LazyLock<StyleSheet>; 2] = [&theme_sheet::SHEET, &base_sheet::SHEET];

/// The browser's style with the shadcn/ui theme and Tailwind's reset on top.
///
/// Every token of [`Theme`](crate::Theme) is a custom property
/// (`var(--primary)`), `.dark` on an element switches all of them inside it,
/// and an app's own sheets win over the reset, which is in `@layer base`.
///
/// ```no_run
/// use div::prelude::*;
///
/// App::new("dev.example.hello")
///     .style_preset(div_components::PRESET)
///     .window(WindowSpec::new("main"), || view! { <p class="dark">"Hello"</p> });
/// ```
#[cfg(div_const_preset)]
pub const PRESET: StylePreset = StylePreset::BROWSER.with_base(&BASE);

/// The same browser style, theme and reset on compilers that reject
/// references to lazy sheets in constants. StylePreset is Copy.
#[cfg(not(div_const_preset))]
pub static PRESET: StylePreset = StylePreset::BROWSER.with_base(&BASE);

#[test]
fn preset_keeps_the_theme_and_reset_in_order() {
    let preset = PRESET;
    assert_eq!(preset.user_agent, StylePreset::BROWSER.user_agent);
    assert_eq!(preset.base.len(), 2);
    assert!(std::ptr::eq(preset.base[0], &theme_sheet::SHEET));
    assert!(std::ptr::eq(preset.base[1], &base_sheet::SHEET));
}
