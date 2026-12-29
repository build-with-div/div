//! The file being edited: reading, writing and asking about unsaved changes.

use crate::editor::Editor;
use div::prelude::*;
use div::task::{spawn_blocking, spawn_local};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// What to do once the changes are saved or given up.
type Next = Rc<dyn Fn()>;

const MARK: char = '\u{feff}';

/// `text` with `\n` for every line break.
pub fn newlines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// How the file writes its text, which saving keeps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Format {
    /// Lines end in `\r\n`, as in most Windows files.
    pub crlf: bool,
    /// The file starts with a byte order mark.
    pub mark: bool,
}

impl Default for Format {
    fn default() -> Self {
        Self {
            crlf: cfg!(target_os = "windows"),
            mark: false,
        }
    }
}

/// Read a file's text. Mixed line breaks become the kind there is most of.
fn read(path: &Path) -> Result<(String, Format), String> {
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    let text = String::from_utf8(bytes).map_err(|_| "it is not UTF-8 text".to_owned())?;
    let breaks = text.matches('\n').count();
    let format = Format {
        crlf: match breaks {
            0 => Format::default().crlf,
            _ => text.matches("\r\n").count() * 2 > breaks,
        },
        mark: text.starts_with(MARK),
    };
    Ok((newlines(text.trim_start_matches(MARK)), format))
}

#[derive(Clone)]
pub struct Files {
    pub editor: Editor,
    pub path: Signal<Option<PathBuf>>,
    pub format: Signal<Format>,
    question: NodeRef,
    next: Rc<RefCell<Option<Next>>>,
}

impl Files {
    pub fn new(editor: Editor, question: NodeRef) -> Self {
        Self {
            editor,
            path: create_signal(None),
            format: create_signal(Format::default()),
            question,
            next: Rc::default(),
        }
    }

    pub fn name(&self) -> String {
        self.path.with(|path| {
            path.as_deref()
                .and_then(Path::file_name)
                .map_or("Untitled".into(), |name| {
                    name.to_string_lossy().into_owned()
                })
        })
    }

    /// Run `next`, after asking what to do with unsaved changes if there are
    /// any.
    pub fn leave(&self, next: impl Fn() + 'static) {
        if !self.editor.status.with_untracked(|it| it.modified) {
            return next();
        }
        *self.next.borrow_mut() = Some(Rc::new(next));
        if let Some(question) = self.question.get() {
            self.editor.report(question.show_modal());
        }
    }

    /// The answer to the question: save, don't save, or `None` to go back.
    pub fn answer(&self, save: Option<bool>) {
        if let Some(question) = self.question.get() {
            self.editor.report(question.close(None));
        }
        let next = self.next.borrow_mut().take();
        match (save, next) {
            (Some(true), next) => self.save(next),
            (Some(false), Some(next)) => next(),
            _ => {}
        }
    }

    pub fn new_file(&self) {
        let files = self.clone();
        self.leave(move || {
            files.path.set(None);
            files.format.set(Format::default());
            files.editor.report(files.editor.load(""));
            files.editor.message.set(String::new());
        });
    }

    /// Read a file on a background thread and show it.
    pub fn open_path(&self, path: PathBuf) {
        let files = self.clone();
        spawn_local(async move {
            let from = path.clone();
            match spawn_blocking(move || read(&from)).await {
                Ok((text, format)) => {
                    files.path.set(Some(path));
                    files.format.set(format);
                    files.editor.report(files.editor.load(&text));
                    files.editor.message.set(String::new());
                }
                Err(error) => files
                    .editor
                    .message
                    .set(format!("Could not open {}: {error}", path.display())),
            }
        })
        .detach();
    }

    /// Write to the file, or ask for one if the text has none.
    pub fn save(&self, next: Option<Next>) {
        match self.path.get_untracked() {
            Some(path) => self.save_to(path, next),
            None => self.save_as(next),
        }
    }

    /// Write the text to `path` on a background thread.
    pub fn save_to(&self, path: PathBuf, next: Option<Next>) {
        let format = self.format.get_untracked();
        let line_break = if format.crlf { "\r\n" } else { "\n" };
        let (mut text, revision) = self.editor.snapshot(line_break);
        if format.mark {
            text.insert(0, MARK);
        }
        let files = self.clone();
        spawn_local(async move {
            let to = path.clone();
            match spawn_blocking(move || std::fs::write(to, text)).await {
                Ok(()) => {
                    files.editor.mark_saved(revision);
                    files
                        .editor
                        .message
                        .set(format!("Saved {}", path.display()));
                    files.path.set(Some(path));
                    if let Some(next) = next {
                        next();
                    }
                }
                Err(error) => files
                    .editor
                    .message
                    .set(format!("Could not save {}: {error}", path.display())),
            }
        })
        .detach();
    }

    #[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
    pub fn open(&self) {
        let files = self.clone();
        self.leave(move || {
            let files = files.clone();
            let chosen = div::dialog::open_file().title("Open a text file").pick();
            spawn_local(async move {
                match chosen.await {
                    Ok(Some(path)) => files.open_path(path),
                    Ok(None) => {}
                    Err(error) => files.editor.message.set(error.to_string()),
                }
            })
            .detach();
        });
    }

    #[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
    pub fn save_as(&self, next: Option<Next>) {
        let files = self.clone();
        let name = match self.path.get_untracked() {
            Some(_) => self.name(),
            None => "Untitled.txt".to_owned(),
        };
        let chosen = div::dialog::save_file()
            .title("Save the text")
            .file_name(name)
            .pick();
        spawn_local(async move {
            match chosen.await {
                Ok(Some(path)) => files.save_to(path, next),
                Ok(None) => {}
                Err(error) => files.editor.message.set(error.to_string()),
            }
        })
        .detach();
    }

    /// Choosing a file needs a window system.
    #[cfg(not(any(feature = "linux", feature = "macos", feature = "windows")))]
    pub fn open(&self) {
        let message = "Opening needs --features linux or windows";
        self.editor.message.set(message.into());
    }

    #[cfg(not(any(feature = "linux", feature = "macos", feature = "windows")))]
    pub fn save_as(&self, _: Option<Next>) {
        let message = "Saving needs --features linux or windows";
        self.editor.message.set(message.into());
    }
}
