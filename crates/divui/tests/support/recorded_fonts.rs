//! The system fonts the recordings of Chromium were made with, for a test
//! that compares with one: whatever other fonts a machine has, text without a
//! web font looks the same.
//!
//! `mod recorded_fonts;` is all a test file needs:
//!
//! ```ignore
//! #[path = "support/recorded_fonts.rs"]
//! mod recorded_fonts;
//! ```
//!
//! It points Fontconfig at `recorded_fonts.conf` when the test binary loads:
//! before `main`, so before a test asks for a font and while there is one
//! thread. A binary without the fonts ends there, with the packages to
//! install. Only on Linux: elsewhere Div does not ask Fontconfig, and the
//! tests name what differs there.
//!
//! Only for tests. A program uses the fonts of its user.
#![cfg(target_os = "linux")]

use std::path::Path;

const FILE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../divui/tests/support/recorded_fonts.conf"
);
pub const RULES: &str = include_str!("recorded_fonts.conf");

#[used]
#[link_section = ".init_array"]
static USE_THE_RECORDED_FONTS: extern "C" fn() = {
    extern "C" fn use_the_recorded_fonts() {
        if let Err(message) = check(RULES) {
            eprintln!("{message}");
            std::process::exit(1);
        }
        std::env::set_var("FONTCONFIG_FILE", FILE);
        // The others that change what Fontconfig finds.
        std::env::remove_var("FONTCONFIG_SYSROOT");
        std::env::set_var("FC_LANG", "en");
    }
    use_the_recorded_fonts
};

/// The text of each `<name>` element of `rules` that has its line to itself.
fn elements<'a>(rules: &'a str, name: &str) -> Vec<&'a str> {
    let (start, end) = (format!("<{name}>"), format!("</{name}>"));
    rules
        .lines()
        .filter_map(|line| line.trim().strip_prefix(&start)?.strip_suffix(&end))
        .collect()
}

/// What to do when a face that `rules` accept is in none of their folders.
pub fn check(rules: &str) -> Result<(), String> {
    let folders = elements(rules, "dir");
    let missing: Vec<&str> = elements(rules, "glob")
        .iter()
        .filter_map(|glob| glob.strip_prefix("*/"))
        .filter(|name| {
            !folders
                .iter()
                .any(|dir| Path::new(dir).join(name).is_file())
        })
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    Err(format!(
        "This test compares with recordings of Chromium that were made with the DejaVu fonts, \
         and this machine has no {}. Install DejaVu 2.37: on Debian and Ubuntu the packages \
         fonts-dejavu-core and fonts-dejavu-mono. (Looked in {}.)",
        missing.join(", "),
        folders.join(", ")
    ))
}
