//! The message for a system without a usable font, where text would
//! otherwise be blank without a word.

use std::io::Write;
use std::sync::Once;

const MESSAGE: &str = if cfg!(target_os = "linux") {
    "no font was found, so text is not drawn. Install one, for example the package \
     `fonts-dejavu-core` on Debian and Ubuntu or `dejavu-sans-fonts` on Fedora (`fc-list` \
     shows the installed ones), or register a font file with `Document::register_font_face` and \
     name its family in `font-family`"
} else {
    "no font was found, so text is not drawn. Install a font, or register a font file with \
     `Document::register_font_face` and name its family in `font-family`"
};

/// Write the message to standard error, once in a program.
pub(super) fn report() {
    static ONCE: Once = Once::new();
    // A closed standard error, as in a Windows app, is not an error.
    ONCE.call_once(|| {
        let _ = writeln!(std::io::stderr(), "div: {MESSAGE}");
    });
}
