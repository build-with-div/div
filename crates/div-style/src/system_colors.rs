//! CSS system colours (CSS Color 4, sections 6.2 and Appendix A).
//!
//! The values are what Chromium 147 computes on Linux with the default theme,
//! in a light and a dark `color-scheme` (`everyday-css-v1`), and on macOS with
//! the blue accent colour ([`ON_A_MAC`]). Each deprecated name is the system
//! colour the specification maps it to.

use crate::{Color, UsedColors};

/// Name, light, dark; channels with alpha in 1/255.
const COLORS: [(&str, u32, u32); 17] = [
    ("activetext", 0xff00_00ff, 0xff00_00ff),
    ("buttonborder", 0x0000_00ff, 0xffff_ffff),
    ("buttonface", 0xefef_efff, 0x6b6b_6bff),
    ("buttontext", 0x0000_00ff, 0xffff_ffff),
    ("canvas", 0xffff_ffff, 0x1212_12ff),
    ("canvastext", 0x0000_00ff, 0xffff_ffff),
    ("field", 0xffff_ffff, 0x3b3b_3bff),
    ("fieldtext", 0x0000_00ff, 0xffff_ffff),
    ("graytext", 0x8080_80ff, 0x8080_80ff),
    ("highlight", 0x0041_c6cc, 0x0041_c6cc),
    ("highlighttext", 0xffff_ffff, 0xffff_ffff),
    ("linktext", 0x0000_eeff, 0x9e9e_ffff),
    ("mark", 0xffff_00ff, 0xffff_00ff),
    ("marktext", 0x0000_00ff, 0x0000_00ff),
    ("selecteditem", 0x1967_d2ff, 0x99c8_ffff),
    ("selecteditemtext", 0xffff_ffff, 0x3b3b_3bff),
    ("visitedtext", 0x551a_8bff, 0xd0ad_f0ff),
];

/// Those that Chromium computes otherwise on macOS 26.
const ON_A_MAC: [(&str, u32, u32); 4] = [
    ("highlight", 0x80bc_fe99, 0xb3d7_ffcc),
    ("highlighttext", 0x0000_00ff, 0x0000_00ff),
    ("selecteditem", 0xb3d7_ffff, 0x99c8_ffff),
    ("selecteditemtext", 0x0000_00ff, 0x3b3b_3bff),
];

const DEPRECATED: [(&str, &str); 25] = [
    ("activeborder", "buttonborder"),
    ("activecaption", "canvas"),
    ("appworkspace", "canvas"),
    ("background", "canvas"),
    ("buttonhighlight", "buttonface"),
    ("buttonshadow", "buttonface"),
    ("captiontext", "canvastext"),
    ("inactiveborder", "buttonborder"),
    ("inactivecaption", "canvas"),
    ("inactivecaptiontext", "graytext"),
    ("infobackground", "canvas"),
    ("infotext", "canvastext"),
    ("menu", "canvas"),
    ("menutext", "canvastext"),
    ("scrollbar", "canvas"),
    ("threeddarkshadow", "buttonborder"),
    ("threedface", "buttonface"),
    ("threedhighlight", "buttonborder"),
    ("threedlightshadow", "buttonborder"),
    ("threedshadow", "buttonborder"),
    ("window", "canvas"),
    ("windowframe", "buttonborder"),
    ("windowtext", "canvastext"),
    ("-webkit-link", "linktext"),
    ("-webkit-activelink", "activetext"),
];

/// The system colour of this name in a light or a dark colour scheme.
pub(crate) fn system_color(name: &str, dark: bool) -> Option<Color> {
    used_system_color(name, dark, UsedColors::default())
}

/// The system colour of this name, which is one of the user's own while they
/// are in use.
pub(crate) fn used_system_color(name: &str, dark: bool, used: UsedColors<'_>) -> Option<Color> {
    let name = name.to_ascii_lowercase();
    let name = DEPRECATED
        .iter()
        .find(|(old, _)| *old == name)
        .map_or(name.as_str(), |(_, current)| current);
    if let Some(color) = used.system_color(name, dark) {
        return Some(color);
    }
    let own: &[_] = if cfg!(target_os = "macos") {
        &ON_A_MAC
    } else {
        &[]
    };
    let mut colors = own.iter().chain(&COLORS);
    let (_, light_value, dark_value) = colors.find(|(known, ..)| *known == name)?;
    let [r, g, b, a] = if dark { dark_value } else { light_value }.to_be_bytes();
    Some(Color::from_rgba8(r, g, b, a))
}
