//! How long the path of a folder may be on Windows when Skia is compiled in it.
//!
//! Ninja asks Windows for the whole name of every header that the compiler
//! reports, and stops with "The filename or extension is too long" when its
//! build folder and the header's path from there have more than
//! [`LIMIT`] characters together, also where long paths are switched on.
//! The header's path goes up to the drive's root and down to Cargo's folder,
//! so the depth of the project counts as well as the length of its name.
//!
//! `tools/framework/test_path_limit.py` measures the limit with Ninja and
//! holds the numbers here to it.

use std::path::{Component, Path, PathBuf};

/// The longest name Ninja 1.13 takes.
pub const LIMIT: usize = 259;

/// The length of the longest path below Skia's folder, of all the headers that
/// a build with Div's settings reads. `tools/release/skia_archives.py` compares
/// it with each build that it packs.
const HEADER: usize = 83;

/// Where Cargo keeps Skia below its home folder.
const SKIA: &str = "git/checkouts/rust-skia-b4d79b6a888cdb4c/a31b86b/skia-bindings/skia";

/// Where Skia is compiled below `<target>/<profile>`.
const BUILD: &str = "build/skia-bindings-0123456789abcdef/out/skia";

/// The length of the longest name in a build of Skia, with Cargo's target
/// folder `target`, for `profile` (`debug` or `release`).
fn longest(target: &Path, profile: &str, cargo_home: &Path) -> usize {
    let build: Vec<String> = parts(&target.join(profile).join(BUILD));
    let skia: Vec<String> = parts(&cargo_home.join(SKIA));
    let length = |parts: &[String]| parts.iter().map(|part| part.len() + 1).sum::<usize>();
    if build.first() != skia.first() {
        // On another drive the compiler gets, and reports, whole names.
        return length(&skia) + HEADER;
    }
    let shared = build.iter().zip(&skia).take_while(|(a, b)| a == b).count();
    length(&build) + "../".len() * (build.len() - shared) + length(&skia[shared..]) + HEADER
}

/// The drive and the folders of a path.
fn parts(path: &Path) -> Vec<String> {
    path.components()
        .filter_map(|part| match part {
            Component::Prefix(drive) => {
                Some(drive.as_os_str().to_string_lossy().to_ascii_uppercase())
            }
            Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect()
}

/// Whether Skia can be compiled with this target folder; if not, what to do.
pub fn check(target: &Path, profile: &str, cargo_home: &Path) -> Result<String, String> {
    let length = longest(target, profile, cargo_home);
    if length <= LIMIT {
        return Ok(format!(
            "Skia's longest path has {length} of {LIMIT} characters in {}",
            target.display()
        ));
    }
    let root: PathBuf = target.components().take(2).collect();
    let near_root = root.join("t");
    let mut advice = format!(
        "use a folder whose path is {} characters shorter",
        length - LIMIT
    );
    if longest(&near_root, "release", cargo_home) <= LIMIT {
        advice += &format!(
            ", or set the environment variable CARGO_TARGET_DIR to a folder near the drive's root, such as {}",
            near_root.display()
        );
    } else {
        advice += ", or a folder on another drive";
    }
    Err(format!(
        "Skia cannot be compiled in {}: its longest path would have {length} characters, and Ninja takes {LIMIT}; {advice}",
        target.display()
    ))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    const HOME: &str = r"C:\Users\Alice\.cargo";

    fn length(target: &str, profile: &str) -> usize {
        longest(Path::new(target), profile, Path::new(HOME))
    }

    /// The names are written out as Ninja joins them.
    #[test]
    fn the_name_is_the_build_folder_and_the_way_to_the_header() {
        let build =
            r"C:\Users\Alice\my-app\target\debug\build\skia-bindings-0123456789abcdef\out\skia";
        let header = "h".repeat(HEADER);
        let way = format!("../../../../../../../.cargo/{SKIA}/{header}");
        assert_eq!(
            length(r"C:\Users\Alice\my-app\target", "debug"),
            format!(r"{build}\{way}").len()
        );
        assert_eq!(
            length(r"D:\my-app\target", "release"),
            format!(r"{HOME}\{SKIA}\{header}").len()
        );
        assert_eq!(length(r"c:\t", "debug"), length(r"C:\t", "debug"));
    }

    #[test]
    fn a_long_folder_is_refused_with_what_to_do() {
        let home = Path::new(HOME);
        let check = |target: &str| check(Path::new(target), "release", home);
        assert!(check(r"C:\t").is_ok());
        assert!(check(r"D:\projects\a-long-name\another-one\my-app\target").is_ok());
        let error = check(r"C:\Users\Alice\my-app\target").unwrap_err();
        assert!(error.contains("would have 262 characters"), "{error}");
        assert!(error.contains("3 characters shorter"), "{error}");
        assert!(
            error.contains(r"CARGO_TARGET_DIR to a folder near the drive's root, such as C:\t"),
            "{error}"
        );
        // Exactly at the limit, and one more.
        let fits =
            |name: usize| check(&format!(r"C:\Users\Alice\{}\target", "a".repeat(name))).is_ok();
        assert!(fits(3) && !fits(4));
        // With a long user name nothing on this drive is short enough.
        let long = Path::new(r"C:\Users\Alice.Longname-Example\.cargo");
        let error = super::check(Path::new(r"C:\my-app\target"), "release", long).unwrap_err();
        assert!(error.ends_with("or a folder on another drive"), "{error}");
    }
}
