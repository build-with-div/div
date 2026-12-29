//! Native open, save and folder dialogs.
//!
//! Build a dialog, then await [`FileDialog::pick`] or
//! [`FileDialog::pick_many`] in a task. The dialog runs on a background
//! thread, so the app keeps drawing while it is open. It is owned by the
//! window that was current when it was built, or the one passed to
//! [`FileDialog::parent`].
//!
//! On Windows this is the system's common item dialog. On Linux it is the
//! XDG desktop portal's file chooser, or `zenity` where no portal runs. On
//! other systems there is no dialog yet, and the result is
//! [`Error::PlatformUnavailable`].
//!
//! ```no_run
//! use div::{dialog, task};
//!
//! task::spawn_local(async {
//!     let chosen = dialog::open_file()
//!         .title("Open notes")
//!         .filter("Text", &["txt", "md"])
//!         .pick()
//!         .await;
//!     if let Ok(Some(path)) = chosen {
//!         println!("open {}", path.display());
//!     }
//! })
//! .detach();
//! ```
//!
//! While a thread has a [`HeadlessApp`](crate::HeadlessApp) no dialog
//! appears. A test prepares its answer with
//! `TestApp::answer_file_dialog`; without one the result is an error.

use crate::style::Error;
use crate::window::{self, WindowHandle};
use div_platform::dialog::{DialogKind, FileFilter};
use div_platform::{NativeWindow, PlatformError};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::path::PathBuf;

/// A dialog that chooses existing files.
pub fn open_file() -> FileDialog {
    FileDialog::new(DialogKind::Open)
}

/// A dialog that chooses where to save a file. It asks before replacing an
/// existing file.
pub fn save_file() -> FileDialog {
    FileDialog::new(DialogKind::Save)
}

/// A dialog that chooses existing folders.
pub fn pick_folder() -> FileDialog {
    FileDialog::new(DialogKind::Folder)
}

/// A native file dialog to show. Build it with [`open_file`],
/// [`save_file`] or [`pick_folder`].
#[derive(Debug, Clone)]
#[must_use = "a dialog appears only when `pick` or `pick_many` is awaited"]
pub struct FileDialog {
    request: div_platform::dialog::FileDialog,
    parent: Option<WindowHandle>,
}

impl FileDialog {
    fn new(kind: DialogKind) -> Self {
        Self {
            request: div_platform::dialog::FileDialog::new(kind),
            parent: window::current(),
        }
    }

    /// The dialog's title.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.request.title = Some(title.into());
        self
    }

    /// The folder the dialog starts in.
    pub fn directory(mut self, directory: impl Into<PathBuf>) -> Self {
        self.request.directory = Some(directory.into());
        self
    }

    /// The file name the dialog suggests, for example when saving.
    pub fn file_name(mut self, name: impl Into<String>) -> Self {
        self.request.file_name = Some(name.into());
        self
    }

    /// Offer a file type: a name and its extensions, such as
    /// `filter("Images", &["png", "jpg"])`. The first filter is selected
    /// first, and when saving its first extension is added to a bare name.
    /// Without extensions it shows every file.
    /// Folder dialogs ignore filters.
    pub fn filter(mut self, name: impl Into<String>, extensions: &[&str]) -> Self {
        self.request.filters.push(FileFilter {
            name: name.into(),
            extensions: extensions
                .iter()
                .map(|extension| extension.to_string())
                .collect(),
        });
        self
    }

    /// Own the dialog by `window` instead of the current window.
    pub fn parent(mut self, window: &WindowHandle) -> Self {
        self.parent = Some(window.clone());
        self
    }

    /// Show the dialog and wait for one choice; `None` if the user
    /// cancelled.
    pub fn pick(self) -> impl Future<Output = Result<Option<PathBuf>, Error>> {
        let chosen = self.show(false);
        async move { Ok(chosen.await?.into_iter().next()) }
    }

    /// Show the dialog and wait for any number of choices; empty if the
    /// user cancelled. A save dialog chooses at most one.
    pub fn pick_many(self) -> impl Future<Output = Result<Vec<PathBuf>, Error>> {
        self.show(true)
    }

    /// Start the dialog now, while the parent window is known, and return
    /// its result.
    fn show(mut self, multiple: bool) -> impl Future<Output = Result<Vec<PathBuf>, Error>> {
        self.request.multiple = multiple;
        let answer = if crate::shell::keeps_opened() {
            Answer::Prepared(prepared(self.request))
        } else {
            let parent = self.parent.as_ref().and_then(native_of);
            let request = self.request;
            Answer::Awaited(crate::task::spawn_blocking(move || {
                div_platform::dialog::show(&request, parent)
            }))
        };
        async move {
            match answer {
                Answer::Prepared(chosen) => chosen,
                Answer::Awaited(chosen) => chosen.await.map_err(|error| match error {
                    PlatformError::Unavailable => Error::PlatformUnavailable,
                    error => Error::Platform(error.to_string()),
                }),
            }
        }
    }
}

enum Answer<T> {
    Prepared(Result<Vec<PathBuf>, Error>),
    Awaited(T),
}

/// The dialogs of this thread's headless apps.
struct Headless {
    answers: VecDeque<Vec<PathBuf>>,
    asked: Vec<div_platform::dialog::FileDialog>,
}

thread_local! {
    static HEADLESS: RefCell<Headless> = const {
        RefCell::new(Headless {
            answers: VecDeque::new(),
            asked: Vec::new(),
        })
    };
}

/// What a dialog in a headless app returns.
fn prepared(request: div_platform::dialog::FileDialog) -> Result<Vec<PathBuf>, Error> {
    let one = !request.multiple || request.kind == DialogKind::Save;
    let answer = HEADLESS.with_borrow_mut(|headless| {
        headless.asked.push(request);
        headless.answers.pop_front()
    });
    match answer {
        None => Err(Error::Platform(
            "a headless app shows no file dialog; prepare its answer with \
             TestApp::answer_file_dialog"
                .to_owned(),
        )),
        Some(files) if one && files.len() > 1 => Err(Error::Platform(format!(
            "this file dialog chooses one item, and the prepared answer has {}",
            files.len()
        ))),
        Some(files) => Ok(files),
    }
}

/// Whether the next dialog of a headless app has an answer.
pub(crate) fn has_answer() -> bool {
    HEADLESS.with_borrow(|headless| !headless.answers.is_empty())
}

#[cfg(feature = "testing")]
pub(crate) fn prepare_answer(files: Vec<PathBuf>) {
    HEADLESS.with_borrow_mut(|headless| headless.answers.push_back(files));
}

#[cfg(feature = "testing")]
pub(crate) fn take_asked() -> Vec<div_platform::dialog::FileDialog> {
    HEADLESS.with_borrow_mut(|headless| std::mem::take(&mut headless.asked))
}

/// The thread's last headless app is gone.
pub(crate) fn forget_headless() {
    // It can go after this thread's locals.
    let _ = HEADLESS.try_with(|headless| {
        let mut headless = headless.borrow_mut();
        headless.answers.clear();
        headless.asked.clear();
    });
}

thread_local! {
    /// Native handles of this thread's open windows, by runtime window id.
    static NATIVE: RefCell<HashMap<u64, NativeWindow>> = RefCell::new(HashMap::new());
}

#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) fn window_opened(id: u64, native: NativeWindow) {
    NATIVE.with(|windows| windows.borrow_mut().insert(id, native));
}

#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) fn window_closed(id: u64) {
    NATIVE.with(|windows| windows.borrow_mut().remove(&id));
}

pub(crate) fn reset() {
    NATIVE.with(|windows| windows.borrow_mut().clear());
}

fn native_of(window: &WindowHandle) -> Option<NativeWindow> {
    let id = window::id_of(window.key())?;
    NATIVE.with(|windows| windows.borrow().get(&id).copied())
}
