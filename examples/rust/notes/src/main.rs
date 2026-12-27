//! Notes: a list with a search field, and an editor that saves by itself.
//! Every note is a text file, in the app's data folder or in the folder given
//! as the argument. `Ctrl+N` makes a note, `Ctrl+F` searches, `Ctrl+S` saves.

// A release build with a window opens no console on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(test)]
mod tests;

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use div::prelude::*;
use div::task::{spawn_local, time, Task};
use div_components::primitives::{DialogOptions, DialogState};
use div_components::*;

const APP_ID: &str = "dev.example.notes";
/// How long the user has to stop typing before the note is saved.
const SAVE_AFTER: Duration = Duration::from_millis(400);

stylesheet!(sheet, "src/notes.css");

/// One note. Its file is `<id>.txt`, and the id is the time it was made.
#[derive(Clone, Copy)]
struct Note {
    id: u64,
    text: Signal<String>,
}

/// The app's state. Signals are `Copy`, so every handler can have it.
#[derive(Clone, Copy)]
struct Notes {
    folder: Signal<PathBuf>,
    /// The newest first.
    all: Signal<Vec<Note>>,
    query: Signal<String>,
    current: Signal<Option<Note>>,
    unsaved: Signal<Vec<Note>>,
    /// The save that waits for the user to stop typing. Dropping it cancels it.
    waiting: Signal<Option<Task<()>>>,
    status: Signal<String>,
}

impl Notes {
    /// The notes in `folder`, which is made if it is not there. A file that
    /// cannot be read is left alone and named in the status line.
    fn load(folder: PathBuf) -> std::io::Result<Self> {
        std::fs::create_dir_all(&folder)?;
        let (mut all, mut status) = (Vec::new(), String::new());
        for file in std::fs::read_dir(&folder)? {
            let path = file?.path();
            let Some(id) = note_id(&path) else { continue };
            match std::fs::read_to_string(&path) {
                Ok(text) => all.push(Note {
                    id,
                    text: create_signal(text),
                }),
                Err(error) => status = format!("Could not read {}: {error}", path.display()),
            }
        }
        all.sort_by_key(|note| std::cmp::Reverse(note.id));
        Ok(Self {
            folder: create_signal(folder),
            current: create_signal(all.first().copied()),
            all: create_signal(all),
            query: create_signal(String::new()),
            unsaved: create_signal(Vec::new()),
            waiting: create_signal(None),
            status: create_signal(status),
        })
    }

    fn path(&self, note: Note) -> PathBuf {
        let folder = self.folder.get_untracked();
        folder.join(format!("{}.txt", note.id))
    }

    /// The notes that have every word of the search.
    fn found(&self) -> Vec<Note> {
        let query = self.query.with(|query| query.to_lowercase());
        let words: Vec<&str> = query.split_whitespace().collect();
        let mut notes = self.all.get();
        if !words.is_empty() {
            notes.retain(|note| {
                let text = note.text.with(|text| text.to_lowercase());
                words.iter().all(|word| text.contains(word))
            });
        }
        notes
    }

    fn add(&self) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let next = self.all.get().first().map_or(0, |newest| newest.id + 1);
        let note = Note {
            id: next.max(now.unwrap_or_default().as_millis() as u64),
            text: create_signal(String::new()),
        };
        self.query.set(String::new());
        self.all.update(|all| all.insert(0, note));
        self.current.set(Some(note));
    }

    fn edit(self, text: String) {
        let Some(note) = self.current.get_untracked() else {
            return;
        };
        note.text.set(text);
        self.unsaved.update(|unsaved| {
            unsaved.retain(|other| other.id != note.id);
            unsaved.push(note);
        });
        self.status.set("Saving…".to_owned());
        self.waiting.set(Some(spawn_local(async move {
            time::sleep(SAVE_AFTER).await;
            self.save();
        })));
    }

    /// Write what has changed. What could not be written stays unsaved, and
    /// the next change or `Ctrl+S` tries again.
    fn save(&self) {
        let mut unsaved = self.unsaved.get_untracked();
        if unsaved.is_empty() {
            return;
        }
        let mut status = "Saved".to_owned();
        unsaved.retain(|note| {
            let (path, text) = (self.path(*note), note.text.get_untracked());
            // A crash in the middle leaves the old file whole.
            let draft = path.with_extension("tmp");
            let written = std::fs::write(&draft, text).and_then(|()| std::fs::rename(&draft, path));
            if let Err(error) = &written {
                status = format!("Not saved: {error}");
            }
            written.is_err()
        });
        self.unsaved.set(unsaved);
        self.status.set(status);
    }

    fn delete(&self) {
        let Some(note) = self.current.get_untracked() else {
            return;
        };
        let path = self.path(note);
        // A note that was never typed in has no file.
        if path.exists() {
            if let Err(error) = std::fs::remove_file(path) {
                return self.status.set(format!("Not deleted: {error}"));
            }
        }
        let others = |notes: &mut Vec<Note>| notes.retain(|other| other.id != note.id);
        self.unsaved.update(others);
        self.all.update(others);
        self.current.set(self.found().first().copied());
        self.status.set("Deleted".to_owned());
    }
}

/// The id in a note's file name, or `None` for a file of another kind.
fn note_id(path: &Path) -> Option<u64> {
    let id = path.file_name()?.to_str()?.strip_suffix(".txt")?;
    let number: u64 = id.parse().ok()?;
    (number.to_string() == id).then_some(number)
}

/// The note's line `index` that is not blank, or `other` without one.
fn line(text: &str, index: usize, other: &str) -> String {
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    lines.nth(index).unwrap_or(other).to_owned()
}

fn typed(event: &Event) -> String {
    let field = event.target().expect("an input event has a target");
    field.control_value().ok().flatten().unwrap_or_default()
}

fn delete_button(notes: Notes, question: DialogState) -> ViewNode {
    view! {
        <AlertDialog state={question}>
            <AlertDialogTrigger variant={ButtonVariant::Outline} size={ButtonSize::Sm}>"Delete"</AlertDialogTrigger>
            <AlertDialogContent size={AlertDialogSize::Sm}>
                <AlertDialogHeader>
                    <AlertDialogTitle>"Delete this note?"</AlertDialogTitle>
                    <AlertDialogDescription>"Its file is deleted too."</AlertDialogDescription>
                </AlertDialogHeader>
                <AlertDialogFooter>
                    <AlertDialogCancel>"Keep it"</AlertDialogCancel>
                    <AlertDialogAction variant={ButtonVariant::Destructive}
                        on:click={move |_| notes.delete()}>"Delete note"</AlertDialogAction>
                </AlertDialogFooter>
            </AlertDialogContent>
        </AlertDialog>
    }
}

fn row(notes: Notes, note: Note) -> ViewNode {
    let current = move || notes.current.get().is_some_and(|other| other.id == note.id);
    view! {
        <li>
            <button type="button" class="note" class:current={current()} aria-current={current()}
                on:click={move |_| notes.current.set(Some(note))}>
                <span class="title">{note.text.with(|text| line(text, 0, "New note"))}</span>
                <span class="preview">{note.text.with(|text| line(text, 1, "No more text"))}</span>
            </button>
        </li>
    }
}

fn app(notes: Notes) -> ViewNode {
    let document = current_document();
    register_fonts(&document).expect("the bundled fonts are valid");
    document
        .adopt_stylesheet(&sheet::SHEET)
        .expect("the style sheet is valid");
    let (search, editor) = (create_node_ref(), create_node_ref());
    let focus = |field: NodeRef| {
        let _ = field.get().map(|field| field.focus());
    };
    let add = move || {
        notes.add();
        // `Input` has no prop for a value that follows a signal.
        if let Some(field) = search.get() {
            field.set_control_value("").expect("a text field");
        }
        focus(editor);
    };
    let question = DialogState::new(DialogOptions::default());
    let asked = question.clone();
    document
        .on("keydown", move |event: &Event| {
            // The question is about the note that was there when it came up.
            if event.modifiers != Modifiers::CTRL.bits() as i32 || asked.is_open() {
                return;
            }
            match event.key() {
                Some(Key::Char('n' | 'N')) => add(),
                Some(Key::Char('s' | 'S')) => notes.save(),
                Some(Key::Char('f' | 'F')) => focus(search),
                _ => return,
            }
            event.prevent_default();
        })
        .expect("listen for shortcuts");
    view! {
        <main class="app">
            <div class="side">
                <Input input_type={"search"} placeholder={"Search notes"} ref={search}
                    on:input={move |event: &Event| notes.query.set(typed(event))} />
                <ul class="list" aria-label="Notes">
                    {For(move || notes.found(), |note| note.id, move |note| row(notes, note))}
                </ul>
                <p class="empty" hidden={!notes.found().is_empty()}>
                    {if notes.all.with(Vec::is_empty) { "No notes yet." } else { "No note has these words." }}
                </p>
                <Button button_type={"button"} on:click={move |_| add()}>"New note"</Button>
            </div>
            <div class="page">
                <textarea class="editor" aria-label="Note" placeholder="Write something"
                    ref={editor} disabled={notes.current.with(Option::is_none)}
                    prop:value={notes.current.get().map(|note| note.text.get()).unwrap_or_default()}
                    on:input={move |event: &Event| notes.edit(typed(event))} />
                <div class="footer">
                    <p class="status" role="status">{notes.status.get()}</p>
                    <div hidden={notes.current.with(Option::is_none)}>{delete_button(notes, question)}</div>
                </div>
            </div>
        </main>
    }
}

fn main() -> Result<(), Error> {
    let folder = match std::env::args_os().nth(1) {
        Some(folder) => PathBuf::from(folder),
        None => div::paths::of(APP_ID)?.data.join("notes"),
    };
    let notes = Notes::load(folder)?;
    // If the disk refuses the last change, the first click on the close
    // button shows why and the second one closes.
    let warned = Cell::new(false);
    let close = move || {
        notes.save();
        if notes.unsaved.with(Vec::is_empty) || warned.replace(true) {
            Close::Allow
        } else {
            Close::Prevent
        }
    };
    let window = WindowSpec::new("main").size(820.0, 560.0);
    App::new(APP_ID)
        .name("Notes")
        .style_preset(PRESET)
        .window(window.on_close_requested(close), move || app(notes))
        .run()
}
