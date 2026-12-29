//! Changed CSS files in the running app, without a build. `div dev` alone
//! turns this module on, with the `live-css` feature.
//!
//! `stylesheet!(name, "file.css")` notes here which file each sheet comes
//! from, and documents note which of these sheets they use. `div dev` watches
//! the files, as it watches the Rust sources. When only CSS files changed it
//! writes a line with their paths to the app's standard input:
//!
//! ```text
//! <request>\t<path>\t<path>
//! ```
//!
//! The app reads the files, gives every document the new rules and adds a
//! line to the file that [`ANSWERS_ENV`] names: `<request> shown`, or
//! `<request> kept` when a file has a mistake, which it prints as a build
//! would, `<request> build` when it doesn't use one of the files as a sheet,
//! or `<request> unread` when it cannot read one. After the last two `div dev`
//! builds the app as for any other change.
//!
//! So the app watches no file and opens no port, and without `div dev`
//! nothing here runs, even in a program that has this feature.

use std::cell::RefCell;
use std::fmt::Display;
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::{mpsc, Arc, LazyLock, Mutex, MutexGuard, Once};
use std::thread;
use std::time::{Duration, Instant};

use div_engine::{StyleSheetError, StyleSheetId};
use div_style::stylesheet::StyleSheet;

use crate::document::DocumentInner;
use crate::{Document, Error};

/// The file for the answers. `div dev` sets it.
const ANSWERS_ENV: &str = "DIV_LIVE_CSS";
/// How long an editor may keep a file locked or away while it saves.
const READ_TIME: Duration = Duration::from_secs(1);

/// A sheet that `stylesheet!` compiled from a file.
struct Source {
    /// The sheet itself. `SHEET` derefs to a place inside of it.
    sheet: &'static LazyLock<StyleSheet>,
    path: &'static str,
    /// The path as the macro call has it, for messages.
    written: &'static str,
    /// Read as a browser reads it, without mistakes.
    browser: bool,
    /// Whether a document has used it.
    used: bool,
    /// The sheet of the file's newest text, once that has changed.
    newest: Option<Arc<StyleSheet>>,
}

impl Source {
    fn is(&self, sheet: &StyleSheet) -> bool {
        let start = std::ptr::from_ref(self.sheet) as usize;
        let place = std::ptr::from_ref(sheet) as usize;
        (start..start + size_of::<LazyLock<StyleSheet>>()).contains(&place)
    }

    fn parse(&self, text: &str) -> Result<StyleSheet, Vec<String>> {
        let folder = Path::new(self.path).parent().unwrap_or(Path::new(""));
        let written = self.written;
        if self.browser {
            let (mut sheet, _) = StyleSheet::from_css(text);
            sheet.read_font_files(folder);
            return Ok(sheet);
        }
        let mut sheet = StyleSheet::parse(text).map_err(|report| {
            let mistakes = report.items.iter();
            mistakes
                .map(|mistake| format!("{written}, {mistake}"))
                .collect::<Vec<_>>()
        })?;
        let missing = sheet.read_font_files(folder);
        if missing.is_empty() {
            Ok(sheet)
        } else {
            let message = |problem: &String| format!("{written}: {problem}");
            Err(missing.iter().map(message).collect())
        }
    }
}

static SOURCES: Mutex<Vec<Source>> = Mutex::new(Vec::new());

fn sources() -> MutexGuard<'static, Vec<Source>> {
    SOURCES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A document that uses the sheet `SOURCES[source]`.
struct Use {
    document: Weak<DocumentInner>,
    source: usize,
    place: Place,
}

#[derive(Clone, Copy, PartialEq)]
enum Place {
    Adopted(StyleSheetId),
    /// A base sheet of the document's style preset.
    Preset,
}

thread_local! {
    static USES: RefCell<Vec<Use>> = const { RefCell::new(Vec::new()) };
}

/// `stylesheet!` calls this when a sheet it made from a file is first used.
pub fn register(
    sheet: &'static LazyLock<StyleSheet>,
    path: &'static str,
    written: &'static str,
    browser: bool,
) {
    let mut sources = sources();
    // Another call names the same file, and its text has changed since.
    let same = sources
        .iter()
        .find(|one| one.path == path && one.browser == browser);
    let newest = same.and_then(|one| one.newest.clone());
    sources.push(Source {
        sheet,
        path,
        written,
        browser,
        used: false,
        newest,
    });
}

/// The newest rules of a sheet from a file, if they are not `sheet`'s.
pub(crate) fn newest(sheet: &StyleSheet) -> Option<Arc<StyleSheet>> {
    let sources = sources();
    sources
        .iter()
        .find(|source| source.is(sheet))?
        .newest
        .clone()
}

/// `document` has adopted `sheet`.
pub(crate) fn adopted(document: &Document, sheet: &StyleSheet, id: StyleSheetId) {
    note_use(document, sheet, Place::Adopted(id));
}

/// `document` has these base sheets now, and no others.
pub(crate) fn preset(document: &Document, base: &[&LazyLock<StyleSheet>]) {
    USES.with_borrow_mut(|uses| {
        uses.retain(|one| {
            one.place != Place::Preset || !std::ptr::eq(one.document.as_ptr(), &*document.inner)
        });
    });
    for sheet in base {
        note_use(document, sheet, Place::Preset);
    }
}

fn note_use(document: &Document, sheet: &StyleSheet, place: Place) {
    let source = {
        let mut sources = sources();
        let Some(source) = sources.iter().position(|source| source.is(sheet)) else {
            return;
        };
        sources[source].used = true;
        source
    };
    USES.with_borrow_mut(|uses| {
        uses.retain(|one| one.document.strong_count() > 0);
        uses.push(Use {
            document: Rc::downgrade(&document.inner),
            source,
            place,
        });
    });
    start();
}

/// What came of changed files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Every document has the new rules.
    Shown,
    /// These mistakes are in the files. A sheet with one stays as it was.
    Kept(Vec<String>),
    /// The app doesn't use one of the files as a sheet, so nothing changed.
    Build,
}

/// Give the documents of this thread the new text of these files.
pub fn change(files: &[(PathBuf, String)]) -> Outcome {
    let mut changed = Vec::new();
    {
        let sources = sources();
        for (path, text) in files {
            let Ok(path) = fs::canonicalize(path) else {
                return Outcome::Build;
            };
            let mut used = false;
            for (index, source) in sources.iter().enumerate() {
                if fs::canonicalize(source.path).is_ok_and(|own| own == path) {
                    used |= source.used;
                    changed.push((index, source.written, source.parse(text)));
                }
            }
            if !used {
                return Outcome::Build;
            }
        }
    }
    let mut mistakes = Vec::new();
    for (index, written, sheet) in changed {
        match sheet.map(Arc::new) {
            Ok(sheet) => {
                if let Err(error) = show(index, &sheet) {
                    mistakes.push(format!("{written}: {error}"));
                }
            }
            Err(found) => {
                for mistake in found {
                    // Two calls that name one file have the same mistakes.
                    if !mistakes.contains(&mistake) {
                        mistakes.push(mistake);
                    }
                }
            }
        }
    }
    if mistakes.is_empty() {
        Outcome::Shown
    } else {
        Outcome::Kept(mistakes)
    }
}

/// Swap one sheet in every document that uses it. The first document that
/// refuses the sheet ends this, and then no document has changed: they all
/// refuse the same rules.
fn show(source: usize, sheet: &Arc<StyleSheet>) -> Result<(), Error> {
    let uses: Vec<(Document, Place)> = USES.with_borrow(|uses| {
        uses.iter()
            .filter(|one| one.source == source)
            .filter_map(|one| {
                let inner = one.document.upgrade()?;
                Some((Document { inner }, one.place))
            })
            .collect()
    });
    let old = sources()[source].newest.replace(sheet.clone());
    for (document, place) in uses {
        let result = match place {
            Place::Adopted(id) => match document.replace_stylesheet(id, sheet) {
                // The app has removed the sheet since.
                Err(Error::StyleSheet(StyleSheetError::UnknownSheet)) => {
                    USES.with_borrow_mut(|uses| {
                        uses.retain(|one| {
                            one.place != place
                                || !std::ptr::eq(one.document.as_ptr(), &*document.inner)
                        });
                    });
                    Ok(())
                }
                result => result,
            },
            Place::Preset => document.apply_style_preset(document.style_preset()),
        };
        if let Err(error) = result {
            sources()[source].newest = old;
            return Err(error);
        }
    }
    Ok(())
}

/// Listen to `div dev`, if it started this app. The thread that calls this
/// first is the UI thread.
///
/// The runtime also waits for the end of the standard input, to exit with
/// `div dev`. It gets its turn when the thread here has seen the end: this
/// returns once that thread has locked the standard input.
pub(crate) fn start() {
    static STARTED: Once = Once::new();
    let Some(answers) = std::env::var_os(ANSWERS_ENV) else {
        return;
    };
    STARTED.call_once(|| {
        let queue = crate::task::ui_queue();
        let (locked, wait) = mpsc::channel();
        let listener = thread::Builder::new()
            .name("div-live-css".into())
            .spawn(move || {
                let input = io::stdin().lock();
                let _ = locked.send(());
                let answers = Arc::new(PathBuf::from(answers));
                for line in input.lines().map_while(Result::ok) {
                    let mut parts = line.split('\t');
                    let request = parts.next().unwrap_or_default().to_owned();
                    let files: io::Result<Vec<_>> = parts.map(read).collect();
                    let answers = answers.clone();
                    queue.push_job(Box::new(move || {
                        let word = files.map_or("unread", |files| say(&change(&files)));
                        answer(&answers, &request, word);
                    }));
                }
            });
        if listener.is_ok() {
            // An app that reads its standard input itself does not hang here.
            let _ = wait.recv_timeout(READ_TIME);
        }
    });
}

/// Read a file that an editor may still be saving.
fn read(path: &str) -> io::Result<(PathBuf, String)> {
    let started = Instant::now();
    loop {
        match fs::read_to_string(path) {
            Ok(text) => return Ok((path.into(), text)),
            Err(error) if started.elapsed() > READ_TIME => return Err(error),
            Err(_) => thread::sleep(Duration::from_millis(20)),
        }
    }
}

/// Print the mistakes, and give the word for `div dev`.
fn say(outcome: &Outcome) -> &'static str {
    match outcome {
        Outcome::Shown => "shown",
        Outcome::Kept(mistakes) => {
            for mistake in mistakes {
                let _ = print_error(mistake);
            }
            "kept"
        }
        Outcome::Build => "build",
    }
}

/// Tell `div dev` what came of its request. Without an answer it builds the
/// app, so nothing is left to do on an error here.
fn answer(answers: &Path, request: &str, word: &str) {
    let file = fs::OpenOptions::new().append(true).open(answers);
    let _ = file.and_then(|mut file| file.write_all(format!("{request} {word}\n").as_bytes()));
}

fn print_error(mistake: &dyn Display) -> io::Result<()> {
    writeln!(io::stderr(), "error: {mistake}")
}
