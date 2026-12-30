//! The font files an `@font-face` rule names with `url()`: which file it is,
//! and its bytes for a sheet that is read while the program runs.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use super::StyleSheet;
use crate::font_face_rule::FontFaceSource;

impl StyleSheet {
    /// Read the font files that the sheet's `@font-face` rules name, and say
    /// which cannot be read. `folder` is the one the sheet's file is in.
    /// `stylesheet!` puts the files into the program instead.
    pub fn read_font_files(&mut self, folder: &Path) -> Vec<String> {
        let mut problems = Vec::new();
        let sources = self.font_faces.iter_mut();
        for source in sources.flat_map(|face| &mut face.rule.sources) {
            let FontFaceSource::Url(url) = source else {
                continue;
            };
            let bytes = font_file(url, folder).and_then(|file| {
                std::fs::read(&file).map_err(|error| {
                    format!(
                        "`url({url})` in `@font-face`: cannot read `{}`: {error}",
                        file.display()
                    )
                })
            });
            match bytes {
                Ok(bytes) => *source = FontFaceSource::Data(Cow::Owned(bytes)),
                Err(problem) => problems.push(problem),
            }
        }
        problems
    }
}

/// The file a `url()` in a sheet in `folder` names.
pub fn font_file(url: &str, folder: &Path) -> Result<PathBuf, String> {
    let file = folder.join(file_path(url)?);
    if !file.is_file() {
        return Err(format!(
            "`url({url})` in `@font-face`: there is no file `{}`",
            file.display()
        ));
    }
    Ok(file)
}

/// The relative path a `url()` names, without its query and fragment.
fn file_path(url: &str) -> Result<String, String> {
    let path = url.split(['?', '#']).next().unwrap_or_default();
    if path.starts_with('/') {
        return Err(format!(
            "`url({url})` in `@font-face` starts at a server's root; write the path from the \
             sheet's folder"
        ));
    }
    // A scheme is letters before the first colon, and a drive has only one.
    if let Some((scheme, _)) = path.split_once(':') {
        if !scheme.contains(['/', '.']) {
            return Err(format!(
                "`url({url})` in `@font-face`: Div puts fonts into the program and does not \
                 fetch `{scheme}:` addresses; add the font file to the app and name its path"
            ));
        }
    }
    percent_decoded(path).ok_or_else(|| format!("`url({url})` in `@font-face` is not a path"))
}

fn percent_decoded(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let [first, tail @ ..] = rest {
        rest = tail;
        if *first == b'%' {
            let digits = tail
                .get(..2)
                .and_then(|hex| std::str::from_utf8(hex).ok())?;
            bytes.push(u8::from_str_radix(digits, 16).ok()?);
            rest = &tail[2..];
        } else {
            bytes.push(*first);
        }
    }
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_name_files_beside_the_sheet() {
        assert_eq!(
            file_path("fonts/A%20B.woff2?v=1#iefix").unwrap(),
            "fonts/A B.woff2"
        );
        assert_eq!(file_path("../a.ttf").unwrap(), "../a.ttf");
        assert!(file_path("https://a.test/b.woff2")
            .unwrap_err()
            .contains("`https:`"));
        assert!(file_path("data:font/woff2;base64,AA")
            .unwrap_err()
            .contains("`data:`"));
        assert!(file_path("/a.woff2").unwrap_err().contains("server's root"));
        assert!(file_path("%zz").is_err());
    }
}
