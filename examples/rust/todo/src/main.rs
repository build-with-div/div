//! Todo list: a form, a keyed list and a style sheet.
//!
//! `For` keeps one row per item, so ticking, adding or removing an item
//! touches only its own row. The rules are in `todo.css`.

// A release build with a window opens no console on Windows.
#![cfg_attr(
    all(feature = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

use div::StylePreset;
use div::prelude::*;
use div_components::register_fonts;

mod removal;

stylesheet!(styles, "src/todo.css");

const SIZE: (f64, f64) = (560.0, 560.0);

#[derive(Clone)]
struct Item {
    id: u32,
    title: String,
    done: Signal<bool>,
}

impl Item {
    fn new(id: u32, title: impl Into<String>, done: bool) -> Self {
        Self {
            id,
            title: title.into(),
            done: create_signal(done),
        }
    }
}

fn todo_app() -> ViewNode {
    let document = current_document();
    register_fonts(&document).expect("the bundled fonts are valid");
    document
        .adopt_stylesheet(&styles::SHEET)
        .expect("the style sheet applies");
    let items = create_signal(vec![
        Item::new(1, "Learn Rust", true),
        Item::new(2, "Build with Div", false),
        Item::new(3, "Ship to production", false),
    ]);
    let next_id = create_signal(4);
    let draft = create_signal(String::new());
    let add = move |event: &Event| {
        event.prevent_default();
        let title = draft.get().trim().to_owned();
        if title.is_empty() {
            return;
        }
        items.update(|items| items.push(Item::new(next_id.get(), title, false)));
        next_id.update(|id| *id += 1);
        draft.set(String::new());
    };
    let typed = move |event: &Event| {
        if let Some(Ok(Some(text))) = event.target().map(|field| field.control_value()) {
            draft.set(text);
        }
    };
    let rows = For(
        move || items.get(),
        |item| item.id,
        move |item| row(item, items),
    );
    view! {
        <main>
            <h1>"Todo"</h1>
            <form on:submit={add}>
                <input id="title" aria-label="New item" placeholder="What needs doing?"
                    prop:value={draft.get()} on:input={typed} />
                <button id="add" disabled={draft.with(|text| text.trim().is_empty())}>"Add"</button>
            </form>
            <ul>{rows}</ul>
            <p id="left" role="status">{left(&items.get())}</p>
        </main>
    }
}

fn row(item: Item, items: Signal<Vec<Item>>) -> ViewNode {
    let Item { id, title, done } = item;
    let remove = format!("Remove {title}");
    view! {
        <li class:done={done.get()}>
            <label>
                <input type="checkbox" prop:checked={done.get()}
                    on:change={move |_| done.update(|done| *done = !*done)} />
                <span>{title}</span>
            </label>
            <button class="remove" id={format!("remove-{id}")} aria-label={remove}
                on:click={move |_| removal::remove(items, id)}>
                "Remove"
            </button>
        </li>
    }
}

fn left(items: &[Item]) -> String {
    match items.iter().filter(|item| !item.done.get()).count() {
        0 => "All done".to_owned(),
        1 => "1 item left".to_owned(),
        count => format!("{count} items left"),
    }
}

#[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
fn main() -> Result<(), Error> {
    App::builder()
        .title("Todo")
        .size(LogicalSize::new(SIZE.0, SIZE.1))
        .style_preset(StylePreset::BROWSER)
        .build()?
        .run(todo_app)
}

#[cfg(not(any(feature = "linux", feature = "macos", feature = "windows")))]
fn main() -> Result<(), Error> {
    for (scheme, path) in [
        (div::ColorScheme::Light, "todo-light.png"),
        (div::ColorScheme::Dark, "todo-dark.png"),
    ] {
        let mut app = HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0)?)?;
        app.document().set_style_preset(StylePreset::BROWSER)?;
        app.document().set_color_scheme(scheme)?;
        app.mount(todo_app)?;
        app.render_png_to(0.0, path)?;
        println!("Rendered {path}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    include!("focus_tests.rs");
    include!("list_tests.rs");
    use div::testing::TestApp;

    fn ui() -> TestApp {
        TestApp::new(LogicalSize::new(SIZE.0, SIZE.1))
            .style_preset(StylePreset::BROWSER)
            .mount(todo_app)
    }

    #[test]
    fn a_typed_item_is_added_and_the_field_empties() {
        let mut ui = ui();
        let title = ui.by_id("title");
        ui.click(&title);
        ui.type_text("Water the plants");
        ui.press(Key::Enter);
        ui.find_by_text("Water the plants");
        ui.find_by_text("3 items left");
        assert_eq!(title.control_value().unwrap().as_deref(), Some(""));
    }

    #[test]
    fn ticking_and_removing_items_updates_the_count() {
        let mut ui = ui();
        ui.click(&ui.by_text("Build with Div"));
        ui.find_by_text("1 item left");
        let remove = ui.document().elements_with_class("remove").unwrap();
        ui.click(&remove[2]);
        ui.find_by_text("All done");
        assert!(ui.find_text("Ship to production").is_none());
    }
}
