//! Which elements take focus, what a press does to it, and where the Tab key
//! goes on from when nothing has it.
//!
//! The rules are those of the HTML Standard, "6.6 Focus":
//!
//! - "6.6.2 Data model" lists the focusable areas. An element's scrollable
//!   regions are among them, so a scroll container can take focus.
//! - "6.6.3 The tabindex attribute" gives the meaning of the tabindex value
//!   and names the elements that are focusable without one.
//! - "6.6.5 Sequential focus navigation" defines the sequential focus
//!   navigation starting point, which [`NavigationStart`] holds.
//!
//! The standard leaves some choices to the user agent. Real input in Chromium
//! 147.0.7727.50 settled these, as recorded in
//! `tests/fidelity/fixtures/focus-navigation-v1/` and
//! `tests/fidelity/fixtures/focus-fixup-v1/`:
//!
//! - A scroll container is focusable when the user can scroll it along an axis
//!   that overflows, even by a fraction of a pixel. A press doesn't focus it.
//! - Sequential focus navigation skips a scroll container for an element in it
//!   with `tabindex="0"`. No other case is recorded. This module extends it to
//!   anything in the container that navigation can stop at, such as another
//!   scroll container.
//! - The starting point is the node pressed or focused last. It stays in place
//!   when that node can no longer take focus or leaves the document.
//! - The scroll buttons of a scroll container come right before it, in both
//!   directions (`tests/fidelity/fixtures/tab-after-detach-v1/`, `tab_order`).

use crate::{Engine, EngineError, NodeHandle};
use div_dom::{ElementTag, NodeId};
use div_geometry::{LayoutUnit, PhysicalRect};
use div_layout::Fragment;
use div_style::{ComputedStyle, Direction, Overflow};

/// Where focus is after a press, as the default action of its `mousedown`. See
/// [`Engine::focus_after_press`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusAfterPress {
    /// The press focuses this element.
    On(NodeHandle),
    /// The press focuses nothing, so the focused element loses focus.
    Nowhere,
    /// The press is on a scrollbar and leaves focus where it is.
    Unchanged,
}

/// Whether an element takes focus, and how.
impl Engine {
    /// Whether the element is of a kind that takes focus: it has a tabindex
    /// value, or it is focusable without one (HTML Standard, "6.6.3 The
    /// tabindex attribute").
    ///
    /// This leaves out its state, such as being disabled or outside an open
    /// modal dialog, and that a scroll container can take focus while it
    /// overflows. [`Engine::can_focus`] considers both.
    pub fn qualifies_for_focus(&self, node: NodeHandle) -> bool {
        self.tabindex_value(node).is_some() || self.default_focus(node) != DefaultFocus::Never
    }

    /// Whether the element is click focusable, so that a press can focus it
    /// (HTML Standard, "6.6.2 Data model").
    ///
    /// Every element that is focusable by its tabindex value or its kind is. A
    /// scroll container that is focusable only because it overflows isn't.
    pub(crate) fn is_click_focusable(&self, node: NodeHandle) -> bool {
        self.qualifies_for_focus(node) && self.is_focusable(node)
    }

    /// Whether the element is sequentially focusable, so that the Tab key stops
    /// at it (HTML Standard, "6.6.2 Data model" and "6.6.3 The tabindex
    /// attribute").
    ///
    /// A scroll container without a tabindex value gives way to anything in it
    /// that navigation can stop at. Its own scroll buttons are beside it, not
    /// in it.
    pub(crate) fn is_sequentially_focusable(&self, node: NodeHandle) -> bool {
        self.is_sequential_candidate(node)
            && (self.tabindex_value(node).is_some()
                || self.default_focus(node) == DefaultFocus::Sequential
                || !self.contains_sequential_candidate(node))
    }

    /// Whether the element has a scrollable region that is a focusable area:
    /// the user can scroll it along an axis with content outside the
    /// scrollport, as of the latest layout.
    ///
    /// HTML Standard, "6.6.2 Data model", makes the scrollable regions of an
    /// element focusable areas. CSS Overflow 3 defines the rest: only content
    /// that isn't in the unreachable region counts ("2.2. Scrollable
    /// Overflow"), and `overflow: hidden` offers the user no way to scroll
    /// ("3.1. Managing Overflow: the overflow-x, overflow-y, and overflow
    /// properties").
    ///
    /// The viewport is a focusable area of the document rather than of an
    /// element, so the root node never qualifies.
    pub(crate) fn has_focusable_scroll_region(&self, node: NodeHandle) -> bool {
        let Ok(node) = self.resolve(node) else {
            return false;
        };
        if node == self.document.root() {
            return false;
        }
        // Finding the scroll area walks the fragment tree. Most elements never
        // clip their overflow, and their style says so.
        let style = &self.document.node(node).style;
        if [style.overflow_x, style.overflow_y]
            .iter()
            .all(|overflow| matches!(overflow, Overflow::Visible | Overflow::Clip))
        {
            return false;
        }
        let Some(area) = self.layout_scroll_area(node) else {
            return false;
        };
        let (content, client) = (area.content_rect.size, area.client_rect.size);
        let user_scrolls = |overflow| matches!(overflow, Overflow::Auto | Overflow::Scroll);
        (user_scrolls(area.overflow_x) && content.width > client.width)
            || (user_scrolls(area.overflow_y) && content.height > client.height)
    }

    /// The element's tabindex value: its `tabindex` attribute read by the rules
    /// for parsing integers, or `None` (null) without a valid integer (HTML
    /// Standard, "6.6.3 The tabindex attribute").
    pub(crate) fn tabindex_value(&self, node: NodeHandle) -> Option<i32> {
        let node = self.resolve(node).ok()?;
        parse_integer(self.document.attribute(node, "tabindex")?)
    }

    /// How the element takes focus when its tabindex value is null.
    ///
    /// HTML Standard, "6.6.3 The tabindex attribute", suggests which elements
    /// are then focusable and sequentially focusable. Two entries of its list
    /// are narrower here:
    ///
    /// - Elements with a `draggable` attribute are left out. The condition is
    ///   that they can be dragged without a pointing device, which Div doesn't
    ///   offer.
    /// - `iframe` is the only navigable container. "6.6 Focus" names no other
    ///   element as one, so `object` and `embed` are left out.
    ///
    /// "6.6.2 Data model" also names `dialog` as focusable. It isn't on the
    /// list, so sequential focus navigation doesn't stop at it.
    ///
    /// The standard doesn't mention scroll buttons. They count as buttons here.
    fn default_focus(&self, handle: NodeHandle) -> DefaultFocus {
        let Ok(node) = self.resolve(handle) else {
            return DefaultFocus::Never;
        };
        if self.scroll_buttons.bindings.contains_key(&handle) {
            return DefaultFocus::Sequential;
        }
        let data = self.document.node(node);
        let attribute = |name| self.document.attribute(node, name);
        let sequential = match data.tag {
            ElementTag::Button | ElementTag::Select | ElementTag::TextArea | ElementTag::IFrame => {
                true
            }
            ElementTag::Input => {
                attribute("type").is_none_or(|kind| !kind.eq_ignore_ascii_case("hidden"))
            }
            ElementTag::Summary => self.is_first_summary_of_details(node),
            // It shows a summary line of its own (`details_summary.rs`).
            ElementTag::Details => self.is_summaryless_details(handle),
            // A link in edited text is text: only its editing host has focus.
            _ => self.is_focusable_link(handle, node) && !self.is_editable(node),
        };
        if sequential || self.is_editing_host(node) {
            DefaultFocus::Sequential
        } else if data.local_name() == Some("dialog") {
            DefaultFocus::NotSequential
        } else {
            DefaultFocus::Never
        }
    }

    /// Whether `node` is the first `summary` child of a `details` element.
    pub(crate) fn is_first_summary_of_details(&self, node: NodeId) -> bool {
        let parent = self.document.node(node).parent;
        !parent.is_none()
            && self.document.node(parent).tag == ElementTag::Details
            && self
                .document
                .children(parent)
                .find(|child| self.document.node(*child).tag == ElementTag::Summary)
                == Some(node)
    }

    /// Whether the element is a link that takes focus: a hyperlink, or an `a`
    /// of another namespace with `href`.
    fn is_focusable_link(&self, handle: NodeHandle, node: NodeId) -> bool {
        self.is_link(handle)
            || (self.document.node(node).local_name() == Some("a")
                && self.document.attribute(node, "href").is_some())
    }

    /// Whether `node` is an editing host (HTML Standard, "6.8.4 Editing
    /// APIs"): its `contenteditable` attribute is in the true or the
    /// plaintext-only state, and its parent isn't editable. Div focuses it; it
    /// doesn't edit it.
    pub(crate) fn is_editing_host(&self, node: NodeId) -> bool {
        let parent = self.document.node(node).parent;
        self.contenteditable_state(node) == Some(true)
            && (parent.is_none() || !self.is_editable(parent))
    }

    /// Whether the state of the element's own `contenteditable` attribute makes
    /// it editable. `None` is the inherit state. An empty value means true
    /// ("6.8.1 Making document regions editable: The contenteditable content
    /// attribute").
    fn contenteditable_state(&self, node: NodeId) -> Option<bool> {
        let value = self.document.attribute(node, "contenteditable")?;
        let is = |keyword: &str| value.eq_ignore_ascii_case(keyword);
        if value.is_empty() || is("true") || is("plaintext-only") {
            Some(true)
        } else {
            is("false").then_some(false)
        }
    }

    /// Whether the element's content is editable, by its own `contenteditable`
    /// attribute or that of the nearest ancestor that doesn't inherit.
    fn is_editable(&self, node: NodeId) -> bool {
        let mut current = node;
        while !current.is_none() {
            if let Some(editable) = self.contenteditable_state(current) {
                return editable;
            }
            current = self.document.node(current).parent;
        }
        false
    }

    /// Whether a press on the element is one on the text that its editing host
    /// edits. A text field in there keeps its own focus.
    fn is_edited_content(&self, handle: NodeHandle) -> bool {
        self.resolve(handle)
            .is_ok_and(|node| self.is_editable(node) && !self.is_editing_host(node))
            && !self.may_trigger_virtual_keyboard(handle)
    }

    /// [`Engine::is_sequentially_focusable`], without a scroll container giving
    /// way to its content.
    fn is_sequential_candidate(&self, node: NodeHandle) -> bool {
        let sequential = match self.tabindex_value(node) {
            Some(value) => value >= 0,
            None => {
                self.default_focus(node) == DefaultFocus::Sequential
                    || self.has_focusable_scroll_region(node)
            }
        };
        sequential && self.is_focusable(node)
    }

    /// Whether navigation can stop at a descendant of `scroller`. Any candidate
    /// will do: if it gives way, it is to another one, and the innermost has
    /// nothing in it to give way to.
    fn contains_sequential_candidate(&self, scroller: NodeHandle) -> bool {
        let Ok(scroller) = self.resolve(scroller) else {
            return false;
        };
        let mut pending: Vec<_> = self.document.children(scroller).collect();
        while let Some(node) = pending.pop() {
            if self
                .node_handle(node)
                .is_some_and(|handle| self.is_sequential_candidate(handle))
            {
                return true;
            }
            pending.extend(self.document.children(node));
        }
        false
    }
}

/// How an element whose tabindex value is null takes focus.
///
/// UI Events, "3.3.3. Document Focus and Focus Context", allows for elements
/// that a click focuses and tabbing doesn't.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DefaultFocus {
    /// It isn't a focusable area.
    Never,
    /// Script and a press can focus it, and the Tab key can't.
    NotSequential,
    /// The Tab key can focus it as well.
    Sequential,
}

/// HTML Standard, "2.3.4.1 Signed integers": the rules for parsing integers.
/// `None` is their error result.
///
/// The rules put no bound on the integer. One that `i32` can't hold becomes
/// the nearest value it can, which keeps its sign.
fn parse_integer(input: &str) -> Option<i32> {
    let input = input.trim_start_matches(|character: char| character.is_ascii_whitespace());
    let (negative, digits) = match input.strip_prefix('-') {
        Some(digits) => (true, digits),
        None => (false, input.strip_prefix('+').unwrap_or(input)),
    };
    let end = digits
        .find(|character: char| !character.is_ascii_digit())
        .unwrap_or(digits.len());
    if end == 0 {
        return None;
    }
    let value = digits[..end].bytes().fold(0_i32, |value, digit| {
        let digit = i32::from(digit - b'0');
        let shifted = value.saturating_mul(10);
        if negative {
            shifted.saturating_sub(digit)
        } else {
            shifted.saturating_add(digit)
        }
    });
    Some(value)
}

/// What a press does to focus.
impl Engine {
    /// Where focus is after a press at (x, y), in viewport coordinates, whose
    /// `mousedown` isn't cancelled. `target` is the node it hit. This only
    /// answers the question. The caller moves focus.
    ///
    /// The press focuses the nearest click focusable element, from the target
    /// outwards (HTML Standard, "6.6.2 Data model"). Without one, it takes
    /// focus from the focused element, unless it is on a scrollbar of the
    /// target.
    ///
    /// Neither the standard nor a recording covers a press on a disabled
    /// control. It goes to the control's ancestors here, or from a scroll button
    /// to the element it scrolls.
    ///
    /// This lays the document out first if that is needed.
    ///
    /// # Errors
    ///
    /// [`EngineError::InvalidInput`] if a coordinate isn't finite, the error
    /// for a `target` that is stale or from another document, and any error of
    /// layout.
    pub fn focus_after_press(
        &mut self,
        target: NodeHandle,
        x: f32,
        y: f32,
    ) -> Result<FocusAfterPress, EngineError> {
        if !x.is_finite() || !y.is_finite() {
            return Err(EngineError::InvalidInput(
                "press coordinates must be finite",
            ));
        }
        let target_node = self.resolve(target)?;
        self.update()?;
        let mut current = Some(target);
        while let Some(node) = current {
            // Edited text leaves the press to its editing host.
            if !self.is_edited_content(node) && self.is_click_focusable(node) {
                return Ok(FocusAfterPress::On(node));
            }
            current = match self.scroll_buttons.bindings.get(&node) {
                Some(binding) => Some(binding.origin),
                None => self.parent(node)?,
            };
        }
        Ok(if self.is_on_scrollbar(target_node, x, y) {
            FocusAfterPress::Unchanged
        } else {
            FocusAfterPress::Nowhere
        })
    }

    /// Whether the point (x, y), in viewport coordinates and CSS pixels, is on
    /// a scrollbar of the node's scroll box, as of the latest layout.
    pub(crate) fn is_on_scrollbar(&self, node: NodeId, x: f32, y: f32) -> bool {
        let Some(fragment) = self
            .latest_fragment
            .as_ref()
            .and_then(|root| root.find_scroll_box(node))
        else {
            return false;
        };
        let Some(scrollbars) = Scrollbars::of(fragment, &self.document.node(node).style) else {
            return false;
        };
        let (x, y) = self.device_point(x, y);
        self.point_in_scroll_box(node, fragment, x, y)
            .is_some_and(|(x, y)| scrollbars.contains(x, y))
    }

    /// The point (x, y), in viewport coordinates and device pixels, in those of
    /// `fragment`, the node's scroll box. `None` when the node has no box or a transform that
    /// can't be inverted.
    fn point_in_scroll_box(
        &self,
        node: NodeId,
        fragment: &Fragment,
        x: f32,
        y: f32,
    ) -> Option<(f32, f32)> {
        let to_border_box = self.fragment_box_worlds.get(&node)?.inverse()?;
        let (x, y) = to_border_box.project_point(x, y);
        let border_box = self.reveal_fragment(node)?.border_box_rect().offset;
        let (x, y) = (x + border_box.left.to_f32(), y + border_box.top.to_f32());
        // A fieldset scrolls an anonymous box inside its own, which keeps the
        // legend in place.
        Some(if fragment.anonymous_layout_box.is_some() {
            (
                x - fragment.offset.left.to_f32(),
                y - fragment.offset.top.to_f32(),
            )
        } else {
            (x, y)
        })
    }
}

/// The classic scrollbars of a scroll box, in its fragment's coordinates.
///
/// CSS Overflow 3, "4.1. Scrollbar Contributions to Sizing", puts them between
/// the inner border edge and the outer padding edge, so they adjoin the
/// scrollport.
struct Scrollbars {
    scrollport: PhysicalRect,
    thickness: LayoutUnit,
    horizontal: bool,
    vertical: bool,
    vertical_on_left: bool,
}

impl Scrollbars {
    /// The scrollbars that layout gave `fragment`, the scroll box of an
    /// element styled by `style`.
    fn of(fragment: &Fragment, style: &ComputedStyle) -> Option<Self> {
        if let Some(viewport) = fragment.viewport_scrollport {
            return Some(Self {
                scrollport: viewport.client_rect,
                thickness: viewport.scrollbar_thickness,
                horizontal: viewport.horizontal_scrollbar,
                vertical: viewport.vertical_scrollbar,
                vertical_on_left: false,
            });
        }
        let scrollbars = fragment.element_scrollbars?;
        let style = fragment.layout_style(style);
        Some(Self {
            scrollport: scrollbars.client_rect(fragment),
            thickness: scrollbars.thickness,
            horizontal: scrollbars.horizontal,
            vertical: scrollbars.vertical,
            vertical_on_left: style.writing_mode.is_horizontal()
                && style.direction == Direction::Rtl,
        })
    }

    /// Whether the point (x, y) is on a scrollbar. The corner between two
    /// scrollbars and a gutter without a scrollbar belong to neither.
    fn contains(&self, x: f32, y: f32) -> bool {
        let (left, top, width, height) = self.scrollport.to_f32_rect();
        let (right, bottom) = (left + width, top + height);
        let thickness = self.thickness.to_f32();
        let vertical = if self.vertical_on_left {
            left - thickness..left
        } else {
            right..right + thickness
        };
        let horizontal = bottom..bottom + thickness;
        (self.vertical && vertical.contains(&x) && (top..bottom).contains(&y))
            || (self.horizontal && horizontal.contains(&y) && (left..right).contains(&x))
    }
}

/// The sequential focus navigation starting point: where navigation starts
/// when nothing is focused (HTML Standard, "6.6.5 Sequential focus
/// navigation").
///
/// It is at a node until that node leaves the document. From then on it is the
/// place in the tree that the node had.
///
/// The standard also starts from it when it is inside the focused element. Div
/// doesn't, and starts from the focused element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NavigationStart(Place);

/// A place in the tree for a [`NavigationStart`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// At this node.
    At(NodeHandle),
    /// Between two children of `parent`: after `sibling` and everything in it.
    /// What is inserted there later follows the starting point.
    After {
        parent: NodeHandle,
        sibling: NodeHandle,
    },
    /// In this node, before all its children.
    Opening(NodeHandle),
}

impl NavigationStart {
    /// The starting point at `node`, which was pressed or focused.
    pub(crate) fn at(node: NodeHandle) -> Self {
        Self(Place::At(node))
    }

    /// The node that the starting point is at, or `None` once that node has
    /// left the document.
    pub(crate) fn node(self) -> Option<NodeHandle> {
        match self.0 {
            Place::At(node) => Some(node),
            Place::After { .. } | Place::Opening(_) => None,
        }
    }

    /// The nodes of `document_order` before and after the starting point, both
    /// in document order. The node that it is at is in neither.
    ///
    /// `document_order` is a pre-order list of the nodes that navigation
    /// considers, with scroll buttons before the element they scroll. The result is `None` when the
    /// starting point isn't among those nodes.
    pub(crate) fn split_order<'order>(
        self,
        engine: &Engine,
        document_order: &'order [NodeHandle],
    ) -> Option<(&'order [NodeHandle], &'order [NodeHandle])> {
        let index_of = |node: NodeHandle| document_order.iter().position(|entry| *entry == node);
        let last_before = match self.0 {
            Place::At(node) => {
                let index = index_of(node)?;
                return Some((&document_order[..index], &document_order[index + 1..]));
            }
            Place::After { parent, sibling } if engine.parent(sibling) == Ok(Some(parent)) => {
                engine.last_in_subtree(sibling)
            }
            // A sibling that has moved to another parent no longer marks the
            // place, and all that is left of it is the parent. One that moves
            // within the parent still does, and takes it along.
            Place::After { parent, .. } | Place::Opening(parent) => parent,
        };
        Some(document_order.split_at(index_of(last_before)? + 1))
    }

    /// The place of `root` in the tree, for [`NavigationStart::after_removal`].
    /// `None` when `root` has no parent.
    ///
    /// `leaving` are the nodes that leave with `root`. A sibling among them,
    /// such as a group of scroll markers, doesn't mark the place.
    ///
    /// Take it before the tree changes. Nothing says afterwards where `root`
    /// was.
    pub(crate) fn in_place_of(engine: &Engine, root: NodeId, leaving: &[NodeId]) -> Option<Self> {
        let parent = engine.node_handle(engine.document.node(root).parent)?;
        Some(Self(match engine.sibling_before(root, leaving) {
            Some(sibling) => Place::After { parent, sibling },
            None => Place::Opening(parent),
        }))
    }

    /// The starting point after a subtree has left the document. It keeps its
    /// place, also when what marked that place is in the subtree. `None` when
    /// no place is left.
    ///
    /// `removed` are the nodes that left, scroll buttons included, and
    /// `former_place` is where the root of the subtree was, from
    /// [`NavigationStart::in_place_of`].
    pub(crate) fn after_removal(
        self,
        removed: &[NodeHandle],
        former_place: Option<Self>,
    ) -> Option<Self> {
        let loses_place = match self.0 {
            Place::At(node) | Place::Opening(node) => removed.contains(&node),
            // A sibling that has moved to another parent isn't what marks the
            // place, so its removal from there changes nothing.
            Place::After { parent, sibling } => {
                removed.contains(&parent)
                    || (removed.contains(&sibling)
                        && former_place.is_some_and(|place| place.is_in(parent)))
            }
        };
        if loses_place {
            former_place
        } else {
            Some(self)
        }
    }

    /// Whether this is a place among the children of `node`.
    fn is_in(self, node: NodeHandle) -> bool {
        match self.0 {
            Place::At(_) => false,
            Place::After { parent, .. } | Place::Opening(parent) => parent == node,
        }
    }
}

/// Questions about the tree.
impl Engine {
    /// Whether `node` is in the subtree at `root`, which includes `root`
    /// itself. A handle that doesn't resolve is only in its own.
    pub(crate) fn subtree_contains(&self, root: NodeHandle, node: NodeHandle) -> bool {
        let mut current = Some(node);
        while let Some(node) = current {
            if node == root {
                return true;
            }
            let Ok(parent) = self.parent(node) else {
                return false;
            };
            current = parent;
        }
        false
    }

    /// The last node of the subtree at `node` in the order of navigation. That
    /// is never a scroll button, which comes before the element it scrolls.
    fn last_in_subtree(&self, node: NodeHandle) -> NodeHandle {
        let mut last = node;
        while let Ok([.., child]) = self.children(last).as_deref() {
            last = *child;
        }
        last
    }

    /// The sibling before `node` that isn't `leaving` with it. Scroll buttons
    /// are skipped, as they come and go with the element they scroll.
    fn sibling_before(&self, node: NodeId, leaving: &[NodeId]) -> Option<NodeHandle> {
        let mut sibling = self.document.node(node).prev_sibling;
        while !sibling.is_none() {
            let child = self
                .node_handle(sibling)
                .filter(|_| !leaving.contains(&sibling))
                .filter(|handle| !self.scroll_buttons.bindings.contains_key(handle));
            if child.is_some() {
                return child;
            }
            sibling = self.document.node(sibling).prev_sibling;
        }
        None
    }

    /// The handle of a node in the tree. Generated content that no handle
    /// refers to has none.
    pub(crate) fn node_handle(&self, node: NodeId) -> Option<NodeHandle> {
        self.node_slots
            .get(&node)
            .map(|index| self.handle_for_slot(*index))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PointerEventKind, ScrollButtonDirection, ViewportMetrics};

    /// A 100x60 scroll container at (20, 20).
    const SCROLLER: &str = "position: absolute; left: 20px; top: 20px; \
                            width: 100px; height: 60px; overflow: auto";

    fn engine() -> Engine {
        Engine::new(ViewportMetrics::from_logical_size(480.0, 400.0, 1.0).unwrap()).unwrap()
    }

    fn add(engine: &mut Engine, parent: NodeHandle, tag: ElementTag, style: &str) -> NodeHandle {
        let node = engine.create_native_element(tag).unwrap();
        engine.set_attribute(node, "style", style).unwrap();
        engine.append_child(parent, node).unwrap();
        node
    }

    fn add_named(engine: &mut Engine, parent: NodeHandle, name: &str) -> NodeHandle {
        let node = engine
            .create_native_element_named(ElementTag::Div, name)
            .unwrap();
        engine.append_child(parent, node).unwrap();
        node
    }

    /// Whether a press and the Tab key can focus `node`.
    fn reach(engine: &mut Engine, node: NodeHandle) -> (bool, bool) {
        engine.update().unwrap();
        (
            engine.is_click_focusable(node),
            engine.is_sequentially_focusable(node),
        )
    }

    /// What a press at (x, y) does, on the node it hits.
    fn press(engine: &mut Engine, x: f32, y: f32) -> FocusAfterPress {
        let target = engine.hit_test(x, y).unwrap().unwrap();
        engine.focus_after_press(target, x, y).unwrap()
    }

    #[test]
    fn integers_parse_by_the_html_rules() {
        for (input, expected) in [
            ("0", Some(0)),
            ("-1", Some(-1)),
            ("+7", Some(7)),
            ("-0", Some(0)),
            ("007", Some(7)),
            (" \t\n\u{c}\r12", Some(12)),
            ("5px", Some(5)),
            ("3.9", Some(3)),
            ("4 5", Some(4)),
            ("", None),
            ("  ", None),
            ("-", None),
            ("+-1", None),
            ("- 1", None),
            ("x1", None),
            ("\u{a0}1", None),
            ("\u{661}", None),
            ("2147483647", Some(i32::MAX)),
            ("-2147483648", Some(i32::MIN)),
            ("99999999999", Some(i32::MAX)),
            ("-99999999999", Some(i32::MIN)),
        ] {
            assert_eq!(parse_integer(input), expected, "{input:?}");
        }
    }

    #[test]
    fn elements_take_focus_by_kind_without_a_tabindex_value() {
        let mut engine = engine();
        let root = engine.root();
        for (tag, expected) in [
            (ElementTag::Button, (true, true)),
            (ElementTag::Input, (true, true)),
            (ElementTag::Select, (true, true)),
            (ElementTag::TextArea, (true, true)),
            (ElementTag::IFrame, (true, true)),
            (ElementTag::Div, (false, false)),
            (ElementTag::Fieldset, (false, false)),
            (ElementTag::Image, (false, false)),
        ] {
            let node = add(&mut engine, root, tag, "");
            assert_eq!(reach(&mut engine, node), expected, "{tag:?}");
            assert_eq!(engine.qualifies_for_focus(node), expected.0, "{tag:?}");
        }
    }

    #[test]
    fn attributes_make_links_and_editing_hosts_focusable_and_hidden_inputs_not() {
        let mut engine = engine();
        let root = engine.root();

        let link = add_named(&mut engine, root, "a");
        assert_eq!(reach(&mut engine, link), (false, false));
        engine.set_attribute(link, "href", "").unwrap();
        assert_eq!(reach(&mut engine, link), (true, true));

        let input = add(&mut engine, root, ElementTag::Input, "");
        engine.set_attribute(input, "type", "HIDDEN").unwrap();
        assert!(!engine.qualifies_for_focus(input));

        let region = add(&mut engine, root, ElementTag::Div, "");
        for (value, editable) in [
            ("", true),
            ("true", true),
            ("TRUE", true),
            ("Plaintext-Only", true),
            ("false", false),
            ("inherit", false),
        ] {
            engine
                .set_attribute(region, "contenteditable", value)
                .unwrap();
            assert_eq!(
                reach(&mut engine, region),
                (editable, editable),
                "{value:?}"
            );
        }
    }

    #[test]
    fn only_the_first_summary_of_a_details_element_is_focusable() {
        let mut engine = engine();
        let root = engine.root();
        let details = add(&mut engine, root, ElementTag::Details, "");
        engine.set_attribute(details, "open", "").unwrap();
        add(&mut engine, details, ElementTag::Div, "");
        let first = add(&mut engine, details, ElementTag::Summary, "");
        let second = add(&mut engine, details, ElementTag::Summary, "");
        let stray = add(&mut engine, root, ElementTag::Summary, "");
        assert_eq!(reach(&mut engine, first), (true, true));
        assert_eq!(reach(&mut engine, second), (false, false));
        assert_eq!(reach(&mut engine, stray), (false, false));
    }

    /// The standard suggests this. No recording covers it.
    #[test]
    fn an_open_dialog_is_focusable_but_not_a_tab_stop() {
        let mut engine = engine();
        let root = engine.root();
        let dialog = add_named(&mut engine, root, "dialog");
        assert_eq!(reach(&mut engine, dialog), (false, false));
        engine.set_attribute(dialog, "open", "").unwrap();
        assert_eq!(reach(&mut engine, dialog), (true, false));
    }

    #[test]
    fn a_tabindex_value_decides_before_the_kind_of_element() {
        let mut engine = engine();
        let root = engine.root();
        for (tag, value, expected) in [
            (ElementTag::Div, "0", (true, true)),
            (ElementTag::Div, "2nd", (true, true)),
            (ElementTag::Div, "-1", (true, false)),
            (ElementTag::Div, "none", (false, false)),
            (ElementTag::IFrame, "-1", (true, false)),
            (ElementTag::Button, "-1", (true, false)),
            (ElementTag::Button, "none", (true, true)),
        ] {
            let node = add(&mut engine, root, tag, "");
            engine.set_attribute(node, "tabindex", value).unwrap();
            assert_eq!(reach(&mut engine, node), expected, "{tag:?} {value:?}");
        }
    }

    #[test]
    fn a_disabled_or_hidden_element_keeps_its_kind_but_takes_no_focus() {
        let mut engine = engine();
        let root = engine.root();
        let disabled = add(&mut engine, root, ElementTag::Button, "");
        engine.set_attribute(disabled, "disabled", "").unwrap();
        let hidden = add(&mut engine, root, ElementTag::Button, "visibility: hidden");
        for node in [disabled, hidden] {
            assert!(engine.qualifies_for_focus(node));
            assert_eq!(reach(&mut engine, node), (false, false));
        }
    }

    #[test]
    fn a_scroller_is_focusable_only_for_overflow_it_can_reach() {
        let mut engine = engine();
        let root = engine.root();
        for (direction, expected) in [("ltr", false), ("rtl", true)] {
            let style = format!("{SCROLLER}; direction: {direction}");
            let scroller = add(&mut engine, root, ElementTag::Div, &style);
            add(
                &mut engine,
                scroller,
                ElementTag::Div,
                "position: absolute; left: -50px; top: 0px; width: 40px; height: 20px",
            );
            assert_eq!(
                reach(&mut engine, scroller),
                (false, expected),
                "{direction}"
            );
            assert_eq!(engine.can_focus(scroller).unwrap(), expected, "{direction}");
        }
    }

    /// Only `tabindex="0"` in one scroller is recorded.
    #[test]
    fn a_scroller_gives_way_to_the_innermost_tab_stop_in_it() {
        let mut engine = engine();
        let root = engine.root();
        let outer = add(&mut engine, root, ElementTag::Div, SCROLLER);
        let inner = add(
            &mut engine,
            outer,
            ElementTag::Div,
            "height: 40px; overflow: auto",
        );
        add(&mut engine, outer, ElementTag::Div, "height: 200px");
        let content = add(&mut engine, inner, ElementTag::Div, "height: 200px");
        let button = add(&mut engine, content, ElementTag::Button, "");
        let tab_stops = |engine: &mut Engine| {
            engine.update().unwrap();
            [outer, inner, button].map(|node| engine.is_sequentially_focusable(node))
        };
        assert_eq!(tab_stops(&mut engine), [false, false, true]);
        engine.set_attribute(button, "tabindex", "-1").unwrap();
        assert_eq!(tab_stops(&mut engine), [false, true, false]);
        engine.set_attribute(inner, "tabindex", "-1").unwrap();
        assert_eq!(tab_stops(&mut engine), [true, false, false]);
        engine.set_attribute(button, "tabindex", "0").unwrap();
        assert_eq!(tab_stops(&mut engine), [false, false, true]);
        engine.set_attribute(outer, "tabindex", "0").unwrap();
        assert_eq!(tab_stops(&mut engine), [true, false, true]);
    }

    #[test]
    fn a_scroll_button_is_a_tab_stop_beside_its_scroller_while_enabled() {
        let mut engine = engine();
        let root = engine.root();
        let scroller = add(&mut engine, root, ElementTag::Div, SCROLLER);
        add(&mut engine, scroller, ElementTag::Div, "height: 200px");
        let down = engine
            .create_scroll_button(scroller, ScrollButtonDirection::Down)
            .unwrap();
        let up = engine
            .create_scroll_button(scroller, ScrollButtonDirection::Up)
            .unwrap();
        assert_eq!(reach(&mut engine, down), (true, true));
        assert_eq!(reach(&mut engine, up), (false, false));
        assert_eq!(reach(&mut engine, scroller), (false, true));

        // No recording covers a press on a disabled scroll button.
        assert_eq!(
            engine.focus_after_press(up, 0.0, 0.0),
            Ok(FocusAfterPress::Nowhere)
        );
        engine.set_attribute(scroller, "tabindex", "-1").unwrap();
        assert_eq!(
            engine.focus_after_press(up, 0.0, 0.0),
            Ok(FocusAfterPress::On(scroller))
        );
    }

    #[test]
    fn a_press_on_a_scrollbar_keeps_focus() {
        use FocusAfterPress::{Nowhere, Unchanged};
        fn check(style: &str, content: &str, presses: &[(f32, f32, FocusAfterPress)]) {
            let mut engine = engine();
            let root = engine.root();
            let style = format!("{SCROLLER}; {style}");
            let scroller = add(&mut engine, root, ElementTag::Div, &style);
            add(&mut engine, scroller, ElementTag::Div, content);
            for (x, y, expected) in presses {
                assert_eq!(press(&mut engine, *x, *y), *expected, "{style}: {x}, {y}");
            }
        }
        // Both scrollbars are 15px thick and leave a corner between them.
        check(
            "",
            "width: 200px; height: 200px",
            &[
                (60.0, 40.0, Nowhere),
                (104.0, 40.0, Nowhere),
                (106.0, 40.0, Unchanged),
                (119.0, 64.0, Unchanged),
                (60.0, 66.0, Unchanged),
                (104.0, 79.0, Unchanged),
                (112.0, 72.0, Nowhere),
            ],
        );
        // From right to left, the vertical scrollbar is on the left.
        check(
            "direction: rtl",
            "width: 200px; height: 200px",
            &[
                (27.0, 40.0, Unchanged),
                (80.0, 72.0, Unchanged),
                (27.0, 72.0, Nowhere),
                (112.0, 40.0, Nowhere),
            ],
        );
        // A gutter without a scrollbar in it.
        check(
            "scrollbar-gutter: stable",
            "height: 40px",
            &[(60.0, 40.0, Nowhere), (112.0, 40.0, Nowhere)],
        );
        // Turned about its centre, (70, 50).
        check(
            "transform: rotate(180deg)",
            "height: 200px",
            &[(27.0, 60.0, Unchanged), (112.0, 60.0, Nowhere)],
        );
    }

    #[test]
    fn a_press_on_a_viewport_scrollbar_keeps_focus() {
        let mut engine = engine();
        let root = engine.root();
        add(
            &mut engine,
            root,
            ElementTag::Div,
            "width: 100px; height: 1000px",
        );
        for scrolled in [0.0, 300.0] {
            engine.scroll_to(root, 0.0, scrolled).unwrap();
            assert_eq!(press(&mut engine, 470.0, 100.0), FocusAfterPress::Unchanged);
            assert_eq!(press(&mut engine, 50.0, 100.0), FocusAfterPress::Nowhere);
        }
        // The viewport is a focusable area of the document, not of an element.
        assert_eq!(reach(&mut engine, root), (false, false));
    }

    #[test]
    fn a_fieldset_has_its_scrollbar_beside_the_content_below_the_legend() {
        let mut engine = engine();
        let root = engine.root();
        let fieldset = add(
            &mut engine,
            root,
            ElementTag::Fieldset,
            "width: 100px; height: 60px; margin: 0px; padding: 0px; border: none; overflow: auto",
        );
        add(
            &mut engine,
            fieldset,
            ElementTag::Legend,
            "width: 30px; height: 20px; margin: 0px; padding: 0px",
        );
        add(&mut engine, fieldset, ElementTag::Div, "height: 200px");
        assert_eq!(
            engine.focus_after_press(fieldset, 92.0, 50.0),
            Ok(FocusAfterPress::Unchanged)
        );
        assert_eq!(
            engine.focus_after_press(fieldset, 92.0, 10.0),
            Ok(FocusAfterPress::Nowhere)
        );
    }

    #[test]
    fn a_press_focuses_the_nearest_element_that_takes_focus() {
        let mut engine = engine();
        let root = engine.root();
        let scroller = add(&mut engine, root, ElementTag::Div, SCROLLER);
        engine.set_attribute(scroller, "tabindex", "0").unwrap();
        let content = add(&mut engine, scroller, ElementTag::Div, "height: 200px");
        let button = add(&mut engine, content, ElementTag::Button, "");
        assert_eq!(
            engine.focus_after_press(button, 25.0, 25.0),
            Ok(FocusAfterPress::On(button))
        );
        engine.set_attribute(button, "disabled", "").unwrap();
        assert_eq!(
            engine.focus_after_press(button, 25.0, 25.0),
            Ok(FocusAfterPress::On(scroller))
        );
        // The scroller takes focus from its scrollbar too.
        assert_eq!(
            press(&mut engine, 112.0, 40.0),
            FocusAfterPress::On(scroller)
        );
    }

    #[test]
    fn a_press_reports_bad_coordinates_and_stale_targets() {
        let mut engine = engine();
        let root = engine.root();
        for (x, y) in [(f32::NAN, 0.0), (0.0, f32::INFINITY)] {
            assert_eq!(
                engine.focus_after_press(root, x, y),
                Err(EngineError::InvalidInput(
                    "press coordinates must be finite"
                ))
            );
        }
        let gone = add(&mut engine, root, ElementTag::Div, "");
        engine.remove(gone).unwrap();
        assert_eq!(
            engine.focus_after_press(gone, 0.0, 0.0),
            Err(EngineError::StaleHandle)
        );
    }

    #[test]
    fn a_subtree_contains_its_root_and_the_nodes_below_it() {
        let mut engine = engine();
        let root = engine.root();
        let parent = add(&mut engine, root, ElementTag::Div, "");
        let child = add(&mut engine, parent, ElementTag::Div, "");
        let sibling = add(&mut engine, root, ElementTag::Div, "");
        for ancestor in [root, parent, child] {
            assert!(engine.subtree_contains(ancestor, child));
        }
        assert!(!engine.subtree_contains(child, parent));
        assert!(!engine.subtree_contains(sibling, child));
        engine.detach(parent).unwrap();
        assert!(engine.subtree_contains(parent, child));
        assert!(!engine.subtree_contains(root, child));
        engine.remove(child).unwrap();
        assert!(!engine.subtree_contains(parent, child));
    }

    /// The tab stops before and after the starting point.
    fn neighbours(engine: &mut Engine) -> [Option<NodeHandle>; 2] {
        engine.update().unwrap();
        [-1, 1].map(|direction| engine.next_focus_target(direction).unwrap())
    }

    fn start_at(engine: &mut Engine, node: NodeHandle) {
        engine.navigation_start = Some(NavigationStart::at(node));
    }

    /// Children of `parent`: a button, a box that takes no focus, a button.
    fn add_row(engine: &mut Engine, parent: NodeHandle) -> [NodeHandle; 3] {
        [ElementTag::Button, ElementTag::Div, ElementTag::Button]
            .map(|tag| add(engine, parent, tag, ""))
    }

    #[test]
    fn a_starting_point_splits_the_document_order_at_its_place() {
        let mut engine = engine();
        let root = engine.root();
        let [first, start, last] = add_row(&mut engine, root);
        let at_node = NavigationStart::at(start);
        assert_eq!(at_node.node(), Some(start));
        let order = [root, first, start, last];
        assert_eq!(
            at_node.split_order(&engine, &order),
            Some((&order[..2], &order[3..]))
        );
        assert_eq!(at_node.split_order(&engine, &[root, first]), None);

        start_at(&mut engine, start);
        engine.remove(start).unwrap();
        let place = engine.navigation_start.unwrap();
        assert_eq!(place.node(), None);
        let order = [root, first, last];
        assert_eq!(
            place.split_order(&engine, &order),
            Some((&order[..2], &order[2..]))
        );
    }

    #[test]
    fn a_removed_starting_point_keeps_its_place_as_the_nodes_around_it_go() {
        let mut engine = engine();
        let root = engine.root();
        let [first, group, last] = add_row(&mut engine, root);
        let [before, start, after] = add_row(&mut engine, group);
        start_at(&mut engine, start);
        assert_eq!(neighbours(&mut engine), [Some(before), Some(after)]);
        for (gone, expected) in [
            (start, [Some(before), Some(after)]),
            (before, [Some(first), Some(after)]),
            (after, [Some(first), Some(last)]),
            (group, [Some(first), Some(last)]),
            // Nothing is left before it, so going back wraps around.
            (first, [Some(last), Some(last)]),
        ] {
            engine.remove(gone).unwrap();
            assert_eq!(neighbours(&mut engine), expected);
        }
    }

    /// No recording covers this.
    #[test]
    fn what_takes_the_place_of_a_removed_starting_point_comes_after_it() {
        for detach in [false, true] {
            let mut engine = engine();
            let root = engine.root();
            let [first, start, last] = add_row(&mut engine, root);
            start_at(&mut engine, start);
            if detach {
                engine.detach(start).unwrap();
            } else {
                engine.remove(start).unwrap();
            }
            let replacement = engine.create_native_element(ElementTag::Button).unwrap();
            engine.insert_before(root, replacement, last).unwrap();
            assert_eq!(neighbours(&mut engine), [Some(first), Some(replacement)]);
        }
    }

    #[test]
    fn a_removed_last_child_leaves_the_starting_point_after_its_siblings() {
        let mut engine = engine();
        let root = engine.root();
        let [_, group, last] = add_row(&mut engine, root);
        let nested = add(&mut engine, group, ElementTag::Div, "");
        let [_, _, before] = add_row(&mut engine, nested);
        let start = add(&mut engine, group, ElementTag::Button, "");
        start_at(&mut engine, start);
        engine.remove(start).unwrap();
        assert_eq!(neighbours(&mut engine), [Some(before), Some(last)]);
    }

    #[test]
    fn a_starting_point_whose_neighbour_moved_away_is_at_the_start_of_its_parent() {
        let mut engine = engine();
        let root = engine.root();
        let [first, group, _] = add_row(&mut engine, root);
        let [before, start, after] = add_row(&mut engine, group);
        start_at(&mut engine, start);
        engine.remove(start).unwrap();
        engine.append_or_move_child(root, before).unwrap();
        assert_eq!(neighbours(&mut engine), [Some(first), Some(after)]);
        // Removing it from there doesn't take the starting point along.
        engine.remove(before).unwrap();
        assert_eq!(neighbours(&mut engine), [Some(first), Some(after)]);
    }

    #[test]
    fn a_removed_scroller_leaves_the_starting_point_between_its_siblings() {
        let mut engine = engine();
        let root = engine.root();
        let first = add(&mut engine, root, ElementTag::Button, "");
        let scroller = add(&mut engine, root, ElementTag::Div, SCROLLER);
        add(&mut engine, scroller, ElementTag::Div, "height: 200px");
        let last = add(&mut engine, root, ElementTag::Button, "");
        // The tree keeps the button right after the scroller.
        engine
            .create_scroll_button(scroller, ScrollButtonDirection::Down)
            .unwrap();
        start_at(&mut engine, scroller);
        engine.remove(scroller).unwrap();
        assert_eq!(neighbours(&mut engine), [Some(first), Some(last)]);
    }

    /// Chrome for Testing 147.0.7727.50, with real input and `remove()`: Tab
    /// goes on after the scroller's old place and Shift+Tab before it, wherever
    /// in the scroller navigation started.
    #[test]
    fn a_scroller_that_leaves_the_tree_leaves_the_starting_point_in_its_place() {
        #[derive(Debug, Clone, Copy)]
        enum Start {
            PressedContent,
            FocusedContent,
            FocusedScrollButton,
        }
        fn check(
            siblings: (bool, bool),
            start: Start,
            leave: fn(&mut Engine, NodeHandle) -> Result<(), EngineError>,
        ) {
            use ScrollButtonDirection::{Down, Left, Right, Up};
            let (sibling_before, sibling_after) = siblings;
            let mut engine = engine();
            let root = engine.root();
            let button = |engine: &mut Engine, parent| add(engine, parent, ElementTag::Button, "");
            let outer_before = (!sibling_before).then(|| button(&mut engine, root));
            let parent = add(&mut engine, root, ElementTag::Div, "");
            let before = outer_before.unwrap_or_else(|| button(&mut engine, parent));
            let scroller = add(
                &mut engine,
                parent,
                ElementTag::Div,
                "position: absolute; left: 20px; top: 20px; \
                 width: 160px; height: 60px; overflow: auto",
            );
            let content = add(
                &mut engine,
                scroller,
                ElementTag::Div,
                "width: 600px; height: 48px",
            );
            let inner = button(&mut engine, content);
            let inner_after = sibling_after.then(|| button(&mut engine, parent));
            let last = button(&mut engine, root);
            let after = inner_after.unwrap_or(last);
            let [_, right, ..] = [Left, Right, Up, Down]
                .map(|direction| engine.create_scroll_button(scroller, direction).unwrap());
            engine.update().unwrap();

            let started_at = match start {
                Start::PressedContent => {
                    for kind in [PointerEventKind::Down, PointerEventKind::Up] {
                        engine.pointer_event(1, kind, 100.0, 40.0).unwrap();
                    }
                    content
                }
                Start::FocusedContent => {
                    engine.focus(inner).unwrap();
                    inner
                }
                Start::FocusedScrollButton => {
                    engine.focus(right).unwrap();
                    right
                }
            };
            assert_eq!(
                engine.navigation_start,
                Some(NavigationStart::at(started_at)),
                "{siblings:?} {start:?}"
            );
            leave(&mut engine, scroller).unwrap();
            assert_eq!(engine.focused(), None, "{siblings:?} {start:?}");
            assert_eq!(
                neighbours(&mut engine),
                [Some(before), Some(after)],
                "{siblings:?} {start:?}"
            );
        }
        for siblings in [(true, true), (true, false), (false, true)] {
            for start in [
                Start::PressedContent,
                Start::FocusedContent,
                Start::FocusedScrollButton,
            ] {
                check(siblings, start, Engine::detach);
                check(siblings, start, Engine::remove);
            }
        }
    }

    /// The recorded Tab stops from `#a`, and those of Shift+Tab from `#z`. A
    /// stop on a scroll button names the scroller, which then has no focus.
    #[test]
    fn scroll_buttons_come_before_their_scroller_in_the_tab_order() {
        use ScrollButtonDirection::{Down, Left, Right, Up};
        let recording: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fidelity/fixtures/tab-after-detach-v1/chromium-linux.json"
        ))
        .unwrap();
        for (inside, shift) in [
            ("text", false),
            ("text", true),
            ("button", false),
            ("button", true),
        ] {
            let mut engine = engine();
            let root = engine.root();
            let a = add(&mut engine, root, ElementTag::Button, "");
            let scroller = add(
                &mut engine,
                root,
                ElementTag::Div,
                "width: 160px; height: 60px; overflow: auto",
            );
            // The button in the container overflows it down as well.
            let height = if inside == "text" { 20 } else { 63 };
            let content = add(
                &mut engine,
                scroller,
                ElementTag::Div,
                &format!("width: 600px; height: {height}px"),
            );
            let within =
                (inside == "button").then(|| add(&mut engine, content, ElementTag::Button, ""));
            let b = add(&mut engine, root, ElementTag::Button, "");
            let z = add(&mut engine, root, ElementTag::Button, "");
            let buttons = [Left, Right, Up, Down]
                .map(|direction| engine.create_scroll_button(scroller, direction).unwrap());
            engine.focus(if shift { z } else { a }).unwrap();
            let key = format!("{inside}/{}", if shift { "shift-tab" } else { "tab" });
            for (index, stop) in recording["tab_order"]["stops"][&key]
                .as_array()
                .unwrap()
                .iter()
                // Beyond the ends, Chromium goes on to the page itself.
                .take_while(|stop| stop[0] != "BODY")
                .enumerate()
            {
                let next = engine
                    .advance_focus(if shift { -1 } else { 1 })
                    .unwrap()
                    .unwrap();
                let name = [
                    (Some(a), "a"),
                    (Some(b), "b"),
                    (Some(z), "z"),
                    (within, "in"),
                ]
                .into_iter()
                .find(|(node, _)| *node == Some(next))
                .map_or("sc", |(_, name)| name);
                assert_eq!(stop[0], name, "{key} {index}");
                assert_eq!(stop[1], next == scroller, "{key} {index}");
                assert_eq!(
                    name == "sc" && next != scroller,
                    buttons.contains(&next),
                    "{key} {index}"
                );
            }
        }
    }

    #[test]
    fn a_starting_point_after_a_scroller_is_after_the_scroller_itself() {
        let mut engine = engine();
        let root = engine.root();
        let scroller = add(&mut engine, root, ElementTag::Div, SCROLLER);
        let content = add(&mut engine, scroller, ElementTag::Div, "height: 200px");
        let start = add(&mut engine, root, ElementTag::Div, "");
        let last = add(&mut engine, root, ElementTag::Button, "");
        let down = engine
            .create_scroll_button(scroller, ScrollButtonDirection::Down)
            .unwrap();
        start_at(&mut engine, start);
        engine.remove(start).unwrap();
        assert_eq!(neighbours(&mut engine), [Some(scroller), Some(last)]);
        // The content is a stop now, so the scroller gives way to it.
        engine.set_attribute(content, "tabindex", "0").unwrap();
        assert_eq!(neighbours(&mut engine), [Some(content), Some(last)]);
        engine.focus(scroller).unwrap();
        assert_eq!(neighbours(&mut engine), [Some(down), Some(content)]);
    }

    #[test]
    fn a_starting_point_outside_the_modal_part_is_not_used() {
        let mut engine = engine();
        let root = engine.root();
        let [_, group, last] = add_row(&mut engine, root);
        let [before, _, after] = add_row(&mut engine, group);
        // This sets the scope without moving focus into it.
        engine.prepare_modal_focus(Some(group)).unwrap();
        start_at(&mut engine, last);
        assert_eq!(neighbours(&mut engine), [Some(after), Some(before)]);
    }
}
