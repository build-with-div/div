//! The system's open and save panels.
//!
//! AppKit shows a panel on the main thread only. [`show`] is called on
//! another one: it leaves the panel to the main thread's queue, which the
//! event loop serves, and waits for the answer, so every window keeps
//! drawing while the panel is open.

use crate::dialog::{allowed_extensions, DialogKind, FileDialog};
use crate::{NativeWindow, PlatformError};
use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSModalResponse, NSModalResponseOK, NSOpenPanel, NSSavePanel};
use objc2_foundation::{NSArray, NSString, NSURL};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};

/// Show `dialog` as a sheet of `parent`, or in a window of its own, and wait
/// for the user. Off the main thread this needs a running event loop.
pub(crate) fn show(
    dialog: &FileDialog,
    parent: Option<NativeWindow>,
) -> Result<Vec<PathBuf>, PlatformError> {
    if let Some(mtm) = MainThreadMarker::new() {
        // Waiting for the main thread on the main thread would never end, so
        // the panel runs an event loop of its own here.
        let panel = Panel::new(dialog, mtm);
        let response = panel.save.runModal();
        return panel.chosen(response);
    }
    let (sender, answer) = channel();
    let dialog = dialog.clone();
    DispatchQueue::main().exec_async(move || {
        if let Some(mtm) = MainThreadMarker::new() {
            begin(&dialog, parent, sender, mtm);
        }
    });
    answer
        .recv()
        .unwrap_or_else(|_| Err(PlatformError::Dialog("the panel closed unanswered".into())))
}

type Answer = Result<Vec<PathBuf>, PlatformError>;

/// Open the panel and return; `sender` gets the answer later.
fn begin(
    dialog: &FileDialog,
    parent: Option<NativeWindow>,
    sender: Sender<Answer>,
    mtm: MainThreadMarker,
) {
    let panel = Panel::new(dialog, mtm);
    let save = panel.save.clone();
    // AppKit keeps the block, and with it the panel, until the answer.
    let answered = RcBlock::new(move |response: NSModalResponse| {
        // Nobody listens when the caller's thread has ended.
        let _ = sender.send(panel.chosen(response));
    });
    let window = parent
        .and_then(NativeWindow::appkit_window_number)
        .and_then(|number| super::window_with_number(number, mtm));
    match window {
        Some(window) => save.beginSheetModalForWindow_completionHandler(&window, &answered),
        None => save.beginWithCompletionHandler(&answered),
    }
}

struct Panel {
    /// The panel. An open panel is a kind of save panel.
    save: Retained<NSSavePanel>,
    /// The same panel, if it opens files or folders.
    open: Option<Retained<NSOpenPanel>>,
}

impl Panel {
    fn new(dialog: &FileDialog, mtm: MainThreadMarker) -> Self {
        let open = match dialog.kind {
            DialogKind::Save => None,
            DialogKind::Open | DialogKind::Folder => {
                let open = NSOpenPanel::openPanel(mtm);
                let folders = dialog.kind == DialogKind::Folder;
                open.setCanChooseDirectories(folders);
                open.setCanChooseFiles(!folders);
                open.setAllowsMultipleSelection(dialog.multiple);
                Some(open)
            }
        };
        let save = match &open {
            Some(open) => Retained::into_super(open.clone()),
            None => NSSavePanel::savePanel(mtm),
        };
        save.setCanCreateDirectories(dialog.kind != DialogKind::Open);
        if let Some(title) = &dialog.title {
            // Neither a sheet nor a panel has a title bar with a title since
            // macOS 11; the message is what the user sees.
            let title = NSString::from_str(title);
            save.setTitle(Some(&title));
            save.setMessage(Some(&title));
        }
        if let Some(directory) = &dialog.directory {
            save.setDirectoryURL(folder_url(directory).as_deref());
        }
        if let (Some(name), DialogKind::Save) = (&dialog.file_name, dialog.kind) {
            save.setNameFieldStringValue(&NSString::from_str(name));
        }
        if let Some(extensions) = allowed_extensions(dialog) {
            let extensions: Vec<_> = extensions
                .iter()
                .map(|extension| NSString::from_str(extension))
                .collect();
            // Its successor takes content types and needs macOS 11.
            #[allow(deprecated)]
            save.setAllowedFileTypes(Some(&NSArray::from_retained_slice(&extensions)));
            // A name with another extension is the user's choice.
            save.setAllowsOtherFileTypes(true);
        }
        Self { save, open }
    }

    /// The paths the user chose, none if they cancelled.
    fn chosen(&self, response: NSModalResponse) -> Answer {
        if response != NSModalResponseOK {
            return Ok(Vec::new());
        }
        match &self.open {
            Some(open) => open.URLs().iter().map(|url| path_of(&url)).collect(),
            None => {
                let url = self.save.URL().ok_or_else(|| {
                    PlatformError::Dialog("the save panel returned no location".into())
                })?;
                Ok(vec![path_of(&url)?])
            }
        }
    }
}

/// A folder that does not exist leaves the system's default.
fn folder_url(directory: &Path) -> Option<Retained<NSURL>> {
    let path = directory.to_str().filter(|_| directory.is_dir())?;
    Some(NSURL::fileURLWithPath_isDirectory(
        &NSString::from_str(path),
        true,
    ))
}

fn path_of(url: &NSURL) -> Result<PathBuf, PlatformError> {
    url.path()
        .map(|path| PathBuf::from(path.to_string()))
        .ok_or_else(|| PlatformError::Dialog("the chosen item is not a file".into()))
}
