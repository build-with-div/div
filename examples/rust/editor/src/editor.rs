//! The editor: its text, what the keys and the pointer do to it, and the
//! signals the rest of the window shows.

use crate::buffer::{Buffer, Position};
use crate::history::{EditKind, History, Selection};
use crate::surface::{LINE, Parts, Scene, Surface};
use div::MouseButton;
use div::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

/// What a menu item or a shortcut asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
}

#[derive(Clone, Copy, PartialEq)]
enum Unit {
    Character,
    Word,
    Line,
}

/// A selection being made with the pointer.
struct Drag {
    unit: Unit,
    /// What the first press selected.
    origin: Selection,
    pointer: Point,
    scrolling: bool,
}

/// Text an input method is still working on. It is in the buffer, but not in
/// the history.
struct Composition {
    before: Selection,
    replaced: String,
    start: Position,
    end: Position,
}

struct State {
    buffer: Buffer,
    history: History,
    selection: Selection,
    /// Where vertical moves aim, from the content's left edge.
    goal: Option<f64>,
    composition: Option<Composition>,
    drag: Option<Drag>,
    query: String,
    found: Vec<(Position, Position)>,
    /// The text changed since `found` was filled.
    stale: bool,
    saved: u64,
    surface: Option<Surface>,
}

/// Where the caret is and what is found, for the status bar and the menu.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub line: usize,
    pub column: usize,
    pub lines: usize,
    pub modified: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub selected: bool,
    /// The number of matches, and which of them is selected.
    pub found: usize,
    pub current: Option<usize>,
}

/// A handle to the window's editor.
#[derive(Clone)]
pub struct Editor {
    state: Rc<RefCell<State>>,
    pub status: Signal<Status>,
    /// The last thing that went wrong or was done.
    pub message: Signal<String>,
}

impl Editor {
    pub fn new(text: &str) -> Self {
        Self {
            state: Rc::new(RefCell::new(State {
                buffer: Buffer::new(text),
                history: History::default(),
                selection: Selection::default(),
                goal: None,
                composition: None,
                drag: None,
                query: String::new(),
                found: Vec::new(),
                stale: false,
                saved: 0,
                surface: None,
            })),
            status: create_signal(Status::default()),
            message: create_signal(String::new()),
        }
    }

    /// Show an error in the status bar.
    pub fn report(&self, result: Result<(), Error>) {
        if let Err(error) = result {
            self.message.set(error.to_string());
        }
    }

    /// Draw the text in these elements and listen to them.
    pub fn attach(&self, document: Document, parts: Parts) -> Result<(), Error> {
        let keys = parts.keys.clone();
        let scroller = parts.scroller.clone();
        let app = parts.app.clone();
        self.state.borrow_mut().surface = Some(Surface::new(document, parts));

        let listen =
            |element: &Element, name: &str, handler: fn(&Editor, &Event) -> Result<(), Error>| {
                let editor = self.clone();
                element
                    .on(name, move |event| {
                        let result = handler(&editor, event);
                        editor.report(result);
                    })
                    .map(|_| ())
            };
        listen(&keys, "keydown", Self::key_down)?;
        listen(&keys, "beforeinput", |editor, event| {
            let Some(info) = event.input_info().filter(|info| !info.is_composing()) else {
                return Ok(());
            };
            // The element stays empty: the text goes into the buffer.
            event.prevent_default();
            match info.data() {
                // More than a character at once, as an emoji panel or a
                // handwriting tool sends, is a step of its own.
                Some(text) if text.chars().nth(1).is_some() => {
                    editor.insert(text, EditKind::Single)
                }
                Some(text) => editor.insert(text, EditKind::Type),
                None => Ok(()),
            }
        })?;
        listen(&keys, "compositionstart", |editor, _| {
            editor.compose_start()
        })?;
        listen(&keys, "compositionupdate", |editor, event| {
            editor.compose(&event.key_text)
        })?;
        listen(&keys, "compositionend", |editor, event| {
            editor.compose_end(&event.key_text)?;
            match event.current_target() {
                Some(keys) => keys.set_control_value(""),
                None => Ok(()),
            }
        })?;
        listen(&scroller, "scroll", |editor, _| editor.refresh(false))?;
        listen(&scroller, "mousedown", Self::press)?;
        listen(&scroller, "pointerdown", |_, event| {
            match (event.current_target(), event.pointer_info()) {
                (Some(scroller), Some(pointer)) => scroller.set_pointer_capture(pointer.pointer_id),
                _ => Ok(()),
            }
        })?;
        listen(&scroller, "pointermove", |editor, event| {
            match event.mouse_info() {
                Some(mouse) => editor.drag_to(mouse.client),
                None => Ok(()),
            }
        })?;
        for name in ["pointerup", "pointercancel"] {
            listen(&scroller, name, |editor, _| {
                editor.state.borrow_mut().drag = None;
                Ok(())
            })?;
        }
        for (name, focused) in [("focus", true), ("blur", false)] {
            let app = app.clone();
            let editor = self.clone();
            keys.on(name, move |_| {
                editor.state.borrow_mut().history.close();
                let result = if focused {
                    app.add_class("focused")
                } else {
                    app.remove_class("focused")
                };
                editor.report(result.map(|_| ()));
            })?;
        }
        self.refresh(false)
    }

    /// Put another text in the editor. `text` uses `\n` for its line breaks.
    pub fn load(&self, text: &str) -> Result<(), Error> {
        let scroller = {
            let mut state = self.state.borrow_mut();
            state.buffer = Buffer::new(text);
            state.history = History::default();
            state.selection = Selection::default();
            state.goal = None;
            state.composition = None;
            state.drag = None;
            state.saved = 0;
            state.stale = true;
            state.surface.as_mut().map(|surface| {
                surface.reset();
                surface.parts.scroller.clone()
            })
        };
        if let Some(scroller) = scroller {
            scroller.scroll_to(0.0, 0.0)?;
        }
        self.refresh(true)
    }

    /// The text, and what names it for [`Self::mark_saved`].
    pub fn snapshot(&self, line_break: &str) -> (String, u64) {
        let mut state = self.state.borrow_mut();
        state.history.close();
        (state.buffer.text(line_break), state.history.revision())
    }

    /// A file now holds the text a snapshot returned.
    pub fn mark_saved(&self, revision: u64) {
        self.state.borrow_mut().saved = revision;
        self.publish();
    }

    /// The text, without ending the undo step as a snapshot does.
    #[cfg(test)]
    pub fn peek(&self) -> String {
        self.state.borrow().buffer.text("\n")
    }

    #[cfg(test)]
    pub fn selection(&self) -> Selection {
        self.state.borrow().selection
    }

    #[cfg(test)]
    pub fn drawn_lines(&self) -> usize {
        let state = self.state.borrow();
        state.surface.as_ref().map_or(0, Surface::drawn_lines)
    }

    /// Select from `anchor` to `head`, where the caret goes.
    pub fn select(&self, anchor: Position, head: Position) -> Result<(), Error> {
        {
            let mut state = self.state.borrow_mut();
            let selection = Selection {
                anchor: state.buffer.clamp(anchor),
                head: state.buffer.clamp(head),
            };
            state.selection = selection;
            state.goal = None;
            state.history.close();
        }
        self.refresh(true)
    }

    pub fn focus(&self) -> Result<(), Error> {
        let keys = self.keys();
        // The input follows the caret. Only the editor decides when to reveal it.
        keys.map_or(Ok(()), |keys| {
            keys.focus_with(FocusOptions {
                prevent_scroll: true,
                ..Default::default()
            })
        })
    }

    fn keys(&self) -> Option<Element> {
        let state = self.state.borrow();
        state.surface.as_ref().map(|it| it.parts.keys.clone())
    }

    /// Bring the window in step with the text.
    pub fn refresh(&self, reveal: bool) -> Result<(), Error> {
        {
            let state = &mut *self.state.borrow_mut();
            if std::mem::take(&mut state.stale) {
                state.found = state.buffer.find(&state.query);
            }
            if let Some(surface) = &mut state.surface {
                let scene = Scene {
                    buffer: &state.buffer,
                    selection: state.selection,
                    composed: state.composition.as_ref().map(|it| (it.start, it.end)),
                    found: &state.found,
                };
                surface.draw(&scene, reveal)?;
            }
        }
        self.publish();
        Ok(())
    }

    fn publish(&self) {
        let status = {
            let state = self.state.borrow();
            let Position { line, column } = state.selection.head;
            let before = &state.buffer.line(line)[..column];
            let selected = (state.selection.from(), state.selection.to());
            Status {
                line: line + 1,
                column: before.chars().count() + 1,
                lines: state.buffer.len(),
                modified: state.history.revision() != state.saved,
                can_undo: state.history.can_undo(),
                can_redo: state.history.can_redo(),
                selected: !state.selection.is_empty(),
                found: state.found.len(),
                current: state.found.binary_search(&selected).ok(),
            }
        };
        if self.status.with_untracked(|old| *old != status) {
            self.status.set(status);
        }
    }

    // ── Edits ──────────────────────────────────────────────

    /// Replace the selection.
    pub fn insert(&self, text: &str, kind: EditKind) -> Result<(), Error> {
        let selection = self.state.borrow().selection;
        self.edit(selection.from(), selection.to(), text, kind)
    }

    fn edit(&self, from: Position, to: Position, text: &str, kind: EditKind) -> Result<(), Error> {
        if from == to && text.is_empty() {
            return Ok(());
        }
        {
            let state = &mut *self.state.borrow_mut();
            let before = state.selection;
            let caret = state
                .history
                .edit(&mut state.buffer, (from, to), text, kind, before);
            state.selection = Selection::caret(caret);
            state.goal = None;
            state.stale = true;
        }
        self.refresh(true)
    }

    fn delete(&self, forward: bool, word: bool) -> Result<(), Error> {
        let (from, to, kind) = {
            let state = self.state.borrow();
            let (selection, buffer) = (state.selection, &state.buffer);
            let caret = selection.head;
            let (from, to) = match (selection.is_empty(), forward, word) {
                (false, ..) => (selection.from(), selection.to()),
                (_, true, true) => (caret, buffer.next_word(caret)),
                (_, true, false) => (caret, buffer.next(caret)),
                (_, false, true) => (buffer.previous_word(caret), caret),
                (_, false, false) => (buffer.previous(caret), caret),
            };
            let kind = match (word && selection.is_empty(), forward) {
                (true, _) => EditKind::DeleteWord,
                (_, true) => EditKind::DeleteForward,
                (_, false) => EditKind::DeleteBackward,
            };
            (from, to, kind)
        };
        self.edit(from, to, "", kind)
    }

    /// A new line that starts as this one does.
    fn new_line(&self) -> Result<(), Error> {
        let text = {
            let state = self.state.borrow();
            let from = state.selection.from();
            let before = &state.buffer.line(from.line)[..from.column];
            let indent = before.len() - before.trim_start_matches([' ', '\t']).len();
            format!("\n{}", &before[..indent])
        };
        self.insert(&text, EditKind::Type)
    }

    /// Tab: four spaces, or one step more or less for the selected lines.
    fn indent(&self, less: bool) -> Result<(), Error> {
        let (selection, text) = {
            let state = self.state.borrow();
            let selection = state.selection;
            let (from, to) = (selection.from(), selection.to());
            if !less && from.line == to.line {
                (selection, None)
            } else {
                let end = Position::new(to.line, state.buffer.line(to.line).len());
                let lines = state.buffer.slice(Position::new(from.line, 0), end);
                let changed: Vec<String> = lines
                    .split('\n')
                    .map(|line| match less {
                        true => {
                            let spaces = line.len() - line.trim_start_matches(' ').len();
                            let tab = usize::from(line.starts_with('\t'));
                            line[spaces.min(4).max(tab)..].to_owned()
                        }
                        false if line.is_empty() => String::new(),
                        false => format!("    {line}"),
                    })
                    .collect();
                let changed = changed.join("\n");
                (selection, (changed != lines).then_some((end, changed)))
            }
        };
        if !less && selection.from().line == selection.to().line {
            return self.insert("    ", EditKind::Type);
        }
        let Some((end, text)) = text else {
            return Ok(());
        };
        let start = Position::new(selection.from().line, 0);
        self.edit(start, end, &text, EditKind::Single)?;
        let last = start.after(&text);
        if selection.is_empty() {
            let shift = end.column - last.column;
            let column = selection.head.column.saturating_sub(shift);
            let caret = Position::new(start.line, column);
            self.select(caret, caret)
        } else {
            self.select(start, last)
        }
    }

    fn compose_start(&self) -> Result<(), Error> {
        let mut state = self.state.borrow_mut();
        let before = state.selection;
        let (start, end) = (before.from(), before.to());
        state.composition = Some(Composition {
            before,
            replaced: state.buffer.slice(start, end),
            start,
            end,
        });
        Ok(())
    }

    fn compose(&self, text: &str) -> Result<(), Error> {
        {
            let state = &mut *self.state.borrow_mut();
            let Some(composition) = &mut state.composition else {
                return Ok(());
            };
            composition.end = state
                .buffer
                .replace(composition.start, composition.end, text);
            state.selection = Selection::caret(composition.end);
            state.stale = true;
        }
        self.refresh(true)
    }

    fn compose_end(&self, text: &str) -> Result<(), Error> {
        {
            let state = &mut *self.state.borrow_mut();
            let Some(it) = state.composition.take() else {
                return Ok(());
            };
            state.buffer.replace(it.start, it.end, &it.replaced);
            state.selection = it.before;
            state.stale = true;
        }
        self.insert(text, EditKind::Compose)?;
        self.refresh(true)
    }

    pub fn run(&self, command: Command) -> Result<(), Error> {
        match command {
            Command::Undo | Command::Redo => {
                {
                    let state = &mut *self.state.borrow_mut();
                    let selection = match command {
                        Command::Undo => state.history.undo(&mut state.buffer),
                        _ => state.history.redo(&mut state.buffer),
                    };
                    let Some(selection) = selection else {
                        return Ok(());
                    };
                    state.selection = selection;
                    state.goal = None;
                    state.stale = true;
                }
                self.refresh(true)
            }
            Command::Copy | Command::Cut => {
                let (selection, text) = {
                    let state = self.state.borrow();
                    let selection = state.selection;
                    let text = state.buffer.slice(selection.from(), selection.to());
                    (selection, text)
                };
                if selection.is_empty() {
                    return Ok(());
                }
                if let Some(document) = self.document() {
                    document.set_clipboard_text(text)?;
                }
                match command {
                    Command::Cut => self.insert("", EditKind::Single),
                    _ => Ok(()),
                }
            }
            Command::Paste => {
                // Without text on the clipboard there is nothing to paste.
                let text = self.document().and_then(|it| it.clipboard_text().ok());
                match text {
                    Some(text) => self.insert(&crate::files::newlines(&text), EditKind::Single),
                    None => Ok(()),
                }
            }
            Command::SelectAll => {
                {
                    let mut state = self.state.borrow_mut();
                    state.selection = Selection {
                        anchor: Position::default(),
                        head: state.buffer.end(),
                    };
                    state.history.close();
                }
                self.refresh(false)
            }
        }
    }

    fn document(&self) -> Option<Document> {
        let state = self.state.borrow();
        state.surface.as_ref().map(|it| it.document.clone())
    }

    // ── Moving ─────────────────────────────────────────────

    fn move_to(&self, head: Position, extend: bool) -> Result<(), Error> {
        let anchor = if extend {
            self.state.borrow().selection.anchor
        } else {
            head
        };
        self.select(anchor, head)
    }

    /// Move the caret up or down, keeping its distance from the left edge.
    fn move_lines(&self, down: bool, count: usize, extend: bool) -> Result<(), Error> {
        let (target, x) = {
            let state = self.state.borrow();
            let Some(surface) = &state.surface else {
                return Ok(());
            };
            let head = state.selection.head;
            let last = state.buffer.len() - 1;
            if !down && head.line == 0 {
                drop(state);
                return self.move_to(Position::default(), extend);
            }
            if down && head.line == last {
                let end = state.buffer.end();
                drop(state);
                return self.move_to(end, extend);
            }
            let x = match state.goal {
                Some(goal) => Some(goal),
                None => surface.x_of(head)?,
            };
            let target = match down {
                true => (head.line + count).min(last),
                false => head.line.saturating_sub(count),
            };
            (target, x)
        };
        let Some(x) = x else {
            // The caret's line is out of view, so where it is isn't known.
            self.refresh(true)?;
            let known = {
                let state = self.state.borrow();
                let head = state.selection.head;
                let surface = state.surface.as_ref();
                surface.map(|it| it.x_of(head)).transpose()?.flatten()
            };
            self.state.borrow_mut().goal = Some(known.unwrap_or(0.0));
            return self.move_lines(down, count, extend);
        };
        // Bring the line into view first: only drawn lines can be measured.
        self.move_to(Position::new(target, 0), extend)?;
        let place = {
            let state = self.state.borrow();
            let Some(surface) = &state.surface else {
                return Ok(());
            };
            surface.place_at(&state.buffer, target, x)?
        };
        self.move_to(place, extend)?;
        self.state.borrow_mut().goal = Some(x);
        Ok(())
    }

    fn key_down(&self, event: &Event) -> Result<(), Error> {
        let Some(key) = event.key() else {
            return Ok(());
        };
        if self.state.borrow().composition.is_some() {
            return Ok(());
        }
        let modifiers = Modifiers(event.modifiers as u32);
        let shift = modifiers.contains(Modifiers::SHIFT);
        let alt = modifiers.contains(Modifiers::ALT);
        let control = modifiers.contains(Modifiers::CTRL) || modifiers.contains(Modifiers::META);
        // Ctrl and Alt together type characters on many keyboards.
        if alt {
            return Ok(());
        }
        let (selection, page) = {
            let state = self.state.borrow();
            let height = match &state.surface {
                Some(surface) => surface.view()?.1,
                None => 0.0,
            };
            (state.selection, ((height / LINE) as usize).max(2) - 1)
        };
        let head = selection.head;
        let place = |find: &dyn Fn(&Buffer) -> Position| find(&self.state.borrow().buffer);
        let handled = match key {
            Key::ArrowLeft if !shift && !control && !selection.is_empty() => {
                self.move_to(selection.from(), false)
            }
            Key::ArrowRight if !shift && !control && !selection.is_empty() => {
                self.move_to(selection.to(), false)
            }
            Key::ArrowLeft if control => self.move_to(place(&|it| it.previous_word(head)), shift),
            Key::ArrowRight if control => self.move_to(place(&|it| it.next_word(head)), shift),
            Key::ArrowLeft => self.move_to(place(&|it| it.previous(head)), shift),
            Key::ArrowRight => self.move_to(place(&|it| it.next(head)), shift),
            Key::ArrowUp if !control => self.move_lines(false, 1, shift),
            Key::ArrowDown if !control => self.move_lines(true, 1, shift),
            Key::PageUp if !control => self.move_lines(false, page, shift),
            Key::PageDown if !control => self.move_lines(true, page, shift),
            Key::Home if control => self.move_to(Position::default(), shift),
            Key::End if control => self.move_to(place(&Buffer::end), shift),
            Key::Home => {
                // The first character of the text, then the line's start.
                let text = place(&|it| {
                    let line = it.line(head.line);
                    let column = line.len() - line.trim_start().len();
                    Position::new(head.line, if column == head.column { 0 } else { column })
                });
                self.move_to(text, shift)
            }
            Key::End => {
                let end = place(&|it| Position::new(head.line, it.line(head.line).len()));
                self.move_to(end, shift)
            }
            Key::Backspace => self.delete(false, control),
            Key::Delete => self.delete(true, control),
            Key::Enter if !control => self.new_line(),
            Key::Tab if !control => self.indent(shift),
            Key::Char(letter) if control => {
                let command = match letter.to_ascii_lowercase() {
                    'z' if shift => Command::Redo,
                    'z' => Command::Undo,
                    'y' => Command::Redo,
                    'x' => Command::Cut,
                    'c' => Command::Copy,
                    'v' => Command::Paste,
                    'a' => Command::SelectAll,
                    _ => return Ok(()),
                };
                self.run(command)
            }
            _ => return Ok(()),
        };
        event.prevent_default();
        handled
    }

    // ── The pointer ────────────────────────────────────────

    fn place_at_point(&self, point: Point) -> Result<Option<Position>, Error> {
        let state = self.state.borrow();
        let Some(surface) = &state.surface else {
            return Ok(None);
        };
        let content = surface.parts.content.bounding_rect()?;
        let left = content.map_or(0.0, |rect| f64::from(rect.x));
        let Some(view) = surface.parts.scroller.bounding_rect()? else {
            return Ok(None);
        };
        let (top, height) = (f64::from(view.y), surface.view()?.1);
        let y = point.y.min(top + height - 1.0).max(top);
        let line = surface.line_at(&state.buffer, y)?;
        let place = surface.place_at(&state.buffer, line, point.x - left)?;
        Ok(Some(place))
    }

    fn press(&self, event: &Event) -> Result<(), Error> {
        let (Some(mouse), Some(scroller)) = (event.mouse_info(), event.current_target()) else {
            return Ok(());
        };
        let view = scroller.scroll_metrics()?;
        let inside = scroller.bounding_rect()?.zip(view).is_some_and(|(at, it)| {
            mouse.client.x < f64::from(at.x) + it.client_width
                && mouse.client.y < f64::from(at.y) + it.client_height
        });
        // A press on a scrollbar scrolls.
        if !inside || mouse.button != Some(MouseButton::Main) {
            return Ok(());
        }
        event.prevent_default();
        self.focus()?;
        let Some(place) = self.place_at_point(mouse.client)? else {
            return Ok(());
        };
        let extend = mouse.modifiers.contains(Modifiers::SHIFT);
        let unit = match mouse.detail {
            0 | 1 => Unit::Character,
            2 => Unit::Word,
            _ => Unit::Line,
        };
        let origin = if extend {
            Selection::caret(self.state.borrow().selection.anchor)
        } else {
            self.unit_at(place, unit)
        };
        self.state.borrow_mut().drag = Some(Drag {
            unit,
            origin,
            pointer: mouse.client,
            scrolling: false,
        });
        self.drag_over(place)
    }

    fn unit_at(&self, place: Position, unit: Unit) -> Selection {
        let state = self.state.borrow();
        let (anchor, head) = match unit {
            Unit::Character => (place, place),
            Unit::Word => state.buffer.word_at(place),
            Unit::Line => {
                let end = Position::new(place.line, state.buffer.line(place.line).len());
                (Position::new(place.line, 0), state.buffer.next(end))
            }
        };
        Selection { anchor, head }
    }

    /// Select from the first press to `place`, in whole words or lines after
    /// a double or triple click.
    fn drag_over(&self, place: Position) -> Result<(), Error> {
        let Some((unit, origin)) = self
            .state
            .borrow()
            .drag
            .as_ref()
            .map(|drag| (drag.unit, drag.origin))
        else {
            return Ok(());
        };
        let reached = self.unit_at(place, unit);
        if reached.head < origin.head || reached.anchor < origin.anchor {
            self.select(origin.head, reached.anchor)
        } else {
            self.select(origin.anchor, reached.head)
        }
    }

    fn drag_to(&self, pointer: Point) -> Result<(), Error> {
        let starts = {
            let mut state = self.state.borrow_mut();
            let Some(surface) = &state.surface else {
                return Ok(());
            };
            let outside = Self::beyond(surface, pointer)? != (0.0, 0.0);
            let Some(drag) = &mut state.drag else {
                return Ok(());
            };
            drag.pointer = pointer;
            outside && !std::mem::replace(&mut drag.scrolling, outside)
        };
        if starts {
            self.scroll_on();
        }
        match self.place_at_point(pointer)? {
            Some(place) => self.drag_over(place),
            None => Ok(()),
        }
    }

    /// How far a point is outside the text's view.
    fn beyond(surface: &Surface, point: Point) -> Result<(f64, f64), Error> {
        let Some(rect) = surface.parts.scroller.bounding_rect()? else {
            return Ok((0.0, 0.0));
        };
        let (width, height) = surface.view()?;
        let (x, y) = (point.x - f64::from(rect.x), point.y - f64::from(rect.y));
        let over = |at: f64, size: f64| at.min(0.0) + (at - size).max(0.0);
        Ok((over(x, width), over(y, height)))
    }

    /// Scroll on every frame while the pointer is held outside the text.
    fn scroll_on(&self) {
        let Some(document) = self.document() else {
            return;
        };
        let editor = self.clone();
        document.request_animation_frame(move |_| {
            let step = || -> Result<bool, Error> {
                let (scroller, pointer, (x, y)) = {
                    let mut state = editor.state.borrow_mut();
                    let state = &mut *state;
                    let (Some(surface), Some(drag)) = (&state.surface, &mut state.drag) else {
                        return Ok(false);
                    };
                    let beyond = Self::beyond(surface, drag.pointer)?;
                    drag.scrolling = beyond != (0.0, 0.0);
                    (surface.parts.scroller.clone(), drag.pointer, beyond)
                };
                if (x, y) == (0.0, 0.0) {
                    return Ok(false);
                }
                scroller.scroll_by(x.clamp(-60.0, 60.0) / 2.0, y.clamp(-60.0, 60.0) / 2.0)?;
                editor.refresh(false)?;
                if let Some(place) = editor.place_at_point(pointer)? {
                    editor.drag_over(place)?;
                }
                Ok(true)
            };
            match step() {
                Ok(true) => editor.scroll_on(),
                Ok(false) => {}
                Err(error) => editor.report(Err(error)),
            }
        });
    }

    // ── Finding ────────────────────────────────────────────

    /// The selection, if it fits in the find field.
    pub fn selected_line(&self) -> Option<String> {
        let state = self.state.borrow();
        let selection = state.selection;
        (!selection.is_empty() && selection.from().line == selection.to().line)
            .then(|| state.buffer.slice(selection.from(), selection.to()))
    }

    /// Look for `query` and select its first match from the caret on.
    pub fn find(&self, query: &str) -> Result<(), Error> {
        {
            let mut state = self.state.borrow_mut();
            query.clone_into(&mut state.query);
            state.stale = true;
        }
        self.refresh(false)?;
        let next = {
            let state = self.state.borrow();
            let from = state.selection.from();
            let index = state.found.partition_point(|it| it.0 < from);
            state.found.get(index).or(state.found.first()).copied()
        };
        match next {
            Some((from, to)) => self.select(from, to),
            None => Ok(()),
        }
    }

    /// Select the next match, or the one before, going round at the ends.
    pub fn find_next(&self, backward: bool) -> Result<(), Error> {
        let next = {
            let state = self.state.borrow();
            let (from, found) = (state.selection.from(), &state.found);
            if backward {
                let index = found.partition_point(|it| it.0 < from);
                index
                    .checked_sub(1)
                    .map(|it| found[it])
                    .or(found.last().copied())
            } else {
                let past = |it: &(Position, Position)| {
                    it.0 < from || (it.0 == from && it.1 <= state.selection.to())
                };
                let index = found.partition_point(past);
                found.get(index).or(found.first()).copied()
            }
        };
        match next {
            Some((from, to)) => self.select(from, to),
            None => Ok(()),
        }
    }
}
