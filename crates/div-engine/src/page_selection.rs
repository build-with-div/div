//! The selection of the page's text: what the mouse and the keyboard select,
//! and what script sets. `selected_paint.rs` shows it.
//!
//! The text of `<input>` and `<textarea>` has its own selection
//! (`text_caret.rs`). The expected ends, texts and scroll offsets are recorded
//! from Chromium 147 in `tests/fidelity/fixtures/text-selection-v1`.

use crate::page_text::{authored_children, PageText, Place};
use crate::{Engine, EngineError, InvalidationClass, NodeHandle, SceneRect};
use div_dom::{ElementTag, NodeId, ReplacedResourceKind};
use div_style::{Overflow, UserSelect};

#[path = "editing_caret.rs"]
mod editing_caret;
#[path = "editing_host.rs"]
mod editing_host;
mod field_menu;
mod press_site;
mod selection_hit;
pub(crate) use editing_host::editable_attribute;
pub use editing_host::{HostEditKind, HostMove, HostMovePlan};

/// How near to a scroller's edge a dragged selection scrolls it, in CSS
/// pixels (`autoscroll` in the captures).
const AUTOSCROLL_EDGE: f32 = 20.0;

/// An end of a selection: a byte offset in a text node, or a child index in
/// an element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PagePoint {
    /// The text node or element.
    pub node: NodeHandle,
    /// The byte offset or the child index.
    pub offset: usize,
}

/// The selection of the page. With equal ends it is only a caret, which shows
/// nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageSelection {
    /// Where the selection began.
    pub anchor: PagePoint,
    /// The end that moves.
    pub focus: PagePoint,
}

impl PageSelection {
    /// Whether nothing is between the ends.
    pub fn is_collapsed(&self) -> bool {
        self.anchor == self.focus
    }
}

/// Where a key takes the selection's focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionMove {
    /// The next or the previous character.
    Character,
    /// The end of the next word or the start of the previous one.
    Word,
    /// The line below or above.
    Line,
    /// The end or the start of the line.
    LineEdge,
    /// The end or the start of the page.
    Document,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    Character,
    Word,
    Paragraph,
}

/// What a press selected, which a drag and a Shift+click extend.
#[derive(Debug, Clone, Copy)]
struct Origin {
    scroll_from: Option<NodeHandle>,
    start: PagePoint,
    end: PagePoint,
    unit: Unit,
    /// The button is down and the pointer extends the selection.
    held: bool,
    /// The press was on the selection, which stays unless the button is
    /// released where it went down.
    on_selection: bool,
    /// The press took a whole `user-select: all` element.
    whole: bool,
}

/// What a press would select. [`Engine::commit_page_press`] does it, unless
/// a `selectstart` listener refuses.
#[derive(Debug, Clone, Copy)]
pub struct PagePress {
    change: Option<(PageSelection, Origin)>,
    /// Where `selectstart` goes, or `None` if the press falls on the
    /// selection.
    pub select_start: Option<NodeHandle>,
}

#[derive(Debug, Default)]
pub(crate) struct PageSelectionState {
    host_history: editing_host::HostHistory,
    caret_position: Option<(NodeHandle, PagePoint)>,
    pub(crate) caret_hidden: bool,
    selection: Option<PageSelection>,
    origin: Option<Origin>,
    /// The pointer of a drag, for scrolling at an edge.
    pointer: Option<(f32, f32)>,
    /// A drag is scrolling the pressed text.
    scrolling: bool,
    /// Where Up and Down stay, in device pixels.
    column: Option<f32>,
    /// The focus, while its caret is at the end of a line that wraps there
    /// and not at the start of the next one.
    upstream: Option<PagePoint>,
    /// `selectionchange` is due.
    changed: bool,
}

/// A gap in the page's text with the place that stands for it.
type End = (usize, Place);

/// How far a frame scrolls for a pointer at `at` near or past an edge.
fn autoscroll_step(at: f32, start: f32, size: f32) -> f64 {
    let first = start + AUTOSCROLL_EDGE;
    let last = start + size - 1.0 - AUTOSCROLL_EDGE;
    f64::from((at - first).min(0.0) + (at - last).max(0.0))
}

impl Engine {
    pub(crate) fn page_point(&self, (node, offset): Place) -> Option<PagePoint> {
        let index = self.node_slots.get(&node)?;
        Some(PagePoint {
            node: self.handle_for_slot(*index),
            offset,
        })
    }

    fn page_gap(&self, page: &PageText, point: PagePoint) -> Option<usize> {
        let node = self.resolve(point.node).ok()?;
        page.gap_of(&self.document, (node, point.offset))
    }

    /// The selection that both ends make. At the start of a block, the later
    /// end is in the block and not in its text.
    fn page_selection_between(
        &self,
        page: &PageText,
        anchor: End,
        focus: End,
    ) -> Option<PageSelection> {
        let end = |(gap, place)| page.block_place(&self.document, gap).unwrap_or(place);
        let (anchor, focus) = match anchor.0.cmp(&focus.0) {
            std::cmp::Ordering::Equal => (anchor.1, anchor.1),
            std::cmp::Ordering::Less => (anchor.1, end(focus)),
            std::cmp::Ordering::Greater => (end(anchor), focus.1),
        };
        Some(PageSelection {
            anchor: self.page_point(anchor)?,
            focus: self.page_point(focus)?,
        })
    }

    /// The page's selection. An end in a tree that left the document takes
    /// the selection with it, and an offset stays inside its node.
    pub fn page_selection(&self) -> Option<PageSelection> {
        let selection = self.page_selection.selection?;
        let live = |point: PagePoint| {
            let node = self.resolve(point.node).ok()?;
            if !self.node_is_connected(node) {
                return None;
            }
            let offset = match &self.document.node(node).text {
                Some(text) => {
                    crate::interaction::scalar_boundary(text, point.offset.min(text.len()))
                }
                None => point
                    .offset
                    .min(authored_children(&self.document, node).count()),
            };
            Some(PagePoint { offset, ..point })
        };
        Some(PageSelection {
            anchor: live(selection.anchor)?,
            focus: live(selection.focus)?,
        })
    }

    /// Each end of the selection, and of what a drag extends from.
    fn selection_ends(&mut self) -> impl Iterator<Item = &mut PagePoint> {
        let state = &mut self.page_selection;
        let selection = state.selection.iter_mut();
        let origin = state.origin.iter_mut();
        selection
            .flat_map(|selection| [&mut selection.anchor, &mut selection.focus])
            .chain(origin.flat_map(|origin| [&mut origin.start, &mut origin.end]))
    }

    /// The parent of `node`, how many children are before it, and whether
    /// the selection has to follow a change there.
    fn selection_place(&self, node: NodeId) -> Option<(NodeHandle, usize)> {
        let state = &self.page_selection;
        if state.selection.is_none() && state.origin.is_none() {
            return None;
        }
        let parent = self.document.node(node).parent;
        let handle = self.handle_for_slot(*self.node_slots.get(&parent)?);
        let index = authored_children(&self.document, parent).position(|child| child == node)?;
        Some((handle, index))
    }

    /// `node` is about to leave its place. An end inside it goes to the
    /// place it had, and an end behind it in its parent moves up (DOM §5.5,
    /// live range pre-remove steps). `selectionchange` is not sent for this
    /// (`tests/fidelity/fixtures/list-rows-v1`).
    pub(crate) fn move_selection_for_removal(&mut self, node: NodeId) {
        let Some((parent, index)) = self.selection_place(node) else {
            return;
        };
        let inside: Vec<bool> = self
            .selection_ends()
            .map(|end| end.node)
            .collect::<Vec<_>>()
            .into_iter()
            .map(|end| {
                let mut current = self.resolve(end).unwrap_or(NodeId::NONE);
                while !current.is_none() && current != node {
                    current = self.document.node(current).parent;
                }
                current == node
            })
            .collect();
        for (end, inside) in self.selection_ends().zip(inside) {
            if inside {
                *end = PagePoint {
                    node: parent,
                    offset: index,
                };
            } else if end.node == parent && end.offset > index {
                end.offset -= 1;
            }
        }
    }

    /// `node` came to its place: an end behind it in its parent moves down
    /// (DOM §4.2.3, insert).
    pub(crate) fn move_selection_for_insertion(&mut self, node: NodeId) {
        let Some((parent, index)) = self.selection_place(node) else {
            return;
        };
        for end in self.selection_ends() {
            if end.node == parent && end.offset > index {
                end.offset += 1;
            }
        }
    }

    /// The text of `node` was replaced: an end in it goes to its start (DOM
    /// §4.10, replace data).
    pub(crate) fn reset_selection_in_text(&mut self, node: NodeHandle) {
        let mut changed = false;
        for end in self.selection_ends() {
            if end.node == node && end.offset != 0 {
                end.offset = 0;
                changed = true;
            }
        }
        self.page_selection.changed |= changed;
    }

    /// Select from `anchor` to `focus`, as script does. Returns whether the
    /// selection changed.
    pub fn set_page_selection(
        &mut self,
        anchor: PagePoint,
        focus: PagePoint,
    ) -> Result<bool, EngineError> {
        for point in [anchor, focus] {
            let node = self.resolve(point.node)?;
            let valid = match &self.document.node(node).text {
                Some(text) => text.is_char_boundary(point.offset),
                None => point.offset <= authored_children(&self.document, node).count(),
            };
            if !valid {
                return Err(EngineError::InvalidSelection);
            }
        }
        self.page_selection.origin = None;
        self.page_selection.column = None;
        Ok(self.replace_page_selection(Some(PageSelection { anchor, focus })))
    }

    /// Select nothing. Returns whether anything was selected.
    pub fn clear_page_selection(&mut self) -> bool {
        self.page_selection.origin = None;
        self.page_selection.column = None;
        self.replace_page_selection(None)
    }

    fn replace_page_selection(&mut self, selection: Option<PageSelection>) -> bool {
        if self.page_selection.upstream.take().is_some() {
            self.mark_dirty_flags(InvalidationClass::Paint);
        }
        if self.page_selection.selection == selection {
            return false;
        }
        self.page_selection.selection = selection;
        self.page_selection.changed = true;
        if self.editing_caret_point().is_some() || self.page_selection.caret_position.is_some() {
            self.restart_editing_caret_blink();
        }
        // Which text is painted anew is found when the frame is recorded.
        self.mark_dirty_flags(InvalidationClass::Paint);
        true
    }

    /// Whether the selection changed since [`Self::take_page_selection_change`].
    pub fn page_selection_changed(&self) -> bool {
        self.page_selection.changed
    }

    /// Whether the selection changed since the last call.
    pub fn take_page_selection_change(&mut self) -> bool {
        std::mem::take(&mut self.page_selection.changed)
    }

    /// The text of the selection as `Selection.toString()` gives it, or with
    /// `copied` as a copy takes it: without `text-transform`, and with plain
    /// spaces for no-break spaces.
    pub fn page_selection_text(&mut self, copied: bool) -> Result<String, EngineError> {
        self.update()?;
        let Some(page) = PageText::build(self) else {
            return Ok(String::new());
        };
        Ok(self
            .selected_gaps(&page)
            .filter(|&(from, to)| !selection_hit::empty_range(&page, from, to))
            .map(|(from, to)| page.text(&self.document, from, to, copied))
            .unwrap_or_default())
    }

    /// The gaps the selection is between, in order.
    pub(crate) fn selected_gaps(&self, page: &PageText) -> Option<(usize, usize)> {
        let selection = self.page_selection()?;
        if selection.is_collapsed() {
            return None;
        }
        let anchor = self.page_gap(page, selection.anchor)?;
        let focus = self.page_gap(page, selection.focus)?;
        Some((anchor.min(focus), anchor.max(focus)))
    }

    /// `user-select` in effect on a node, and the outermost element that is
    /// selected only as a whole with it.
    pub(crate) fn effective_user_select(&self, node: NodeId) -> (UserSelect, Option<NodeId>) {
        // Inert content can't be selected (form-extras-v1, `inert`).
        if self.node_has_inert_attribute(node) {
            return (UserSelect::None, None);
        }
        let mut effective = None;
        let mut whole = None;
        let mut current = node;
        while !current.is_none() {
            let data = self.document.node(current);
            let own = data.style.user_select;
            if data.tag != ElementTag::Text && own != UserSelect::Auto {
                let effective = *effective.get_or_insert(own);
                if effective != UserSelect::All || own != UserSelect::All {
                    break;
                }
                whole = Some(current);
            }
            current = data.parent;
        }
        (effective.unwrap_or(UserSelect::Text), whole)
    }

    /// Whether a press on the node belongs to a control and not to the text.
    pub(crate) fn is_in_control(&self, mut node: NodeId) -> bool {
        while !node.is_none() {
            let data = self.document.node(node);
            if data.form_control.is_some() || data.tag == ElementTag::Button {
                return true;
            }
            node = data.parent;
        }
        false
    }

    /// The gaps around a whole `user-select: all` element.
    fn whole_element(&self, page: &PageText, item: usize) -> Option<(usize, usize)> {
        let node = page.items.get(item)?.node;
        if node.is_none() {
            return None;
        }
        page.range_of(self.effective_user_select(node).1?)
    }

    /// Whether a press on the element is not the page's: Chromium starts no
    /// selection on a `<canvas>` or an image and keeps the one there is
    /// (text-selection-v1, `canvas-*` and `image-*`), and so for a `<video>`,
    /// whatever it shows (video-frames-v1, `press`). An inline `<svg>` is
    /// like any other block.
    fn is_picture(&self, node: NodeId) -> bool {
        let replaced = self.document.node(node).replaced.as_ref();
        replaced.is_some_and(|content| {
            matches!(
                content.resource,
                ReplacedResourceKind::Image(_)
                    | ReplacedResourceKind::StaticSvg(_)
                    | ReplacedResourceKind::MissingImage
                    | ReplacedResourceKind::Canvas(_)
                    | ReplacedResourceKind::TransparentCanvas
                    | ReplacedResourceKind::MediaPoster(_)
                    | ReplacedResourceKind::VideoFrame
            )
        })
    }

    /// What a press of a mouse button at a viewport point in CSS pixels does
    /// to the selection. `extend` moves the focus, as Shift does; `primary`
    /// is the left button, which can also drag. `None` leaves the selection.
    pub fn page_press(
        &mut self,
        target: NodeHandle,
        (x, y): (f32, f32),
        clicks: u32,
        extend: bool,
        primary: bool,
    ) -> Result<Option<PagePress>, EngineError> {
        self.update()?;
        let node = self.resolve(target)?;
        if self.is_in_control(node)
            || self.effective_user_select(node).0 == UserSelect::None
            || self.is_picture(node)
            || self.is_on_scrollbar(node, x, y)
        {
            return Ok(None);
        }
        let Some(page) = PageText::build(self) else {
            return Ok(None);
        };
        let point = self.device_point(x, y);
        let clicks = if primary { clicks } else { 1 };
        Ok(self.press_in(&page, node, point, clicks, extend && primary, primary))
    }

    fn press_in(
        &self,
        page: &PageText,
        target: NodeId,
        (x, y): (f32, f32),
        clicks: u32,
        extend: bool,
        primary: bool,
    ) -> Option<PagePress> {
        let (gap, item) = self.selection_hit(page, Some(target), x, y)?;
        let on = page.items.get(item)?;
        if !on.selectable {
            return self.press_beside_unselectable(on, self.node_handle(target)?);
        }
        let scroll_from = self
            .selection_scroll_origin(target, on)
            .filter(|_| page.is_on_line(item, x, y));
        let on_text = scroll_from.is_some();
        // Beside the text, `selectstart` goes to the element there.
        let mut started = target;
        if on_text && !on.node.is_none() {
            started = on.node;
            if self.document.node(started).tag == ElementTag::Text {
                started = self.document.node(started).parent;
            }
        }
        let select_start = Some(self.page_point((started, 0))?.node);
        let current = self.page_selection();
        if let Some(current) = current.filter(|_| extend) {
            let origin = Origin {
                scroll_from,
                held: true,
                on_selection: false,
                ..self.page_selection.origin.unwrap_or(Origin {
                    scroll_from,
                    start: current.anchor,
                    end: current.anchor,
                    unit: Unit::Character,
                    held: true,
                    on_selection: false,
                    whole: false,
                })
            };
            return Some(PagePress::new(
                self.extended(page, &origin, gap, item)?,
                origin,
                select_start,
            ));
        }
        let unit = match clicks {
            0 | 1 => Unit::Character,
            2 => Unit::Word,
            _ => Unit::Paragraph,
        };
        let over_selection = unit == Unit::Character
            && on_text
            && self
                .selected_gaps(page)
                .is_some_and(|(from, to)| (from..to).contains(&item));
        if over_selection {
            let selection = current?;
            return primary.then_some(PagePress::new(
                selection,
                Origin {
                    scroll_from,
                    start: selection.anchor,
                    end: selection.focus,
                    unit,
                    held: true,
                    on_selection: true,
                    whole: false,
                },
                None,
            ));
        }
        let whole = self.whole_element(page, item);
        let (from, to) = whole.unwrap_or_else(|| self.unit_at(page, unit, gap));
        let start = if to == from {
            (from, page.pointed_place(from)?)
        } else {
            (from, page.start_place(from)?)
        };
        let end = if to == from {
            start
        } else {
            (to, page.end_place(to)?)
        };
        let selection = self.page_selection_between(page, start, end)?;
        let again = whole.is_some() && unit != Unit::Paragraph && current == Some(selection);
        Some(PagePress::new(
            selection,
            Origin {
                scroll_from,
                start: self.page_point(start.1)?,
                end: self.page_point(end.1)?,
                unit,
                held: primary,
                on_selection: false,
                whole: whole.is_some(),
            },
            select_start.filter(|_| !again),
        ))
    }

    fn unit_at(&self, page: &PageText, unit: Unit, gap: usize) -> (usize, usize) {
        match unit {
            Unit::Character => (gap, gap),
            Unit::Word => page.word_at(gap),
            Unit::Paragraph => page.paragraph_at(gap),
        }
    }

    /// The selection from what a press selected to a point: by characters, or
    /// by the words or paragraphs of a double or triple click.
    fn extended(
        &self,
        page: &PageText,
        origin: &Origin,
        gap: usize,
        item: usize,
    ) -> Option<PageSelection> {
        let start = self.page_gap(page, origin.start)?;
        let end = self.page_gap(page, origin.end)?;
        let (gap, place) = page.selectable_gap(gap, item)?;
        let (from, to) = self
            .whole_element(page, item)
            .unwrap_or_else(|| self.unit_at(page, origin.unit, gap));
        let (anchor, focus) = if gap < start {
            let anchor = if start == end {
                self.point_place(page, origin.start, start)?
            } else {
                page.end_place(end)?
            };
            let focus = if from == to {
                place
            } else {
                page.start_place(from)?
            };
            ((end, anchor), (from, focus))
        } else {
            let focus = if from == to && to >= end {
                (to, place)
            } else {
                (to.max(end), page.end_place(to.max(end))?)
            };
            ((start, self.point_place(page, origin.start, start)?), focus)
        };
        self.page_selection_between(page, anchor, focus)
    }

    /// A point's own place in text, or the text at an element's place.
    fn point_place(&self, page: &PageText, point: PagePoint, gap: usize) -> Option<Place> {
        let node = self.resolve(point.node).ok()?;
        if self.document.node(node).tag == ElementTag::Text {
            Some((node, point.offset))
        } else {
            page.start_place(gap)
        }
    }

    /// Do what [`Self::page_press`] found. Returns whether the selection
    /// changed.
    pub fn commit_page_press(&mut self, press: &PagePress) -> bool {
        let Some((selection, origin)) = press.change else {
            return false;
        };
        self.page_selection.origin = Some(origin);
        self.page_selection.column = None;
        self.page_selection.pointer = None;
        self.page_selection.scrolling = false;
        self.replace_page_selection(Some(selection))
    }

    /// Whether the button that began a selection is still down.
    pub fn is_selecting_page(&self) -> bool {
        self.page_selection.origin.is_some_and(|origin| origin.held)
    }

    /// Whether the main button went down on the selection and is still down:
    /// moving it drags the selected text.
    pub fn pressing_page_selection(&self) -> bool {
        self.page_selection
            .origin
            .is_some_and(|origin| origin.held && origin.on_selection)
    }

    /// The pointer moved. If the button that selects is down, extend the
    /// selection. Returns whether it changed.
    pub fn drag_page_selection(&mut self, x: f32, y: f32) -> Result<bool, EngineError> {
        let Some(origin) = self.page_selection.origin.filter(|origin| origin.held) else {
            return Ok(false);
        };
        self.page_selection.pointer = Some((x, y));
        if origin.on_selection || origin.whole {
            return Ok(false);
        }
        self.page_selection.scrolling = self.autoscroll(&origin, (x, y))?.is_some();
        self.select_to(&origin, (x, y))
    }

    fn select_to(&mut self, origin: &Origin, (x, y): (f32, f32)) -> Result<bool, EngineError> {
        let target = self.hit_test(x, y)?;
        let mut target = target.and_then(|target| self.resolve(target).ok());
        // A selection that began in an editing host does not leave it: with
        // the pointer elsewhere it ends at the nearest place in the host, and
        // over an element that can't be edited at that element's near edge.
        let host = self.resolve(origin.start.node);
        let host = host.ok().and_then(|node| self.editing_root_of(node));
        let mut island = None;
        if host.is_some() && target.and_then(|target| self.editing_root_of(target)) != host {
            island = target.and_then(|target| self.editing_island(target, host?));
            target = host;
        }
        let Some(page) = PageText::build(self) else {
            return Ok(false);
        };
        let (x, y) = self.device_point(x, y);
        let selection = island
            .and_then(|island| self.extended_to_island(&page, origin, island))
            .or_else(|| {
                let (gap, item) = self.selection_hit(&page, target, x, y)?;
                self.extended(&page, origin, gap, item)
            })
            .filter(|selection| {
                // A host without text has no such place.
                let focus = self.resolve(selection.focus.node).ok();
                island.is_some()
                    || host.is_none()
                    || focus.and_then(|focus| self.editing_root_of(focus)) == host
            });
        Ok(selection.is_some_and(|selection| self.replace_page_selection(Some(selection))))
    }

    /// The outermost element of an editing host that can't be edited and that
    /// is or holds a node.
    fn editing_island(&self, node: NodeId, host: NodeId) -> Option<NodeId> {
        let mut island = None;
        let mut at = node;
        while at != host {
            if at.is_none() {
                return None;
            }
            if editable_attribute(&self.document, at) == Some(false) {
                island = Some(at);
            }
            at = self.document.node(at).parent;
        }
        island
    }

    /// The selection from what a press selected to the near edge of an element
    /// that can't be edited.
    fn extended_to_island(
        &self,
        page: &PageText,
        origin: &Origin,
        island: NodeId,
    ) -> Option<PageSelection> {
        let (first, _) = page.range_of(island)?;
        let start = self.page_gap(page, origin.start)?;
        let (anchor, offset) = if start <= first {
            (origin.start, 0)
        } else {
            let children = crate::page_text::authored_children(&self.document, island);
            (origin.end, children.count())
        };
        Some(PageSelection {
            anchor,
            focus: self.page_point((island, offset))?,
        })
    }

    /// The button is up. A press on the selection that did not move takes the
    /// selection away. Returns whether it changed.
    pub fn release_page_selection(&mut self) -> bool {
        let moved = self.page_selection.pointer.take().is_some();
        self.page_selection.scrolling = false;
        let Some(origin) = &mut self.page_selection.origin else {
            return false;
        };
        let clicked = origin.held && std::mem::take(&mut origin.on_selection) && !moved;
        origin.held = false;
        clicked && self.clear_page_selection()
    }

    /// The scroller of the pressed text that the pointer is at an edge of,
    /// and how far a frame scrolls it.
    fn autoscroll(
        &mut self,
        origin: &Origin,
        (x, y): (f32, f32),
    ) -> Result<Option<(NodeHandle, f64, f64)>, EngineError> {
        self.update()?;
        let mut current = origin
            .scroll_from
            .and_then(|target| self.resolve(target).ok());
        while let Some(node) = current.filter(|node| !node.is_none()) {
            let data = self.document.node(node);
            current = Some(data.parent);
            let Some((area, client)) = self.scrollport(node) else {
                continue;
            };
            let scrolls = |overflow: Overflow| {
                matches!(overflow, Overflow::Auto | Overflow::Scroll)
                    || (overflow == Overflow::Visible && node == self.document.root())
            };
            let (none, all) = (area.clamp_offset(-1e9, -1e9), area.clamp_offset(1e9, 1e9));
            let (across, down) = (
                scrolls(area.overflow_x) && none.0 != all.0,
                scrolls(area.overflow_y) && none.1 != all.1,
            );
            if !across && !down {
                continue;
            }
            // The nearest scroller takes the drag, also at its end.
            let mut step = (0.0, 0.0);
            if across {
                step.0 = autoscroll_step(x.floor(), client.x, client.width);
            }
            if down {
                step.1 = autoscroll_step(y.floor(), client.y, client.height);
            }
            let after = area.clamp_offset(
                f64::from(data.scroll_left) + self.device_px(step.0),
                f64::from(data.scroll_top) + self.device_px(step.1),
            );
            let moves = after != (data.scroll_left, data.scroll_top);
            let handle = self.page_point((node, 0)).filter(|_| moves);
            return Ok(handle.map(|point| (point.node, step.0, step.1)));
        }
        Ok(None)
    }

    /// A scroller's area and its client box in the viewport, in CSS pixels.
    pub(crate) fn scrollport(&self, node: NodeId) -> Option<(div_layout::ScrollArea, SceneRect)> {
        let area = self.layout_scroll_area(node)?;
        if node != self.document.root() && !area.is_scroll_container() {
            return None;
        }
        let client = area.client_rect;
        let (left, top) = if node == self.document.root() {
            (0.0, 0.0)
        } else {
            let bounds = self.node_bounds(node)?;
            (bounds.x, bounds.y)
        };
        let client = self.css_rect(SceneRect {
            x: left + client.x().to_f32(),
            y: top + client.y().to_f32(),
            width: client.width().to_f32(),
            height: client.height().to_f32(),
        });
        Some((area, client))
    }

    /// Whether a drag at the edge of a scroller goes on scrolling it.
    pub fn is_autoscrolling(&self) -> bool {
        self.page_selection.scrolling
    }

    /// Scroll for one frame of a drag at a scroller's edge, and select up to
    /// the text now under the pointer. Returns whether the selection changed.
    pub fn autoscroll_page_selection(&mut self) -> Result<bool, EngineError> {
        let origin = self.page_selection.origin.filter(|origin| origin.held);
        let (true, Some(origin), Some(pointer)) = (
            std::mem::take(&mut self.page_selection.scrolling),
            origin,
            self.page_selection.pointer,
        ) else {
            return Ok(false);
        };
        let Some((scroller, dx, dy)) = self.autoscroll(&origin, pointer)? else {
            return Ok(false);
        };
        self.move_for_selection(scroller, dx, dy)?;
        self.drag_page_selection(pointer.0, pointer.1)
    }

    /// Select all of the page's text. Returns whether the selection changed.
    pub fn select_page(&mut self) -> Result<bool, EngineError> {
        self.update()?;
        let Some(page) = PageText::build(self) else {
            return Ok(false);
        };
        let ends = page.first_gap().zip(page.last_gap());
        let all = ends.and_then(|(first, last)| {
            Some(PageSelection {
                anchor: self.page_point(page.start_place(first)?)?,
                focus: self.page_point(page.end_place(last)?)?,
            })
        });
        self.page_selection.origin = None;
        self.page_selection.column = None;
        Ok(all.is_some_and(|all| self.replace_page_selection(Some(all))))
    }

    /// Move the focus as Shift with a caret key does. Only a selection with
    /// text in it moves; `None` leaves the key to something else.
    pub fn extend_page_selection(
        &mut self,
        to: SelectionMove,
        forward: bool,
    ) -> Result<Option<bool>, EngineError> {
        let Some(selection) = self.page_selection().filter(|own| !own.is_collapsed()) else {
            return Ok(None);
        };
        self.update()?;
        let Some(page) = PageText::build(self) else {
            return Ok(None);
        };
        let (Some(anchor), Some(gap)) = (
            self.page_gap(&page, selection.anchor),
            self.page_gap(&page, selection.focus),
        ) else {
            return Ok(None);
        };
        let side = |(start, end): (usize, usize)| if forward { end } else { start };
        let mut column = None;
        let next = match to {
            SelectionMove::Character => page.step(gap, forward, false),
            SelectionMove::Word => page.step(gap, forward, true),
            SelectionMove::Line => {
                let x = self.page_selection.column.unwrap_or_else(|| page.x_of(gap));
                column = Some(x);
                page.line_step(gap, forward, x)
            }
            SelectionMove::LineEdge => {
                let line = page.line_of(gap).and_then(|line| page.line_edges(line));
                line.map_or(gap, side)
            }
            SelectionMove::Document => page.first_gap().zip(page.last_gap()).map_or(gap, side),
        };
        let places = self
            .point_place(&page, selection.anchor, anchor)
            .zip(page.start_place(next));
        let Some(extended) = places
            .and_then(|(from, to)| self.page_selection_between(&page, (anchor, from), (next, to)))
        else {
            return Ok(None);
        };
        self.page_selection.origin = None;
        self.page_selection.column = column;
        let changed = self.replace_page_selection(Some(extended));
        let line = page.line_of(next);
        if let Some(run) = page.runs.iter().find(|run| Some(run.line) == line) {
            self.reveal_page_line(run.node, self.css_rect(run.bounds))?;
        }
        Ok(Some(changed))
    }

    /// Reveal the line containing the editing host's current caret.
    pub(crate) fn reveal_editing_caret(&mut self) -> Result<(), EngineError> {
        self.update()?;
        let Some(selection) = self.page_selection() else {
            return Ok(());
        };
        if let Some((node, line)) = self.editing_caret_line(selection.focus) {
            return self.reveal_page_line(node, line);
        }
        let Some(page) = PageText::build(self) else {
            return Ok(());
        };
        let line = self
            .page_gap(&page, selection.focus)
            .and_then(|gap| page.line_of(gap));
        if let Some(run) = page.runs.iter().find(|run| Some(run.line) == line) {
            self.reveal_page_line(run.node, self.css_rect(run.bounds))?;
        }
        Ok(())
    }

    /// Scroll the line that a key moved the focus to into view.
    fn reveal_page_line(&mut self, node: NodeId, line: SceneRect) -> Result<(), EngineError> {
        let mut top = line.y;
        let mut current = self.page_point((node, 0)).map(|point| point.node);
        while let Some(handle) = current {
            if let Some((_, client)) = self.scrollport(self.resolve(handle)?) {
                let above = top - client.y;
                let below = above + line.height - client.height;
                let by = if above < 0.0 {
                    above
                } else {
                    below.min(above).max(0.0)
                };
                if by != 0.0 {
                    let before = self.scroll_offset(handle)?.1;
                    self.scroll_by(handle, 0.0, f64::from(by))?;
                    top -= (self.scroll_offset(handle)?.1 - before) as f32;
                }
            }
            current = self.parent(handle)?;
        }
        Ok(())
    }
}
