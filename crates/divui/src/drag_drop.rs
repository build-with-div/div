//! HTML drag and drop: a mouse drag of a `draggable="true"` element inside
//! the document, and files dragged in from outside the window.
//!
//! The order is pinned Windows Chromium 147's
//! (`tests/fidelity/fixtures/drag-drop-v1/chromium-windows.json`, recorded by
//! `tools/qualification/capture_drag_drop_oracle.py`):
//!
//! - A main-button press on a draggable element arms a drag. The move that
//!   takes the pointer 4 CSS pixels or more from the press on either axis is
//!   dispatched as usual, then `dragstart` goes to the element with the
//!   press's point. Cancelling it leaves the mouse as it was.
//! - Otherwise the pointer is cancelled (`pointercancel` at the source, its
//!   point and buttons zero) and no pointer or mouse event follows until the
//!   drag ends.
//! - Each later move is a step: `drag` at the source, then, when the element
//!   under the pointer changed, `dragenter` at it and `dragleave` at the one
//!   before, then `dragover` at the element under the pointer. A cancelled
//!   `dragover` accepts the drop with its `dropEffect`, or the first of copy,
//!   move and link that the source allows.
//! - The release drops: `drop` at the element under the pointer when the last
//!   `dragover` accepted it, else `dragleave` there; then `dragend` at the
//!   source with the operation done. Escape cancels: `dragend` with `none`
//!   and no `dragleave`.
//!
//! Chromium sometimes sends a step's `dragover` late, or skips it, when the
//! target changes; Div sends one every step, as HTML says.
//!
//! Without a `draggable` attribute, links and images drag, and so does the
//! page's selected text from a press on it, each with the data pinned
//! Chromium 147 gives it (`tests/fidelity/fixtures/default-drag-v1`): a link
//! its URL as `text/uri-list` and `text/plain` and its HTML, an image its
//! source and HTML, a selection its HTML and text. A text field that can
//! change takes dropped text without a listener: it gets the focus, the text
//! goes in at the drop point as `insertFromDrop`, selected, and the drop is a
//! copy. An editing host takes dropped HTML in the same way, cleaned as in a
//! paste (`tests/fidelity/fixtures/rich-clipboard-v1`).

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use div_engine::{NodeHandle, SelectionDirection, TextEntry};

use crate::clipboard::ClipboardContent;
use crate::events::InputType;
use crate::pointer::{Buttons, MouseInfo, Point};
use crate::{Document, Error, Event, Modifiers};

/// How far, in CSS pixels on either axis, a pressed mouse moves before a
/// drag starts: Windows' default drag rectangle.
const DRAG_THRESHOLD: f32 = 4.0;

/// A file dragged in from outside the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DroppedFile {
    /// The file's path on this machine.
    pub path: PathBuf,
    /// The last component of the path, as the web's `File.name`.
    pub name: String,
    /// The size in bytes when the drop happened, or 0 if it could not be read.
    pub size: u64,
    /// The MIME type the file's extension names, as the web's `File.type`, or
    /// empty.
    pub mime_type: String,
}

impl DroppedFile {
    /// The file at `path`, its size read now.
    pub fn from_path(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let size = std::fs::metadata(&path).map_or(0, |metadata| metadata.len());
        let mime_type = mime_type_of(&path).to_owned();
        Self {
            path,
            name,
            size,
            mime_type,
        }
    }
}

fn mime_type_of(path: &Path) -> &'static str {
    let extension = path
        .extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "txt" | "text" => "text/plain",
        "htm" | "html" => "text/html",
        "css" => "text/css",
        "csv" => "text/csv",
        "js" | "mjs" => "text/javascript",
        "json" => "application/json",
        "xml" => "text/xml",
        "md" => "text/markdown",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        _ => "",
    }
}

/// What a listener may do with a drag's data, as HTML's drag data store
/// mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// `dragstart`: data can be added and read.
    ReadWrite,
    /// `drop`: data can be read.
    ReadOnly,
    /// Every other drag event: only the formats are visible.
    Protected,
}

#[derive(Debug)]
struct DataStore {
    /// Formats and their data, in the order they were set.
    items: RefCell<Vec<(String, String)>>,
    files: RefCell<Vec<DroppedFile>>,
    effect_allowed: Cell<&'static str>,
}

/// The data of a drag, copy, cut or paste event, as the web's `DataTransfer`.
#[derive(Debug, Clone)]
pub struct DataTransfer {
    store: Rc<DataStore>,
    mode: Mode,
    /// The drop target sees the source's `uninitialized` as `all`.
    target_side: bool,
    drop_effect: Rc<Cell<&'static str>>,
}

const DROP_EFFECTS: [&str; 4] = ["none", "copy", "link", "move"];
const EFFECTS_ALLOWED: [&str; 9] = [
    "none",
    "copy",
    "copyLink",
    "copyMove",
    "link",
    "linkMove",
    "move",
    "all",
    "uninitialized",
];

fn normalize_format(format: &str) -> String {
    let format = format.to_ascii_lowercase();
    match format.as_str() {
        "text" => "text/plain".into(),
        "url" => "text/uri-list".into(),
        _ => format,
    }
}

impl DataTransfer {
    /// The data of a `paste` event, or with nothing that of a `copy` or `cut`
    /// event, which a listener fills.
    pub(crate) fn clipboard(content: Option<&ClipboardContent>) -> Self {
        let items = content.map_or_else(Vec::new, |content| {
            let known = [("text/plain", &content.text), ("text/html", &content.html)];
            let known = known
                .into_iter()
                .filter_map(|(format, data)| Some((format.to_owned(), data.clone()?)))
                .filter(|(_, data)| !data.is_empty());
            known.chain(content.custom.iter().cloned()).collect()
        });
        let store = Rc::new(DataStore {
            items: RefCell::new(items),
            files: RefCell::default(),
            effect_allowed: Cell::new("uninitialized"),
        });
        let mode = if content.is_some() {
            Mode::ReadOnly
        } else {
            Mode::ReadWrite
        };
        Self::view(&store, mode, false, "none")
    }

    /// The data as it goes on the clipboard.
    pub(crate) fn clipboard_content(&self) -> ClipboardContent {
        let mut content = ClipboardContent::default();
        for (format, data) in self.store.items.borrow().iter() {
            match format.as_str() {
                "text/plain" => content.text = Some(data.clone()),
                "text/html" => content.html = Some(data.clone()),
                _ => content.custom.push((format.clone(), data.clone())),
            }
        }
        content
    }

    /// The formats set, in order, and `Files` when files are dragged.
    pub fn types(&self) -> Vec<String> {
        let mut types: Vec<String> = self
            .store
            .items
            .borrow()
            .iter()
            .map(|(format, _)| format.clone())
            .collect();
        if !self.store.files.borrow().is_empty() {
            types.push("Files".into());
        }
        types
    }

    /// The data for `format`, or empty while the data is protected.
    pub fn get_data(&self, format: &str) -> String {
        if self.mode == Mode::Protected {
            return String::new();
        }
        let format = normalize_format(format);
        self.store
            .items
            .borrow()
            .iter()
            .find(|(item, _)| *item == format)
            .map(|(_, data)| data.clone())
            .unwrap_or_default()
    }

    /// Set the data for `format`, in `dragstart`, `copy` and `cut` only. A
    /// `copy` or `cut` puts it on the clipboard when the listener also
    /// prevents the default action.
    pub fn set_data(&self, format: &str, data: &str) {
        if self.mode != Mode::ReadWrite {
            return;
        }
        let format = normalize_format(format);
        let mut items = self.store.items.borrow_mut();
        match items.iter_mut().find(|(item, _)| *item == format) {
            Some(item) => item.1 = data.to_owned(),
            None => items.push((format, data.to_owned())),
        }
    }

    /// Remove `format`'s data, or all of it, where [`Self::set_data`] works.
    pub fn clear_data(&self, format: Option<&str>) {
        if self.mode != Mode::ReadWrite {
            return;
        }
        let mut items = self.store.items.borrow_mut();
        match format.map(normalize_format) {
            Some(format) => items.retain(|(item, _)| *item != format),
            None => items.clear(),
        }
    }

    /// The operation this event asks for: `none`, `copy`, `link` or `move`.
    pub fn drop_effect(&self) -> &'static str {
        self.drop_effect.get()
    }

    /// Ask for an operation; anything but the four names is ignored.
    pub fn set_drop_effect(&self, effect: &str) {
        if let Some(effect) = DROP_EFFECTS.iter().find(|name| **name == effect) {
            self.drop_effect.set(effect);
        }
    }

    /// The operations the source allows, as the web's `effectAllowed`.
    pub fn effect_allowed(&self) -> &'static str {
        match self.store.effect_allowed.get() {
            "uninitialized" if self.target_side => "all",
            effect => effect,
        }
    }

    /// Set the operations the source allows, in `dragstart` only.
    pub fn set_effect_allowed(&self, effect: &str) {
        if self.mode != Mode::ReadWrite {
            return;
        }
        if let Some(effect) = EFFECTS_ALLOWED.iter().find(|name| **name == effect) {
            self.store.effect_allowed.set(effect);
        }
    }

    /// The files dragged in from outside, readable on `drop` only.
    pub fn files(&self) -> Vec<DroppedFile> {
        if self.mode != Mode::ReadOnly {
            return Vec::new();
        }
        self.store.files.borrow().clone()
    }

    fn view(store: &Rc<DataStore>, mode: Mode, target_side: bool, effect: &'static str) -> Self {
        Self {
            store: store.clone(),
            mode,
            target_side,
            drop_effect: Rc::new(Cell::new(effect)),
        }
    }
}

/// The operations an `effectAllowed` value lets through.
fn allows(effect_allowed: &str, operation: &str) -> bool {
    match effect_allowed {
        "all" | "uninitialized" => operation != "none",
        "copyLink" => matches!(operation, "copy" | "link"),
        "copyMove" => matches!(operation, "copy" | "move"),
        "linkMove" => matches!(operation, "link" | "move"),
        single => single == operation && operation != "none",
    }
}

#[derive(Debug)]
pub(crate) struct ActiveDrag {
    /// The dragged element; `None` for files from outside.
    source: Option<NodeHandle>,
    store: Rc<DataStore>,
    /// The element the last step was over.
    current: Option<NodeHandle>,
    /// The operation the last `dragover` accepted, or `none`.
    operation: &'static str,
    point: (f32, f32),
    modifiers: Modifiers,
}

#[derive(Debug, Default)]
pub(crate) enum DragState {
    #[default]
    Idle,
    /// A main-button press on a draggable element, not yet moved far enough.
    Armed {
        source: NodeHandle,
        at: (f32, f32),
        buttons: Buttons,
        /// The press was on the page's selection, which the drag carries.
        selection: bool,
    },
    Active(ActiveDrag),
}

impl Document {
    /// The element a press on `target` would drag: the nearest inclusive
    /// ancestor with a `draggable` attribute that says `true`, or without
    /// one that drags by default (a link or an image). One that says `false`
    /// stops the search.
    pub(crate) fn draggable_source(&self, target: NodeHandle) -> Result<Option<NodeHandle>, Error> {
        self.with_engine(|engine| {
            let mut node = Some(target);
            while let Some(current) = node {
                match engine.attribute(current, "draggable").ok().flatten() {
                    Some(value) if value.eq_ignore_ascii_case("true") => return Some(current),
                    Some(value) if value.eq_ignore_ascii_case("false") => return None,
                    _ if engine.drags_by_default(current).unwrap_or(false) => return Some(current),
                    _ => {}
                }
                node = engine.parent(current).ok().flatten();
            }
            None
        })
    }

    /// Whether `target` is a link or inside one.
    pub(crate) fn in_link(&self, target: NodeHandle) -> Result<bool, Error> {
        self.with_engine(|engine| {
            let mut node = Some(target);
            while let Some(current) = node {
                if engine.is_link(current) {
                    return true;
                }
                node = engine.parent(current).ok().flatten();
            }
            false
        })
    }

    /// Arm a drag after a main-button press on a draggable element.
    pub(crate) fn arm_drag(&self, source: NodeHandle, at: (f32, f32), buttons: Buttons) {
        *self.inner.drag.borrow_mut() = DragState::Armed {
            source,
            at,
            buttons,
            selection: false,
        };
    }

    /// Arm a drag of the page's selection after a main-button press on it.
    pub(crate) fn arm_selection_drag(&self, pressed: NodeHandle, at: (f32, f32), buttons: Buttons) {
        *self.inner.drag.borrow_mut() = DragState::Armed {
            source: pressed,
            at,
            buttons,
            selection: true,
        };
    }

    /// The data a drag starts with before `dragstart`: a selection's, a
    /// link's or an image's (default-drag-v1).
    fn default_drag_data(
        &self,
        source: NodeHandle,
        selection: bool,
    ) -> Result<Vec<(String, String)>, Error> {
        let item = |format: &str, data: String| (format.to_owned(), data);
        if selection {
            let (html, text) = self.with_engine_mut(|engine| {
                Ok((
                    engine.page_selection_html()?,
                    engine.page_selection_text(true)?,
                ))
            })?;
            let html = html.map(|html| item("text/html", html));
            return Ok(html.into_iter().chain([item("text/plain", text)]).collect());
        }
        self.with_engine(|engine| {
            if engine.is_link(source) {
                let href = engine
                    .attribute(source, "href")?
                    .unwrap_or_default()
                    .to_owned();
                return Ok(vec![
                    item("text/uri-list", href.clone()),
                    item("text/plain", href),
                    item("text/html", engine.outer_html(source)?),
                ]);
            }
            if engine.drags_by_default(source)? {
                let src = engine
                    .attribute(source, "src")?
                    .unwrap_or_default()
                    .to_owned();
                return Ok(vec![
                    item("text/uri-list", src),
                    item("text/html", engine.outer_html(source)?),
                ]);
            }
            Ok::<_, div_engine::EngineError>(Vec::new())
        })?
        .map_err(Into::into)
    }

    /// Forget an armed drag: the button went up first.
    pub(crate) fn disarm_drag(&self) {
        let mut drag = self.inner.drag.borrow_mut();
        if matches!(*drag, DragState::Armed { .. }) {
            *drag = DragState::Idle;
        }
    }

    pub(crate) fn drag_active(&self) -> bool {
        matches!(*self.inner.drag.borrow(), DragState::Active(_))
    }

    /// After a mouse move was dispatched: start the armed drag if the move
    /// went far enough. Returns whether a drag started.
    pub(crate) fn maybe_start_drag(
        &self,
        x: f32,
        y: f32,
        modifiers: Modifiers,
    ) -> Result<bool, Error> {
        let (source, at, buttons, selection) = match *self.inner.drag.borrow() {
            DragState::Armed {
                source,
                at,
                buttons,
                selection,
            } => (source, at, buttons, selection),
            _ => return Ok(false),
        };
        if (x - at.0).abs() < DRAG_THRESHOLD && (y - at.1).abs() < DRAG_THRESHOLD {
            return Ok(false);
        }
        *self.inner.drag.borrow_mut() = DragState::Idle;
        if !self.target_is_live(source)? {
            return Ok(false);
        }
        let store = Rc::new(DataStore {
            items: RefCell::new(self.default_drag_data(source, selection)?),
            files: RefCell::default(),
            effect_allowed: Cell::new("uninitialized"),
        });
        let start = self.drag_event(
            "dragstart",
            source,
            at,
            buttons,
            modifiers,
            DataTransfer::view(&store, Mode::ReadWrite, false, "none"),
        )?;
        self.dispatch_to(source, &start)?;
        if start.default_prevented() {
            return Ok(false);
        }
        // The drag takes the mouse: the page sees the pointer cancelled.
        self.cancel_mouse_for_drag(source)?;
        *self.inner.drag.borrow_mut() = DragState::Active(ActiveDrag {
            source: Some(source),
            store,
            current: None,
            operation: "none",
            point: (x, y),
            modifiers,
        });
        Ok(true)
    }

    /// One step of the drag at `(x, y)`: the pointer moved, or a file
    /// dragged in from outside moved.
    pub(crate) fn drag_step(
        &self,
        x: f32,
        y: f32,
        buttons: Buttons,
        modifiers: Modifiers,
    ) -> Result<(), Error> {
        let (source, store, previous) = match &mut *self.inner.drag.borrow_mut() {
            DragState::Active(drag) => {
                drag.point = (x, y);
                drag.modifiers = modifiers;
                (drag.source, drag.store.clone(), drag.current)
            }
            _ => return Ok(()),
        };
        if let Some(source) = source.filter(|source| self.target_is_live(*source).unwrap_or(false))
        {
            let drag = self.drag_event(
                "drag",
                source,
                (x, y),
                buttons,
                modifiers,
                DataTransfer::view(&store, Mode::Protected, false, "none"),
            )?;
            self.dispatch_to(source, &drag)?;
            if drag.default_prevented() {
                return self.end_drag(true);
            }
        }
        let under = self.with_engine_mut(|engine| {
            Ok(engine.hit_test(x, y)?.unwrap_or_else(|| engine.root()))
        })?;
        let previous = previous.filter(|node| self.target_is_live(*node).unwrap_or(false));
        if previous != Some(under) {
            let enter = self.drag_event(
                "dragenter",
                under,
                (x, y),
                buttons,
                modifiers,
                DataTransfer::view(&store, Mode::Protected, true, "none"),
            )?;
            self.dispatch_to(under, &enter)?;
            if let Some(previous) = previous {
                let leave = self.drag_event(
                    "dragleave",
                    previous,
                    (x, y),
                    buttons,
                    modifiers,
                    DataTransfer::view(&store, Mode::Protected, true, "none"),
                )?;
                self.dispatch_to(previous, &leave)?;
            }
        }
        let view = DataTransfer::view(&store, Mode::Protected, true, "none");
        let over = self.drag_event("dragover", under, (x, y), buttons, modifiers, view.clone())?;
        self.dispatch_to(under, &over)?;
        let allowed = store.effect_allowed.get();
        let operation = if !over.default_prevented() {
            // A text field that can change takes text without a listener, and
            // an editing host takes formatted text too.
            let takes = self.takes_dropped_text(under, &store)?.is_some()
                || self
                    .host_for_drop(under, source, modifiers, &store)?
                    .is_some();
            if takes && allows(allowed, "copy") {
                "copy"
            } else {
                "none"
            }
        } else if allows(allowed, view.drop_effect()) {
            view.drop_effect()
        } else {
            ["copy", "move", "link"]
                .into_iter()
                .find(|operation| allows(allowed, operation))
                .unwrap_or("none")
        };
        if let DragState::Active(drag) = &mut *self.inner.drag.borrow_mut() {
            drag.current = Some(under);
            drag.operation = operation;
        }
        Ok(())
    }

    /// A step at `(x, y)` unless the last step was there: a release away
    /// from the last move drops where it happens.
    pub(crate) fn drag_step_if_moved(
        &self,
        x: f32,
        y: f32,
        buttons: Buttons,
        modifiers: Modifiers,
    ) -> Result<(), Error> {
        let moved = match &*self.inner.drag.borrow() {
            DragState::Active(drag) => drag.point != (x, y) || drag.current.is_none(),
            _ => false,
        };
        if moved {
            self.drag_step(x, y, buttons, modifiers)?;
        }
        Ok(())
    }

    /// The pointer left the window during a drag: the element it was over
    /// gets `dragleave`, and nothing accepts the drop until it comes back.
    pub(crate) fn drag_left_window(&self) -> Result<(), Error> {
        let (store, current, point, modifiers) = match &mut *self.inner.drag.borrow_mut() {
            DragState::Active(drag) => {
                drag.operation = "none";
                (
                    drag.store.clone(),
                    drag.current.take(),
                    drag.point,
                    drag.modifiers,
                )
            }
            _ => return Ok(()),
        };
        if let Some(current) = current.filter(|node| self.target_is_live(*node).unwrap_or(false)) {
            let leave = self.drag_event(
                "dragleave",
                current,
                point,
                Buttons::NONE,
                modifiers,
                DataTransfer::view(&store, Mode::Protected, true, "none"),
            )?;
            self.dispatch_to(current, &leave)?;
        }
        Ok(())
    }

    /// The drag ends at its last point: a release drops, Escape cancels.
    pub(crate) fn end_drag(&self, cancelled: bool) -> Result<(), Error> {
        let drag = match std::mem::take(&mut *self.inner.drag.borrow_mut()) {
            DragState::Active(drag) => drag,
            other => {
                *self.inner.drag.borrow_mut() = other;
                return Ok(());
            }
        };
        let point = drag.point;
        let modifiers = drag.modifiers;
        let current = drag
            .current
            .filter(|node| self.target_is_live(*node).unwrap_or(false));
        let mut done = "none";
        if !cancelled {
            if let Some(current) = current {
                if drag.operation != "none" {
                    let view =
                        DataTransfer::view(&drag.store, Mode::ReadOnly, true, drag.operation);
                    let drop = self.drag_event(
                        "drop",
                        current,
                        point,
                        Buttons::NONE,
                        modifiers,
                        view.clone(),
                    )?;
                    self.dispatch_to(current, &drop)?;
                    if drop.default_prevented() {
                        done = view.drop_effect();
                    } else if let Some(text) = self.takes_dropped_text(current, &drag.store)? {
                        self.drop_text(current, point, &text)?;
                        done = drag.operation;
                    } else if let Some(host) =
                        self.host_for_drop(current, drag.source, modifiers, &drag.store)?
                    {
                        self.drop_in_host(host, point, &view)?;
                        done = drag.operation;
                    }
                } else {
                    let leave = self.drag_event(
                        "dragleave",
                        current,
                        point,
                        Buttons::NONE,
                        modifiers,
                        DataTransfer::view(&drag.store, Mode::Protected, true, "none"),
                    )?;
                    self.dispatch_to(current, &leave)?;
                }
            }
        }
        if let Some(source) = drag
            .source
            .filter(|source| self.target_is_live(*source).unwrap_or(false))
        {
            let end = self.drag_event(
                "dragend",
                source,
                point,
                Buttons::NONE,
                modifiers,
                DataTransfer::view(&drag.store, Mode::Protected, false, done),
            )?;
            self.dispatch_to(source, &end)?;
        }
        Ok(())
    }

    /// Files dragged in from outside the window moved to `(x, y)`, in CSS
    /// pixels: the first call starts the drag, as `dragenter` from the
    /// system does. A call while another drag runs adds nothing.
    pub fn dispatch_file_drag_move(
        &self,
        x: f32,
        y: f32,
        paths: &[PathBuf],
        modifiers: Modifiers,
    ) -> Result<(), Error> {
        if !x.is_finite() || !y.is_finite() {
            return Err(Error::InvalidArgument("drag coordinates must be finite"));
        }
        let start = match &*self.inner.drag.borrow() {
            DragState::Active(drag) => {
                if drag.source.is_some() {
                    return Ok(());
                }
                false
            }
            _ => true,
        };
        if start {
            let store = Rc::new(DataStore {
                items: RefCell::default(),
                files: RefCell::new(paths.iter().map(DroppedFile::from_path).collect()),
                effect_allowed: Cell::new("copy"),
            });
            *self.inner.drag.borrow_mut() = DragState::Active(ActiveDrag {
                source: None,
                store,
                current: None,
                operation: "none",
                point: (x, y),
                modifiers,
            });
        }
        self.drag_step(x, y, Buttons::NONE, modifiers)
    }

    /// Files dragged in from outside were dropped at `(x, y)`: a last step
    /// there, then `drop` if the page accepted them. `paths` are the files
    /// the system dropped.
    pub fn dispatch_file_drop(
        &self,
        x: f32,
        y: f32,
        paths: &[PathBuf],
        modifiers: Modifiers,
    ) -> Result<(), Error> {
        self.dispatch_file_drag_move(x, y, paths, modifiers)?;
        if let DragState::Active(drag) = &*self.inner.drag.borrow() {
            if drag.source.is_none() {
                *drag.store.files.borrow_mut() = paths.iter().map(DroppedFile::from_path).collect();
            }
        }
        self.end_drag(false)
    }

    /// Files dragged in from outside left the window or the drag was
    /// cancelled: as pinned Chromium, no event follows.
    pub fn dispatch_file_drag_cancel(&self) -> Result<(), Error> {
        let mut drag = self.inner.drag.borrow_mut();
        if matches!(&*drag, DragState::Active(active) if active.source.is_none()) {
            *drag = DragState::Idle;
        }
        Ok(())
    }

    /// The text a drop on `target` puts in it: its `text/plain` when it is
    /// a text field the user can change, else `None`.
    fn takes_dropped_text(
        &self,
        target: NodeHandle,
        store: &DataStore,
    ) -> Result<Option<String>, Error> {
        let editable = self.target_is_live(target)?
            && self.with_engine(|engine| engine.can_edit_text(target).unwrap_or(false))?;
        if !editable {
            return Ok(None);
        }
        Ok(store
            .items
            .borrow()
            .iter()
            .find(|(format, _)| format == "text/plain")
            .map(|(_, text)| text.clone()))
    }

    /// The editing host that takes what is dropped on `target` by itself.
    /// A selection dragged inside one host would have to move, which only a
    /// copy (with Ctrl) does not.
    fn host_for_drop(
        &self,
        target: NodeHandle,
        source: Option<NodeHandle>,
        modifiers: Modifiers,
        store: &DataStore,
    ) -> Result<Option<NodeHandle>, Error> {
        let has_text = store
            .items
            .borrow()
            .iter()
            .any(|(format, _)| matches!(format.as_str(), "text/plain" | "text/html"));
        if !has_text || !self.target_is_live(target)? {
            return Ok(None);
        }
        let live = source.filter(|source| self.target_is_live(*source).unwrap_or(false));
        let (host, from) = self.with_engine(|engine| {
            Ok::<_, div_engine::EngineError>((
                engine.editing_host_of(target)?,
                match live {
                    Some(source) => engine.editing_host_of(source)?,
                    None => None,
                },
            ))
        })??;
        Ok(host.filter(|host| from != Some(*host) || modifiers.contains(Modifiers::CTRL)))
    }

    /// Put dropped text in a field at `(x, y)`: the field takes the focus,
    /// the text goes in as `insertFromDrop` and stays selected.
    fn drop_text(&self, field: NodeHandle, (x, y): (f32, f32), text: &str) -> Result<(), Error> {
        self.focus_element(field)?;
        if self.with_engine(|engine| engine.focused())? != Some(field) {
            return Ok(());
        }
        self.mutate_control(field, false, |engine| {
            engine.press_text(field, x, y, 1, false)?;
            engine.release_text().map(|_| ())
        })?;
        if !self.before_edit(field, InputType::InsertFromDrop, Some(text), false)? {
            return Ok(());
        }
        let edit = self.mutate_control(field, false, |engine| {
            let start = engine
                .control_state(field)?
                .map_or(0, |state| state.selection().0);
            let edit = engine.enter_text(field, text, TextEntry::Pasted)?;
            let end = start + edit.inserted.len();
            engine.set_selection_range(field, start, end, SelectionDirection::Forward)?;
            Ok(edit)
        })?;
        if edit.edited {
            self.after_edit(
                field,
                InputType::InsertFromDrop,
                Some(&edit.inserted),
                false,
            )?;
        }
        Ok(())
    }

    fn drag_event(
        &self,
        name: &str,
        node: NodeHandle,
        (x, y): (f32, f32),
        buttons: Buttons,
        modifiers: Modifiers,
        data: DataTransfer,
    ) -> Result<Event, Error> {
        let (offset_x, offset_y) = self.with_engine_mut(|engine| engine.local_point(node, x, y))?;
        let client = Point::new(f64::from(x), f64::from(y));
        let info = MouseInfo {
            button: Some(crate::MouseButton::Main),
            buttons,
            client,
            offset: Point::new(f64::from(offset_x), f64::from(offset_y)),
            screen: client,
            movement: Point::default(),
            modifiers,
            detail: 0,
        };
        let mut event =
            Event::from_mouse_info(name, crate::pointer::PointerId::MOUSE.engine(), info);
        event.set_data_transfer(data);
        Ok(event)
    }
}
