//! The window: a toolbar, the text on the left, its page on the right, and a
//! bar with the status.

use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;

use div::prelude::*;
use div::{create_node_ref, stylesheet, EditCommand, NodeRef, RangeSelectionMode};
use div::{ScrollIntoViewOptions, TextDirection, TextUnit};
use div_components::register_fonts;

use crate::edit::{self, Edit};
use crate::files;
use crate::markdown::Task;
use crate::preview::Preview;
use crate::sync;
use crate::view::{self, page, View};

stylesheet!(app_sheet, "src/app.css");
stylesheet!(markdown_sheet, "src/markdown.css");

/// The text a new window starts with.
pub const WELCOME: &str = include_str!("welcome.md");

#[derive(Clone, Copy, PartialEq)]
pub enum Panes {
    Write,
    Split,
    Read,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Theme {
    System,
    Light,
    Dark,
}

/// What waits for an answer about unsaved changes.
#[derive(Clone, Copy, PartialEq)]
pub enum Pending {
    New,
    Open,
    Close,
}

#[derive(Clone, Copy)]
pub struct State {
    pub source: Signal<String>,
    /// The text as it is on disk.
    pub saved: Signal<String>,
    pub path: Signal<Option<PathBuf>>,
    pub status: Signal<String>,
    pub pending: Signal<Option<Pending>>,
    /// Whether the file has `\r\n` line endings; a text area has `\n`.
    pub crlf: Signal<bool>,
    panes: Signal<Panes>,
    theme: Signal<Theme>,
    words: Signal<usize>,
    tasks: Signal<Vec<Task>>,
    editor: NodeRef,
    release_tab: Signal<bool>,
    pane: NodeRef,
    ruler: NodeRef,
    preview: Signal<Option<Rc<Preview>>>,
}

impl State {
    pub fn new(theme: Theme) -> Self {
        Self {
            source: create_signal(WELCOME.replace('\r', "")),
            saved: create_signal(WELCOME.replace('\r', "")),
            path: create_signal(None),
            status: create_signal(String::new()),
            pending: create_signal(None),
            crlf: create_signal(false),
            panes: create_signal(Panes::Split),
            theme: create_signal(theme),
            words: create_signal(0),
            tasks: create_signal(Vec::new()),
            editor: create_node_ref(),
            release_tab: create_signal(false),
            pane: create_node_ref(),
            ruler: create_node_ref(),
            preview: create_signal(None),
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.source
            .with(|source| self.saved.with(|saved| source != saved))
    }

    pub fn name(&self) -> String {
        self.path.with(
            |path| match path.as_ref().and_then(|path| path.file_name()) {
                Some(name) => name.to_string_lossy().into_owned(),
                None => "Untitled.md".to_owned(),
            },
        )
    }

    /// Says what went wrong instead of dropping it.
    pub fn report(&self, result: Result<(), Error>) {
        if let Err(error) = result {
            self.status.set(error.to_string());
        }
    }

    /// Shows another file's text, or an empty one without a path.
    pub fn load(&self, text: &str, path: Option<PathBuf>) {
        self.crlf.set(text.contains("\r\n"));
        let text = text
            .trim_start_matches('\u{feff}')
            .replace("\r\n", "\n")
            .replace('\r', "\n");
        self.path.set(path);
        self.status.set(String::new());
        let Some(editor) = self.editor.get() else {
            return;
        };
        self.report((|| {
            editor.set_control_value(&text)?;
            editor.set_selection(0, 0)?;
            editor.scroll_to(0.0, 0.0)?;
            if let Some(pane) = self.pane.get() {
                pane.scroll_to(0.0, 0.0)?;
            }
            let preview = self.preview.get_untracked();
            if let Some(preview) = preview {
                preview.show_again(page(&text).views)?;
            }
            Ok(())
        })());
        self.saved.set(text.clone());
        self.source.set(text);
    }

    fn show(&self, source: &str) {
        let preview = self.preview.get_untracked();
        let Some(preview) = preview else { return };
        let page = page(source);
        self.words.set(count_words(&page.views));
        self.tasks.set(page.tasks);
        self.report(preview.show(page.views));
    }

    /// Applies an edit as the user's own: undo takes it back.
    fn apply(&self, edit: Edit) -> Result<(), Error> {
        let Some(editor) = self.editor.get() else {
            return Ok(());
        };
        editor.focus()?;
        editor.set_selection(edit.range.start, edit.range.end)?;
        if edit.text.is_empty() {
            if !edit.range.is_empty() {
                editor.edit_text(EditCommand::Delete {
                    direction: TextDirection::Backward,
                    unit: TextUnit::Grapheme,
                })?;
            }
        } else {
            current_document().dispatch_text_input(&edit.text)?;
        }
        editor.set_selection(edit.select.start, edit.select.end)?;
        if let Some(value) = editor.control_value()? {
            if self.source.with_untracked(|source| *source != value) {
                self.source.set(value);
            }
        }
        Ok(())
    }

    fn selected(&self) -> Option<Range<usize>> {
        let (anchor, focus) = self.editor.get()?.selection().ok()??;
        Some(anchor.min(focus)..anchor.max(focus))
    }

    /// Runs one of `edit`'s functions on the text and its selection.
    fn edit(&self, edit: impl FnOnce(&str, Range<usize>) -> Option<Edit>) -> bool {
        let Some(selected) = self.selected() else {
            return false;
        };
        let source = self.source.get_untracked();
        let Some(edit) = edit(&source, selected) else {
            return false;
        };
        self.report(self.apply(edit));
        true
    }

    /// A key in the text. Whether it did something of the app's.
    fn key(&self, event: &Event) -> bool {
        if crate::tab_exit::release(self.release_tab, event) {
            return false;
        }
        let modifiers = event.modifiers as u32;
        let shift = Modifiers::SHIFT.bits();
        let command = modifiers == Modifiers::CTRL.bits() || modifiers == Modifiers::META.bits();
        match event.key() {
            Some(Key::Char(letter)) if command => match letter.to_ascii_lowercase() {
                'b' => self.edit(|source, at| Some(edit::wrap(source, at, "**"))),
                'i' => self.edit(|source, at| Some(edit::wrap(source, at, "*"))),
                'e' => self.edit(|source, at| Some(edit::wrap(source, at, "`"))),
                'k' => self.edit(|source, at| Some(edit::link(source, at))),
                _ => false,
            },
            Some(Key::Enter) if modifiers == 0 => self.edit(edit::enter),
            Some(Key::Tab) if modifiers == 0 || modifiers == shift => {
                self.edit(|source, at| edit::indent(source, at, modifiers == shift));
                true
            }
            _ => false,
        }
    }

    /// A click in the page: a task's box or a link.
    fn click(&self, event: &Event) -> Result<(), Error> {
        let mut element = event.target();
        while let Some(at) = element {
            if let Some(index) = at.get_attribute("data-task")? {
                return self.toggle(index.parse().unwrap_or(usize::MAX));
            }
            if let Some(url) = at.get_attribute("href")? {
                event.prevent_default();
                return self.follow(&url);
            }
            if at.get_attribute("id")?.as_deref() == Some("page") {
                break;
            }
            element = at.parent()?;
        }
        Ok(())
    }

    fn toggle(&self, index: usize) -> Result<(), Error> {
        let task = self.tasks.with_untracked(|tasks| tasks.get(index).copied());
        let (Some(task), Some(editor)) = (task, self.editor.get()) else {
            return Ok(());
        };
        let mark = if task.done { " " } else { "x" };
        editor.replace_control_range(mark, task.at, task.at + 1, RangeSelectionMode::Preserve)?;
        if let Some(value) = editor.control_value()? {
            self.source.set(value);
        }
        Ok(())
    }

    fn follow(&self, url: &str) -> Result<(), Error> {
        if let Some(anchor) = url.strip_prefix('#') {
            let anchor = files::percent_decoded(anchor);
            return match current_document().element_by_id(&anchor)? {
                Some(target) => target.scroll_into_view(ScrollIntoViewOptions::default()),
                None => {
                    self.status.set(format!("No heading is called #{anchor}"));
                    Ok(())
                }
            };
        }
        let web = ["http://", "https://", "mailto:"]
            .iter()
            .any(|scheme| url.to_ascii_lowercase().starts_with(scheme));
        if web {
            self.status.set(format!("Opened {url}"));
            return div::shell::open_url(url);
        }
        files::follow(self, url);
        Ok(())
    }

    /// Scrolls the page to the lines the text shows.
    fn sync_scroll(&self) -> Result<(), Error> {
        if self.panes.get_untracked() != Panes::Split {
            return Ok(());
        }
        let (Some(editor), Some(pane), Some(ruler)) =
            (self.editor.get(), self.pane.get(), self.ruler.get())
        else {
            return Ok(());
        };
        let Some(preview) = self.preview.get_untracked() else {
            return Ok(());
        };
        let top = editor.scroll_top()?;
        let end = f64::from(editor.scroll_height()? - editor.client_height()?);
        let page_end = f64::from(pane.scroll_height()? - pane.client_height()?);
        let y = if top <= 0.0 {
            0.0
        } else if top >= end - 1.0 {
            page_end
        } else {
            let Some(rect) = ruler.bounding_rect()? else {
                return Ok(());
            };
            let width = f64::from(rect.width) / sync::RULER.len() as f64;
            let room = f64::from(editor.client_width()?) - 2.0 * sync::PADDING;
            let rows = (top - sync::PADDING).max(0.0) / sync::LINE_HEIGHT;
            let line = self
                .source
                .with_untracked(|source| sync::line_at(source, (room / width) as usize, rows));
            preview.offset_of_line(line)?.min(page_end)
        };
        pane.scroll_to(0.0, y)
    }
}

fn count_words(views: &[View]) -> usize {
    views
        .iter()
        .map(|view| match view {
            View::Text(text) => text
                .split_whitespace()
                .filter(|word| word.contains(char::is_alphanumeric))
                .count(),
            View::Element(element) => count_words(&element.children),
        })
        .sum()
}

/// The page alone, as a browser shows the exported one: with the system's
/// fonts, because that file brings none.
#[cfg(not(any(feature = "linux", feature = "macos", feature = "windows")))]
pub fn page_view(source: &str) -> ViewNode {
    let document = current_document();
    document
        .adopt_stylesheet(&markdown_sheet::SHEET)
        .expect("adopt the style sheet");
    files::show_pictures(&State::new(Theme::Light)).expect("the document takes a provider");
    let article = create_node_ref();
    let view = view! {
        <article class="markdown" ref={article} style:box-sizing="border-box"
            style:max-width="860px" style:margin="0 auto" style:padding="32px"></article>
    };
    if let Some(article) = article.get() {
        Preview::new(document, article)
            .show(page(source).views)
            .expect("the page is made");
    }
    view
}

/// The exported page.
pub fn export(title: &str, source: &str) -> String {
    let title = title.replace('&', "&amp;").replace('<', "&lt;");
    let css = include_str!("markdown.css");
    let body = view::to_html(&page(source).views);
    format!(
        "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<title>{title}</title>\n\
         <style>\n{css}\nbody {{ margin: 0; }}\n.markdown {{ box-sizing: border-box; max-width: 860px; margin: 0 auto; \
         padding: 32px; }}\n</style>\n</head>\n<body>\n<article class=\"markdown\">\n{body}\
         </article>\n</body>\n</html>\n"
    )
}

/// Whether the system asks for dark, kept up to date.
fn system_is_dark() -> Result<Signal<bool>, Error> {
    let query = current_document().match_media("(prefers-color-scheme: dark)")?;
    let dark = create_signal(query.matches()?);
    query.on_change(move |event| dark.set(event.matches()))?;
    Ok(dark)
}

/// A picture of the toolbar: strokes in a box of 16.
fn icon(path: &'static str) -> ViewNode {
    view! {
        <svg class="icon" width="16" height="16" viewBox="0 0 16 16"><path d={path}/></svg>
    }
}

fn tool(
    name: &'static str,
    id: &'static str,
    face: ViewNode,
    run: impl Fn() + 'static,
) -> ViewNode {
    view! {
        <button class="tool" id={id} title={name} aria-label={name} on:click={move |_| run()}>
            {face}
        </button>
    }
}

fn choice<T: Copy + PartialEq + 'static>(
    chosen: Signal<T>,
    options: &[(&'static str, &'static str, T)],
) -> ViewNode {
    let options: Vec<ViewNode> = options
        .iter()
        .map(|&(id, name, value)| {
            view! {
                <button class="choice" id={id} class:chosen={chosen.get() == value}
                    aria-pressed={chosen.get() == value}
                    on:click={move |_| chosen.set(value)}>{name}</button>
            }
        })
        .collect();
    view! { <div class="choices">{options}</div> }
}

fn toolbar(state: State) -> ViewNode {
    let edits = move |edit: fn(&str, Range<usize>) -> Edit| {
        move || {
            state.edit(|source, at| Some(edit(source, at)));
        }
    };
    let panes = [
        ("panes-write", "Write", Panes::Write),
        ("panes-split", "Split", Panes::Split),
        ("panes-read", "Read", Panes::Read),
    ];
    let themes = [
        ("theme-system", "System", Theme::System),
        ("theme-light", "Light", Theme::Light),
        ("theme-dark", "Dark", Theme::Dark),
    ];
    let bold = view! { <b class="bold">"B"</b> };
    let italic = view! { <i class="italic">"I"</i> };
    let strike = view! { <s class="strike">"S"</s> };
    let tools = vec![
        tool(
            "Heading",
            "heading",
            icon("M4 3v10M12 3v10M4 8h8"),
            edits(edit::heading),
        ),
        tool(
            "Bold (Ctrl+B)",
            "bold",
            bold,
            edits(|s, at| edit::wrap(s, at, "**")),
        ),
        tool(
            "Italic (Ctrl+I)",
            "italic",
            italic,
            edits(|s, at| edit::wrap(s, at, "*")),
        ),
        tool(
            "Strikethrough",
            "strike",
            strike,
            edits(|s, at| edit::wrap(s, at, "~~")),
        ),
        tool(
            "Code (Ctrl+E)",
            "code",
            icon("M5.5 4L1.5 8l4 4M10.5 4l4 4l-4 4"),
            edits(|s, at| edit::wrap(s, at, "`")),
        ),
        tool(
            "Link (Ctrl+K)",
            "link",
            icon("M7 5H5a3 3 0 0 0 0 6h2M9 5h2a3 3 0 0 1 0 6H9M5.5 8h5"),
            edits(edit::link),
        ),
        tool(
            "List",
            "list",
            icon("M2 4h1M2 8h1M2 12h1M6 4h8M6 8h8M6 12h8"),
            edits(|s, at| edit::prefix(s, at, "- ")),
        ),
        tool(
            "Numbered list",
            "numbers",
            icon("M2 3l1-.5V6M1.8 10.5h1.8L2 13.5h1.8M7 4h7M7 8h7M7 12h7"),
            edits(|s, at| edit::prefix(s, at, "1. ")),
        ),
        tool(
            "Task list",
            "task",
            icon("M2.5 2.5h11v11h-11zM5 8l2 2l4-4"),
            edits(|s, at| edit::prefix(s, at, "- [ ] ")),
        ),
        tool(
            "Quote",
            "quote",
            icon("M2.5 3v10M6 4h8M6 8h8M6 12h5"),
            edits(|s, at| edit::prefix(s, at, "> ")),
        ),
        tool(
            "Code block",
            "block",
            icon("M1.5 2.5h13v11h-13zM4 6l2 2l-2 2M8 10h4"),
            edits(edit::code_block),
        ),
    ];
    let panes = choice(state.panes, &panes);
    let themes = choice(state.theme, &themes);
    view! {
        <header class="toolbar">
            <button class="file" id="new" on:click={move |_| files::ask(&state, Pending::New)}>"New"</button>
            <button class="file" id="open" on:click={move |_| files::ask(&state, Pending::Open)}>"Open"</button>
            <button class="file" id="save" on:click={move |_| files::save(&state, false, None)}>"Save"</button>
            <button class="file" id="export" on:click={move |_| files::export(&state)}>"Export HTML"</button>
            <span class="gap"></span>
            {tools}
            <span class="space"></span>
            {panes}
            {themes}
        </header>
    }
}

/// The question about unsaved changes: a modal dialog, so that the keyboard
/// stays in it while it is open and goes back to the text after it.
fn question(state: State) -> ViewNode {
    let pending = state.pending;
    let dialog = create_node_ref();
    let view = view! {
        <dialog class="question" role="alertdialog" id="question" ref={dialog}
            aria-labelledby="question-title" aria-describedby="question-text"
            on:close={move |_| pending.set(None)}>
            <h2 class="question-title" id="question-title">{format!("Save the changes to {}?", state.name())}</h2>
            <p class="question-text" id="question-text">"They are lost if you don't."</p>
            <div class="answers">
                <button class="answer" id="answer-cancel"
                    on:click={move |_| pending.set(None)}>"Cancel"</button>
                <button class="answer" id="answer-discard" on:click={
                    move |_| if let Some(next) = pending.get_untracked() {
                        files::go_on(&state, next);
                    }
                }>"Don't save"</button>
                <button class="answer first" id="answer-save" autofocus="" on:click={
                    move |_| files::save(&state, false, pending.get_untracked())
                }>"Save"</button>
            </div>
        </dialog>
    };
    create_effect(move || {
        let asked = pending.get().is_some();
        let Some(dialog) = dialog.get() else {
            return;
        };
        let open = dialog.get_attribute("open").ok().flatten().is_some();
        let result = match (asked, open) {
            (true, false) => dialog.show_modal(),
            (false, true) => dialog.close(None),
            _ => Ok(()),
        };
        if let Err(error) = result {
            state.status.set(error.to_string());
        }
    });
    view
}

/// The keys that work wherever the focus is.
fn document_keys(state: State) -> Result<(), Error> {
    current_document().on("keydown", move |event| {
        let modifiers = event.modifiers as u32 & !Modifiers::SHIFT.bits();
        if modifiers != Modifiers::CTRL.bits() && modifiers != Modifiers::META.bits() {
            if event.key() == Some(Key::Escape) {
                state.pending.set(None);
            }
            return;
        }
        let shift = event.modifiers as u32 & Modifiers::SHIFT.bits() != 0;
        match event.key() {
            Some(Key::Char('s' | 'S')) => files::save(&state, shift, None),
            Some(Key::Char('o' | 'O')) => files::ask(&state, Pending::Open),
            Some(Key::Char('n' | 'N')) => files::ask(&state, Pending::New),
            _ => return,
        }
        event.prevent_default();
    })?;
    Ok(())
}

pub fn application_view(state: State) -> ViewNode {
    let document = current_document();
    register_fonts(&document).expect("the bundled fonts are valid");
    for sheet in [&app_sheet::SHEET, &markdown_sheet::SHEET] {
        document
            .adopt_stylesheet(sheet)
            .expect("adopt the style sheet");
    }
    files::show_pictures(&state).expect("the document takes a provider");
    document_keys(state).expect("the document takes a listener");
    let system = system_is_dark().expect("a valid media query");
    let theme = state.theme;
    let dark = move || match theme.get() {
        Theme::System => system.get(),
        Theme::Light => false,
        Theme::Dark => true,
    };
    let panes = state.panes;
    let article = create_node_ref();
    let (toolbar, question) = (toolbar(state), question(state));
    let (editor, ruler, pane) = (state.editor, state.ruler, state.pane);
    let root: ViewNode = view! {
        <main class="app" class:dark={dark()} id="app">
            {toolbar}
            <div class="panes" class:only-write={panes.get() == Panes::Write}
                class:only-read={panes.get() == Panes::Read}>
                <section class="writing">
                    <textarea class="editor" id="editor" ref={editor} spellcheck="false"
                        aria-label="Markdown text" aria-describedby="editor-help"
                        on:blur={move |_| state.release_tab.set(false)}
                        on:pointerdown={move |_| state.release_tab.set(false)}
                        on:input={move |_| {
                            if let Some(Ok(Some(value))) =
                                state.editor.get().map(|editor| editor.control_value())
                            {
                                state.source.set(value);
                            }
                        }}
                        on:keydown={move |event| if state.key(event) { event.prevent_default(); }}
                        on:scroll={move |_| state.report(state.sync_scroll())}></textarea>
                    <span class="ruler" ref={ruler} aria-hidden="true">{sync::RULER}</span>
                    <span hidden="" id="editor-help">"Tab indents. Press Escape, then Tab or Shift+Tab to leave the editor."</span>
                </section>
                <section class="reading" id="reading" ref={pane}>
                    <article class="markdown" id="page" ref={article}
                        on:click={move |event| state.report(state.click(event))}></article>
                </section>
            </div>
            <footer class="status">
                <span id="name">{format!("{}{}", state.name(), if state.is_dirty() { " (edited)" } else { "" })}</span>
                <span id="message" class="message" role="status">{state.status.get()}</span>
                <span id="count">{state.source.with(|source| format!(
                    "{} words, {} lines", state.words.get(), source.split('\n').count()))}</span>
            </footer>
            {question}
        </main>
    };
    if let Some(page) = article.get() {
        state
            .preview
            .set(Some(Rc::new(Preview::new(document, page))));
    }
    if let Some(editor) = state.editor.get() {
        state.report(
            state
                .source
                .with_untracked(|source| editor.set_control_value(source)),
        );
    }
    create_effect(move || state.source.with(|source| state.show(source)));
    if let Some(window) = div::window::current() {
        create_effect(move || {
            let mark = if state.is_dirty() { "\u{2022} " } else { "" };
            window.set_title(format!("{mark}{} - Markdown", state.name()));
        });
    }
    root
}
