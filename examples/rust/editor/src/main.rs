//! A plain text editor.
//!
//! `cargo run -p editor --features windows -- notes.txt` opens a file. Only
//! the lines in view have elements, so a long file is as fast as a short one.
//! `buffer.rs` holds the text, `history.rs` undo, `surface.rs` draws, and
//! `editor.rs` answers the keys and the pointer.
//!
//! Without a window feature it renders `editor.png`. Set `DIV_SMOKE_EXIT=1`
//! to open the window, print the result and exit, as CI does.

mod buffer;
mod editor;
mod files;
mod history;
mod surface;
#[cfg(test)]
mod tests;

#[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
use div::app::Opened;
use div::prelude::*;
use editor::{Command, Editor};
use files::Files;
use surface::Parts;

/// The window's size in CSS pixels.
const SIZE: (f64, f64) = (960.0, 640.0);
#[cfg(not(any(feature = "linux", feature = "macos", feature = "windows")))]
const WELCOME: &str = "Type here, or open a file.\n";

stylesheet!(sheet, "src/editor.css");

/// What the window and its menu share.
#[derive(Clone)]
struct Session {
    editor: Editor,
    files: Files,
    /// The find bar is open.
    finding: Signal<bool>,
    field: NodeRef,
    question: NodeRef,
}

impl Session {
    fn new(text: &str) -> Self {
        let editor = Editor::new(text);
        let question = create_node_ref();
        Self {
            files: Files::new(editor.clone(), question),
            editor,
            finding: create_signal(false),
            field: create_node_ref(),
            question,
        }
    }

    fn open_find(&self) -> Result<(), Error> {
        self.finding.set(true);
        let Some(field) = self.field.get() else {
            return Ok(());
        };
        if let Some(text) = self.editor.selected_line() {
            field.set_control_value(&text)?;
        }
        field.focus()?;
        field.edit_text(EditCommand::SelectAll)?;
        self.look()
    }

    fn close_find(&self) -> Result<(), Error> {
        self.finding.set(false);
        self.editor.find("")?;
        self.editor.focus()
    }

    /// Find what the field says.
    fn look(&self) -> Result<(), Error> {
        let Some(field) = self.field.get() else {
            return Ok(());
        };
        let query = field.control_value()?.unwrap_or_default();
        self.editor.find(&query)
    }

    fn find_next(&self, backward: bool) -> Result<(), Error> {
        if self.finding.get_untracked() {
            self.editor.find_next(backward)
        } else {
            self.open_find()
        }
    }

    /// An edit command from the menu goes to the field that has the focus.
    #[cfg_attr(
        not(any(feature = "linux", feature = "macos", feature = "windows")),
        allow(dead_code)
    )]
    fn edit(&self, command: Command) -> Result<(), Error> {
        let field = self.field.get();
        let Some(field) = field.filter(|field| matches!(field.has_focus(), Ok(true))) else {
            return self.editor.run(command);
        };
        let selection = field.selection()?.unwrap_or_default();
        let (from, to) = (selection.0.min(selection.1), selection.0.max(selection.1));
        let document = current_document();
        match command {
            Command::Undo => field.edit_text(EditCommand::Undo)?,
            Command::Redo => field.edit_text(EditCommand::Redo)?,
            Command::SelectAll => field.edit_text(EditCommand::SelectAll)?,
            Command::Copy | Command::Cut => {
                let value = field.control_value()?.unwrap_or_default();
                if from < to {
                    document.set_clipboard_text(&value[from..to])?;
                    if command == Command::Cut {
                        field.edit_text(EditCommand::Delete {
                            direction: TextDirection::Backward,
                            unit: TextUnit::Grapheme,
                        })?;
                    }
                }
            }
            Command::Paste => {
                if let Ok(text) = document.clipboard_text() {
                    document.dispatch_text_input(&text)?;
                }
            }
        }
        self.look()
    }

    /// The shortcuts that work wherever the focus is. A native menu takes
    /// its own before they get here.
    fn key_down(&self, event: &Event) -> Result<(), Error> {
        let modifiers = Modifiers(event.modifiers as u32);
        let shift = modifiers.contains(Modifiers::SHIFT);
        let control = modifiers.contains(Modifiers::CTRL) || modifiers.contains(Modifiers::META);
        if event.default_prevented() || modifiers.contains(Modifiers::ALT) {
            return Ok(());
        }
        let result = match event.key() {
            Some(Key::Function(3)) => self.find_next(shift),
            Some(Key::Escape) if self.finding.get_untracked() => self.close_find(),
            Some(Key::Char(letter)) if control => match letter.to_ascii_lowercase() {
                'f' => self.open_find(),
                'n' => {
                    self.files.new_file();
                    Ok(())
                }
                'o' => {
                    self.files.open();
                    Ok(())
                }
                's' if shift => {
                    self.files.save_as(None);
                    Ok(())
                }
                's' => {
                    self.files.save(None);
                    Ok(())
                }
                _ => return Ok(()),
            },
            _ => return Ok(()),
        };
        event.prevent_default();
        result
    }
}

fn find_bar(session: &Session) -> ViewNode {
    let editor = session.editor.clone();
    let act = |action: fn(&Session) -> Result<(), Error>| {
        let session = session.clone();
        move |_: &Event| session.editor.report(action(&session))
    };
    let typed = act(Session::look);
    let previous = act(|it| it.find_next(true));
    let next = act(|it| it.find_next(false));
    let close = act(Session::close_find);
    let enter = {
        let session = session.clone();
        move |event: &Event| {
            if event.key() == Some(Key::Enter) {
                event.prevent_default();
                let shift = Modifiers(event.modifiers as u32).contains(Modifiers::SHIFT);
                session.editor.report(session.find_next(shift));
            }
        }
    };
    let bar = create_node_ref();
    let finding = session.finding;
    let count = move || {
        editor.status.with(|it| match (it.found, it.current) {
            (0, _) => "No matches".to_owned(),
            (found, None) => format!("{found} matches"),
            (found, Some(current)) => format!("{} of {found}", current + 1),
        })
    };
    let view = view! {
        <div class="find" id="find" ref={bar}>
            <input class="find-text" id="find-text" aria-label="Find" ref={session.field}
                   on:input={typed} on:keydown={enter}/>
            <span class="find-count" id="find-count">{count()}</span>
            <button class="button" id="previous" on:click={previous}>"Previous"</button>
            <button class="button" id="next" on:click={next}>"Next"</button>
            <button class="button" id="close-find" on:click={close}>"Close"</button>
        </div>
    };
    let session = session.clone();
    create_effect(move || {
        let shown = finding.get();
        if let Some(bar) = bar.get() {
            let display = if shown { "flex" } else { "none" };
            session.editor.report(bar.set_style("display", display));
        }
    });
    view
}

fn status_bar(session: &Session) -> ViewNode {
    let status = session.editor.status;
    let message = session.editor.message;
    let files = session.files.clone();
    let format = session.files.format;
    view! {
        <footer class="status">
            <span id="file">{format!("{}{}", files.name(), if status.with(|it| it.modified) { " *" } else { "" })}</span>
            <span class="message" id="message" role="status">{message.get()}</span>
            <span id="place">{status.with(|it| format!("Line {}, column {}", it.line, it.column))}</span>
            <span id="lines">{status.with(|it| format!("{} lines", it.lines))}</span>
            <span>{if format.get().crlf { "CRLF" } else { "LF" }}</span>
        </footer>
    }
}

fn unsaved_dialog(session: &Session) -> ViewNode {
    let answer = |save: Option<bool>| {
        let files = session.files.clone();
        move |_: &Event| files.answer(save)
    };
    let files = session.files.clone();
    view! {
        <dialog class="dialog" id="unsaved" ref={session.question}>
            <p class="question">{format!("Save the changes to {}?", files.name())}</p>
            <div class="answers">
                <button class="button main" id="save" on:click={answer(Some(true))}>"Save"</button>
                <button class="button" id="discard" on:click={answer(Some(false))}>"Don't save"</button>
                <button class="button" id="cancel" on:click={answer(None)}>"Cancel"</button>
            </div>
        </dialog>
    }
}

fn application_view(session: Session) -> ViewNode {
    let document = current_document();
    document
        .adopt_stylesheet(&sheet::SHEET)
        .expect("adopt the style sheet");
    let part = create_node_ref;
    let (app, gutter, numbers, scroller) = (part(), part(), part(), part());
    let (content, back, lines, caret, keys) = (part(), part(), part(), part(), part());
    let shortcuts = {
        let session = session.clone();
        move |event: &Event| session.editor.report(session.key_down(event))
    };
    let find = find_bar(&session);
    let status = status_bar(&session);
    let question = unsaved_dialog(&session);
    let view = view! {
        <div class="app" ref={app} on:keydown={shortcuts}>
            {find}
            <div class="code">
                <div class="gutter" ref={gutter} aria-hidden="true">
                    <div class="numbers" ref={numbers}></div>
                </div>
                <div class="scroller" id="scroller" ref={scroller}>
                    <div class="content" ref={content}>
                        <div class="layer" id="marks" ref={back}></div>
                        <div class="layer" id="text" ref={lines}></div>
                        <div class="caret" id="caret" ref={caret}></div>
                        <textarea class="keys" id="keys" aria-label="Text" spellcheck="false"
                                  ref={keys}></textarea>
                    </div>
                </div>
            </div>
            {status}
            {question}
        </div>
    };
    let get = |part: NodeRef| part.get().expect("the view made its elements");
    let parts = Parts {
        app: get(app),
        gutter: get(gutter),
        numbers: get(numbers),
        scroller: get(scroller),
        content: get(content),
        back: get(back),
        lines: get(lines),
        caret: get(caret),
        keys: get(keys),
    };
    let watched = parts.scroller.clone();
    let editor = session.editor.clone();
    editor.report(editor.attach(document.clone(), parts));
    // The first report comes when the window has its size.
    let first = std::cell::Cell::new(true);
    let observer = ResizeObserver::new(&document, move |_, _| {
        editor.report(editor.refresh(false));
        if first.replace(false) {
            editor.report(editor.focus());
        }
    });
    observer.observe(&watched, ResizeObserverBox::ContentBox);
    on_cleanup(move || observer.disconnect());
    view
}

#[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
fn app_menu(session: &Session) -> div::menu::Menu {
    use div::menu::{Accelerator, Key, Menu, MenuItem, Modifiers, Role};
    let item = |label: &str, action: fn(&Session)| {
        let session = session.clone();
        MenuItem::new(label).on_select(move || action(&session))
    };
    let edit = |label: &str, command: Command, on: fn(&editor::Status) -> bool| {
        let status = session.editor.status;
        let session = session.clone();
        MenuItem::new(label)
            .enabled(move || status.with(on) || session.finding.get())
            .on_select({
                let session = session.clone();
                move || session.editor.report(session.edit(command))
            })
    };
    let primary = |key| Accelerator::new(Modifiers::PRIMARY, key);
    let shifted = |key| Accelerator::new(Modifiers::PRIMARY | Modifiers::SHIFT, key);
    Menu::new()
        .submenu("&File", |menu| {
            menu.item(item("&New", |it| it.files.new_file()).accelerator(primary(Key::N)))
                .item(item("&Open...", |it| it.files.open()).accelerator(primary(Key::O)))
                .item(item("&Save", |it| it.files.save(None)).accelerator(primary(Key::S)))
                .item(item("Save &As...", |it| it.files.save_as(None)).accelerator(shifted(Key::S)))
                .separator()
                .role(Role::CloseWindow)
        })
        .submenu("&Edit", |menu| {
            menu.item(edit("&Undo", Command::Undo, |it| it.can_undo))
                .item(edit("&Redo", Command::Redo, |it| it.can_redo))
                .separator()
                .item(edit("Cu&t", Command::Cut, |it| it.selected))
                .item(edit("&Copy", Command::Copy, |it| it.selected))
                .item(edit("&Paste", Command::Paste, |_| true))
                .item(edit("Select &All", Command::SelectAll, |_| true))
                .separator()
                .item(
                    item("&Find...", |it| it.editor.report(it.open_find()))
                        .accelerator(primary(Key::F)),
                )
                .item(
                    item("Find &Next", |it| it.editor.report(it.find_next(false)))
                        .accelerator(Accelerator::new(Modifiers::NONE, Key::Function(3))),
                )
        })
}

#[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
fn main() -> Result<(), Error> {
    let session = Session::new("");
    let menu = session.clone();
    let closing = session.clone();
    let opening = session.clone();
    let window = WindowSpec::new("main")
        .title("Editor")
        .size(SIZE.0, SIZE.1)
        .on_close_requested(move || {
            if !closing.editor.status.with_untracked(|it| it.modified) {
                return Close::Allow;
            }
            if let Some(window) = div::window::current() {
                closing.files.leave(move || window.close());
            }
            Close::Prevent
        });
    App::new("build.div.examples.editor")
        .name("Editor")
        .menu(move || app_menu(&menu))
        // macOS: a file opened in the Finder. Elsewhere it is an argument.
        .on_open(move |opened| {
            if let Some(Opened::File(path)) = opened.into_iter().next() {
                let files = opening.files.clone();
                opening.files.leave(move || files.open_path(path.clone()));
            }
        })
        .window(window, move || {
            if let Some(path) = std::env::args_os().nth(1) {
                session.files.open_path(path.into());
            }
            if let Some(window) = div::window::current() {
                let (files, status) = (session.files.clone(), session.editor.status);
                create_effect(move || {
                    let mark = if status.with(|it| it.modified) {
                        "*"
                    } else {
                        ""
                    };
                    window.set_title(format!("{mark}{} - Editor", files.name()));
                });
            }
            if std::env::var_os("DIV_SMOKE_EXIT").is_some() {
                println!("editor: started");
                div::app::exit();
            }
            application_view(session.clone())
        })
        .run()
}

#[cfg(not(any(feature = "linux", feature = "macos", feature = "windows")))]
fn main() -> Result<(), Error> {
    let mut app = HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0)?)?;
    let session = Session::new(WELCOME);
    if let Some(path) = std::env::args_os().nth(1) {
        session.files.open_path(path.into());
    }
    app.mount(|| application_view(session))?;
    app.run_until_idle()?;
    app.advance_frame(16.0)?;
    app.render_png_to(32.0, "editor.png")?;
    println!("Rendered editor.png");
    Ok(())
}
