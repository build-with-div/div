//! What changed in the document since layout last read it.
//!
//! The node arena keeps a copy of every node from just before its first
//! mutable access after a layout. The next layout compares the copies with
//! the nodes as they are now, so a value that was written again, or changed
//! and changed back, is no change. The record is made at the arena itself:
//! no caller has to report what it did.

use std::cell::{Cell, OnceCell, RefCell};
use std::ops::{Index, IndexMut};

use crate::list_ordinals::ItemNumbers;
use crate::StyleQuery;
use crate::{Attribute, BrowserControl, ControlPart, Document, NodeData, NodeId};
use div_style::{ComputedStyle, Display, FieldSizing, LineClamp, ListStylePosition, ListStyleType};

/// Which layout results a changed node can alter, besides its own and those
/// of its ancestors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LayoutChange {
    /// Only how its box is painted. Fragments depend on it in few places: in
    /// columns, which split a box by it, and where one keeps a box's style.
    Paint,
    /// Only its scroll offsets. The positions of sticky boxes follow them,
    /// and those are resolved in the finished tree of every layout.
    Scroll,
    /// Only which children it has. Those it had before see that through the
    /// space they are given, in the boxes that place one child after another.
    Children,
    /// The size, the edges or the paint of the node's own box. Descendants
    /// see such a change only through the space they are given; the node's
    /// children may also read it directly.
    Box,
    /// Anything else, such as its display type or its text: every
    /// descendant's result can depend on it.
    Subtree,
}

// Store the arena in pages. A node occupies several hundred bytes.
// Growing one flat array can copy megabytes and leave nearly as much
// empty space as live data. Each id still indexes the same node.
const PAGE: usize = 1024;

// A repaint asks the same questions on consecutive frames. A write
// invalidates just one block, even when the value that changed was
// unrelated to style, e.g. a scroll offset.
const BLOCK: usize = 128;
const _: () = assert!(PAGE.is_multiple_of(BLOCK));
type Answers = [OnceCell<bool>; StyleQuery::ScrollSnap as usize + 1];

/// The document's nodes, and the copies of those touched since the last
/// layout while changes are tracked.
pub(crate) struct NodeArena {
    // A page has PAGE logical slots. A long suffix of retired slots
    // can share the last blank record until one of them is written.
    pages: Vec<Box<[NodeData]>>,
    tail: Vec<NodeData>,
    answers: Vec<Answers>,
    journal: Option<Journal>,
    /// The list items counted since a node was last touched.
    numbers: RefCell<ItemNumbers>,
}

/// A copy is a document of its own, whose changes nobody has asked for yet.
impl Clone for NodeArena {
    fn clone(&self) -> Self {
        Self {
            pages: self.pages.clone(),
            tail: self.tail.clone(),
            answers: self.answers.clone(),
            ..Self::new()
        }
    }
}

#[derive(Default)]
struct Journal {
    /// A change that no node names: everything may be different.
    everything: bool,
    /// Whether the node was touched or created, by index.
    touched: Vec<bool>,
    /// Touched nodes as they were. New or retired slots have no prior data.
    before: Vec<(u32, Option<Box<NodeData>>)>,
    /// Nodes with a change that their data does not show.
    named: Vec<NodeId>,
}

impl NodeArena {
    pub(crate) fn new() -> Self {
        Self {
            pages: Vec::new(),
            tail: Vec::new(),
            answers: Vec::new(),
            journal: None,
            numbers: RefCell::default(),
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.pages.len() * PAGE + self.tail.len()
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &NodeData> {
        self.pages
            .iter()
            .flat_map(|page| {
                let blank = page.last().expect("nonempty arena page");
                page.iter()
                    .chain(std::iter::repeat_n(blank, PAGE - page.len()))
            })
            .chain(&self.tail)
    }

    pub(crate) fn uses_style(&self, query: StyleQuery) -> bool {
        self.answers.iter().enumerate().any(|(i, answers)| {
            *answers[query as usize].get_or_init(|| {
                let start = i * BLOCK;
                let end = (start + BLOCK).min(self.len());
                (start..end).any(|j| query.matches(&self[j].style))
            })
        })
    }

    pub(crate) fn numbers(&self) -> &RefCell<ItemNumbers> {
        &self.numbers
    }

    pub(crate) fn push(&mut self, data: NodeData) {
        let next = self.len();
        if let Some(journal) = &mut self.journal {
            journal.touched.push(true);
            if !journal.everything {
                journal.before.push((next as u32, None));
            }
        }
        if self.tail.len() == PAGE {
            let full = std::mem::replace(&mut self.tail, Vec::with_capacity(PAGE));
            self.pages.push(full.into_boxed_slice());
        }
        if next.is_multiple_of(BLOCK) {
            self.answers.push(Answers::default());
        } else {
            self.answers[next / BLOCK] = Answers::default();
        }
        self.tail.push(data);
    }

    // Every slot in this batch was just reset to the same blank div.
    // The released indices are distinct. Count only this batch, since
    // a client could have written to a slot released earlier.
    pub(crate) fn collapse_retired_pages(&mut self, nodes: &[NodeId]) {
        if nodes.len() < PAGE / 2 {
            return;
        }
        if self.tail.len() == PAGE {
            self.pages
                .push(std::mem::take(&mut self.tail).into_boxed_slice());
        } else if self.tail.len() <= self.tail.capacity() / 2 {
            self.tail.shrink_to_fit();
        }
        let mut batches = vec![(PAGE, 0); self.pages.len()];
        for node in nodes {
            if let Some((first, count)) = batches.get_mut(node.index() / PAGE) {
                *first = (*first).min(node.index() % PAGE);
                *count += 1;
            }
        }
        for (page, (first, count)) in self.pages.iter_mut().zip(batches) {
            // Only a complete suffix can be collapsed. This also covers
            // the first page where the root stays at slot zero.
            if count >= PAGE / 2 && first + count == PAGE {
                let mut old = std::mem::take(page).into_vec();
                old.truncate(first + 1);
                *page = old.into_boxed_slice();
            }
        }
    }

    // A detached leaf which was already detached when this journal
    // started cannot contribute links to a former parent. Treat any
    // reuse as creation. Keep the original snapshot if the node was
    // touched earlier, e.g. detached during the current journal.
    pub(crate) fn retire(&mut self, index: usize) {
        if let Some(journal) = &mut self.journal {
            if !journal.everything && !journal.touched[index] {
                journal.touched[index] = true;
                journal.before.push((index as u32, None));
            }
        }
    }

    /// Records a change of `node` that its data does not show.
    pub(crate) fn changed(&mut self, node: NodeId) {
        let len = self.len();
        if let Some(journal) = &mut self.journal {
            journal.named.push(node);
            // A document that is not laid out for long, as in a minimized
            // window, still changes. A node named twice says no more.
            if journal.named.len() > 2 * len + 64 {
                journal.named.sort_unstable_by_key(|node| node.0);
                journal.named.dedup();
            }
        }
    }

    /// Records a change that is not in one node's data.
    pub(crate) fn everything_changed(&mut self) {
        if let Some(journal) = &mut self.journal {
            journal.everything = true;
            journal.before.clear();
        }
    }
}

// Keep the ordinary lookup to one bounds check. Only the missing
// suffix uses the last record of a shortened page.
#[cold]
fn retired_slot(page: &[NodeData]) -> &NodeData {
    page.last().expect("nonempty arena page")
}

#[cold]
fn expand_page(page: &mut Box<[NodeData]>) {
    let mut full = std::mem::take(page).into_vec();
    full.resize(PAGE, full.last().expect("nonempty arena page").clone());
    *page = full.into_boxed_slice();
}

impl Index<usize> for NodeArena {
    type Output = NodeData;

    #[inline]
    fn index(&self, index: usize) -> &NodeData {
        if let Some(page) = self.pages.get(index / PAGE) {
            page.get(index % PAGE).unwrap_or_else(|| retired_slot(page))
        } else {
            &self.tail[index - self.pages.len() * PAGE]
        }
    }
}

impl IndexMut<usize> for NodeArena {
    #[inline]
    fn index_mut(&mut self, index: usize) -> &mut NodeData {
        self.numbers.get_mut().forget();
        self.answers[index / BLOCK] = Answers::default();
        let count = self.pages.len();
        let node = if let Some(page) = self.pages.get_mut(index / PAGE) {
            let slot = index % PAGE;
            if page.len() < PAGE && slot >= page.len() - 1 {
                expand_page(page);
            }
            &mut page[slot]
        } else {
            &mut self.tail[index - count * PAGE]
        };
        if let Some(journal) = &mut self.journal {
            if !journal.everything && !journal.touched[index] {
                journal.touched[index] = true;
                let before = layout_copy(node);
                journal.before.push((index as u32, Some(Box::new(before))));
            }
        }
        node
    }
}

/// The node without the styles layout never reads.
fn layout_copy(node: &NodeData) -> NodeData {
    NodeData {
        tag: node.tag,
        created_name: node.created_name.clone(),
        namespace: node.namespace,
        prefix: node.prefix.clone(),
        svg_declared: 0,
        text_caret: node.text_caret,
        style: node.style.clone(),
        computed: None,
        element_zoom: node.element_zoom,
        pseudo_kind: node.pseudo_kind,
        pseudo_origin: node.pseudo_origin,
        attributes: node.attributes.clone(),
        scroll_left: node.scroll_left,
        scroll_top: node.scroll_top,
        table_col_span: node.table_col_span,
        table_row_span: node.table_row_span,
        replaced: node.replaced,
        natural: None,
        embedded_document: node.embedded_document,
        embedded_canvas_color: node.embedded_canvas_color,
        form_control: node.form_control,
        textarea_value: node.textarea_value.clone(),
        browser_control: node.browser_control.clone(),
        image_fallback: node.image_fallback,
        form_control_native_appearance: node.form_control_native_appearance,
        form_control_disabled: node.form_control_disabled,
        form_control_checked: node.form_control_checked,
        form_control_indeterminate: node.form_control_indeterminate,
        is_svg_foreign_object: node.is_svg_foreign_object,
        scroll_marker_inactive_background: node.scroll_marker_inactive_background,
        container_query_rules: node.container_query_rules.clone(),
        parent: node.parent,
        first_child: node.first_child,
        last_child: node.last_child,
        next_sibling: node.next_sibling,
        prev_sibling: node.prev_sibling,
        text: node.text.clone(),
        marker: node.marker.clone(),
        label: None,
    }
}

/// Whether layout reads the attribute from the node. A change of any other
/// one reaches layout only through styles and nodes, if it does. The value of
/// a one-line text field is painted and not laid out, unless the field is as
/// wide as its value.
fn is_layout_attribute(node: &NodeData, name: &str) -> bool {
    match name {
        "alt" | "contenteditable" | "lang" | "src" | "xml:lang" => true,
        "multiple" | "placeholder" | "size" | "type" | "wrap" => node.form_control.is_some(),
        "value" if node.form_control.is_some() => node.style.field_sizing == FieldSizing::Content,
        "reversed" | "start" | "value" => numbers_items(node, name),
        _ => false,
    }
}

/// Whether the attribute sets the number of list items (HTML, "The li
/// element").
fn numbers_items(node: &NodeData, name: &str) -> bool {
    match node.local_name() {
        Some("li") => name == "value",
        Some("ol") => matches!(name, "reversed" | "start"),
        _ => false,
    }
}

/// Whether a control that the browser draws takes the same space: by its
/// texts and parts. The rest is the state it is painted in.
fn same_control_texts(before: Option<&BrowserControl>, now: Option<&BrowserControl>) -> bool {
    fn part(part: &ControlPart) -> (&str, bool) {
        let ControlPart {
            text,
            editable,
            current: _,
        } = part;
        (text, *editable)
    }
    fn same(before: &BrowserControl, now: &BrowserControl) -> bool {
        let BrowserControl {
            hovered: _,
            active: _,
            dark: _,
            label,
            choices,
            parts,
            picker,
            moving: _,
            spinning: _,
            spin_hovered: _,
        } = now;
        before.label == *label
            && before.choices == *choices
            && before.picker == *picker
            && before.parts.iter().map(part).eq(parts.iter().map(part))
    }
    match (before, now) {
        (Some(before), Some(now)) => same(before, now),
        (before, now) => before.is_none() && now.is_none(),
    }
}

thread_local! {
    static LAYING_OUT: Cell<bool> = const { Cell::new(false) };
}

/// Runs a layout that relies on [`Document::take_layout_changes`]. Debug
/// builds check that it reads no attribute whose changes that leaves out.
#[doc(hidden)]
pub fn while_laying_out<T>(layout: impl FnOnce() -> T) -> T {
    let outer = LAYING_OUT.replace(true);
    let result = layout();
    LAYING_OUT.set(outer);
    result
}

pub(crate) fn check_attribute_read(node: &NodeData, name: &str) {
    debug_assert!(
        !LAYING_OUT.get() || is_layout_attribute(node, name),
        "layout reads {name:?} of a {:?}: list it in is_layout_attribute",
        node.tag
    );
}

fn same_attributes(before: &NodeData, now: &NodeData) -> bool {
    fn inputs(node: &NodeData) -> impl Iterator<Item = &Attribute> {
        let entries = node.attributes.entries().iter();
        entries.filter(|attribute| is_layout_attribute(node, attribute.name()))
    }
    before.attributes == now.attributes || inputs(before).eq(inputs(now))
}

/// `before` with the paint of its box from `now`: see [`LayoutChange::Paint`].
fn with_paint_of(before: &ComputedStyle, now: &ComputedStyle) -> ComputedStyle {
    let mut style = before.clone();
    // A box with an opacity below 1 paints as a group, and one with an
    // opaque or a transparent background may be fragmented differently in
    // columns. Outside of them only an inline box with a background is
    // another one, to the blocks inside. Layout asks no more of these values
    // than that.
    let same_group = (before.opacity < 1.0) == (now.opacity < 1.0);
    let [is, was] = [now.background_color, before.background_color];
    let same_fill = now.display != Display::Inline
        || is.is_transparent() == was.is_transparent() && is.is_opaque() == was.is_opaque();
    style.update_derived(|style| {
        if same_group {
            style.opacity = now.opacity;
        }
        if same_fill {
            style.background_color = is;
        }
        style.outline_color = now.outline_color.clone();
        style.box_shadow = now.box_shadow.clone();
        // Borders that collapse are settled between the boxes of a table.
        let display = now.display;
        if !display.is_table_wrapper() && !display.is_table_part() {
            style.border_top_color = now.border_top_color.clone();
            style.border_right_color = now.border_right_color.clone();
            style.border_bottom_color = now.border_bottom_color.clone();
            style.border_left_color = now.border_left_color.clone();
        }
    });
    style
}

macro_rules! text_paint {
    ($with:ident) => {
        $with!(
            color,
            text_fill_color,
            text_stroke_color,
            text_stroke_width,
            text_decoration_line,
            text_decoration_style,
            text_decoration_color,
            text_decoration_thickness,
            text_decoration_skip_ink,
            text_underline_offset,
            text_underline_position,
            text_emphasis_mark,
            text_emphasis_fill,
            text_emphasis_position,
            text_emphasis_color,
            text_shadow,
            font_palette,
            paint_order,
            visibility,
        )
    };
}

/// Whether text looks the same in both styles, as far as a change of these
/// values asks for no layout.
fn same_text_paint(before: &ComputedStyle, now: &ComputedStyle) -> bool {
    macro_rules! same {
        ($($field:ident),* $(,)?) => { $(before.$field == now.$field)&&* };
    }
    text_paint!(same)
}

/// `kept`, a style that layout made for a box of its own out of an earlier
/// style of a node, with the values that only paint reads as they are `now`.
#[doc(hidden)]
pub fn with_current_paint(kept: &ComputedStyle, now: &ComputedStyle) -> ComputedStyle {
    let mut style = with_paint_of(kept, now);
    style.update_derived(|style| {
        macro_rules! copy {
            ($($field:ident),* $(,)?) => { $(style.$field = now.$field.clone();)* };
        }
        text_paint!(copy);
        style.scrollbar_thumb_color = now.scrollbar_thumb_color.clone();
        style.scrollbar_track_color = now.scrollbar_track_color.clone();
    });
    style
}

/// `before` with the values of its own box, which a descendant's layout does
/// not read, replaced by the ones of `now`.
fn with_own_box_of(before: &ComputedStyle, now: &ComputedStyle) -> ComputedStyle {
    let mut style = before.clone();
    macro_rules! take {
        ($($field:ident),* $(,)?) => {
            style.update_derived(|style| { $(style.$field = now.$field.clone();)* })
        };
    }
    take!(
        width,
        height,
        min_width,
        min_height,
        max_width,
        max_height,
        margin_top,
        margin_right,
        margin_bottom,
        margin_left,
        top,
        right,
        bottom,
        left,
        padding_top,
        padding_right,
        padding_bottom,
        padding_left,
        border_top_width,
        border_right_width,
        border_bottom_width,
        border_left_width,
        border_top_color,
        border_right_color,
        border_bottom_color,
        border_left_color,
        outline_width,
        outline_color,
        outline_offset,
        background_color,
        box_shadow,
        opacity,
        flex_grow,
        flex_shrink,
        flex_basis,
        align_self,
        justify_self,
        order,
        custom_properties,
    );
    style
}

/// What a change from `before` to `now` alters; `None` when layout reads the
/// same values from both. Every field is named, so that a new one has to be
/// placed here.
fn compare(before: &NodeData, now: &NodeData) -> Option<LayoutChange> {
    let NodeData {
        tag,
        created_name,
        namespace,
        prefix,
        svg_declared: _,
        text_caret: _,
        style,
        computed: _,
        // Layout reads what it makes of the style.
        element_zoom: _,
        pseudo_kind,
        pseudo_origin,
        attributes: _,
        scroll_left,
        scroll_top,
        table_col_span,
        table_row_span,
        replaced,
        natural: _,
        embedded_document,
        embedded_canvas_color,
        form_control,
        textarea_value,
        browser_control,
        image_fallback,
        form_control_native_appearance,
        form_control_disabled,
        form_control_checked,
        form_control_indeterminate,
        is_svg_foreign_object,
        scroll_marker_inactive_background: _,
        container_query_rules,
        parent,
        first_child,
        // The children that came or went name their parents.
        last_child: _,
        next_sibling: _,
        prev_sibling: _,
        text,
        marker,
        label: _,
    } = now;
    let same = before.tag == *tag
        && before.created_name == *created_name
        && before.namespace == *namespace
        && before.prefix == *prefix
        && before.pseudo_kind == *pseudo_kind
        && before.pseudo_origin == *pseudo_origin
        && same_attributes(before, now)
        && before.table_col_span == *table_col_span
        && before.table_row_span == *table_row_span
        && before.replaced == *replaced
        && before.embedded_document == *embedded_document
        && before.embedded_canvas_color == *embedded_canvas_color
        && before.form_control == *form_control
        && before.textarea_value == *textarea_value
        && same_control_texts(
            before.browser_control.as_deref(),
            browser_control.as_deref(),
        )
        && before.image_fallback == *image_fallback
        && before.form_control_native_appearance == *form_control_native_appearance
        && before.form_control_disabled == *form_control_disabled
        && before.form_control_checked == *form_control_checked
        && before.form_control_indeterminate == *form_control_indeterminate
        && before.is_svg_foreign_object == *is_svg_foreign_object
        && before.container_query_rules.is_empty()
        && container_query_rules.is_empty()
        && before.parent == *parent
        && before.text == *text
        && before.marker == *marker;
    if !same {
        return Some(LayoutChange::Subtree);
    }
    let same_style = crate::same_style(&before.style, style);
    let same_layout = same_style || with_paint_of(&before.style, style) == *style;
    if !same_layout {
        return Some(if with_own_box_of(&before.style, style) == *style {
            LayoutChange::Box
        } else {
            LayoutChange::Subtree
        });
    }
    // What scrolls in a box without child boxes is text of its own, such as a
    // field's value, which only paint puts in its place.
    let scrolled = !(first_child.is_none() && before.first_child.is_none())
        && (before.scroll_left != *scroll_left || before.scroll_top != *scroll_top);
    if scrolled && same_style {
        Some(LayoutChange::Scroll)
    } else if scrolled {
        Some(LayoutChange::Box)
    } else {
        (!same_style).then_some(LayoutChange::Paint)
    }
}

/// Whether the numbers of list items around the node can differ.
fn renumbers(before: &NodeData, now: &NodeData) -> bool {
    fn numbers(node: &NodeData) -> [Option<&str>; 3] {
        ["reversed", "start", "value"].map(|name| {
            let value = node.plain_attribute(name);
            value.filter(|_| numbers_items(node, name))
        })
    }
    before.style.display != now.style.display
        || crate::list_ordinals::number_differs(&before.style, &now.style)
        || numbers(before) != numbers(now)
}

impl Document {
    /// Starts recording changes from the document's current state on.
    #[doc(hidden)]
    pub fn track_layout_changes(&mut self) {
        self.nodes.journal = Some(Journal {
            touched: vec![false; self.nodes.len()],
            ..Journal::default()
        });
    }

    /// Whether text changed its paint where layout made it a style of its
    /// own, so that only layout can renew it: under a `::first-line` or a
    /// `::first-letter`, for a clamp marker on a line without text, and
    /// where an ellipsis comes or goes. All other text is painted in the
    /// style its node has now.
    #[doc(hidden)]
    pub fn layout_copies_text_paint(&self) -> bool {
        self.nodes.journal.as_ref().is_some_and(|journal| {
            journal.before.iter().any(|(index, before)| {
                before.as_ref().is_some_and(|before| {
                    let now = &self.nodes[*index as usize];
                    before.style.text_overflow != now.style.text_overflow
                        || !same_text_paint(&before.style, &now.style)
                            && self.text_has_a_copied_style(now)
                })
            })
        })
    }

    fn text_has_a_copied_style(&self, node: &NodeData) -> bool {
        if node.style.line_clamp != LineClamp::None || node.style.legacy_webkit_line_clamp {
            return true;
        }
        let mut around = Some(node);
        while let Some(node) = around {
            if node.style.first_line_style.is_some() || node.style.first_letter_style.is_some() {
                return true;
            }
            around = (!node.parent.is_none()).then(|| &self.nodes[node.parent.index()]);
        }
        false
    }

    /// The nodes whose layout inputs differ from what they were at the last
    /// call, and starts recording again. `None` when anything may differ,
    /// as before the first call.
    #[doc(hidden)]
    pub fn take_layout_changes(&mut self) -> Option<Vec<(NodeId, LayoutChange)>> {
        let journal = self.nodes.journal.take();
        self.track_layout_changes();
        let journal = journal.filter(|journal| !journal.everything)?;
        let mut changes = Vec::new();
        let mut parents = Vec::new();
        let mut numbered = Vec::new();
        for (index, before) in &journal.before {
            let node = NodeId(*index);
            let now = &self.nodes[*index as usize];
            let change = match before {
                None => Some(LayoutChange::Subtree),
                Some(before) => compare(before, now),
            };
            changes.extend(change.map(|change| (node, change)));
            let old_parent = before.as_ref().map_or(NodeId::NONE, |node| node.parent);
            // A node moved among its siblings changes only links between
            // them; its parent's first and last child can stay the same.
            let moved = old_parent != now.parent
                || before.as_ref().is_some_and(|before| {
                    (before.prev_sibling, before.next_sibling)
                        != (now.prev_sibling, now.next_sibling)
                });
            if moved {
                parents.extend([old_parent, now.parent]);
            }
            if moved || before.as_ref().is_some_and(|before| renumbers(before, now)) {
                numbered.extend([node, old_parent, now.parent]);
            }
        }
        changes.extend((journal.named.iter()).map(|node| (*node, LayoutChange::Subtree)));
        // A list of children changed, even if its first and last did not.
        parents.sort_unstable_by_key(|parent| parent.index());
        parents.dedup();
        changes.extend(
            parents
                .into_iter()
                .filter(|parent| !parent.is_none())
                .map(|parent| (parent, LayoutChange::Children)),
        );
        changes.extend(
            self.items_with_laid_out_numbers(numbered)
                .into_iter()
                .map(|item| (item, LayoutChange::Box)),
        );
        Some(changes)
    }

    /// The list items whose number takes space in their first line, and is
    /// counted over a part of the tree that `changed` nodes are in.
    fn items_with_laid_out_numbers(&self, changed: Vec<NodeId>) -> Vec<NodeId> {
        // An item counts those before it below the nearest list around both,
        // or below its parent. Counting from the root covers all parents.
        let mut lists: Vec<NodeId> = Vec::new();
        for node in changed.into_iter().filter(|node| !node.is_none()) {
            let mut list = node;
            while !self.is_list(list) && !self.node(list).parent.is_none() {
                list = self.node(list).parent;
            }
            lists.push(list);
        }
        lists.sort_unstable_by_key(|list| list.index());
        lists.dedup();
        let mut items = Vec::new();
        for list in lists {
            self.visit_items(list, &mut |item| {
                let style = &self.node(item).style;
                let has_number = !matches!(
                    style.list_style_type,
                    ListStyleType::None
                        | ListStyleType::Disc
                        | ListStyleType::Circle
                        | ListStyleType::Square
                        | ListStyleType::DisclosureOpen
                        | ListStyleType::DisclosureClosed
                );
                if has_number && style.list_style_position == ListStylePosition::Inside {
                    items.push(item);
                }
                true
            });
        }
        items
    }

    /// Whether a box in the tree is laid out from boxes elsewhere in it: the
    /// origin of scroll markers and scroll buttons. What a box takes from its
    /// anchor is in its style.
    #[doc(hidden)]
    pub fn layout_reads_across_tree(&self) -> bool {
        use crate::PseudoElementKind::{
            Column, ColumnScrollMarker, ScrollButton, ScrollMarker, ScrollMarkerGroup,
        };
        self.nodes.iter().any(|node| {
            matches!(
                node.pseudo_kind,
                Some(
                    ScrollMarker
                        | ScrollMarkerGroup
                        | ScrollButton(_)
                        | Column
                        | ColumnScrollMarker
                )
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::LayoutChange::{Box, Children, Paint, Scroll, Subtree};
    use crate::{
        BrowserControl, ControlPart, Document, ElementTag, FormControlRole, LocalName, NodeId,
        TopLayerBox,
    };
    use div_geometry::Length;
    use div_style::*;

    fn child(doc: &mut Document, parent: NodeId) -> NodeId {
        let node = doc.create_node(ElementTag::Div);
        doc.append_child(parent, node);
        node
    }

    #[test]
    fn pages_preserve_ids_across_growth_cloning_and_reuse() {
        let mut doc = Document::new();
        let root = doc.root();
        let rows = (1..=super::PAGE)
            .map(|_| child(&mut doc, root))
            .collect::<Vec<_>>();
        let before = rows[super::PAGE - 2];
        let after = rows[super::PAGE - 1];
        assert_eq!(before.index(), super::PAGE - 1);
        assert_eq!(after.index(), super::PAGE);
        assert_eq!(doc.node(before).next_sibling, after);
        assert_eq!(doc.node(after).prev_sibling, before);

        // A clone has a partly filled last page. Growing it and
        // changing both sides of the boundary must not affect the original.
        let mut copy = doc.clone();
        copy.track_layout_changes();
        let added = child(&mut copy, root);
        copy.update_resolved_style(before, |s| s.display = Display::None);
        copy.detach(after);
        assert!(copy.release_detached_node(after));
        let reused = child(&mut copy, root);
        assert_eq!(reused, after);
        // The new occupant is also an unstyled div. Moving it changes
        // the parent's child list, but not the slot's own layout inputs.
        let changes = copy.take_layout_changes().unwrap();
        assert_eq!(changes.len(), 3, "{changes:?}");
        for expected in [(root, Children), (before, Subtree), (added, Subtree)] {
            assert!(changes.contains(&expected), "{expected:?} in {changes:?}");
        }
        copy.update_resolved_style(reused, |s| s.display = Display::None);
        assert_eq!(copy.take_layout_changes(), Some(vec![(reused, Subtree)]));
        assert_ne!(doc.node(after).style.display, Display::None);
        assert_eq!(doc.children(root).collect::<Vec<_>>(), rows);
        assert_eq!(copy.node(before).next_sibling, added);
        assert_eq!(copy.node(added).next_sibling, reused);
        assert_eq!(copy.node(reused).prev_sibling, added);
        assert_eq!(copy.node_count(), doc.node_count() + 1);
    }

    #[test]
    fn retired_pages_keep_their_indices_and_expand_on_the_first_write() {
        let mut doc = Document::new();
        let root = doc.root();
        let all = (1..2 * super::PAGE + 1)
            .map(|_| doc.create_node(ElementTag::Span))
            .collect::<Vec<_>>();
        let free = &all[super::PAGE - 1..2 * super::PAGE - 1];
        let first = free[0];
        let last = *free.last().unwrap();
        let end = all[2 * super::PAGE - 1];
        doc.track_layout_changes();
        doc.release_nodes_after_layout(free);
        assert_eq!(doc.node_count(), 2 * super::PAGE + 1);
        assert_eq!(doc.reusable_node_count(), super::PAGE);
        assert_eq!(doc.nodes.pages[0].len(), super::PAGE);
        assert_eq!(doc.nodes.pages[1].len(), 1);
        assert_eq!(doc.nodes.iter().count(), doc.node_count());
        assert_eq!(doc.node(first).tag, ElementTag::Div);
        assert_eq!(doc.node(last).tag, ElementTag::Div);
        assert_eq!(doc.node(end).tag, ElementTag::Span);
        let mut copy = doc.clone();
        assert_eq!(copy.nodes.pages[1].len(), 1);
        assert_eq!(copy.create_node(ElementTag::Span), last);
        assert_eq!(copy.node(last).tag, ElementTag::Span);
        assert_eq!(copy.node(first).tag, ElementTag::Div);
        assert_eq!(doc.node(last).tag, ElementTag::Div);
        let added = child(&mut doc, root);
        assert_eq!(added, last);
        assert_eq!(doc.nodes.pages[1].len(), super::PAGE);
        assert!(doc
            .take_layout_changes()
            .unwrap()
            .contains(&(added, Subtree)));
        assert_eq!(doc.node(first).parent, NodeId::NONE);
        for &node in free[..free.len() - 1].iter().rev() {
            assert_eq!(doc.create_node(ElementTag::Div), node);
        }
        assert_eq!(
            doc.create_node(ElementTag::Div).index(),
            2 * super::PAGE + 1
        );
        assert_eq!(doc.node(end).tag, ElementTag::Span);
    }

    #[test]
    fn retired_suffix_keeps_the_prefix_and_stops_at_a_live_slot() {
        let mut doc = Document::new();
        let root = doc.root();
        let all = (1..2 * super::PAGE)
            .map(|_| doc.create_node(ElementTag::Span))
            .collect::<Vec<_>>();
        let (first, last) = all.split_at(super::PAGE - 1);
        let mut gone = first[1..].to_vec();
        gone.extend_from_slice(&last[..super::PAGE - 1]);
        doc.release_nodes_after_layout(&gone);
        assert_eq!(doc.nodes.pages[0].len(), 3);
        assert_eq!(doc.nodes.pages[1].len(), super::PAGE);
        assert_eq!(doc.node_count(), 2 * super::PAGE);
        assert_eq!(doc.node(*last.last().unwrap()).tag, ElementTag::Span);
        doc.append_child(root, first[0]);
        assert_eq!(doc.nodes.pages[0].len(), 3);
        assert_eq!(doc.node(first[0]).parent, root);
        assert_eq!(doc.node(first[1]).tag, ElementTag::Div);
        // Writing the shared blank itself must expand all the slots.
        doc.nodes[first[1].index()].tag = ElementTag::Span;
        assert_eq!(doc.nodes.pages[0].len(), super::PAGE);
        assert_eq!(doc.node(first[2]).tag, ElementTag::Div);
        assert_eq!(doc.node(first[0]).parent, root);
    }

    #[test]
    fn nothing_is_known_before_the_first_call() {
        let mut doc = Document::new();
        assert_eq!(doc.take_layout_changes(), None);
        assert_eq!(doc.take_layout_changes(), Some(vec![]));
    }

    #[test]
    fn a_value_changed_and_changed_back_is_no_change() {
        let mut doc = Document::new();
        let root = doc.root();
        let node = child(&mut doc, root);
        doc.take_layout_changes();
        let display = doc.node(node).style.display;
        doc.update_resolved_style(node, |style| style.display = Display::None);
        doc.update_resolved_style(node, |style| style.display = display);
        assert_eq!(doc.take_layout_changes(), Some(vec![]));
        doc.update_resolved_style(node, |style| style.display = Display::None);
        assert_eq!(doc.take_layout_changes(), Some(vec![(node, Subtree)]));
    }

    #[test]
    fn a_change_named_again_and_again_is_kept_a_few_times() {
        let mut doc = Document::new();
        let root = doc.root();
        let node = child(&mut doc, root);
        doc.take_layout_changes();
        let entry = || TopLayerBox::new(node, ComputedStyle::default(), 1.0);
        for _ in 0..1_000 {
            doc.set_top_layer(vec![entry()]);
            doc.set_top_layer(Vec::new());
        }
        assert!(doc.nodes.journal.as_ref().unwrap().named.len() <= 100);
        let changes = doc.take_layout_changes().unwrap();
        assert!(changes.contains(&(node, Subtree)));
    }

    #[test]
    fn border_colors_are_layout_input_of_table_boxes_alone() {
        for (display, expected) in [(Display::Block, Paint), (Display::TableCell, Box)] {
            let mut doc = Document::new();
            let root = doc.root();
            let node = child(&mut doc, root);
            doc.update_resolved_style(node, |style| style.display = display);
            doc.take_layout_changes();
            doc.update_resolved_style(node, |style| style.border_top_color = Color::RED.into());
            assert_eq!(doc.take_layout_changes(), Some(vec![(node, expected)]));
        }
    }

    #[test]
    fn only_boxes_with_children_scroll_something_laid_out() {
        let mut doc = Document::new();
        let root = doc.root();
        let outer = child(&mut doc, root);
        let inner = child(&mut doc, outer);
        doc.take_layout_changes();
        doc.node_mut(inner).scroll_left = 9.0;
        assert_eq!(doc.take_layout_changes(), Some(vec![]));
        doc.node_mut(outer).scroll_left = 9.0;
        assert_eq!(doc.take_layout_changes(), Some(vec![(outer, Scroll)]));
    }

    #[test]
    fn layout_sees_whether_a_box_is_translucent_and_not_how_much() {
        let mut doc = Document::new();
        let root = doc.root();
        let node = child(&mut doc, root);
        let mut change = |style: &dyn Fn(&mut ComputedStyleFields)| {
            doc.update_resolved_style(node, style);
            doc.take_layout_changes()
        };
        change(&|style| style.opacity = 0.5);
        assert_eq!(
            change(&|style| style.opacity = 0.6),
            Some(vec![(node, Paint)])
        );
        assert_eq!(
            change(&|style| style.opacity = 1.0),
            Some(vec![(node, Box)])
        );
        change(&|style| style.background_color = Color::RED);
        assert_eq!(
            change(&|style| style.background_color = Color::BLUE),
            Some(vec![(node, Paint)])
        );
        assert_eq!(
            change(&|style| style.background_color = Color::TRANSPARENT),
            Some(vec![(node, Box)])
        );
    }

    #[test]
    fn a_box_changes_when_it_enters_or_leaves_the_top_layer() {
        let mut doc = Document::new();
        let root = doc.root();
        let [first, second] = [child(&mut doc, root), child(&mut doc, root)];
        let boxes = |nodes: &[NodeId]| -> Vec<TopLayerBox> {
            let entry = |node: &NodeId| TopLayerBox::new(*node, ComputedStyle::default(), 1.0);
            nodes.iter().map(entry).collect()
        };
        doc.take_layout_changes();
        doc.set_top_layer(boxes(&[first]));
        assert_eq!(doc.take_layout_changes(), Some(vec![(first, Subtree)]));
        doc.set_top_layer(boxes(&[first, second]));
        assert_eq!(doc.take_layout_changes(), Some(vec![(second, Subtree)]));
        doc.set_top_layer(boxes(&[second, first]));
        assert_eq!(doc.take_layout_changes(), Some(vec![]));
        doc.set_top_layer(boxes(&[second]));
        assert_eq!(doc.take_layout_changes(), Some(vec![(first, Subtree)]));
    }

    #[test]
    fn a_size_is_the_nodes_own_box_and_a_font_is_not() {
        let mut doc = Document::new();
        let root = doc.root();
        let node = child(&mut doc, root);
        doc.take_layout_changes();
        doc.update_resolved_style(node, |style| style.height = Length::px(9.0));
        assert_eq!(doc.take_layout_changes(), Some(vec![(node, Box)]));
        doc.update_resolved_style(node, |style| style.font_size = 9.0);
        assert_eq!(doc.take_layout_changes(), Some(vec![(node, Subtree)]));
    }

    #[test]
    fn names_are_no_layout_input_and_a_language_is() {
        let mut doc = Document::new();
        let root = doc.root();
        let node = child(&mut doc, root);
        doc.take_layout_changes();
        doc.set_attribute(node, "class", "a");
        doc.set_attribute(node, "data-state", "open");
        doc.set_attribute(node, "value", "typed");
        assert_eq!(doc.take_layout_changes(), Some(vec![]));
        doc.set_attribute(node, "lang", "ja");
        assert_eq!(doc.take_layout_changes(), Some(vec![(node, Subtree)]));
    }

    fn named(doc: &mut Document, name: &str) -> NodeId {
        let node = doc.create_node(ElementTag::Div);
        doc.node_mut(node).created_name = Some(LocalName::new(name));
        node
    }

    #[test]
    fn a_number_inside_a_line_changes_with_the_items_before_it() {
        let mut doc = Document::new();
        let root = doc.root();
        let list = named(&mut doc, "ol");
        doc.append_child(root, list);
        let items = [(); 3].map(|()| {
            let item = named(&mut doc, "li");
            doc.append_child(list, item);
            doc.update_resolved_style(item, |style| {
                style.display = Display::ListItem;
                style.list_style_type = ListStyleType::Decimal;
                style.list_style_position = ListStylePosition::Inside;
            });
            item
        });
        doc.take_layout_changes();
        let mut change = |change: &dyn Fn(&mut Document)| {
            change(&mut doc);
            let changes = doc.take_layout_changes().unwrap();
            items.map(|item| changes.iter().any(|(node, _)| *node == item))
        };
        assert_eq!(change(&|_| {}), [false; 3]);
        let start = change(&|doc| {
            doc.set_attribute(list, "start", "98");
        });
        assert_eq!(start, [true; 3]);
        let value = change(&|doc| {
            doc.set_attribute(items[1], "value", "7");
        });
        assert_eq!(value, [true; 3]);
        let hidden = change(&|doc| {
            doc.update_resolved_style(items[0], |style| style.display = Display::None);
        });
        assert_eq!(hidden, [true; 3]);
        let removed = change(&|doc| {
            doc.detach(items[1]);
        });
        assert_eq!(removed, [false, true, true]);
        // Outside the line a number takes no space.
        change(&|doc| {
            doc.update_resolved_style(items[2], |style| {
                style.list_style_position = ListStylePosition::Outside;
            });
        });
        let start = change(&|doc| {
            doc.set_attribute(list, "start", "5");
        });
        assert_eq!(start, [false; 3]);
    }

    #[test]
    fn a_value_is_a_layout_input_where_a_line_or_a_size_depends_on_it() {
        let mut doc = Document::new();
        let root = doc.root();
        let node = child(&mut doc, root);
        doc.node_mut(node).form_control = Some(FormControlRole::TextInput);
        doc.take_layout_changes();
        doc.set_attribute(node, "value", "typed");
        assert_eq!(doc.take_layout_changes(), Some(vec![]));
        doc.update_resolved_style(node, |style| style.field_sizing = FieldSizing::Content);
        doc.take_layout_changes();
        doc.set_attribute(node, "value", "typed on");
        assert_eq!(doc.take_layout_changes(), Some(vec![(node, Subtree)]));
        doc.node_mut(node).form_control = Some(FormControlRole::TextArea);
        doc.take_layout_changes();
        doc.node_mut(node).textarea_value = Some("lines".to_owned());
        assert_eq!(doc.take_layout_changes(), Some(vec![(node, Subtree)]));
    }

    #[test]
    fn a_drawn_control_is_laid_out_by_its_texts_and_not_by_its_state() {
        let mut doc = Document::new();
        let root = doc.root();
        let node = child(&mut doc, root);
        let mut change = |hovered: bool, label: &str| {
            doc.node_mut(node).browser_control = Some(std::boxed::Box::new(BrowserControl {
                hovered,
                label: Some(label.to_owned()),
                ..BrowserControl::default()
            }));
            doc.take_layout_changes()
        };
        change(false, "Send");
        assert_eq!(change(true, "Send"), Some(vec![]));
        assert_eq!(change(true, "Sent"), Some(vec![(node, Subtree)]));

        let mut parts = |text: &str, current: bool, moving: Option<u32>| {
            doc.node_mut(node).browser_control = Some(std::boxed::Box::new(BrowserControl {
                parts: vec![ControlPart {
                    text: text.to_owned(),
                    editable: true,
                    current,
                }],
                moving,
                ..BrowserControl::default()
            }));
            doc.take_layout_changes()
        };
        parts("12", false, None);
        assert_eq!(parts("12", true, Some(125)), Some(vec![]));
        assert_eq!(parts("2012", true, None), Some(vec![(node, Subtree)]));
    }

    #[test]
    fn a_new_order_of_children_is_a_change_of_the_parent() {
        let mut doc = Document::new();
        let root = doc.root();
        let [_, second, third, _] = [(); 4].map(|_| child(&mut doc, root));
        doc.take_layout_changes();
        // The first and the last child stay, and so does the node's parent.
        doc.detach(third);
        doc.insert_before(second, third);
        let changes = doc.take_layout_changes().unwrap();
        assert!(changes.contains(&(root, Children)), "{changes:?}");
    }

    #[test]
    fn a_moved_node_names_both_parents() {
        let mut doc = Document::new();
        let root = doc.root();
        let (from, to) = (child(&mut doc, root), child(&mut doc, root));
        let nodes = [(); 3].map(|()| child(&mut doc, from));
        let _ = child(&mut doc, to);
        doc.take_layout_changes();
        doc.detach(nodes[1]);
        let last = doc.node(to).last_child;
        doc.insert_before(last, nodes[1]);
        let changes = doc.take_layout_changes().unwrap();
        for expected in [(nodes[1], Subtree), (from, Children), (to, Children)] {
            assert!(changes.contains(&expected), "{expected:?} in {changes:?}");
        }
        assert!(changes
            .iter()
            .all(|(node, _)| *node != nodes[0] && *node != nodes[2] && *node != last));
    }

    #[test]
    fn created_and_reused_nodes_are_changes() {
        let mut doc = Document::new();
        let root = doc.root();
        doc.take_layout_changes();
        let new = child(&mut doc, root);
        let changes = doc.take_layout_changes().unwrap();
        assert!(changes.contains(&(root, Children)) && changes.contains(&(new, Subtree)));
        // A released entry can come back at the same place in the tree.
        doc.detach(new);
        assert!(doc.release_detached_node(new));
        let reused = doc.create_node(ElementTag::Span);
        doc.append_child(root, reused);
        assert_eq!(reused, new);
        assert_eq!(doc.take_layout_changes(), Some(vec![(reused, Subtree)]));
    }

    #[test]
    fn retired_leaves_do_not_pin_their_styles_or_lose_a_move() {
        let mut doc = Document::new();
        let root = doc.root();
        let old_parent = child(&mut doc, root);
        let new_parent = child(&mut doc, root);
        let gone = child(&mut doc, old_parent);
        let moved = child(&mut doc, old_parent);
        doc.detach(gone);
        doc.track_layout_changes();
        doc.detach(moved);
        doc.release_nodes_after_layout(&[moved, gone]);
        let before = &doc.nodes.journal.as_ref().unwrap().before;
        let was = |node: NodeId| {
            before
                .iter()
                .find(|(idx, _)| *idx == node.0)
                .unwrap()
                .1
                .as_ref()
        };
        assert!(was(gone).is_none());
        assert_eq!(was(moved).unwrap().parent, old_parent);
        assert_eq!(child(&mut doc, new_parent), gone);
        assert_eq!(child(&mut doc, new_parent), moved);
        let changes = doc.take_layout_changes().unwrap();
        assert!(changes.contains(&(old_parent, Children)));
        assert!(changes.contains(&(new_parent, Children)));
        assert!(changes.contains(&(gone, Subtree)));
        assert_eq!(doc.take_layout_changes(), Some(vec![]));
    }

    #[test]
    fn the_raster_context_changes_everything() {
        let mut doc = Document::new();
        let root = doc.root();
        let node = child(&mut doc, root);
        doc.take_layout_changes();
        doc.install_resolved_style(node, ComputedStyle::initial());
        doc.set_raster_context(doc.raster_configuration(), 2.0);
        assert_eq!(doc.take_layout_changes(), None);
    }
}

#[cfg(test)]
mod style_queries {
    use super::*;
    use crate::ElementTag;

    fn check(doc: &Document) {
        for query in [
            StyleQuery::NativeText,
            StyleQuery::LcdText,
            StyleQuery::SavesLayer,
            StyleQuery::PromotedTransform,
            StyleQuery::ScrollSnap,
        ] {
            assert_eq!(
                doc.uses_style(query),
                doc.has_style(|style| query.matches(style))
            );
        }
    }

    #[test]
    fn queries_follow_used_styles_clones_and_node_reuse() {
        let mut doc = Document::new();
        let nodes: Vec<_> = (0..PAGE * 2)
            .map(|_| doc.create_node(ElementTag::Div))
            .collect();
        check(&doc);
        let last = nodes[PAGE * 2 - 1];
        // Features on detached nodes count too.
        let old = doc.override_used_style(last, |style| {
            style.will_change_transform = true;
            style.transform.b = 0.5;
            style.filter_blur = 2.0;
            style.scroll_snap_axis = div_style::ScrollSnapAxis::Y;
            style.native_control_text = true;
        });
        assert!(doc.uses_native_control_text());
        assert!(doc.uses_style(StyleQuery::PromotedTransform));
        assert!(doc.uses_style(StyleQuery::SavesLayer));
        assert!(doc.uses_style(StyleQuery::ScrollSnap));
        check(&doc);
        let copy = doc.clone();
        doc.restore_used_style(last, old);
        check(&doc);
        check(&copy);
        assert!(!doc.uses_native_control_text());
        assert!(copy.uses_native_control_text());

        // Shorten one complete page and part of the page with the root.
        for &id in &nodes {
            doc.update_resolved_style(id, |style| style.native_control_text = true);
        }
        check(&doc);
        doc.release_nodes_after_layout(&nodes);
        check(&doc);
        assert!(!doc.uses_native_control_text());
        for i in 0..nodes.len() + BLOCK {
            let id = doc.create_node(ElementTag::Div);
            if i.is_multiple_of(BLOCK) || i + 1 == nodes.len() {
                doc.update_resolved_style(id, |style| style.native_control_text = true);
                check(&doc);
                doc.update_resolved_style(id, |style| style.native_control_text = false);
                check(&doc);
            }
        }
        check(&doc);
        check(&copy);
    }

    #[test]
    fn lcd_includes_first_line_and_new_nodes_in_a_partly_filled_block() {
        let mut doc = Document::new();
        check(&doc);
        let id = doc.create_node(ElementTag::Div);
        let mut line = ComputedStyle::default();
        line.update_derived(|fields| {
            fields.font_family = div_style::FontFamilyList::single("Test LCD Face")
        });
        assert!(!doc.uses_lcd_author_text());
        doc.update_resolved_style(id, |style| style.first_line_style = Some(Box::new(line)));
        assert!(doc.uses_lcd_author_text());
        check(&doc);
        doc.update_resolved_style(id, |style| style.first_line_style = None);
        assert!(!doc.uses_lcd_author_text());
        check(&doc);
    }
}
