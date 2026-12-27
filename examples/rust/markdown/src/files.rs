//! Files: open, save, export, and the pictures beside a text.

use std::path::{Path, PathBuf};

use div::prelude::*;

use crate::app::{Pending, State};

const BADGE: &[u8] = include_bytes!("../../../../brand/icon/icon-64.png");

/// `%20` and the like, decoded.
pub fn percent_decoded(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&first, after)) = rest.split_first() {
        let code = after
            .get(..2)
            .filter(|_| first == b'%')
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .filter(|digits| digits.bytes().all(|digit| digit.is_ascii_hexdigit()))
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        match code {
            Some(code) => {
                bytes.push(code);
                rest = &after[2..];
            }
            None => {
                bytes.push(first);
                rest = after;
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Whether an address names a file on another computer, as `//host/a.png`
/// does. Windows connects to that computer when such a file is read, which a
/// text must not be able to ask for.
fn is_on_a_server(url: &str) -> bool {
    let url = url.split(['?', '#']).next().unwrap_or_default();
    let (host, path) = match url.get(..5) {
        Some(scheme) if scheme.eq_ignore_ascii_case("file:") => match url[5..].strip_prefix("//") {
            Some(rest) => rest.split_at(rest.find('/').unwrap_or(rest.len())),
            None => ("", &url[5..]),
        },
        _ => ("", url),
    };
    let path = percent_decoded(path);
    let mut start = path.chars();
    // Windows also takes `\??\UNC\host` for `\\host`.
    !(host.is_empty() || percent_decoded(host).eq_ignore_ascii_case("localhost"))
        || matches!(start.next(), Some('/' | '\\'))
            && matches!(start.next(), Some('/' | '\\' | '?'))
}

/// The file an address without a scheme names, from the text's folder.
fn beside(path: Option<&Path>, url: &str) -> Option<PathBuf> {
    let url = url.split(['?', '#']).next().unwrap_or_default();
    // Two letters or more before the colon: a scheme, and not a drive.
    if url.is_empty() || url.find(':').is_some_and(|at| at > 1) || is_on_a_server(url) {
        return None;
    }
    let file = PathBuf::from(percent_decoded(url));
    match path.and_then(Path::parent) {
        Some(folder) => Some(folder.join(file)),
        None => file.is_absolute().then_some(file),
    }
}

/// Finds the pictures a text names: files beside it.
pub fn show_pictures(state: &State) -> Result<(), Error> {
    let path = state.path;
    current_document().set_resource_provider(move |url| {
        let path = path.get_untracked();
        if path.is_none() && url == "div.png" {
            return Some(BADGE.to_vec());
        }
        if is_on_a_server(url) {
            // An empty file: without an answer Div would read the address.
            return Some(Vec::new());
        }
        std::fs::read(beside(path.as_deref(), url)?).ok()
    })
}

/// A link to a file: another text opens here.
pub fn follow(state: &State, url: &str) {
    let path = state.path.get_untracked();
    let Some(file) = beside(path.as_deref(), url) else {
        state.status.set(format!("Can't open {url}"));
        return;
    };
    let is_text = file.extension().is_some_and(|kind| {
        ["md", "markdown", "txt"]
            .iter()
            .any(|text| kind.eq_ignore_ascii_case(text))
    });
    if !is_text {
        state
            .status
            .set(format!("{} is not a Markdown file", file.display()));
    } else if state.is_dirty() {
        state
            .status
            .set("Save the changes first, then follow the link".to_owned());
    } else {
        load(state, file);
    }
}

pub fn load(state: &State, path: PathBuf) {
    match std::fs::read_to_string(&path) {
        Ok(text) => state.load(&text, Some(path)),
        Err(error) => state
            .status
            .set(format!("Can't read {}: {error}", path.display())),
    }
}

/// Does `next`, after a question when the text has changes.
pub fn ask(state: &State, next: Pending) {
    if state.is_dirty() {
        state.pending.set(Some(next));
    } else {
        go_on(state, next);
    }
}

pub fn go_on(state: &State, next: Pending) {
    state.pending.set(None);
    match next {
        Pending::New => state.load("", None),
        Pending::Open => open(state),
        Pending::Close => {
            if let Some(window) = div::window::current() {
                window.close();
            }
        }
    }
}

fn write(state: &State, path: PathBuf, then: Option<Pending>) {
    let source = state.source.get_untracked();
    let text = match state.crlf.get_untracked() {
        true => source.replace('\n', "\r\n"),
        false => source.clone(),
    };
    match std::fs::write(&path, text) {
        Ok(()) => {
            state.status.set(format!("Saved {}", path.display()));
            state.saved.set(source);
            state.path.set(Some(path));
            if let Some(next) = then {
                go_on(state, next);
            }
        }
        Err(error) => {
            state.pending.set(None);
            state
                .status
                .set(format!("Can't write {}: {error}", path.display()));
        }
    }
}

/// Saves to the text's file, or asks for one, and goes on to `then`.
pub fn save(state: &State, elsewhere: bool, then: Option<Pending>) {
    match state.path.get_untracked() {
        Some(path) if !elsewhere => write(state, path, then),
        _ => save_as(state, then),
    }
}

#[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
mod dialogs {
    use div::dialog;
    use div::task::spawn_local;

    use super::*;

    pub fn open(state: &State) {
        let chosen = dialog::open_file()
            .title("Open a Markdown file")
            .filter("Markdown", &["md", "markdown", "txt"])
            .filter("All files", &[])
            .pick();
        let state = *state;
        spawn_local(async move {
            match chosen.await {
                Ok(Some(path)) => load(&state, path),
                Ok(None) => {}
                Err(error) => state.status.set(error.to_string()),
            }
        })
        .detach();
    }

    pub fn save_as(state: &State, then: Option<Pending>) {
        let chosen = dialog::save_file()
            .title("Save the text")
            .file_name(state.name())
            .filter("Markdown", &["md"])
            .pick();
        let state = *state;
        spawn_local(async move {
            match chosen.await {
                Ok(Some(path)) => write(&state, path, then),
                Ok(None) => state.pending.set(None),
                Err(error) => state.status.set(error.to_string()),
            }
        })
        .detach();
    }

    pub fn export(state: &State) {
        let name = state.name();
        let title = name
            .rsplit_once('.')
            .map_or(name.as_str(), |(stem, _)| stem);
        let html = crate::app::export(title, &state.source.get_untracked());
        let chosen = dialog::save_file()
            .title("Export as HTML")
            .file_name(format!("{title}.html"))
            .filter("Web page", &["html"])
            .pick();
        let state = *state;
        spawn_local(async move {
            state.status.set(match chosen.await {
                Ok(Some(path)) => match std::fs::write(&path, html) {
                    Ok(()) => format!("Exported {}", path.display()),
                    Err(error) => format!("Can't write {}: {error}", path.display()),
                },
                Ok(None) => return,
                Err(error) => error.to_string(),
            });
        })
        .detach();
    }
}

#[cfg(not(any(feature = "linux", feature = "macos", feature = "windows")))]
mod dialogs {
    use super::*;

    const NONE: &str = "File dialogs need the `windows` or `linux` feature";

    pub fn open(state: &State) {
        state.status.set(NONE.to_owned());
    }

    pub fn save_as(state: &State, _then: Option<Pending>) {
        state.pending.set(None);
        state.status.set(NONE.to_owned());
    }

    pub fn export(state: &State) {
        state.status.set(NONE.to_owned());
    }
}

pub use dialogs::export;
use dialogs::{open, save_as};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_name_files_beside_the_text() {
        let text = Path::new("notes/today.md");
        assert_eq!(
            beside(Some(text), "img/a%20b.png?raw=1"),
            Some(PathBuf::from("notes/img/a b.png"))
        );
        assert_eq!(beside(Some(text), "https://div.build/a.png"), None);
        assert_eq!(beside(None, "a.png"), None);
    }

    #[test]
    fn an_address_on_another_computer_names_no_file() {
        let text = Path::new("notes/today.md");
        for url in [
            "//some.host/share/x.png",
            r"\\some.host\share\x.png",
            r"/\some.host/share/x.png",
            "%2F%2fsome.host/share/x.png",
            "%5C%5Csome.host%5Cshare%5Cx.png",
            r"\\?\UNC\some.host\share\x.png",
            "%5C%3F%3F%5CUNC%5Csome.host%5Cshare%5Cx.png",
        ] {
            assert!(is_on_a_server(url), "{url}");
            assert_eq!(beside(Some(text), url), None, "{url}");
        }
        for url in [
            "file://some.host/share/x.png",
            "FILE://some.host/share/x.png",
            "file:////some.host/share/x.png",
            "file://localhost//some.host/share/x.png",
            "file:///%5C%5Csome.host/share/x.png",
            r"file:\\some.host\share\x.png",
            "file:%2F%2Fsome.host/share/x.png",
            "file:%5C%3F%3F%5CUNC%5Csome.host%5Cshare%5Cx.png",
        ] {
            assert!(is_on_a_server(url), "{url}");
        }
        for url in [
            "img/a.png",
            "/img/a.png",
            "img//a.png",
            "C:/img/a.png",
            "file:///C:/img/a.png",
            "file://localhost/C:/img/a.png",
            "https://div.build/a.png",
            "",
        ] {
            assert!(!is_on_a_server(url), "{url}");
        }
    }
}
