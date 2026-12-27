//! What a first build needs from Apple's tools, for `div doctor` on macOS.
//!
//! Skia's build and its Rust bindings use the clang and the libclang of Xcode
//! or of Xcode's command line tools, whichever `xcode-select` has chosen.

use std::path::{Path, PathBuf};

use crate::host::CheckResult;

/// The library bindgen loads. It has no version in its name on macOS.
pub const LIBCLANG: &str = "libclang.dylib";

const COMMAND_LINE_TOOLS: &str = "/Library/Developer/CommandLineTools";
const XCODE: &str = "/Applications/Xcode.app/Contents/Developer";
pub const FIX: &str =
    "run `xcode-select --install` for Xcode's command line tools; Skia builds with \
                   their compiler and headers";

/// The developer folder in use, as `xcode-select -p` prints it.
pub fn developer_folder() -> CheckResult {
    let printed = crate::host::output("xcode-select", &["-p"]);
    printed_folder(printed.as_deref()).ok_or_else(|| FIX.to_owned())
}

fn printed_folder(printed: Option<&str>) -> Option<String> {
    let folder = printed?.lines().next()?.trim();
    folder.starts_with('/').then(|| folder.to_owned())
}

/// The folders bindgen's libclang loader searches by itself: the toolchain of
/// the developer folder in use, then the usual places of the command line
/// tools and of Xcode.
pub fn libclang_folders(developer: Option<&str>) -> Vec<PathBuf> {
    let toolchain = |folder: &str| Path::new(folder).join("Toolchains/XcodeDefault.xctoolchain");
    developer
        .map(toolchain)
        .into_iter()
        .chain([COMMAND_LINE_TOOLS.into(), toolchain(XCODE)])
        .map(|root| root.join("usr/lib"))
        .collect()
}

/// What no installed tool changes. Said before an app is written, not
/// when it is first started.
pub fn windows() -> CheckResult {
    Err(
        "Div opens no windows on macOS yet, and nobody has run it on a Mac: the code is written \
         for an app that builds, runs its tests, and draws its first frame into the file that \
         DIV_RENDER_PNG names"
            .to_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_developer_folder_is_the_first_line_of_xcode_select() {
        let folder = |printed: &str| printed_folder(Some(printed));
        assert_eq!(
            folder("/Library/Developer/CommandLineTools").as_deref(),
            Some(COMMAND_LINE_TOOLS)
        );
        assert_eq!(folder(&format!("{XCODE}\n")).as_deref(), Some(XCODE));
        // Without tools `xcode-select` explains itself, and may still succeed.
        assert_eq!(folder("xcode-select: error: no tools"), None);
        assert_eq!(folder(""), None);
        assert_eq!(printed_folder(None), None);
    }

    #[test]
    fn libclang_is_searched_in_the_chosen_tools_first() {
        let beta = "/Applications/Xcode-beta.app/Contents/Developer";
        let usual = [
            PathBuf::from("/Library/Developer/CommandLineTools/usr/lib"),
            PathBuf::from(
                "/Applications/Xcode.app/Contents/Developer/Toolchains/XcodeDefault.xctoolchain/usr/lib",
            ),
        ];
        assert_eq!(libclang_folders(None), usual);
        let folders = libclang_folders(Some(beta));
        assert!(folders[0].starts_with(beta));
        assert!(folders[0].ends_with("XcodeDefault.xctoolchain/usr/lib"));
        assert_eq!(folders[1..], usual);
    }
}
