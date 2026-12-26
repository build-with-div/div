//! Choosing files in an `<input type="file">`.

use std::path::PathBuf;
use std::rc::Rc;

use div_engine::NodeHandle;

use crate::document::Document;
use crate::{Element, Error, Event, Modifiers};

/// A file input whose picker the user opened. Answer it with
/// [`choose`](Self::choose) or [`cancel`](Self::cancel), at once or later.
#[derive(Debug, Clone)]
pub struct FileChooserRequest {
    input: Element,
    accept: Vec<String>,
    multiple: bool,
}

pub(crate) type Chooser = Rc<dyn Fn(FileChooserRequest)>;

impl FileChooserRequest {
    /// The file input.
    pub fn input(&self) -> &Element {
        &self.input
    }

    /// The input's `accept`, split at its commas: extensions such as `.png`
    /// and types such as `image/*`.
    pub fn accept(&self) -> &[String] {
        &self.accept
    }

    /// Whether the user can choose several files.
    pub fn multiple(&self) -> bool {
        self.multiple
    }

    /// The user chose `files`. The input fires `input` and `change`, or
    /// `cancel` when it had the same files.
    pub fn choose(&self, files: Vec<PathBuf>) -> Result<(), Error> {
        let document = &self.input.document;
        let input = self.input.handle;
        if !document.target_is_live(input)? {
            return Ok(());
        }
        let changed = document.with_engine_mut(|engine| engine.set_chosen_files(input, files))?;
        if changed {
            document.notify_control_activation(input)
        } else {
            self.cancel()
        }
    }

    /// The user closed the picker without a choice. The input fires `cancel`.
    pub fn cancel(&self) -> Result<(), Error> {
        let document = &self.input.document;
        if !document.target_is_live(self.input.handle)? {
            return Ok(());
        }
        document.dispatch_to(
            self.input.handle,
            &Event::keyboard("cancel", 0, None, Modifiers::NONE),
        )
    }
}

impl Document {
    /// Answer the file inputs of this document with `chooser` in place of the
    /// system's file dialog: an app's own dialog, or a test's files.
    pub fn set_file_chooser(&self, chooser: impl Fn(FileChooserRequest) + 'static) {
        *self.inner.native_popups.file_chooser.borrow_mut() = Some(Rc::new(chooser));
    }

    pub(super) fn open_file_chooser(&self, input: NodeHandle) -> Result<(), Error> {
        let (accept, multiple) = self.with_engine(|engine| {
            Ok::<_, div_engine::EngineError>((
                engine
                    .attribute(input, "accept")?
                    .unwrap_or_default()
                    .to_owned(),
                engine.attribute(input, "multiple")?.is_some(),
            ))
        })??;
        let request = FileChooserRequest {
            input: Element::from_handle(self.clone(), input),
            accept: accept
                .split(',')
                .map(|part| part.trim().to_ascii_lowercase())
                .filter(|part| !part.is_empty())
                .collect(),
            multiple,
        };
        let chooser = self.inner.native_popups.file_chooser.borrow().clone();
        if let Some(chooser) = chooser {
            chooser(request);
            return Ok(());
        }
        open_system_dialog(request);
        Ok(())
    }
}

/// The extensions a part of `accept` stands for.
#[cfg(any(all(feature = "dialog", feature = "async"), test))]
fn extensions(part: &str) -> &[&str] {
    match part {
        "image/*" => &[
            "png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "avif", "svg",
        ],
        "image/png" => &["png"],
        "image/jpeg" => &["jpg", "jpeg"],
        "image/gif" => &["gif"],
        "image/webp" => &["webp"],
        "image/svg+xml" => &["svg"],
        "audio/*" => &["mp3", "wav", "ogg", "flac", "m4a", "opus"],
        "video/*" => &["mp4", "webm", "mov", "mkv", "avi"],
        "text/*" => &["txt", "csv", "md", "html", "css"],
        "text/plain" => &["txt"],
        "text/csv" => &["csv"],
        "text/html" => &["html", "htm"],
        "application/json" => &["json"],
        "application/pdf" => &["pdf"],
        "application/zip" => &["zip"],
        _ => &[],
    }
}

#[cfg(all(feature = "dialog", feature = "async"))]
fn open_system_dialog(request: FileChooserRequest) {
    if crate::shell::keeps_opened() && !crate::dialog::has_answer() {
        // A headless app shows no dialog; without a prepared answer the
        // choice stays open.
        return;
    }
    let mut dialog = crate::dialog::open_file();
    let mut wanted: Vec<&str> = Vec::new();
    let mut known = true;
    for part in request.accept() {
        match part.strip_prefix('.') {
            Some(extension) => wanted.push(extension),
            None => {
                known &= !extensions(part).is_empty();
                wanted.extend(extensions(part));
            }
        }
    }
    // A type Div has no extensions for must not hide its files.
    if known && !wanted.is_empty() {
        dialog = dialog.filter("Accepted files", &wanted);
    }
    dialog = dialog.filter("All files", &["*"]);
    let several = request.multiple();
    crate::task::spawn_local(async move {
        let chosen = if several {
            dialog.pick_many().await
        } else {
            dialog.pick().await.map(|file| file.into_iter().collect())
        };
        let told = match chosen {
            Ok(files) if !files.is_empty() => request.choose(files),
            Ok(_) => request.cancel(),
            Err(error) => Err(error),
        };
        if let Err(error) = told {
            request.input().document.report_error(&error.to_string());
        }
    })
    .detach();
}

/// Without the `dialog` feature an app answers with
/// [`Document::set_file_chooser`].
#[cfg(not(all(feature = "dialog", feature = "async")))]
fn open_system_dialog(_request: FileChooserRequest) {}

impl Element {
    /// The files chosen in this file input, as the DOM's `files`.
    pub fn files(&self) -> Result<Vec<PathBuf>, Error> {
        Ok(self
            .document
            .with_engine(|engine| engine.chosen_files(self.handle).map(<[PathBuf]>::to_vec))??)
    }

    /// Choose `files` in this file input: only the first one without
    /// `multiple`. No event follows.
    pub fn set_files(&self, files: Vec<PathBuf>) -> Result<(), Error> {
        let chosen = self
            .document
            .with_engine_mut(|engine| engine.set_chosen_files(self.handle, files));
        match chosen {
            Err(Error::Engine(div_engine::EngineError::InvalidInput(reason))) => {
                Err(Error::InvalidState(reason))
            }
            other => other.map(|_| ()),
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_known_types_have_extensions() {
        assert!(super::extensions("image/*").contains(&"png"));
        assert!(super::extensions("application/x-own").is_empty());
    }
}
