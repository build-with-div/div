//! Finds the Rust samples of the website's pages, and looks for each in the
//! sources a test compiles. White space and a trailing comma before a closing
//! bracket don't count, so rustfmt may break a line that the page doesn't.

use std::path::{Path, PathBuf};

/// The repository's root, from the folder of the crate under test.
pub fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every page of the website, by its path below `site/src/content/docs`.
pub fn pages() -> Vec<(String, String)> {
    fn visit(folder: &Path, root: &Path, pages: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                visit(&path, root, pages);
            } else if path
                .extension()
                .is_some_and(|kind| kind == "mdx" || kind == "md")
            {
                let name = path.strip_prefix(root).unwrap().to_str().unwrap();
                let text = std::fs::read_to_string(&path).unwrap();
                pages.push((name.replace('\\', "/"), text.replace("\r\n", "\n")));
            }
        }
    }
    let root = repository().join("site/src/content/docs");
    let mut pages = Vec::new();
    visit(&root, &root, &mut pages);
    pages.sort();
    assert!(!pages.is_empty(), "no page in {}", root.display());
    pages
}

/// The text of every code block of `page` in Rust, with its line number.
pub fn rust_blocks(page: &str) -> Vec<(usize, String)> {
    let mut blocks = Vec::new();
    let mut open: Option<(usize, bool, String)> = None;
    for (index, line) in page.lines().enumerate() {
        let fence = line.trim_start().strip_prefix("```");
        match (&mut open, fence) {
            (None, Some(info)) => {
                let language = info.split([' ', ',', '{']).next().unwrap_or_default();
                let rust = matches!(language, "rust" | "rs");
                open = Some((index + 1, rust, String::new()));
            }
            (Some(_), Some(_)) => {
                let (line, rust, text) = open.take().unwrap();
                if rust {
                    blocks.push((line, text));
                }
            }
            (Some((_, _, text)), None) => {
                text.push_str(line);
                text.push('\n');
            }
            (None, None) => {}
        }
    }
    assert!(open.is_none(), "a code block has no end");
    blocks
}

/// The value of `name="…"` in every `<tag …>` of `page`, and what follows it.
pub fn names_in<'a>(page: &'a str, tag: &str) -> Vec<(&'a str, &'a str)> {
    page.split(&format!("<{tag} "))
        .skip(1)
        .map(|rest| {
            let rest = rest.split_once("name=\"").expect("a name").1;
            rest.split_once('"').expect("a closing quote")
        })
        .collect()
}

fn squeezed(text: &str) -> String {
    let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    text.replace(",)", ")")
        .replace(",}", "}")
        .replace(",]", "]")
}

/// Whether `sample` is a part of one of `sources`.
pub fn is_part_of(sample: &str, sources: &[String]) -> bool {
    let sample = squeezed(sample);
    !sample.is_empty()
        && sources
            .iter()
            .any(|source| squeezed(source).contains(&sample))
}
