//! A list of notes, a multiline editor and an explicit Save action.

use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use div::prelude::*;
use div::stylesheet;

stylesheet!(notes_style {
    .notes { display: flex; flex-direction: column; gap: 12px; padding: 16px }
    .notes form { display: flex; flex-direction: column; gap: 12px }
    .actions { display: flex; gap: 8px }
    .editor { display: flex; gap: 12px }
    .list { display: flex; flex-direction: column; gap: 4px; width: 110px }
    .body { flex: 1; min-height: 180px; padding: 8px; border: 1px solid gray }
});

#[derive(Clone)]
struct Notes {
    folder: Rc<Path>,
    ids: Signal<Vec<u32>>,
    selected: Signal<Option<u32>>,
    draft: Signal<String>,
    status: Signal<String>,
}

impl Notes {
    fn open(folder: PathBuf) -> io::Result<Self> {
        std::fs::create_dir_all(&folder)?;
        let mut ids = Vec::new();
        for file in std::fs::read_dir(&folder)? {
            let file = file?;
            if !file.file_type()?.is_file() {
                continue;
            }
            if let Some(id) = file.file_name().to_str().and_then(note_id) {
                ids.push(id);
            }
        }
        ids.sort_unstable();
        let first = ids.first().copied();
        let draft = first.map(|id| std::fs::read_to_string(note_path(&folder, id)));
        Ok(Self {
            folder: Rc::from(folder),
            ids: create_signal(ids),
            selected: create_signal(first),
            draft: create_signal(draft.transpose()?.unwrap_or_default()),
            status: create_signal(String::new()),
        })
    }

    fn select(&self, id: u32) {
        match std::fs::read_to_string(note_path(&self.folder, id)) {
            Ok(text) => {
                self.selected.set(Some(id));
                self.draft.set(text);
                self.status.set(String::new());
            }
            Err(error) => self.status.set(format!("Open failed: {error}")),
        }
    }

    fn add(&self) {
        let last = self.ids.with(|ids| ids.last().copied().unwrap_or(0));
        let Some(id) = last.checked_add(1) else {
            self.status.set("No more note numbers.".into());
            return;
        };
        match std::fs::File::create_new(note_path(&self.folder, id)) {
            Ok(_) => {
                self.ids.update(|ids| ids.push(id));
                self.select(id);
            }
            Err(error) => self.status.set(format!("New note failed: {error}")),
        }
    }

    fn save(&self) {
        let Some(id) = self.selected.get() else {
            self.status.set("Create a note first.".into());
            return;
        };
        let message = match std::fs::write(note_path(&self.folder, id), self.draft.get()) {
            Ok(()) => "Saved.".into(),
            Err(error) => format!("Save failed: {error}"),
        };
        self.status.set(message);
    }
}

fn note_id(filename: &str) -> Option<u32> {
    let text = filename.strip_suffix(".txt")?;
    let id: u32 = text.parse().ok()?;
    (text == id.to_string()).then_some(id)
}

fn note_path(folder: &Path, id: u32) -> PathBuf {
    folder.join(format!("{id}.txt"))
}

fn editor(notes: Notes) -> ViewNode {
    current_document()
        .adopt_stylesheet(&notes_style::SHEET)
        .expect("valid stylesheet");

    let Notes {
        ids,
        selected,
        draft,
        status,
        ..
    } = notes.clone();
    let add = notes.clone();
    let save = notes.clone();
    let input = move |event: &Event| {
        let textarea = event.target().expect("the editor has a target");
        draft.set(textarea.control_value().unwrap().unwrap_or_default());
    };

    view! {
        <main class="notes">
            <form on:submit={move |event| { event.prevent_default(); save.save(); }}>
                <div class="actions">
                    <button id="new" type="button" on:click={move |_| add.add()}>"New note"</button>
                    <button id="save" type="submit">"Save"</button>
                </div>
                <div class="editor">
                    <div class="list">
                        {For(move || ids.get(), |id| *id, move |id| {
                            let notes = notes.clone();
                            view! {
                                <button type="button" id={format!("note-{id}")}
                                    on:click={move |_| notes.select(id)}>
                                    {format!("Note {id}")}
                                </button>
                            }
                        })}
                    </div>
                    <textarea id="draft" class="body" aria-label="Note body"
                        disabled={selected.get().is_none()} prop:value={draft.get()} on:input={input} />
                </div>
            </form>
            <p id="status" role="status">{status.get()}</p>
        </main>
    }
}

// Unit tests use the same editor without a native menu or window. The Windows
// desktop CI job also compiles this entry point with divui's menu feature.
#[cfg(any(not(test), feature = "menu"))]
fn main() -> Result<(), Error> {
    use div::menu::{Accelerator, Key, Menu, MenuItem, Modifiers};

    const APP_ID: &str = "dev.example.notes";
    let notes = Notes::open(div::paths::of(APP_ID)?.data.join("notes"))?;
    let menu = notes.clone();
    App::new(APP_ID)
        .name("Notes")
        // Buttons and the field look as in a browser.
        .style_preset(div::StylePreset::BROWSER)
        .menu(move || {
            let save = menu.clone();
            Menu::new().submenu("&File", |items| {
                items.item(
                    MenuItem::new("&Save")
                        .accelerator(Accelerator::new(Modifiers::PRIMARY, Key::S))
                        .on_select(move || save.save()),
                )
            })
        })
        .window(
            WindowSpec::new("main").title("Notes").size(620.0, 360.0),
            move || editor(notes.clone()),
        )
        .run()
}

#[cfg(test)]
#[test]
fn save_and_reopen_a_note() {
    use div::testing::TestApp;
    use std::time::{SystemTime, UNIX_EPOCH};

    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let folder =
        std::env::temp_dir().join(format!("div-guide-notes-{}-{nonce}", std::process::id()));
    let size = LogicalSize::new(620.0, 360.0);
    let notes = Notes::open(folder.clone()).unwrap();
    let mut app = TestApp::new(size).mount(move || editor(notes));
    assert!(app.find_id("note-1").is_none());
    app.click(&app.by_id("new"));
    app.click(&app.by_id("draft"));
    app.type_text("Buy tea");
    assert_eq!(std::fs::read_to_string(note_path(&folder, 1)).unwrap(), "");
    app.click(&app.by_id("save"));
    assert_eq!(app.by_id("status").text_content().unwrap(), "Saved.");
    assert_eq!(
        std::fs::read_to_string(note_path(&folder, 1)).unwrap(),
        "Buy tea"
    );
    drop(app);

    let notes = Notes::open(folder).unwrap();
    let app = TestApp::new(size).mount(move || editor(notes));
    assert!(app.find_id("note-1").is_some());
    assert_eq!(
        app.by_id("draft").control_value().unwrap().as_deref(),
        Some("Buy tea")
    );
}
