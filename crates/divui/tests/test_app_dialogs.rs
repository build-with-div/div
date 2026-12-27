//! File dialogs in a test: `TestApp::answer_file_dialog` gives the choice, and
//! no native dialog opens.

#![cfg(all(
    feature = "testing",
    feature = "dialog",
    any(target_os = "linux", target_os = "windows")
))]

use div::prelude::*;
use div::task::spawn_local;
use div::testing::{DialogKind, FileFilter, TestApp};
use div::{dialog, HeadlessApp, StylePreset};
use std::path::PathBuf;

/// Buttons that show each kind of dialog, and what came of it.
fn buttons() -> TestApp {
    let result = create_signal(String::from("-"));
    let one = move |dialog: dialog::FileDialog| {
        let chosen = dialog.pick();
        spawn_local(async move {
            result.set(match chosen.await {
                Ok(Some(path)) => path.display().to_string(),
                Ok(None) => "cancelled".to_owned(),
                Err(error) => format!("error: {error}"),
            });
        })
        .detach();
    };
    let several = move |_: &Event| {
        spawn_local(async move {
            let chosen = dialog::pick_folder().pick_many().await.unwrap();
            result.set(format!("{} folders", chosen.len()));
        })
        .detach();
    };
    let open = move |_: &Event| {
        one(dialog::open_file()
            .title("Open notes")
            .directory("notes")
            .filter("Text", &["txt", "md"]))
    };
    let save = move |_: &Event| one(dialog::save_file().file_name("note.txt"));
    TestApp::new(LogicalSize::new(400.0, 300.0)).mount(move || {
        view! {
            <div>
                <button on:click={open}>"Open"</button>
                <button on:click={save}>"Save"</button>
                <button on:click={several}>"Folders"</button>
                <p id="result">{result.get()}</p>
            </div>
        }
    })
}

fn press(app: &mut TestApp, name: &str) -> String {
    app.click(&app.by_role("button", name));
    app.run_until_idle();
    app.by_id("result").text_content().unwrap()
}

#[test]
fn prepared_answers_go_to_the_dialogs_in_order() {
    let mut app = buttons();
    app.answer_file_dialog(["a.txt"]);
    app.cancel_file_dialog();
    app.answer_file_dialog([PathBuf::from("one"), PathBuf::from("two")]);
    assert_eq!(press(&mut app, "Open"), "a.txt");
    assert_eq!(press(&mut app, "Save"), "cancelled");
    assert_eq!(press(&mut app, "Folders"), "2 folders");

    let asked = app.take_file_dialogs();
    let kinds: Vec<_> = asked.iter().map(|asked| asked.kind).collect();
    assert_eq!(
        kinds,
        [DialogKind::Open, DialogKind::Save, DialogKind::Folder]
    );
    assert_eq!(asked[0].title.as_deref(), Some("Open notes"));
    assert_eq!(asked[0].directory, Some(PathBuf::from("notes")));
    assert_eq!(
        asked[0].filters,
        [FileFilter {
            name: "Text".to_owned(),
            extensions: vec!["txt".to_owned(), "md".to_owned()],
        }]
    );
    assert_eq!(asked[1].file_name.as_deref(), Some("note.txt"));
    assert_eq!(
        asked.iter().map(|asked| asked.multiple).collect::<Vec<_>>(),
        [false, false, true]
    );
    assert!(app.take_file_dialogs().is_empty());
}

#[test]
fn a_dialog_without_a_fitting_answer_is_an_error() {
    let mut app = buttons();
    let result = press(&mut app, "Open");
    assert!(
        result.contains("prepare its answer with TestApp::answer_file_dialog"),
        "{result}"
    );
    // It is recorded all the same.
    assert_eq!(app.take_file_dialogs().len(), 1);
    app.answer_file_dialog(["a", "b"]);
    let result = press(&mut app, "Open");
    assert!(result.contains("chooses one item"), "{result}");
}

#[test]
fn an_answer_does_not_outlive_its_app() {
    let mut app = buttons();
    app.answer_file_dialog(["left over"]);
    drop(app);
    let mut app = buttons();
    assert!(press(&mut app, "Open").starts_with("error"));
    // An app without the test helpers shows no dialog either.
    drop(app);
    let mut headless =
        HeadlessApp::new(ViewportMetrics::from_logical_size(10.0, 10.0, 1.0).unwrap()).unwrap();
    let failed = create_signal(false);
    spawn_local(async move { failed.set(dialog::open_file().pick().await.is_err()) }).detach();
    headless.run_until_idle().unwrap();
    assert!(failed.get());
}

#[test]
fn a_file_input_takes_the_prepared_files() {
    let changes = create_signal(0);
    let app = TestApp::new(LogicalSize::new(400.0, 300.0));
    // The preset gives the field its size.
    let mut app = app.style_preset(StylePreset::BROWSER).mount(move || {
        view! {
            <div>
                <label for="photo">"Photo"</label>
                <input id="photo" type="file" accept=".png"
                    on:change={move |_| changes.set(changes.get() + 1)} />
            </div>
        }
    });
    let photo = app.by_label("Photo");
    app.answer_file_dialog(["cat.png"]);
    app.click(&photo);
    app.run_until_idle();
    assert_eq!(photo.files().unwrap(), [PathBuf::from("cat.png")]);
    assert_eq!(changes.get(), 1);
    let asked = app.take_file_dialogs();
    assert_eq!(asked[0].filters[0].extensions, ["png"]);

    // Without an answer the choice stays open, as before.
    app.click(&photo);
    app.run_until_idle();
    assert_eq!(photo.files().unwrap(), [PathBuf::from("cat.png")]);
    assert!(app.take_file_dialogs().is_empty());
}
