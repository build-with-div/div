//! What a built app needs from the PC it is copied to and may not find there.

use std::path::Path;

use crate::Result;

/// The library of Visual C++'s runtime that every program linked with it
/// loads. Windows does not come with it.
const VISUAL_CPP: &[u8] = b"vcruntime140.dll";

const VISUAL_CPP_NOTE: &str = "\
on a PC without the Microsoft Visual C++ Redistributable (x64) this app does not start. Windows does \
not come with it; many PCs have it from another program. Let your installer install it, or tell your \
users where it is: https://aka.ms/vs/17/release/vc_redist.x64.exe";

/// What to say to the author of the app in `program`, if anything.
pub fn note(program: &Path) -> Result<Option<&'static str>> {
    let bytes = std::fs::read(program)
        .map_err(|error| format!("cannot read {}: {error}", program.display()))?;
    Ok(needs_visual_cpp(&bytes).then_some(VISUAL_CPP_NOTE))
}

/// Whether a Windows program names the runtime among the libraries it loads.
/// A program with the runtime inside it (`+crt-static`) does not. Programs of
/// other systems do not start with `MZ`.
fn needs_visual_cpp(program: &[u8]) -> bool {
    program.starts_with(b"MZ")
        && program
            .windows(VISUAL_CPP.len())
            .any(|name| name.eq_ignore_ascii_case(VISUAL_CPP))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_windows_program_that_loads_the_runtime_gets_the_note() {
        assert!(needs_visual_cpp(b"MZ..KERNEL32.dll\0VCRUNTIME140.dll\0"));
        assert!(!needs_visual_cpp(b"MZ..KERNEL32.dll\0"));
        assert!(!needs_visual_cpp(b"\x7fELF..VCRUNTIME140.dll\0"));
        assert!(!needs_visual_cpp(b""));
    }

    /// This test program is linked the way an app is.
    #[test]
    fn the_note_fits_how_rust_links_on_this_system() {
        let note = note(&std::env::current_exe().unwrap()).unwrap();
        let expected = cfg!(all(target_env = "msvc", not(target_feature = "crt-static")));
        assert_eq!(note.is_some(), expected);
    }
}
