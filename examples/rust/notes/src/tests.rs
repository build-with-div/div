//! The app through its own controls, with each test's notes in a new folder.

use std::sync::atomic::{AtomicU32, Ordering};

use div::testing::TestApp;

use super::*;

#[path = "cost.rs"]
mod cost;

/// A folder for one test, deleted when it ends.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("div-example-notes-{}-{number}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    /// Every file's name and text, by name.
    fn files(&self) -> Vec<(String, String)> {
        let mut files: Vec<_> = std::fs::read_dir(&self.0)
            .unwrap()
            .map(|file| {
                let file = file.unwrap();
                let text = String::from_utf8_lossy(&std::fs::read(file.path()).unwrap()).into();
                (file.file_name().into_string().unwrap(), text)
            })
            .collect();
        files.sort();
        files
    }

    fn texts(&self) -> Vec<String> {
        self.files().into_iter().map(|(_, text)| text).collect()
    }

    fn open(&self) -> TestApp {
        self.open_notes().0
    }

    /// The app, and its state for what no control does.
    fn open_notes(&self) -> (TestApp, Notes) {
        let notes = Notes::load(self.0.clone()).unwrap();
        let app = TestApp::new(LogicalSize::new(820.0, 560.0))
            .style_preset(PRESET)
            .mount(move || app(notes));
        (app, notes)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn status(app: &TestApp) -> String {
    let status = app.document().elements_with_class("status").unwrap();
    status[0].text_content().unwrap()
}

/// The titles in the list, from top to bottom.
fn titles(app: &TestApp) -> Vec<String> {
    let titles = app.document().elements_with_class("title").unwrap();
    let text = |title: &Element| title.text_content().unwrap();
    titles.iter().map(text).collect()
}

/// The line under the list while it is empty.
fn empty(app: &TestApp) -> Option<String> {
    let line = &app.document().elements_with_class("empty").unwrap()[0];
    let shown = line.bounding_rect().unwrap().is_some();
    shown.then(|| line.text_content().unwrap())
}

fn control(app: &mut TestApp, key: char) {
    app.press_with(Modifiers::CTRL, Key::Char(key));
}

/// Ask for the note to be deleted, press a button of the dialog and let the
/// dialog go.
fn answer(app: &mut TestApp, name: &str) {
    app.click(&app.by_role("button", "Delete"));
    app.advance_frames(20, 16.0);
    // The question stays about the same note.
    control(app, 'n');
    let button = app.find_by_role("button", name);
    app.click(&button);
    app.advance_frames(20, 16.0);
}

#[test]
fn notes_are_written_searched_and_deleted() {
    let folder = Folder::new();
    let mut app = folder.open();
    assert_eq!(empty(&app).as_deref(), Some("No notes yet."));

    app.click(&app.by_role("button", "New note"));
    app.type_text("Shopping");
    app.press(Key::Enter);
    app.type_text("Milk and bread");
    assert_eq!(empty(&app), None);
    assert_eq!(status(&app), "Saving…");
    assert!(folder.files().is_empty(), "the save waits");
    app.wait_for(|app| status(app) == "Saved");
    assert_eq!(folder.texts(), ["Shopping\nMilk and bread"]);

    control(&mut app, 'n');
    app.type_text("Call Ada");
    assert_eq!(titles(&app), ["Call Ada", "Shopping"]);
    control(&mut app, 's');
    assert_eq!(folder.texts(), ["Shopping\nMilk and bread", "Call Ada"]);

    // The words may stand anywhere in the note, in any order.
    control(&mut app, 'f');
    app.type_text("BREAD shop");
    assert_eq!(titles(&app), ["Shopping"]);
    app.type_text("x");
    assert!(titles(&app).is_empty());
    assert_eq!(empty(&app).as_deref(), Some("No note has these words."));
    app.press(Key::Backspace);

    app.click(&app.by_text("Shopping"));
    let editor = app.by_label("Note");
    let text = || editor.control_value().unwrap().unwrap();
    assert_eq!(text(), "Shopping\nMilk and bread");
    answer(&mut app, "Keep it");
    assert_eq!(folder.files().len(), 2);
    answer(&mut app, "Delete note");
    assert_eq!(folder.texts(), ["Call Ada"]);
    assert_eq!(status(&app), "Deleted");

    // A new note ends the search, or it would not be in the list.
    control(&mut app, 'n');
    assert_eq!(titles(&app), ["New note", "Call Ada"]);
    let search = app.by_role("searchbox", "Search notes");
    assert_eq!(search.control_value().unwrap().as_deref(), Some(""));
    assert!(editor.has_focus().unwrap());
    // It has no file yet, and can be deleted all the same.
    answer(&mut app, "Delete note");
    assert_eq!(text(), "Call Ada");
    answer(&mut app, "Delete note");
    assert!(folder.files().is_empty());
    assert_eq!(empty(&app).as_deref(), Some("No notes yet."));
    assert!(app.find_role("button", "Delete").is_none());
    assert!(app.take_reported_errors().is_empty());
}

#[test]
fn notes_are_there_again_with_the_newest_first() {
    let folder = Folder::new();
    for (name, text) in [
        ("1.txt", "First\n\nwith a second line"),
        ("20.txt", "Second"),
        ("3.txt", ""),
        ("007.txt", "a file of something else"),
        ("todo.txt", "so is this"),
    ] {
        std::fs::write(folder.0.join(name), text).unwrap();
    }
    let mut app = folder.open();
    assert_eq!(titles(&app), ["Second", "New note", "First"]);
    let before = folder.files();
    app.click(&app.by_text("with a second line"));
    app.click(&app.by_label("Note"));
    app.press_with(Modifiers::CTRL, Key::End);
    app.type_text("!");
    // With Caps Lock on.
    control(&mut app, 'S');
    let after = folder.files();
    assert_eq!(after[1].1, "First\n\nwith a second line!");
    assert_eq!((&after[0], &after[2..]), (&before[0], &before[2..]));
}

#[test]
fn undo_does_not_reach_into_another_note() {
    let folder = Folder::new();
    std::fs::write(folder.0.join("1.txt"), "First").unwrap();
    std::fs::write(folder.0.join("2.txt"), "Second").unwrap();
    let mut app = folder.open();
    let editor = app.by_label("Note");
    let text = || editor.control_value().unwrap().unwrap();
    app.click(&editor);
    app.press_with(Modifiers::CTRL, Key::End);
    app.type_text(" one");
    assert_eq!(text(), "Second one");
    app.click(&app.by_text("First"));
    app.click(&editor);
    control(&mut app, 'z');
    assert_eq!(text(), "First");
    control(&mut app, 's');
    assert_eq!(folder.texts(), ["First", "Second one"]);
}

#[test]
fn a_note_that_cannot_be_written_is_kept_and_tried_again() {
    let folder = Folder::new();
    let mut app = folder.open();
    app.click(&app.by_role("button", "New note"));
    app.type_text("Important");
    std::fs::remove_dir(&folder.0).unwrap();
    control(&mut app, 's');
    assert!(status(&app).starts_with("Not saved: "), "{}", status(&app));

    // Another note does not make it forget this one.
    control(&mut app, 'n');
    std::fs::create_dir(&folder.0).unwrap();
    control(&mut app, 's');
    assert_eq!(status(&app), "Saved");
    assert_eq!(folder.texts(), ["Important"]);
}

#[test]
fn the_window_closes_over_a_change_it_could_not_save_only_when_told_twice() {
    let folder = Folder::new();
    let (mut app, notes) = folder.open_notes();
    let close = closing(notes);
    assert_eq!(close(), Close::Allow, "there is nothing to save");
    app.click(&app.by_role("button", "New note"));
    app.type_text("One");
    std::fs::remove_dir(&folder.0).unwrap();
    assert_eq!(close(), Close::Prevent);
    app.advance_frames(1, 16.0);
    assert!(status(&app).starts_with("Not saved: "), "{}", status(&app));
    // Nobody was warned about what is typed after the warning.
    app.type_text(" more");
    assert_eq!(close(), Close::Prevent);
    assert_eq!(close(), Close::Allow);

    std::fs::create_dir(&folder.0).unwrap();
    assert_eq!(close(), Close::Allow);
    assert_eq!(folder.texts(), ["One more"]);
}

#[test]
fn a_new_note_after_the_largest_number_has_a_file_of_its_own() {
    let folder = Folder::new();
    std::fs::write(folder.0.join(format!("{}.txt", u64::MAX)), "Last").unwrap();
    let mut app = folder.open();
    control(&mut app, 'n');
    app.type_text("After it");
    control(&mut app, 's');
    assert_eq!(folder.texts(), ["After it", "Last"]);
}

#[test]
fn a_file_that_is_not_text_is_left_alone() {
    let folder = Folder::new();
    std::fs::write(folder.0.join("5.txt"), [0xff, 0xfe, 0x00]).unwrap();
    std::fs::write(folder.0.join("4.txt"), "Readable").unwrap();
    let app = folder.open();
    assert_eq!(titles(&app), ["Readable"]);
    let status = status(&app);
    assert!(status.starts_with("Could not read "), "{status}");
    assert!(status.contains("5.txt"), "{status}");
    let left = std::fs::read(folder.0.join("5.txt")).unwrap();
    assert_eq!(left, [0xff, 0xfe, 0x00]);
}
