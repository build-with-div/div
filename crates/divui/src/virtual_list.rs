//! Lists of any length with elements only for the rows in sight:
//! [`VirtualFor`] and its handle, [`VirtualList`].
//!
//! The rows are children of one box, with empty boxes as high as the rows
//! that have no element. After each layout, before the frame is painted, the
//! list measures its rows, builds those that came into sight and corrects
//! the scroll offset for rows that turned out higher or lower than expected.
//! A scroll only gives the empty boxes another height. Padding would do too,
//! but the rows inherit from the box that has it, so they would get their
//! styles and layout again.

#![allow(non_snake_case)]

mod heights;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::Hash;
use std::ops::Range;
use std::panic::Location;
use std::rc::{Rc, Weak};

use crate::effect::{batch, create_effect, untrack};
use crate::element::{Element, WeakElement};
use crate::node_ref::{create_node_ref, NodeRef};
use crate::renderer::For;
use crate::signal::{create_memo, create_signal, Memo, Signal};
use crate::view_node::{mount_view, IntoView, ViewNode};
use crate::{current_document, on_cleanup, Document};
use div_engine::{ListBoxes, NodeHandle, ScrollToBehavior};
use heights::Heights;

/// More rows than this in sight mean that nothing limits the height of the
/// element that should scroll.
const MOST_IN_SIGHT: usize = 2000;

/// How a [`VirtualList`] behaves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VirtualListOptions {
    /// How high a row is, in CSS pixels, for the rows that had no layout
    /// yet. Rows may have any height: the list measures each one it shows.
    /// The closer this is, the less the scroll bar's thumb moves by itself.
    pub row_height: f64,
    /// How many rows to build above and below the ones in sight, so that
    /// the Tab key finds a next element.
    pub spare_rows: usize,
    /// Start at the last row, and stay there when rows are added or change
    /// their height, until the user scrolls away: for a log or a chat. The
    /// list also keeps its place when rows come in at its start.
    /// [`VirtualList::set_stay_at_end`] changes it later.
    pub stay_at_end: bool,
}

impl Default for VirtualListOptions {
    fn default() -> Self {
        Self {
            row_height: 32.0,
            spare_rows: 4,
            stay_at_end: false,
        }
    }
}

/// Where [`VirtualList::scroll_to_row`] puts the row.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum RowAlign {
    /// Scroll as little as possible, and not at all if the row is in sight.
    #[default]
    Nearest,
    /// At the top.
    Start,
    /// In the middle.
    Center,
    /// At the bottom.
    End,
}

/// The handle of a [`VirtualFor`]: it tells what is in sight and scrolls.
///
/// It is `Copy`, like a signal. The scope that made it owns it.
#[derive(Clone, Copy)]
pub struct VirtualList {
    /// The element that scrolls. Give it to the view: `ref={list.port}`.
    /// Its height must be limited, by `height`, `max-height` or a flex or
    /// grid container, and its `overflow-y` must be `auto` or `scroll`.
    pub port: NodeRef,
    options: VirtualListOptions,
    stays: Signal<bool>,
    in_sight: Signal<Range<usize>>,
    at_end: Signal<bool>,
    goal: Signal<Option<Goal>>,
    list: Signal<Option<Weak<dyn Settle>>>,
}

/// Where the app wants the list to scroll.
#[derive(Clone, Copy, PartialEq)]
struct Goal {
    to: GoalPlace,
    started: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum GoalPlace {
    Row(usize, RowAlign),
    End,
}

/// A [`VirtualList`] with `options`, for one [`VirtualFor`].
pub fn create_virtual_list(options: VirtualListOptions) -> VirtualList {
    VirtualList {
        port: create_node_ref(),
        options: VirtualListOptions {
            row_height: options.row_height.max(1.0),
            ..options
        },
        stays: create_signal(options.stay_at_end),
        in_sight: create_signal(0..0),
        at_end: create_signal(options.stay_at_end),
        goal: create_signal(None),
        list: create_signal(None),
    }
}

impl VirtualList {
    /// The rows of which something is in sight. It is a signal read: an
    /// effect that calls it runs again when other rows come into sight, for
    /// example to load more of them.
    pub fn rows_in_sight(&self) -> Range<usize> {
        self.in_sight.get()
    }

    /// Whether the list is scrolled to its end. It is a signal read.
    pub fn is_at_end(&self) -> bool {
        self.at_end.get()
    }

    /// Scroll to a row, at once or animated, as the `scroll-behavior` of
    /// [`port`](Self::port) says. After a scroll at once the row has its
    /// element, so it can take the focus. Before the first layout, the list
    /// keeps the row in mind.
    pub fn scroll_to_row(&self, row: usize, align: RowAlign) {
        self.scroll(GoalPlace::Row(row, align));
    }

    /// Scroll to the end of what [`port`](Self::port) scrolls. With
    /// [`stay_at_end`](VirtualListOptions::stay_at_end) the list then stays
    /// there.
    pub fn scroll_to_end(&self) {
        self.scroll(GoalPlace::End);
    }

    /// Whether the list stays at its end from now on, as
    /// [`stay_at_end`](VirtualListOptions::stay_at_end) says: for a switch
    /// that pauses a log. It does not scroll the list.
    pub fn set_stay_at_end(&self, stays: bool) {
        self.stays.set(stays);
    }

    /// The element of a row, if it has one now.
    pub fn row(&self, row: usize) -> Option<Element> {
        self.live()?.element(row)
    }

    fn scroll(&self, to: GoalPlace) {
        self.goal.set(Some(Goal { to, started: false }));
        if let Some(list) = self.live() {
            list.settle();
        }
    }

    fn live(&self) -> Option<Rc<dyn Settle>> {
        untrack(|| self.list.try_get())??.upgrade()
    }
}

/// What a document and a handle know of a list, whatever its rows are.
pub(crate) trait Settle {
    /// Build the rows in sight and put the scroll offset right.
    fn settle(&self);
    /// If the list was scrolled, build the rows that are in sight now if they
    /// are as high as expected. One layout and one picture then do for the
    /// frame.
    fn scrolled(&self);
    fn element(&self, row: usize) -> Option<Element>;
}

/// A document's lists, in the order they were made.
#[derive(Default)]
pub(crate) struct VirtualLists(RefCell<Vec<Weak<dyn Settle>>>);

impl Document {
    /// After a frame's layout and before its paint.
    pub(crate) fn settle_virtual_lists(&self) {
        self.each_virtual_list(|list| list.settle());
    }

    /// Before a frame's layout.
    pub(crate) fn scroll_virtual_lists(&self) {
        self.each_virtual_list(|list| list.scrolled());
    }

    fn each_virtual_list(&self, run: impl Fn(&dyn Settle)) {
        let lists: Vec<_> = {
            let mut lists = self.inner.virtual_lists.0.borrow_mut();
            lists.retain(|list| list.strong_count() > 0);
            lists.iter().filter_map(Weak::upgrade).collect()
        };
        for list in lists {
            crate::panics::guard(
                Some(self),
                || "a row of a `VirtualFor`".into(),
                || crate::context::with_document(self, || untrack(|| run(&*list))),
            );
        }
    }
}

/// Render one view per row of a list, as [`For`], but only for the rows in
/// sight and a few around them: a list of a million rows costs as much as a
/// short one.
///
/// `count` tells how many rows there are, `item` makes the item of a row,
/// and `key` and `children` are those of [`For`]: a row keeps its elements
/// while it is in sight and its key stays. `children` also gets the row's
/// index, which is a signal read. Read signals in `count` and `item`, and
/// the list follows them.
///
/// The rows go into the element that has `ref={list.port}`, or into an
/// element in it. Each row is one element; another view gets a `div` around
/// it. Rows may have any height, and margins that are the same for all.
///
/// A row that goes out of sight loses its elements and its state, except
/// the one that has the focus. Keep state that has to last in the item. Text
/// search and text selection reach the rows that have elements. Each row has
/// `aria-posinset` and `aria-setsize`, unless the view sets them: give the
/// list and its rows their roles, and a screen reader tells which of how
/// many a row is.
///
/// # Example
///
/// ```no_run
/// # use div::prelude::*;
/// # #[derive(Clone)] struct Message { id: u64, text: String }
/// # let messages: Signal<Vec<Message>> = create_signal(vec![]);
/// let list = create_virtual_list(VirtualListOptions {
///     row_height: 48.0,
///     stay_at_end: true,
///     ..Default::default()
/// });
/// view! {
///     <ul ref={list.port} style="height: 400px; overflow-y: auto">
///         {VirtualFor(
///             list,
///             move || messages.with(Vec::len),
///             move |row| messages.with(|all| all[row].clone()),
///             |message| message.id,
///             |message, _row| view! { <li>{message.text}</li> },
///         )}
///     </ul>
/// }
/// # ;
/// ```
#[track_caller]
pub fn VirtualFor<T, K, V>(
    list: VirtualList,
    count: impl Fn() -> usize + 'static,
    item: impl Fn(usize) -> T + 'static,
    key: impl Fn(&T) -> K + 'static,
    children: impl Fn(T, Memo<usize>) -> V + 'static,
) -> ViewNode
where
    T: 'static,
    K: Eq + Hash + Clone + 'static,
    V: IntoView,
{
    let document = current_document();
    let body = Element::create(&document, "div").expect("VirtualFor: make the box of the rows");
    // The margins of its rows stay inside.
    body.set_style("display", "flow-root")
        .expect("VirtualFor: style the box of the rows");
    let rows = Rc::new(Rows {
        list,
        count_of: Box::new(count),
        item: Box::new(item),
        key: Box::new(key),
        body: body.downgrade(),
        shown: create_signal(Rc::new(Shown::default())),
        room: [0.0; 3].map(create_signal),
        elements: RefCell::default(),
        state: RefCell::new(State {
            heights: Heights::new(list.options.row_height),
            start: 0.0,
            port_height: 0.0,
            offset: 0.0,
            at_end: list.options.stay_at_end,
            anchor: None,
            lead: 0.0,
        }),
        version: Cell::new(None),
        settling: Cell::new(false),
        reported: Cell::new(false),
        created_at: Location::caller(),
    });
    let settle: Rc<dyn Settle> = rows.clone();
    let weak = Rc::downgrade(&settle);
    list.list.set(Some(weak.clone()));
    document.inner.virtual_lists.0.borrow_mut().push(weak);

    let total = create_signal(0);
    let changed = rows.clone();
    create_effect(move || {
        let count = (changed.count_of)();
        // The rows shown read what the others read, so this effect follows
        // it when the number of rows stays the same.
        let shown = changed.shown.get_untracked();
        for (row, _) in shown.rows().filter(|(row, _)| *row < count) {
            drop((changed.item)(row));
        }
        untrack(|| {
            total.set(count);
            changed.change(count);
        });
    });
    let (shown, builder) = (rows.shown, rows.clone());
    let content = For(
        move || shown.with(|shown| shown.entries.clone()),
        Entry::key,
        move |entry| match entry {
            Entry::Room(_, height) => {
                let room = Element::create(&current_document(), "div").expect("make room");
                room.set_attribute("aria-hidden", "true").expect("hide it");
                // No rule for the rows shall make it higher. `all: initial`
                // says it shorter, but costs hundreds of values each time.
                for (name, value) in [
                    ("display", "block"),
                    ("margin", "0"),
                    ("border", "0"),
                    ("padding", "0"),
                    ("min-height", "0"),
                    ("max-height", "none"),
                    ("transition", "none"),
                ] {
                    room.set_style(name, value).expect("a style");
                }
                let part = room.clone();
                create_effect(move || {
                    let height = height.get();
                    part.set_style("height", &format!("{height}px"))
                        .expect("a height");
                });
                room.into_view()
            }
            Entry::Row(row, key) => {
                let last = Cell::new(row);
                let own = key.clone();
                let index = create_memo(move || {
                    let now = shown.with(|shown| shown.places.get(&own).copied());
                    last.set(now.unwrap_or(last.get()));
                    last.get()
                });
                let item = untrack(|| (builder.item)(row));
                let element = match children(item, index).into_view() {
                    ViewNode::Element(element) => element,
                    view => {
                        let around = Element::create(&current_document(), "div");
                        let around = around.expect("VirtualFor: make a box around the row");
                        mount_view(&around, view);
                        around
                    }
                };
                number(&element, index, total);
                let elements = &builder.elements;
                elements
                    .borrow_mut()
                    .insert(key.clone(), (element.handle, element.downgrade()));
                let gone = Rc::downgrade(&builder);
                let handle = element.handle;
                on_cleanup(move || {
                    let Some(rows) = gone.upgrade() else { return };
                    let mut elements = rows.elements.borrow_mut();
                    if elements.get(&key).is_some_and(|(own, _)| *own == handle) {
                        elements.remove(&key);
                    }
                });
                element.into_view()
            }
        },
    );
    mount_view(&body, content);
    // The box holds the list, and goes with the view.
    let kept = rows;
    on_cleanup(move || drop(kept));
    body.into_view()
}

/// Tell assistive technology which of how many rows this is.
fn number(element: &Element, index: Memo<usize>, total: Signal<usize>) {
    let set = |name: &'static str, value: Box<dyn Fn() -> usize>| {
        if matches!(element.get_attribute(name), Ok(None)) {
            let element = element.clone();
            create_effect(move || {
                element
                    .set_attribute(name, &value().to_string())
                    .expect("VirtualFor: number a row");
            });
        }
    };
    set("aria-posinset", Box::new(move || index.get() + 1));
    set("aria-setsize", Box::new(move || total.get()));
}

/// What the box holds, in order.
#[derive(Clone)]
enum Entry<K> {
    Row(usize, K),
    /// An empty box as high as the rows it stands for.
    Room(Place, Signal<f64>),
}

/// Which rows without an element: those above and below all that have one,
/// and those between the one that has the focus and the ones in sight.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Place {
    Above,
    Between,
    Below,
}

impl<K: Clone> Entry<K> {
    fn key(&self) -> Result<K, Place> {
        match self {
            Self::Row(_, key) => Ok(key.clone()),
            Self::Room(place, _) => Err(*place),
        }
    }
}

struct Shown<K> {
    entries: Vec<Entry<K>>,
    places: HashMap<K, usize>,
}

impl<K> Default for Shown<K> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            places: HashMap::new(),
        }
    }
}

impl<K> Shown<K> {
    fn rows(&self) -> impl Iterator<Item = (usize, &K)> {
        self.entries.iter().filter_map(|entry| match entry {
            Entry::Row(row, key) => Some((*row, key)),
            Entry::Room(..) => None,
        })
    }
}

/// The row at the top edge, and how much of it is above the edge.
struct Anchor<K> {
    row: usize,
    key: K,
    above: f64,
}

struct State<K> {
    heights: Heights<K>,
    /// Where the list starts in what the port scrolls.
    start: f64,
    port_height: f64,
    /// The scroll offset the list has seen or set last.
    offset: f64,
    at_end: bool,
    anchor: Option<Anchor<K>>,
    /// The margin above a row.
    lead: f64,
}

struct Rows<T, K: 'static> {
    list: VirtualList,
    count_of: Box<dyn Fn() -> usize>,
    item: Box<dyn Fn(usize) -> T>,
    key: Box<dyn Fn(&T) -> K>,
    body: WeakElement,
    shown: Signal<Rc<Shown<K>>>,
    /// How high the empty boxes are, by [`Place`].
    room: [Signal<f64>; 3],
    elements: RefCell<HashMap<K, (NodeHandle, WeakElement)>>,
    state: RefCell<State<K>>,
    /// The layout and scroll offsets the list was settled in.
    version: Cell<Option<(u64, u64)>>,
    settling: Cell<bool>,
    reported: Cell<bool>,
    created_at: &'static Location<'static>,
}

impl<T: 'static, K: Eq + Hash + Clone + 'static> Rows<T, K> {
    fn key_at(&self, row: usize) -> K {
        (self.key)(&(self.item)(row))
    }

    fn report(&self, document: &Document, what: &str) {
        if !self.reported.replace(true) {
            document.report_error(&format!("`VirtualFor` at {}: {what}", self.created_at));
        }
    }

    /// The app's rows changed. The rows that have elements follow at once,
    /// the scroll offset with the next frame.
    fn change(&self, count: usize) {
        let mut state = self.state.borrow_mut();
        let old = state.heights.count();
        // The rows that may tell where the list was: the one at the edge,
        // and if it is gone, those below it.
        let mut candidates = Vec::new();
        if let Some(anchor) = state.anchor.take() {
            let shown = self.shown.get_untracked();
            let edge = state.heights.start(anchor.row) + anchor.above;
            let below = shown.rows().filter(|(row, _)| *row > anchor.row);
            let below = below.map(|(row, key)| Anchor {
                row,
                key: key.clone(),
                above: edge - state.heights.start(row),
            });
            let below: Vec<_> = below.collect();
            candidates.push(anchor);
            candidates.extend(below);
        }
        state.heights.change(count, |row| self.key_at(row));
        state.anchor = candidates.into_iter().find_map(|anchor| {
            let row = self.find(count, old, anchor.row, &anchor.key)?;
            Some(Anchor { row, ..anchor })
        });
        let stays = self.list.stays.get_untracked();
        let place = match state.anchored(stays) {
            _ if stays && state.at_end => state.start + state.heights.total(),
            Some(place) => place,
            None => state.offset,
        };
        drop(state);
        self.version.set(None);
        self.place(place);
    }

    /// Where the row `row` of the `old` ones is among the `count` now.
    fn find(&self, count: usize, old: usize, row: usize, key: &K) -> Option<usize> {
        /// How far to look for a row that moved in no simple way.
        const REACH: usize = 1000;
        let moved = row.checked_add_signed(count as isize - old as isize);
        let near = (1..=REACH).flat_map(|by| [row.checked_sub(by), Some(row + by)]);
        let mut places = [Some(row), moved].into_iter().chain(near).flatten();
        places.find(|at| *at < count && self.key_at(*at) == *key)
    }

    /// The row that has the focus, of those that have elements.
    fn focused(&self, shown: &Shown<K>) -> Option<(usize, K)> {
        let body = self.body.upgrade()?;
        let mut element = body.document.focused_element().ok()??;
        while let Some(parent) = element.parent().ok()? {
            if parent.handle == body.handle {
                let elements = self.elements.borrow();
                let mut rows = shown.rows();
                let row = rows.find(|(_, key)| {
                    let own = elements.get(key).map(|(node, _)| *node);
                    own == Some(element.handle)
                });
                return row.map(|(row, key)| (row, key.clone()));
            }
            element = parent;
        }
        None
    }

    /// Give elements to the rows in sight if the scroll offset is `offset`,
    /// and empty boxes to the others. Whether anything changed.
    fn place(&self, offset: f64) -> bool {
        let state = self.state.borrow();
        let heights = &state.heights;
        let count = heights.count();
        let top = (offset - state.start).max(0.0);
        let bottom = offset - state.start + state.port_height;
        let sight = if count == 0 || bottom <= 0.0 || top >= heights.total() {
            // All of it is above or below what is in sight.
            let at = if bottom <= 0.0 { 0 } else { count };
            at..at
        } else {
            let first = heights.row_at(top);
            let last = heights.row_at((bottom - 1.0 / 128.0).max(top));
            first..last + 1
        };
        let sight = if sight.len() > MOST_IN_SIGHT {
            if let Some(document) = self.body.upgrade().map(|body| body.document.clone()) {
                self.report(
                    &document,
                    "nothing limits the height of the element with `ref={list.port}`, so all \
                     rows are in sight. Give it a `height` or `max-height`, and `overflow-y: auto`.",
                );
            }
            sight.start..sight.start + MOST_IN_SIGHT
        } else {
            sight
        };
        let spare = self.list.options.spare_rows;
        let window = sight.start.saturating_sub(spare)..(sight.end + spare).min(count);

        let old = self.shown.get_untracked();
        let focused = self.focused(&old).and_then(|(row, key)| {
            let row = self.find(count, count, row, &key)?;
            (!window.contains(&row)).then_some((row, key))
        });
        let mut entries: Vec<_> = window
            .clone()
            .map(|row| Entry::Row(row, self.key_at(row)))
            .collect();
        let (mut above, mut end) = (heights.start(window.start), heights.start(window.end));
        let mut between = 0.0;
        let room = |place: Place| Entry::Room(place, self.room[place as usize]);
        if let Some((row, key)) = focused {
            let (row_start, row_end) = (heights.start(row), heights.start(row + 1));
            if row < window.start {
                between = above - row_end - state.lead;
                above = row_start;
                entries.insert(0, room(Place::Between));
                entries.insert(0, Entry::Row(row, key));
            } else {
                between = row_start - end - state.lead;
                end = row_end;
                entries.push(room(Place::Between));
                entries.push(Entry::Row(row, key));
            }
        }
        // At its start and end the list has no empty box there, so a rule for
        // the first or last child finds the first or last row.
        let below = heights.total() - end;
        if above > 1.0 / 128.0 {
            entries.insert(0, room(Place::Above));
        }
        if below > 1.0 / 128.0 {
            entries.push(room(Place::Below));
        }
        drop(state);

        let same = old.entries.len() == entries.len()
            && old.entries.iter().zip(&entries).all(|pair| match pair {
                (Entry::Row(a, one), Entry::Row(b, other)) => a == b && one == other,
                (Entry::Room(a, _), Entry::Room(b, _)) => a == b,
                _ => false,
            });
        let mut changed = !same;
        batch(|| {
            if self.list.in_sight.get_untracked() != sight {
                self.list.in_sight.set(sight);
            }
            for (signal, height) in self.room.iter().zip([above, between, below]) {
                let height = height.max(0.0);
                if signal.get_untracked() != height {
                    signal.set(height);
                    changed = true;
                }
            }
            if !same {
                let places = entries.iter().filter_map(|entry| match entry {
                    Entry::Row(row, key) => Some((key.clone(), *row)),
                    Entry::Room(..) => None,
                });
                let places = places.collect();
                self.shown.set(Rc::new(Shown { entries, places }));
            }
        });
        changed
    }

    /// Note the heights the rows have in the layout. Whether one is news.
    fn measure(&self, boxes: &ListBoxes) -> bool {
        let shown = self.shown.get_untracked();
        let elements = self.elements.borrow();
        let mut state = self.state.borrow_mut();
        let tops = &boxes.children;
        let places: HashMap<_, _> = tops.iter().map(|(node, _)| *node).zip(0..).collect();
        let mut news = false;
        let mut first = true;
        for (row, key) in shown.rows() {
            let element = elements.get(key);
            let Some(at) = element.and_then(|(node, _)| places.get(node).copied()) else {
                continue;
            };
            if std::mem::take(&mut first) {
                let above = self.room[Place::Above as usize].get_untracked();
                state.lead = tops[at].1 - if at > 0 { above } else { 0.0 };
            }
            let end = tops.get(at + 1).map_or(boxes.height, |(_, top)| *top);
            // The next row starts where this one ends, with its margin.
            news |= state.heights.measure(row, key.clone(), end - tops[at].1);
        }
        news
    }
}

impl<K: PartialEq + Clone> State<K> {
    /// The scroll offset that leaves the anchor where it was.
    fn anchored(&self, stays: bool) -> Option<f64> {
        let anchor = self.anchor.as_ref()?;
        // A list that is at its start shows what comes in there.
        let free = stays || self.offset > self.start + 0.5;
        free.then(|| self.start + self.heights.start(anchor.row) + anchor.above)
    }

    /// Take the row at the top edge as the anchor.
    fn hold(&mut self, key_at: impl Fn(usize) -> K) {
        let top = self.offset - self.start;
        self.anchor = (top >= 0.0 && self.heights.count() > 0).then(|| {
            let row = self.heights.row_at(top);
            Anchor {
                row,
                key: key_at(row),
                above: top - self.heights.start(row),
            }
        });
    }

    /// The scroll offset that brings a row to its place.
    fn aim(&self, row: usize, align: RowAlign) -> f64 {
        let row = row.min(self.heights.count().saturating_sub(1));
        let top = self.start + self.heights.start(row);
        let spare = self.port_height - self.heights.height(row);
        match align {
            RowAlign::Start => top,
            RowAlign::Center => top - spare / 2.0,
            RowAlign::End => top - spare,
            RowAlign::Nearest => (top - spare).max(self.offset).min(top),
        }
    }
}

impl<T: 'static, K: Eq + Hash + Clone + 'static> Settle for Rows<T, K> {
    fn element(&self, row: usize) -> Option<Element> {
        let shown = self.shown.try_get()?;
        let (_, key) = shown.rows().find(|(at, _)| *at == row)?;
        self.elements.borrow().get(key)?.1.upgrade()
    }

    fn scrolled(&self) {
        // Without a layout yet, or with a goal, `settle` does all of it.
        let waits = self.version.get().is_none() || self.list.goal.get_untracked().is_some();
        if waits || self.settling.get() || self.shown.try_get().is_none() {
            return;
        }
        let (Some(port), Some(body)) = (self.list.port.get(), self.body.upgrade()) else {
            return;
        };
        let offset = body
            .document
            .with_engine(|engine| engine.offset_before_layout(port.handle));
        let Ok(Ok(offset)) = offset else { return };
        if (offset - self.state.borrow().offset).abs() > 0.01 {
            self.place(offset);
        }
    }

    fn settle(&self) {
        /// Rows can come into sight, turn out lower than expected, and so
        /// bring others into sight. The next frame goes on after this many.
        const ROUNDS: usize = 8;
        struct Done<'a>(&'a Cell<bool>);
        impl Drop for Done<'_> {
            fn drop(&mut self) {
                self.0.set(false);
            }
        }
        let Some(body) = self.body.upgrade() else {
            return;
        };
        if self.shown.try_get().is_none() || self.settling.replace(true) {
            return;
        }
        let _done = Done(&self.settling);
        let document = body.document.clone();
        if !body.is_connected().unwrap_or(false) {
            return;
        }
        let Some(port) = untrack(|| self.list.port.get()) else {
            self.report(
                &document,
                "no element has `ref={list.port}`, the one that scrolls.",
            );
            return;
        };
        let version = || document.with_engine(|engine| engine.view_version());
        let goal = || self.list.goal.get_untracked();
        let going = || {
            let end = document.with_engine(|engine| engine.scroll_destination(port.handle));
            end.ok()?.ok()?
        };
        if goal().is_none() && self.version.get().is_some() && self.version.get() == version().ok()
        {
            return;
        }
        let mut pinned = false;
        for round in 0..ROUNDS {
            let boxes =
                document.with_engine_mut(|engine| engine.list_boxes(port.handle, body.handle));
            // Without a box there is nothing to put right.
            let (Ok(Some(boxes)), Ok(offset)) = (boxes, port.scroll_top()) else {
                return;
            };
            let going = going();
            {
                let mut state = self.state.borrow_mut();
                (state.start, state.port_height) = (boxes.top, boxes.port_height);
                if round == 0 {
                    if (offset - state.offset).abs() > 0.01 {
                        // The user or the app scrolled.
                        state.offset = offset;
                        state.at_end = offset >= boxes.end - 1.0;
                        pinned = state.at_end;
                        state.hold(|row| self.key_at(row));
                        if going.is_none() && goal().is_some_and(|goal| goal.started) {
                            self.list.goal.set(None);
                        }
                    } else {
                        pinned = self.list.stays.get_untracked() && state.at_end;
                    }
                }
            }
            let news = self.measure(&boxes);
            let (want, mut goal) = {
                let state = self.state.borrow();
                let goal = goal();
                let want = match goal.map(|goal| goal.to) {
                    Some(GoalPlace::Row(row, align)) => Some(state.aim(row, align)),
                    Some(GoalPlace::End) => Some(boxes.end),
                    None if pinned => Some(boxes.end),
                    None => state.anchored(self.list.stays.get_untracked()),
                };
                (want.map(|want| want.clamp(0.0, boxes.end)), goal)
            };
            let placed = self.place(match goal {
                Some(_) => offset,
                None => want.unwrap_or(offset),
            });
            let mut moved = false;
            if let Some(want) = want {
                moved = (want - offset).abs() >= 0.5;
                let left = port.scroll_left().unwrap_or(0.0);
                let done = match &mut goal {
                    Some(goal) if !goal.started => {
                        goal.started = true;
                        // From here on it is one place, not the nearest.
                        if let GoalPlace::Row(row, RowAlign::Nearest) = goal.to {
                            let above = want < offset;
                            let align = if above {
                                RowAlign::Start
                            } else {
                                RowAlign::End
                            };
                            goal.to = GoalPlace::Row(row, align);
                        }
                        self.list.goal.set(moved.then_some(*goal));
                        port.scroll_to(left, want)
                    }
                    Some(_) if going.is_some() => {
                        moved = false;
                        document.with_engine_mut(|engine| {
                            engine.set_scroll_destination(port.handle, want)
                        })
                    }
                    _ if !moved => Ok(()),
                    Some(_) => port.scroll_to_with(left, want, ScrollToBehavior::Instant),
                    None => document
                        .with_engine_mut(|engine| engine.shift_scroll(port.handle, want - offset)),
                };
                done.expect("VirtualFor: scroll the list");
            }
            let mut state = self.state.borrow_mut();
            state.offset = port.scroll_top().unwrap_or(offset);
            moved &= (state.offset - offset).abs() > 0.01;
            if !(news || placed || moved) {
                break;
            }
        }
        if going().is_none() && goal().is_some() {
            self.list.goal.set(None);
        }
        let end = port.scroll_metrics().ok().flatten();
        let end = end.map_or(0.0, |it| it.scroll_height - it.client_height);
        let at_end = {
            let mut state = self.state.borrow_mut();
            state.hold(|row| self.key_at(row));
            state.at_end = state.offset >= end - 1.0;
            state.at_end
        };
        if self.list.at_end.get_untracked() != at_end {
            self.list.at_end.set(at_end);
        }
        self.version.set(version().ok());
    }
}
