//! The short code fragments written inline in the docs pages, each in a
//! function so that it compiles against the checked-out `divui`. The page each
//! comes from is named above it. `crates/divui/tests/site_pages.rs` compiles
//! this file and fails when a page has a sample that is not in it: change both
//! together. rustfmt leaves some functions alone, because the page keeps its
//! comments beside the code or its line breaks.
#![allow(non_snake_case, unused_variables, clippy::let_unit_value)]

use div::app::Opened;
use div::menu::{Menu, MenuItem};
use div::prelude::*;
use div::testing::{TestApp, TrayClick};
use div::{AppSpec, Image, StylePreset};
use std::path::{Path, PathBuf};

// docs/concepts/views.mdx
#[component]
fn Stat(label: String, value: String) -> ViewNode {
    view! {
        <div style:padding="12px 16px" style:border="1px solid #e4e4e7">
            <div style:color="#71717a">{label}</div>
            <div style:font-size="24px">{value}</div>
        </div>
    }
}

fn views_component_calls() -> Vec<ViewNode> {
    vec![
        view! { <Stat label={"Uptime".to_string()} value={"99.98%".to_string()} /> },
        Stat(StatProps {
            label: "Uptime".into(),
            value: "99.98%".into(),
        }),
    ]
}

fn views_for(todos: Signal<Vec<String>>) -> ViewNode {
    view! {
        <ul>
            {For(
                move || todos.get(),        // the items
                |todo| todo.clone(),        // a key per item
                |todo| view! { <li>{todo.clone()}</li> },
            )}
        </ul>
    }
}

fn views_conditional_text(done: Signal<bool>) -> ViewNode {
    view! { <span>{if done.get() { "Done" } else { "Pending" }}</span> }
}

// docs/concepts/elements.mdx
fn elements_ref() -> ViewNode {
    let field = create_node_ref();
    view! {
        <input ref={field} placeholder="Search" />
        <button on:click=move |_| {
            if let Some(input) = field.get() { input.focus().unwrap(); }
        }>"Search"</button>
    }
}

#[component]
fn Slot(child: ViewNode) -> ViewNode {
    child
}

#[rustfmt::skip]
fn elements_handle() -> ViewNode {
    let field = view! { <input placeholder="Search" /> };
    if let ViewNode::Element(input) = &field {
        input.set_accessibility_label("Search").unwrap();
    }
    view! { <div><Slot child={field} /></div> }
}

fn elements_attributes(
    busy: bool,
    left: Signal<u32>,
    open: Signal<bool>,
    chosen: Signal<u32>,
    id: u32,
) -> ViewNode {
    view! {
        <button
            disabled={busy}
            title={move || format!("{} left", left.get())}
            aria-expanded={open.get()}
            class="row" class:selected={move || chosen.get() == id}
        />
    }
}

fn elements_role() -> ViewNode {
    let on = create_signal(false);
    view! {
        <div role="switch" tabindex="0" aria-checked={on.get()} aria-label="Wi-Fi" />
    }
}

// docs/concepts/styling.mdx
fn styling_literal() -> ViewNode {
    view! { <div style:padding="12px 16px" style:border="1px solid #e4e4e7" /> }
}

fn styling_setters(element: &Element) {
    element.set_width(LengthValue::px(200.0)).unwrap();
    element.set_background_color(Color::WHITE).unwrap();
}

// docs/concepts/text-and-fonts.mdx
fn text_format(done: Signal<u32>, total: Signal<u32>) -> ViewNode {
    view! { <p>{format!("{} of {} done", done.get(), total.get())}</p> }
}

// docs/concepts/events-and-state.mdx
#[rustfmt::skip]
fn events_signals() {
    let count = create_signal(0);   // Signal<i32>, a Copy handle
    count.get();                    // read (and subscribe, when inside a view or effect)
    count.set(5);                   // replace
    count.update(|n| *n += 1);      // change in place
}

fn events_effect(meter: Element, progress: Signal<f64>) {
    create_effect(move || {
        meter
            .set_attribute("value", &format!("{:.2}", progress.get()))
            .unwrap();
    });
}

fn events_memo_and_batch(count: Signal<i32>, items: Signal<Vec<i32>>) {
    let doubled = create_memo(move || count.get() * 2);
    batch(|| {
        count.set(1);
        items.set(vec![]);
    });
}

// docs/concepts/events-and-state.mdx and elements/input.mdx
fn events_input(draft: Signal<String>) -> ViewNode {
    view! {
        <input on:input={move |event: &Event| {
            let input = event.target().expect("input");
            draft.set(input.control_value().ok().flatten().unwrap_or_default());
        }} />
    }
}

fn events_for(todos: Signal<Vec<String>>) -> ViewNode {
    view! {
        <ul>
            {For(move || todos.get(), |todo| todo.clone(), |todo| view! { <li>{todo.clone()}</li> })}
        </ul>
    }
}

// docs/concepts/events-and-state.mdx and elements/span.mdx
fn link() -> ViewNode {
    view! {
        <a href="https://div.build" on:click=|_| { let _ = div::shell::open_url("https://div.build"); }>"Website"</a>
    }
}

fn events_into_view(load_more: impl Fn() + 'static) -> ViewNode {
    let observer = IntersectionObserver::new(
        &current_document(),
        IntersectionObserverInit {
            root_margin: "200px".into(),
            ..Default::default()
        },
        move |entries, _| {
            if entries.iter().any(|entry| entry.is_intersecting) {
                load_more();
            }
        },
    )
    .unwrap();
    let watched = observer.clone();
    on_cleanup(move || observer.disconnect());

    view! {
        <main>
            // the rows
            <div ref={move |end: &Element| watched.observe(end)} style="height:1px"></div>
        </main>
    }
}

struct Picked {
    color: u32,
}

fn events_of_your_own(
    document: &Document,
    swatch: Element,
    panel: Element,
    color: u32,
) -> Result<(), Error> {
    let event = Event::new("picked", true, false).with_detail(Picked { color });
    document.dispatch_event(&swatch, &event)?;

    panel.on("picked", |event| {
        if let Some(picked) = event.detail::<Picked>() {
            println!("{:x}", picked.color);
        }
    })?;
    Ok(())
}

fn events_window(document: &Document, paused: Signal<bool>) -> Result<(), Error> {
    document.on("blur", move |_| paused.set(true))?;
    document.on("focus", move |_| paused.set(false))?;
    Ok(())
}

// docs/services/desktop.mdx
fn desktop_open(path: PathBuf) -> Result<(), Error> {
    div::shell::open_url("https://div.build")?;
    div::shell::reveal(&path)?;
    Ok(())
}

fn desktop_opened(open_note: fn(&Path), follow: fn(&str)) -> AppSpec {
    App::new("dev.example.notes").on_open(move |opened| {
        for item in opened {
            match item {
                Opened::File(path) => open_note(&path),
                Opened::Link(link) => follow(&link),
                _ => {}
            }
        }
    })
}

fn desktop_folders(text: &str) -> Result<(), Box<dyn std::error::Error>> {
    let folders = div::paths::current()?;
    folders.create()?;
    std::fs::write(folders.data.join("notes.json"), text)?;
    Ok(())
}

// docs/services/images.mdx
fn images_show(path: &Path) -> Result<ViewNode, Error> {
    let logo = Image::from_bytes(include_bytes!("../../assets/landscape.png"))?;
    let photo = Image::from_file(path)?;

    Ok(view! {
        <img src={logo} alt="Example" />
        <img src={photo} width="320" alt="" />
    })
}

fn images_signal() -> ViewNode {
    let picture = create_signal(None::<Image>);
    view! { <img src={picture} alt="" /> }
}

fn images_file(folder: &Path, ready: Signal<bool>, failed: Signal<bool>) -> ViewNode {
    let picture = folder.join("photo.png");
    view! {
        <img src={picture} alt="A photo"
            on:load={move |_| ready.set(true)}
            on:error={move |_| failed.set(true)} />
    }
}

#[rustfmt::skip]
fn images_provider(document: &Document, assets: PathBuf) -> Result<ViewNode, Error> {
    document.set_resource_provider(move |name| std::fs::read(assets.join(name)).ok())?;
    Ok(view! { <img src="logo.png" alt="" /> })
}

fn images_icon() -> Result<AppSpec, Error> {
    Ok(
        App::new("dev.example.notes").icon(Image::from_bytes(include_bytes!(
            "../../assets/landscape.png"
        ))?),
    )
}

// docs/services/menus.mdx
fn menus_context(row: &Element, renaming: Signal<bool>, locked: Signal<bool>) -> Result<(), Error> {
    row.set_context_menu(move || {
        Menu::new()
            .item(MenuItem::new("&Rename").on_select(move || renaming.set(true)))
            .item(MenuItem::new("&Delete").enabled(move || !locked.get()))
    })?;
    Ok(())
}

// elements/index.mdx
fn preset() -> AppSpec {
    App::new("dev.example.notes").style_preset(StylePreset::BROWSER)
}

// elements/button.mdx
fn button_click(count: Signal<i32>) -> ViewNode {
    view! {
        <button on:click={move |_| count.set(count.get() + 1)}>"Add one"</button>
    }
}

// elements/details.mdx
fn details_group() -> ViewNode {
    view! {
        <main>
            <details name="settings" open=true>
                <summary>"General"</summary>
                "Language and theme."
            </details>
            <details name="settings">
                <summary>"Network"</summary>
                "Proxy and limits."
            </details>
        </main>
    }
}

fn details_toggle(expanded: Signal<bool>) -> ViewNode {
    view! {
        <details on:toggle={move |event: &Event| {
            let details = event.target().expect("details");
            expanded.set(details.is_open().unwrap_or(false));
        }}>
            <summary>"More"</summary>
        </details>
    }
}

// elements/dialog.mdx
#[rustfmt::skip]
fn dialog(answer: Signal<String>) -> ViewNode {
    let dialog = create_node_ref();
    view! {
        <button on:click={move |_| dialog.get().unwrap().show_modal().unwrap()}>"Delete…"</button>
        <dialog ref={dialog} aria-label="Delete the file?" on:close={move |event: &Event| {
            let dialog = event.target().expect("the dialog");
            answer.set(dialog.return_value().unwrap_or_default());
        }}>
            <form method="dialog">
                <p>"Delete the file?"</p>
                <button value="cancel">"Keep it"</button>
                <button value="delete">"Delete"</button>
            </form>
        </dialog>
    }
}

// elements/div.mdx
fn div_heading_and_rule() -> ViewNode {
    view! {
        <h1 style:font-size="28px" style:font-weight="700" style:margin="0 0 8px">"Settings"</h1>
        <hr style:border-top="1px solid #e4e4e7" style:margin="16px 0" />
    }
}

// elements/input.mdx
fn input_follows(draft: Signal<String>) -> ViewNode {
    view! { <input prop:value={draft.get()} /> }
}

// docs/services/testing.mdx
fn testing_a_form(app: &mut TestApp) {
    app.click(&app.by_label("Email"));
    app.type_text("me@example.org");
    app.click(&app.by_role("button", "Sign up"));
}

#[rustfmt::skip]
fn testing_a_file_dialog(app: &mut TestApp) {
    app.answer_file_dialog(["notes.txt"]);  // or app.cancel_file_dialog()
    app.click(&app.by_role("button", "Open"));
}

fn testing_a_tray_icon(app: &mut TestApp) {
    let tray = app.trays().remove(0);
    assert_eq!(tray.tooltip, "Notes");
    assert_eq!(tray.menu()[..3], ["Open Notes", "[ ] Mute", "---"]);
    app.click_tray(&tray, TrayClick::Primary);
    app.choose_tray_item(&tray, "Mute");
}

// docs/services/notifications.mdx
#[rustfmt::skip]
fn testing_a_notification(app: &mut TestApp) {
    app.click(&app.by_role("button", "Notify me"));
    let shown = app.notifications();
    assert_eq!(shown[0].title(), "New mail");
    app.click_notification(&shown[0]);    // or app.dismiss_notification(…)
}

// docs/services/clipboard.mdx
#[rustfmt::skip]
mod clipboard_events {
    use div::prelude::*;

    fn listen(list: &Element) -> Result<(), div::Error> {
        list.on("copy", |event| {
            let Some(data) = event.clipboard_data() else { return };
            data.set_data("text/plain", "Milk, bread");
            data.set_data("text/html", "<ul><li>Milk</li><li>Bread</li></ul>");
            data.set_data("application/x-shopping", "[1, 2]");
            event.prevent_default();
        })?;
        list.on("paste", |event| {
            let Some(data) = event.clipboard_data() else { return };
            let html = div::clipboard::clean_html(&data.get_data("text/html"));
            println!("pasted {html}");
            event.prevent_default();
        })?;
        Ok(())
    }
}

// docs/troubleshooting.mdx
fn drawing_choice() -> (AppSpec, div::AppBuilder) {
    let drawing = if std::env::args_os().skip(1).any(|arg| arg == "--processor") {
        div::BackendPreference::Software
    } else {
        div::BackendPreference::Auto
    };
    (
        App::new("dev.example.notes").backend(drawing),
        App::builder().backend(drawing),
    )
}

// elements/form.mdx
fn form_output(percent: Signal<String>) -> ViewNode {
    view! {
        <form>
            <input type="range" on:input={move |event: &Event| {
                let field = event.target().expect("the field");
                percent.set(field.control_value().ok().flatten().unwrap_or_default());
            }} />
            <output>{percent.get()}</output>
        </form>
    }
}

// elements/img.mdx
fn image_density() -> ViewNode {
    view! { <img src="logo.png" srcset="logo@2x.png 2x" alt="Div" /> }
}

fn image_widths() -> ViewNode {
    view! {
        <img
            srcset="lake-480.jpg 480w, lake-960.jpg 960w, lake-1920.jpg 1920w"
            sizes="(max-width: 700px) 100vw, 640px"
            src="lake-960.jpg"
            alt="A lake"
        />
    }
}

fn image_picture() -> ViewNode {
    view! {
        <picture>
            <source media="(prefers-color-scheme: dark)" srcset="chart-dark.png" />
            <img src="chart.png" alt="Sales by month" />
        </picture>
    }
}

// elements/meter-progress.mdx
fn progress(done: Signal<f64>) -> ViewNode {
    view! { <progress value={done.get()} max="100"></progress> }
}

fn meter_update(element: &Element, fraction: f64) -> Result<(), Error> {
    element.set_attribute("value", &format!("{:.2}", fraction))?;
    Ok(())
}

// elements/span.mdx
fn label() -> ViewNode {
    view! {
        <label for="email">"Email"</label>
        <input id="email" type="email" />
    }
}

// guides/forms.mdx
mod field_menu {
    use div::{Document, FieldMenu, FieldMenuCommand};

    fn configure(document: &Document) {
        document.set_field_menu(
            FieldMenu::new()
                .label(FieldMenuCommand::SelectAll, "Select everything")
                .item("Help", |_| println!("Press Ctrl+Z to undo an edit.")),
        );
    }
}

// reference/selectors.mdx
fn pseudo_placeholder(input: &Element) {
    let style = Style::default().color(Color::from_hex(0x71717a, false));
    input
        .set_pseudo_style(PseudoStyleTarget::Placeholder, &style)
        .unwrap();
}
