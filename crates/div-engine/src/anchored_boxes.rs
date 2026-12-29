//! Boxes placed against another box (CSS Anchor Positioning 1).
//!
//! Where a box goes depends on where layout put its anchor, and layout
//! depends on the styles. As with `@container` rules, the engine keeps what
//! layout gave (the anchors' rectangles, how far they are scrolled and which
//! fallback is in use) for each box, and the cascade turns that into insets,
//! sizes and an area inside the containing block. At each update the engine
//! lays the document out, looks again and restyles the boxes for which the
//! answer changed, until none does.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use div_dom::NodeId;
use div_geometry::WritingDirectionMode;
use div_layout::Fragment;
use div_style::{
    anchor_names, apply_to_computed, starts_low, value_from_computed, AnchorDimension, AnchorQuery,
    AnchorSide, AnchoredBox, AreaSpan, ComputedStyle, ComputedStyleFields, ContextualValue,
    Display, ItemAlignment, ItemPosition, Length, Position, PositionArea, PositionTry,
    PositionTryOrder, StyleProperty, TryTactic, Visibility,
};

use crate::rule_cascade::RestyleScope;
use crate::{DirtyGenerations, Engine, EngineError};

/// Anchors can hang on boxes that hang on anchors, and each box can go
/// through its fallbacks; nothing bounds that by itself. An arrangement that
/// comes back ends the search before this does.
const MAX_PASSES: usize = 64;

/// How many entries of `position-try-fallbacks` are tried. The specification
/// lets an implementation set a limit of five or more.
const MAX_FALLBACKS: usize = 32;

/// Left, top, right and bottom, in CSS pixels.
type Edges = [f64; 4];

/// What the engine knows about the boxes with anchors.
#[derive(Default)]
pub(crate) struct AnchorTable {
    /// Whether any style placed a box against an anchor yet.
    used: Cell<bool>,
    boxes: HashMap<NodeId, Placement>,
    /// Answers for one box that only a comparison of its options uses.
    supposed: RefCell<Option<(NodeId, Placement)>>,
    /// What had been invalidated and scrolled when this was last settled.
    settled: Option<(DirtyGenerations, u64)>,
}

/// The answers of the window's layout while the document is on paper.
pub(crate) struct WindowPlacements(HashMap<NodeId, Placement>);

impl AnchorTable {
    /// How many boxes it has answers for, for tests that look for leaks.
    pub(crate) fn retained(&self) -> usize {
        self.boxes.len()
    }

    fn placement(&self, node: NodeId) -> Option<Placement> {
        match &*self.supposed.borrow() {
            Some((other, placement)) if *other == node => Some(placement.clone()),
            _ => self.boxes.get(&node).cloned(),
        }
    }
}

/// The answers for one box.
#[derive(Debug, Clone, PartialEq, Default)]
struct Placement {
    facts: Option<Facts>,
    /// The entry of `position-try-fallbacks` in use; `None` is the box's own
    /// style.
    option: Option<(usize, PositionTry)>,
    /// How far the default anchor was scrolled when the option was chosen.
    remembered: (f64, f64),
    hidden: bool,
    trial: Trial,
}

impl Placement {
    /// How far the default anchor is scrolled now.
    fn scrolled(&self) -> (f64, f64) {
        let default = self.facts.as_ref().and_then(|facts| facts.default);
        default.map_or((0.0, 0.0), |anchor| anchor.scrolled)
    }
}

/// Where the search for a fallback stands.
#[derive(Debug, Clone, PartialEq, Default)]
enum Trial {
    /// No option was looked at yet.
    #[default]
    New,
    /// The options still to be tried after the one in use, and the option to
    /// return to.
    Running(Vec<usize>, Option<(usize, PositionTry)>),
    /// There are no fallbacks.
    Unasked,
    /// The option in use fits.
    Fits,
    /// None fits, with these facts. They are not known until the option that
    /// the box returned to is laid out: a rule can name another anchor.
    Exhausted(Option<Facts>),
}

/// What layout says about a box's surroundings, relative to the padding box
/// of its containing block.
#[derive(Debug, Clone, PartialEq)]
struct Facts {
    size: (f64, f64),
    writing: WritingDirectionMode,
    /// The default anchor.
    default: Option<Anchor>,
    /// The anchors its functions name.
    named: Vec<(String, Option<Anchor>)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Anchor {
    /// Where it would be without scrolling.
    rect: Edges,
    /// How far boxes that the positioned box is not in are scrolled.
    scrolled: (f64, f64),
    /// Whether any of it is inside those boxes.
    in_view: bool,
}

/// A node's box and the fragments it is in, from the outermost.
type Paths<'a> = HashMap<NodeId, Vec<Vec<&'a Fragment>>>;

/// The place of a box in the order in which its containing block lays out what
/// it positions: the tree's, and after it that of the top layer.
type LayoutOrder = (bool, usize);

/// The elements with a name for anchors. A place counts in tree order.
#[derive(Default)]
struct Anchors {
    /// By the name, and by the element whose `anchor-scope` keeps it to its
    /// subtree (`NONE` when none does), with their places.
    named: HashMap<String, HashMap<NodeId, Vec<(usize, NodeId)>>>,
    /// The first and the last place in each containing block.
    blocks: HashMap<NodeId, (usize, usize)>,
    /// The place of each node by its index.
    places: Vec<usize>,
    /// The anchors in a containing block, by that, a scope and a name.
    sorted: RefCell<HashMap<(NodeId, NodeId, String), InLayoutOrder>>,
}

/// When each anchor is laid out, and the place and node of the last one in the
/// tree of those up to it.
type InLayoutOrder = Vec<(LayoutOrder, usize, NodeId)>;

const INSETS: [StyleProperty; 4] = [
    StyleProperty::Left,
    StyleProperty::Top,
    StyleProperty::Right,
    StyleProperty::Bottom,
];
const MARGINS: [StyleProperty; 4] = [
    StyleProperty::MarginLeft,
    StyleProperty::MarginTop,
    StyleProperty::MarginRight,
    StyleProperty::MarginBottom,
];
const SIZES: [(StyleProperty, StyleProperty); 3] = [
    (StyleProperty::Width, StyleProperty::Height),
    (StyleProperty::MinWidth, StyleProperty::MinHeight),
    (StyleProperty::MaxWidth, StyleProperty::MaxHeight),
];

/// Whether the box is placed by an anchor or has fallbacks.
fn uses_anchor(style: &ComputedStyle) -> bool {
    matches!(style.position, Position::Absolute | Position::Fixed)
        && (style.position_area != PositionArea::None
            || style.position_anchor.is_some()
            || !style.position_try_fallbacks.is_empty()
            || style.position_visibility.no_overflow
            || functions(style).next().is_some())
}

fn functions(style: &ComputedStyle) -> impl Iterator<Item = &(StyleProperty, Arc<str>)> {
    style
        .anchored
        .iter()
        .flat_map(|anchored| &anchored.functions)
}

/// One of the values that a fallback can move to another side.
#[derive(Clone)]
enum Value {
    Computed(Length),
    Functions(Arc<str>),
}

/// The values of a box that its anchor and its fallback change.
struct Movable {
    insets: [Value; 4],
    margins: [Value; 4],
    sizes: [(Value, Value); 3],
    /// `justify-self` and `align-self`, by physical axis, and whether each is
    /// `anchor-center`, which is `center` without an anchor.
    alignment: [(ItemAlignment, bool); 2],
    /// The columns and rows of `position-area`.
    area: Option<(AreaSpan, AreaSpan)>,
}

impl Movable {
    /// Swap left and right, or top and bottom.
    fn flip(&mut self, axis: usize) {
        for sides in [&mut self.insets, &mut self.margins] {
            sides.swap(axis, axis + 2);
            for side in [axis, axis + 2] {
                sides[side].rename(true, false);
            }
        }
        let (alignment, _) = &mut self.alignment[axis];
        alignment.position = match alignment.position {
            ItemPosition::Start => ItemPosition::End,
            ItemPosition::End => ItemPosition::Start,
            ItemPosition::SelfStart => ItemPosition::SelfEnd,
            ItemPosition::SelfEnd => ItemPosition::SelfStart,
            ItemPosition::FlexStart => ItemPosition::FlexEnd,
            ItemPosition::FlexEnd => ItemPosition::FlexStart,
            ItemPosition::Left => ItemPosition::Right,
            ItemPosition::Right => ItemPosition::Left,
            other => other,
        };
        if let Some((columns, rows)) = &mut self.area {
            let span = if axis == 0 { columns } else { rows };
            *span = span.reversed();
        }
    }

    /// Swap the horizontal and the vertical axis.
    fn transpose(&mut self) {
        for sides in [&mut self.insets, &mut self.margins] {
            sides.swap(0, 1);
            sides.swap(2, 3);
            sides.iter_mut().for_each(|side| side.rename(false, true));
        }
        for (width, height) in &mut self.sizes {
            std::mem::swap(width, height);
            width.rename(false, true);
            height.rename(false, true);
        }
        self.alignment.swap(0, 1);
        if let Some((columns, rows)) = &mut self.area {
            std::mem::swap(columns, rows);
        }
    }

    fn apply(&mut self, tactic: TryTactic, writing: WritingDirectionMode) {
        let inline = usize::from(!writing.is_horizontal());
        match tactic {
            TryTactic::FlipX => self.flip(0),
            TryTactic::FlipY => self.flip(1),
            TryTactic::FlipInline => self.flip(inline),
            TryTactic::FlipBlock => self.flip(1 - inline),
            TryTactic::FlipStart => {
                self.transpose();
                if starts_low(writing, true) != starts_low(writing, false) {
                    self.flip(0);
                    self.flip(1);
                }
            }
        }
    }
}

impl Value {
    fn rename(&mut self, reversed: bool, transposed: bool) {
        if let Self::Functions(text) = self {
            *text = Arc::from(div_style::flip_anchor_functions(text, reversed, transposed));
        }
    }
}

impl Facts {
    /// The facts with the default anchor where it was at the scroll offset
    /// that the box was placed at. Any other anchor counts without scrolling.
    fn with_remembered_scroll(&self, style: &ComputedStyle, (x, y): (f64, f64)) -> Self {
        let mut facts = self.clone();
        let default = style.position_anchor.as_deref();
        let named = facts
            .named
            .iter_mut()
            .filter(|(name, _)| Some(name.as_str()) == default)
            .map(|(_, anchor)| anchor);
        for anchor in named.chain([&mut facts.default]).flatten() {
            let [left, top, right, bottom] = anchor.rect;
            anchor.rect = [left - x, top - y, right - x, bottom - y];
        }
        facts
    }

    fn anchor(&self, name: Option<&str>) -> Option<&Anchor> {
        match name {
            None => self.default.as_ref(),
            Some(name) => self
                .named
                .iter()
                .find(|(other, _)| other == name)
                .and_then(|(_, anchor)| anchor.as_ref()),
        }
    }

    /// What an anchor function gives in `property` (sections 3.2 and 4.1).
    fn answer(
        &self,
        property: StyleProperty,
        own: WritingDirectionMode,
        name: Option<&str>,
        query: AnchorQuery,
    ) -> Option<f64> {
        let [left, top, right, bottom] = self.anchor(name)?.rect;
        let inset = INSETS.iter().position(|inset| *inset == property);
        let horizontal = matches!(
            property,
            StyleProperty::Left
                | StyleProperty::Right
                | StyleProperty::Width
                | StyleProperty::MinWidth
                | StyleProperty::MaxWidth
                | StyleProperty::MarginLeft
                | StyleProperty::MarginRight
        );
        match query {
            AnchorQuery::Size(dimension) => {
                let width = match dimension {
                    AnchorDimension::Own => horizontal,
                    AnchorDimension::Width => true,
                    AnchorDimension::Height => false,
                    AnchorDimension::Block => !self.writing.is_horizontal(),
                    AnchorDimension::Inline => self.writing.is_horizontal(),
                    AnchorDimension::SelfBlock => !own.is_horizontal(),
                    AnchorDimension::SelfInline => own.is_horizontal(),
                };
                Some(if width { right - left } else { bottom - top })
            }
            AnchorQuery::Side(side) => {
                let inset = inset?;
                let far = inset >= 2;
                let (low, high) = if horizontal {
                    (left, right)
                } else {
                    (top, bottom)
                };
                let from_start = |mode, percent: f64| {
                    if starts_low(mode, horizontal) {
                        percent
                    } else {
                        100.0 - percent
                    }
                };
                let percent = match side {
                    AnchorSide::Left if horizontal => 0.0,
                    AnchorSide::Right if horizontal => 100.0,
                    AnchorSide::Top if !horizontal => 0.0,
                    AnchorSide::Bottom if !horizontal => 100.0,
                    AnchorSide::Left | AnchorSide::Right | AnchorSide::Top | AnchorSide::Bottom => {
                        return None
                    }
                    AnchorSide::Inside => f64::from(u8::from(far)) * 100.0,
                    AnchorSide::Outside => f64::from(u8::from(!far)) * 100.0,
                    AnchorSide::Start => from_start(self.writing, 0.0),
                    AnchorSide::End => from_start(self.writing, 100.0),
                    AnchorSide::SelfStart => from_start(own, 0.0),
                    AnchorSide::SelfEnd => from_start(own, 100.0),
                    AnchorSide::Percentage(percent) => from_start(self.writing, percent),
                };
                let at = low + (high - low) * percent / 100.0;
                Some(if far {
                    let size = if horizontal { self.size.0 } else { self.size.1 };
                    size - at
                } else {
                    at
                })
            }
        }
    }
}

impl Engine {
    /// The `@position-try` rule that the box's option in use names.
    pub(crate) fn position_try_rule(
        &self,
        node: NodeId,
    ) -> Option<&div_style::AuthoredStyleDeclarations> {
        if !self.anchors.used.get() {
            return None;
        }
        let (_, option) = self.anchors.placement(node)?.option?;
        let PositionTry::Options { rule, .. } = option else {
            return None;
        };
        self.position_try_declarations(rule.as_deref()?)
    }

    fn position_try_declarations(
        &self,
        name: &str,
    ) -> Option<&div_style::AuthoredStyleDeclarations> {
        let name = div_style::position_try_rule_name(name);
        let rule = self.rule_set.keyframes(&name, &self.media_values())?;
        rule.frames.first().map(|(_, declarations)| declarations)
    }

    /// Give a cascaded style the insets, sizes, alignment and area that its
    /// anchor and its fallback in use lead to.
    pub(crate) fn place_against_anchor(
        &self,
        node: NodeId,
        style: &mut ComputedStyle,
    ) -> Result<(), EngineError> {
        if !uses_anchor(style) {
            return Ok(());
        }
        self.anchors.used.set(true);
        let Some(placement) = self.anchors.placement(node) else {
            return Ok(());
        };
        let Some(facts) = &placement.facts else {
            return Ok(());
        };
        let facts = &facts.with_remembered_scroll(style, placement.remembered);
        let own = style.direction.writing_direction(style.writing_mode);
        let texts = style
            .anchored
            .as_ref()
            .map(|anchored| anchored.functions.clone())
            .unwrap_or_default();
        let mut computed = style.clone();
        let mut value =
            |property: StyleProperty| match texts.iter().find(|(other, _)| *other == property) {
                Some((_, text)) => Value::Functions(text.clone()),
                None => Value::Computed(length_in(&mut computed, property)),
            };
        // `justify-self` is the inline axis of the containing block.
        let aligns_inline = usize::from(!facts.writing.is_horizontal());
        let at_anchor = |property| texts.iter().any(|(other, _)| *other == property);
        let mut alignment = [
            (style.justify_self, at_anchor(StyleProperty::JustifySelf)),
            (style.align_self, at_anchor(StyleProperty::AlignSelf)),
        ];
        alignment.swap(0, aligns_inline);
        let mut moved = Movable {
            insets: INSETS.map(&mut value),
            margins: MARGINS.map(&mut value),
            sizes: SIZES.map(|(width, height)| (value(width), value(height))),
            alignment,
            area: style.position_area.tracks(facts.writing, own),
        };
        match placement.option.as_ref().map(|(_, option)| option) {
            Some(PositionTry::Area(area)) => moved.area = area.tracks(facts.writing, own),
            Some(PositionTry::Options { tactics, .. }) => {
                for tactic in tactics {
                    moved.apply(*tactic, facts.writing);
                }
            }
            None => {}
        }
        let viewport = self.css_viewport();
        let find =
            |property| move |name: Option<&str>, query| facts.answer(property, own, name, query);
        let mut set = |property: StyleProperty, value: &Value| {
            let value = match value {
                Value::Computed(length) => {
                    style.update_derived(|fields| *length_of(fields, property) = *length);
                    return Ok(());
                }
                Value::Functions(text) => {
                    match ContextualValue::resolve_anchored(property, text, &find(property)) {
                        Some(value) => value,
                        None => value_from_computed(&ComputedStyle::initial(), property),
                    }
                }
            };
            apply_to_computed(style, property, &value, viewport)
                .map(|_| ())
                .map_err(|_| EngineError::PropertyType { property })
        };
        for (properties, values) in [(INSETS, &moved.insets), (MARGINS, &moved.margins)] {
            for (property, value) in properties.into_iter().zip(values) {
                set(property, value)?;
            }
        }
        for ((width, height), values) in SIZES.into_iter().zip(&moved.sizes) {
            set(width, &values.0)?;
            set(height, &values.1)?;
        }

        // The area, and the alignment that `normal` stands for in it.
        let mut inside = [0.0; 4];
        let mut center = [None; 2];
        let mut shift = [0.0; 2];
        let mut zeroed = [false; 2];
        if let Some(anchor) = &facts.default {
            let size = [facts.size.0, facts.size.1];
            let mut lows = [0.0; 2];
            let remembered = [placement.remembered.0, placement.remembered.1];
            for axis in 0..2 {
                let (start, end) = (anchor.rect[axis], anchor.rect[axis + 2]);
                let (aligned, at_anchor) = &mut moved.alignment[axis];
                if let Some(area) = moved.area {
                    let span = if axis == 0 { area.0 } else { area.1 };
                    let (first, last) = (start.min(0.0), end.max(size[axis]));
                    let (low, high) = match span {
                        AreaSpan::Start => (first, start),
                        AreaSpan::Center => (start, end),
                        AreaSpan::End => (end, last),
                        AreaSpan::SpanStart => (first, end),
                        AreaSpan::SpanEnd => (start, last),
                        AreaSpan::All => (first, last),
                    };
                    inside[axis] = low;
                    inside[axis + 2] = size[axis] - high;
                    lows[axis] = low;
                    zeroed[axis] = true;
                    if matches!(aligned.position, ItemPosition::Auto | ItemPosition::Normal) {
                        let low = starts_low(facts.writing, axis == 0);
                        let toward = |start: bool| {
                            if start == low {
                                ItemPosition::Start
                            } else {
                                ItemPosition::End
                            }
                        };
                        aligned.position = match span {
                            AreaSpan::Start | AreaSpan::SpanStart => toward(false),
                            AreaSpan::End | AreaSpan::SpanEnd => toward(true),
                            AreaSpan::Center => ItemPosition::Center,
                            AreaSpan::All => {
                                *at_anchor = true;
                                ItemPosition::Center
                            }
                        };
                    }
                }
                if *at_anchor {
                    zeroed[axis] = true;
                    center[axis] = Some(((start + end) / 2.0 - lows[axis]) as f32);
                }
            }
            // The box follows its anchor as that scrolls (section 3.4).
            let scrolled = [anchor.scrolled.0, anchor.scrolled.1];
            for axis in 0..2 {
                if follows(&moved, axis, style.position_anchor.as_deref()) {
                    shift[axis] = (remembered[axis] - scrolled[axis]) as f32;
                }
            }
        } else if let Some((columns, rows)) = moved.area {
            // Without an anchor there is no area. What is left of it is the
            // alignment in an axis in which it would cover every track.
            for (axis, span) in [columns, rows].into_iter().enumerate() {
                let (aligned, _) = &mut moved.alignment[axis];
                if span == AreaSpan::All
                    && matches!(aligned.position, ItemPosition::Auto | ItemPosition::Normal)
                {
                    aligned.position = ItemPosition::Center;
                    zeroed[axis] = true;
                }
            }
        }
        let mut alignment = moved.alignment.map(|(alignment, _)| alignment);
        alignment.swap(0, aligns_inline);
        let hidden = placement.hidden;
        style.update_derived(|fields| {
            [fields.justify_self, fields.align_self] = alignment;
            let auto = |length: &mut Length, zero: bool| {
                if zero && length.is_auto() {
                    *length = Length::zero();
                }
            };
            for length in [
                &mut fields.left,
                &mut fields.right,
                &mut fields.margin_left,
                &mut fields.margin_right,
            ] {
                auto(length, zeroed[0]);
            }
            for length in [
                &mut fields.top,
                &mut fields.bottom,
                &mut fields.margin_top,
                &mut fields.margin_bottom,
            ] {
                auto(length, zeroed[1]);
            }
            if hidden {
                fields.visibility = Visibility::Hidden;
            }
            let [left, top, right, bottom] = inside.map(|inset| inset as f32);
            fields.anchored = Some(Arc::new(AnchoredBox {
                functions: texts,
                area: [top, right, bottom, left],
                shift,
                center,
            }));
        });
        Ok(())
    }

    /// Bring the boxes with anchors up to date with the layout they lead to.
    /// Whether any style changed, so that others that read layout have to look
    /// again. Boxes that never come to rest are left where they are.
    pub(crate) fn settle_anchored_boxes(&mut self) -> Result<bool, EngineError> {
        if !self.anchors.used.get() {
            return Ok(false);
        }
        let settled = (self.dirty_generations, self.scroll_motion.moved);
        if self.anchors.settled == Some(settled) && self.latest_fragment.is_some() {
            return Ok(false);
        }
        let mut any = false;
        let mut at_rest = false;
        let mut seen = Vec::new();
        for _ in 0..MAX_PASSES {
            let boxes = self.boxes_with_anchors();
            let closed = self.forget_other_boxes(&boxes);
            any |= !closed.is_empty();
            self.restyle_scoped(closed)?;
            if boxes.is_empty() {
                at_rest = true;
                break;
            }
            let fragment = match &self.latest_fragment {
                Some(fragment) if !self.dirty.layout => fragment.clone(),
                _ => Arc::new(self.lay_out_for_containers()?),
            };
            let changed = self.look_at_anchors(&boxes, &fragment)?;
            if changed.is_empty() {
                at_rest = true;
                break;
            }
            any = true;
            self.restyle_scoped(changed)?;
            self.sync_generated_boxes()?;
            if seen.contains(&self.anchors.boxes) {
                break;
            }
            seen.push(self.anchors.boxes.clone());
        }
        self.anchors.settled = Some((self.dirty_generations, self.scroll_motion.moved));
        Ok(any && at_rest)
    }

    /// Place the boxes with anchors by the layout that `flow` gives, which is
    /// asked for only if there are any. Whether any of them moved.
    pub(crate) fn follow_anchors_in(
        &mut self,
        flow: impl FnOnce() -> Fragment,
    ) -> Result<bool, EngineError> {
        if !self.anchors.used.get() {
            return Ok(false);
        }
        let boxes = self.boxes_with_anchors();
        if boxes.is_empty() {
            return Ok(false);
        }
        let changed = self.look_at_anchors(&boxes, &flow())?;
        if changed.is_empty() {
            return Ok(false);
        }
        self.restyle_scoped(changed)?;
        self.sync_generated_boxes()?;
        Ok(true)
    }

    /// Put the answers of the window's layout aside: paper has its own.
    pub(crate) fn put_anchored_boxes_aside(&mut self) -> WindowPlacements {
        self.anchors.settled = None;
        WindowPlacements(std::mem::take(&mut self.anchors.boxes))
    }

    /// Take the window's answers back, with the fallbacks its boxes use, and
    /// style the boxes with them again.
    pub(crate) fn return_anchored_boxes(&mut self, window: WindowPlacements) {
        let paper = std::mem::replace(&mut self.anchors.boxes, window.0);
        self.anchors.settled = None;
        let nodes: HashSet<_> = paper.keys().chain(self.anchors.boxes.keys()).collect();
        let restyled: Vec<_> = nodes
            .into_iter()
            .filter(|node| self.node_slots.contains_key(node))
            .copied()
            .collect();
        self.restyle_elements_later(restyled);
    }

    /// Drop the answers of all but `boxes`, and return the elements among them
    /// that are still there, to restyle. A box that comes back starts anew
    /// (sections 3.4.1 and 5.4).
    fn forget_other_boxes(&mut self, boxes: &[NodeId]) -> Vec<(NodeId, RestyleScope)> {
        if self.anchors.boxes.len() == boxes.len()
            && boxes
                .iter()
                .all(|node| self.anchors.boxes.contains_key(node))
        {
            return Vec::new();
        }
        let shown: HashSet<_> = boxes.iter().copied().collect();
        let mut closed = Vec::new();
        self.anchors.boxes.retain(|node, placement| {
            let stays = shown.contains(node);
            if !stays && self.node_slots.contains_key(node) && *placement != Placement::default() {
                closed.push((*node, RestyleScope::Element));
            }
            stays
        });
        closed
    }

    /// The boxes with anchors in tree order, without those that
    /// `display: none` closes: there is nothing to place, and a closed menu
    /// costs no layout.
    fn boxes_with_anchors(&self) -> Vec<NodeId> {
        let mut found = Vec::new();
        let mut pending = vec![self.document.root()];
        while let Some(node) = pending.pop() {
            let style = self.document.node(node).computed_style();
            if style.display == Display::None {
                continue;
            }
            if self.node_slots.contains_key(&node) && uses_anchor(style) {
                found.push(node);
            }
            let children: Vec<_> = self.document.children(node).collect();
            pending.extend(children.into_iter().rev());
        }
        found
    }

    /// Compare what layout says with what the styles were made from, and
    /// return the boxes to restyle. Fallbacks are looked at only once every
    /// anchor stands still.
    fn look_at_anchors(
        &mut self,
        boxes: &[NodeId],
        root: &Fragment,
    ) -> Result<Vec<(NodeId, RestyleScope)>, EngineError> {
        let containers: Vec<_> = boxes.iter().map(|node| self.container_of(*node)).collect();
        let anchors = self.named_anchors(&containers);
        let named = anchors.named.values().flat_map(HashMap::values);
        let named = named.flatten();
        let mut paths: Paths = boxes
            .iter()
            .chain(named.map(|(_, node)| node))
            .map(|node| (*node, Vec::new()))
            .collect();
        for container in &containers {
            paths.entry(*container).or_default();
        }
        find_paths(root, &mut Vec::new(), &mut paths);

        let mut changed = Vec::new();
        for (&node, &container) in boxes.iter().zip(&containers) {
            let mut new = if paths[&node].is_empty() {
                // Without a box, as with `display: none`, there is nothing to
                // place. The next box starts anew (sections 3.4.1 and 5.4).
                Placement::default()
            } else {
                let facts = self.facts(node, container, &anchors, &paths, root);
                let mut new = self.anchors.boxes.get(&node).cloned().unwrap_or_default();
                new.facts = Some(facts);
                new
            };
            if matches!(new.trial, Trial::New | Trial::Running(..)) {
                // The option is still new, and its anchor is known only now.
                new.remembered = new.scrolled();
            }
            let old = self.anchors.boxes.entry(node).or_default();
            if *old != new {
                *old = new;
                changed.push((node, RestyleScope::Element));
            }
        }
        if !changed.is_empty() {
            return Ok(changed);
        }
        for (&node, &container) in boxes.iter().zip(&containers) {
            if paths[&node].is_empty() {
                continue;
            }
            let (fits, in_place) = self.fits(node, container, &paths)?;
            let old = self.anchors.boxes[&node].clone();
            let mut new = old.clone();
            self.next_option(node, fits, &mut new)?;
            if !in_place && new.option == old.option && new.trial == Trial::Fits {
                // Its anchor took it out of its area, where it still has room
                // (section 3.4.1).
                new.remembered = new.scrolled();
            }
            let visibility = self
                .document
                .node(node)
                .computed_style()
                .position_visibility;
            let settled = !matches!(new.trial, Trial::Running(..));
            let default = new.facts.as_ref().and_then(|facts| facts.default);
            new.hidden = settled
                && (visibility.no_overflow && !fits
                    || visibility.anchors_visible && default.is_some_and(|anchor| !anchor.in_view));
            if new != old {
                let restyles = new.hidden != old.hidden;
                let searching = matches!(new.trial, Trial::New | Trial::Running(..));
                let stays = new.option == old.option && new.remembered == old.remembered;
                if stays && !restyles && !searching {
                    // Only the search has ended; the style is the same.
                    self.anchors.boxes.insert(node, new);
                    continue;
                }
                self.anchors.boxes.insert(node, new);
                changed.push((node, RestyleScope::Element));
            }
        }
        Ok(changed)
    }

    /// Take the next step in the search for a fallback that fits (section
    /// 5.3). One that fits stays in use while it does.
    fn next_option(
        &self,
        node: NodeId,
        fits: bool,
        placement: &mut Placement,
    ) -> Result<(), EngineError> {
        let style = self.document.node(node).computed_style();
        let fallbacks = &style.position_try_fallbacks;
        let known = placement
            .option
            .as_ref()
            .is_none_or(|(index, option)| fallbacks.get(*index) == Some(option));
        if fallbacks.is_empty() || !known {
            if placement.trial != Trial::Unasked {
                placement.remembered = placement.scrolled();
            }
            placement.option = None;
            placement.trial = if fallbacks.is_empty() {
                Trial::Unasked
            } else {
                Trial::New
            };
            return Ok(());
        }
        let ordered = style.position_try_order != PositionTryOrder::Normal;
        let (mut left, start) = match &placement.trial {
            Trial::Running(left, start) => {
                if fits {
                    placement.trial = Trial::Fits;
                    return Ok(());
                }
                (left.clone(), start.clone())
            }
            Trial::New if fits && !ordered => {
                placement.remembered = placement.scrolled();
                placement.trial = Trial::Fits;
                return Ok(());
            }
            Trial::Fits if fits => return Ok(()),
            Trial::Exhausted(None) => {
                placement.trial = Trial::Exhausted(placement.facts.clone());
                return Ok(());
            }
            Trial::Exhausted(facts) if fits || *facts == placement.facts => return Ok(()),
            _ => {
                let options = self.options_in_order(node, placement)?;
                (options, placement.option.clone())
            }
        };
        if left.is_empty() {
            let stayed = placement.option == start;
            placement.trial = Trial::Exhausted(placement.facts.clone().filter(|_| stayed));
            placement.option = start;
            placement.remembered = placement.scrolled();
        } else {
            placement.option = pick_option(style, left.remove(0));
            placement.remembered = placement.scrolled();
            placement.trial = Trial::Running(left, start);
        }
        Ok(())
    }

    /// The box's options, 0 for its own style, in the order in which
    /// `position-try-order` has them tried.
    fn options_in_order(
        &self,
        node: NodeId,
        placement: &Placement,
    ) -> Result<Vec<usize>, EngineError> {
        let style = self.document.node(node).computed_style();
        let mut options: Vec<usize> = (0..=style.position_try_fallbacks.len().min(MAX_FALLBACKS))
            .filter(|index| {
                index.checked_sub(1).is_none_or(|index| {
                    match &style.position_try_fallbacks[index] {
                        PositionTry::Options {
                            rule: Some(rule), ..
                        } => self.position_try_declarations(rule).is_some(),
                        _ => true,
                    }
                })
            })
            .collect();
        let Some(facts) = &placement.facts else {
            return Ok(options);
        };
        let horizontal = facts.writing.is_horizontal();
        let widths = match style.position_try_order {
            PositionTryOrder::Normal => return Ok(options),
            PositionTryOrder::MostWidth => true,
            PositionTryOrder::MostHeight => false,
            PositionTryOrder::MostInlineSize => horizontal,
            PositionTryOrder::MostBlockSize => !horizontal,
        };
        let mut spaces = HashMap::new();
        for &index in &options {
            let supposed = Placement {
                option: pick_option(style, index),
                remembered: placement.scrolled(),
                ..placement.clone()
            };
            let style = self.style_supposing(node, supposed)?;
            let [left, top, right, bottom] = inset_area(&style, facts, None);
            spaces.insert(index, if widths { right - left } else { bottom - top });
        }
        options.sort_by(|a, b| spaces[b].total_cmp(&spaces[a]));
        Ok(options)
    }

    /// The style that `node` would have with other answers.
    fn style_supposing(
        &self,
        node: NodeId,
        placement: Placement,
    ) -> Result<ComputedStyle, EngineError> {
        *self.anchors.supposed.borrow_mut() = Some((node, placement));
        let update = self.prepare_native_cascade_element(node);
        *self.anchors.supposed.borrow_mut() = None;
        Ok(match update? {
            Some(update) => update.style,
            None => self.document.node(node).computed_style().clone(),
        })
    }

    /// Whether the box with its margins has room between its insets, in the
    /// area that it would have if it were placed anew, and whether it is in
    /// that space now.
    fn fits(
        &self,
        node: NodeId,
        container: NodeId,
        paths: &Paths,
    ) -> Result<(bool, bool), EngineError> {
        let Some(placement) = self.anchors.boxes.get(&node) else {
            return Ok((true, true));
        };
        let Some(facts) = &placement.facts else {
            return Ok((true, true));
        };
        let Some(path) = paths.get(&node).and_then(|paths| paths.first()) else {
            return Ok((true, true));
        };
        let scale = self.device_px(self.document.element_zoom(node));
        let (rect, ..) = self.map_up(path, container, false);
        let margin = &path[path.len() - 1].margin;
        let rect = [
            (rect[0] - margin.left.to_f64()) / scale,
            (rect[1] - margin.top.to_f64()) / scale,
            (rect[2] + margin.right.to_f64()) / scale,
            (rect[3] + margin.bottom.to_f64()) / scale,
        ];
        let fresh;
        let style = if placement.remembered == placement.scrolled() {
            self.document.node(node).computed_style()
        } else {
            let supposed = Placement {
                remembered: placement.scrolled(),
                ..placement.clone()
            };
            fresh = self.style_supposing(node, supposed)?;
            &fresh
        };
        let space = inset_area(style, facts, Some(rect));
        // Both come from layout units, a 64th of a device pixel.
        let unit = 1.0 / 64.0 / scale;
        let has_room =
            (0..2).all(|axis| rect[axis + 2] - rect[axis] <= space[axis + 2] - space[axis] + unit);
        let in_place = (0..2).all(|axis| {
            rect[axis] >= space[axis] - unit && rect[axis + 2] <= space[axis + 2] + unit
        });
        Ok((has_room, in_place))
    }

    /// The elements with a name for anchors, and where they and `containers`
    /// are in the tree.
    fn named_anchors(&self, containers: &[NodeId]) -> Anchors {
        let mut found = Anchors::default();
        let blocks = containers.iter().map(|node| (*node, (0, 0)));
        found.blocks = blocks.collect();
        found.blocks.insert(NodeId::NONE, (0, usize::MAX));
        // Each node, and a block once more to note where its subtree ends.
        let mut pending = vec![(self.document.root(), false)];
        let mut place = 0;
        while let Some((node, ends)) = pending.pop() {
            if ends {
                if let Some(block) = found.blocks.get_mut(&node) {
                    block.1 = place;
                }
                continue;
            }
            let style = self.document.node(node).computed_style();
            if style.display == Display::None {
                continue;
            }
            place += 1;
            if found.places.len() <= node.index() {
                found.places.resize(node.index() + 1, 0);
            }
            found.places[node.index()] = place;
            for name in style
                .anchor_name
                .iter()
                .flat_map(|names| anchor_names(names))
            {
                let scopes = found.named.entry(name.to_owned()).or_default();
                let scope = self.scope_of(node, name);
                scopes.entry(scope).or_default().push((place, node));
            }
            if let Some(block) = found.blocks.get_mut(&node) {
                block.0 = place;
                pending.push((node, true));
            }
            let first = pending.len();
            pending.extend(self.document.children(node).map(|child| (child, false)));
            pending[first..].reverse();
        }
        found
    }

    /// The last anchor in the tree with `name` and `scope` that `container`
    /// lays out before `node` (section 2.1, "acceptable anchor element").
    fn last_acceptable(
        &self,
        (name, scope): (&str, NodeId),
        (node, container): (NodeId, NodeId),
        anchors: &Anchors,
        paths: &Paths,
    ) -> Option<(usize, NodeId)> {
        let all = anchors.named.get(name)?.get(&scope)?;
        let mut sorted = anchors.sorted.borrow_mut();
        let sorted = sorted
            .entry((container, scope, name.to_owned()))
            .or_insert_with(|| {
                let (start, end) = anchors.blocks[&container];
                let first = all.partition_point(|(place, _)| *place < start);
                let last = all.partition_point(|(place, _)| *place <= end);
                let mut sorted: Vec<_> = all[first..last]
                    .iter()
                    .filter(|(_, anchor)| !paths[anchor].is_empty())
                    .filter_map(|(place, anchor)| {
                        let order = self.order_in(container, *anchor, &anchors.places)?;
                        Some((order, *place, *anchor))
                    })
                    .collect();
                sorted.sort_by_key(|(order, place, _)| (*order, *place));
                // Each entry names the last anchor of all up to it.
                for index in 1..sorted.len() {
                    let (_, place, anchor) = sorted[index - 1];
                    if place > sorted[index].1 {
                        (sorted[index].1, sorted[index].2) = (place, anchor);
                    }
                }
                sorted
            });
        let own = self.order_of(node, &anchors.places);
        let before = sorted.partition_point(|(order, ..)| *order < own);
        let (_, place, anchor) = sorted[before.checked_sub(1)?];
        Some((place, anchor))
    }

    /// When `container` lays out a box that it positions.
    fn order_of(&self, node: NodeId, places: &[usize]) -> LayoutOrder {
        match self.top_layer_place(node) {
            Some(place) => (true, place),
            None => (false, places[node.index()]),
        }
    }

    /// When `container` lays out `anchor`: with the outermost box around it
    /// that it positions, or before all of those. `None` when the anchor is
    /// not in it.
    fn order_in(&self, container: NodeId, anchor: NodeId, places: &[usize]) -> Option<LayoutOrder> {
        if anchor == container {
            return None;
        }
        let mut current = anchor;
        let mut last = NodeId::NONE;
        while current != container && !current.is_none() {
            let position = self.document.node(current).style.position;
            let positioned = matches!(position, Position::Absolute | Position::Fixed);
            current = if positioned || self.top_layer_place(current).is_some() {
                last = current;
                self.container_of(current)
            } else {
                last = NodeId::NONE;
                self.document.node(current).parent
            };
        }
        (current == container).then(|| {
            if last.is_none() {
                (false, 0)
            } else {
                self.order_of(last, places)
            }
        })
    }

    /// The element whose padding box is the box's containing block; `NONE`
    /// for the viewport.
    fn container_of(&self, node: NodeId) -> NodeId {
        let fixed = self.document.node(node).style.position == Position::Fixed;
        if self.top_layer_place(node).is_some() {
            return NodeId::NONE;
        }
        let mut current = self.document.node(node).parent;
        while !current.is_none() {
            let style = &self.document.node(current).style;
            if style.has_transform_containing_block()
                || style.has_layout_containment()
                || style.has_paint_containment()
                || (!fixed && style.position != Position::Static)
            {
                return current;
            }
            if self.top_layer_place(current).is_some() {
                return NodeId::NONE;
            }
            current = self.document.node(current).parent;
        }
        NodeId::NONE
    }

    fn top_layer_place(&self, node: NodeId) -> Option<usize> {
        self.document
            .top_layer()
            .iter()
            .position(|entry| entry.node == node)
    }

    fn facts(
        &self,
        node: NodeId,
        container: NodeId,
        anchors: &Anchors,
        paths: &Paths,
        root: &Fragment,
    ) -> Facts {
        let style = self.document.node(node).computed_style();
        let scale = self.device_px(self.document.element_zoom(node));
        let holder = paths
            .get(&container)
            .and_then(|paths| paths.first())
            .and_then(|path| path.last().copied());
        let (width, height) = match holder {
            Some(holder) => {
                let bars = holder
                    .element_scrollbars
                    .map(|bars| bars.insets)
                    .unwrap_or_default();
                let border = &holder.border;
                let size = holder.border_box_rect().size;
                (
                    size.width - border.left - border.right - bars.left - bars.right,
                    size.height - border.top - border.bottom - bars.top - bars.bottom,
                )
            }
            None => (root.size.width, root.size.height),
        };
        let viewport = self.device_viewport().logical_size();
        let size = if container.is_none() {
            viewport
        } else {
            (width.to_f64(), height.to_f64())
        };
        let writer = if container.is_none() {
            self.document.root()
        } else {
            container
        };
        let writer = self.document.node(writer).computed_style();
        let find = |name: &str| {
            // The last one in the tree of those whose scope the box is in.
            let mut last: Option<(usize, NodeId)> = None;
            let mut scope = node;
            loop {
                let found = self.last_acceptable((name, scope), (node, container), anchors, paths);
                if found.map(|(place, _)| place) > last.map(|(place, _)| place) {
                    last = found;
                }
                if scope.is_none() {
                    break;
                }
                scope = self.document.node(scope).parent;
            }
            let anchor = &last?.1;
            let mut all: Option<Edges> = None;
            let mut scrolled = (0.0, 0.0);
            let mut in_view = false;
            let anchor_shown =
                self.document.node(*anchor).computed_style().visibility == Visibility::Visible;
            for path in &paths[anchor] {
                let (rect, by, visible) = self.map_up(path, container, true);
                scrolled = by;
                in_view |= visible;
                in_view &= anchor_shown;
                all = Some(match all {
                    None => rect,
                    Some(all) => [
                        all[0].min(rect[0]),
                        all[1].min(rect[1]),
                        all[2].max(rect[2]),
                        all[3].max(rect[3]),
                    ],
                });
            }
            Some(Anchor {
                rect: all?.map(|side| side / scale),
                scrolled: (scrolled.0 / scale, scrolled.1 / scale),
                in_view,
            })
        };
        let mut named: Vec<(String, Option<Anchor>)> = Vec::new();
        for (_, text) in functions(style) {
            for name in div_style::names_in_functions(text) {
                if !named.iter().any(|(other, _)| *other == name) {
                    let anchor = find(&name);
                    named.push((name, anchor));
                }
            }
        }
        Facts {
            size: (size.0 / scale, size.1 / scale),
            writing: writer.direction.writing_direction(writer.writing_mode),
            default: style.position_anchor.as_deref().and_then(find),
            named,
        }
    }

    /// The nearest element, from `anchor` up, whose `anchor-scope` keeps
    /// `name` to its subtree (section 2.3); `NONE` without one.
    fn scope_of(&self, anchor: NodeId, name: &str) -> NodeId {
        let mut current = anchor;
        while !current.is_none() {
            let data = self.document.node(current);
            if data.computed_style().anchor_scope.holds(name) {
                break;
            }
            current = data.parent;
        }
        current
    }

    /// The border box at the end of `path` in the padding box of
    /// `container`, in device pixels without the scroll offsets on the way;
    /// those offsets; and whether the boxes that scroll show any of it.
    fn map_up(
        &self,
        path: &[&Fragment],
        container: NodeId,
        transforms: bool,
    ) -> (Edges, (f64, f64), bool) {
        let fragment = path[path.len() - 1];
        let own = fragment.border_box_rect();
        let mut rect = [
            own.x().to_f64(),
            own.y().to_f64(),
            own.right().to_f64(),
            own.bottom().to_f64(),
        ];
        let mut scrolled = (0.0, 0.0);
        let mut in_view = true;
        for index in (0..path.len()).rev() {
            let fragment = path[index];
            let node = fragment.node_id;
            let owns = index + 1 == path.len() || fragment.owns_element_box();
            if index + 1 != path.len() && node == container && owns {
                rect[0] -= fragment.border.left.to_f64();
                rect[1] -= fragment.border.top.to_f64();
                rect[2] -= fragment.border.left.to_f64();
                rect[3] -= fragment.border.top.to_f64();
                return (rect, scrolled, in_view);
            }
            let data = (!node.is_none()).then(|| self.document.node(node));
            let scrolls = index + 1 != path.len()
                && fragment.owns_scroll_box()
                && fragment
                    .scroll_area
                    .is_some_and(|area| area.is_scroll_container());
            if let Some(data) = data.filter(|_| scrolls) {
                let by = (f64::from(data.scroll_left), f64::from(data.scroll_top));
                let area = fragment.border_box_rect();
                let border = &fragment.border;
                let shown = [
                    (area.x() + border.left).to_f64(),
                    (area.y() + border.top).to_f64(),
                    (area.right() - border.right).to_f64(),
                    (area.bottom() - border.bottom).to_f64(),
                ];
                let (x, y) = (scrolled.0 + by.0, scrolled.1 + by.1);
                // The pages show all that the window would scroll to
                // (`print-state-v1`).
                let on_pages = self.printing.is_some() && node == self.document.root();
                in_view &= on_pages
                    || (rect[0] - x < shown[2]
                        && rect[2] - x > shown[0]
                        && rect[1] - y < shown[3]
                        && rect[3] - y > shown[1]);
                scrolled = (x, y);
            }
            if let Some(data) = data.filter(|_| transforms && owns) {
                if data.style.has_transform_containing_block() {
                    let transform = div_layout::resolved_fragment_transform(fragment, &data.style);
                    let (left, top) = transform.origin;
                    rect = map_rect(rect, |x, y| {
                        let [x, y, _] = transform.matrix.map_point(x - left, y - top, 0.0)?;
                        Some((x + left, y + top))
                    });
                }
            }
            let (x, y) = (fragment.offset.left.to_f64(), fragment.offset.top.to_f64());
            rect = [rect[0] + x, rect[1] + y, rect[2] + x, rect[3] + y];
        }
        (rect, scrolled, in_view)
    }
}

fn length_in(style: &mut ComputedStyle, property: StyleProperty) -> Length {
    let mut length = Length::auto();
    style.update_derived(|fields| length = *length_of(fields, property));
    length
}

/// The computed value of an inset, a margin or a size.
fn length_of(fields: &mut ComputedStyleFields, property: StyleProperty) -> &mut Length {
    use StyleProperty as P;
    match property {
        P::Left => &mut fields.left,
        P::Top => &mut fields.top,
        P::Right => &mut fields.right,
        P::Bottom => &mut fields.bottom,
        P::MarginLeft => &mut fields.margin_left,
        P::MarginTop => &mut fields.margin_top,
        P::MarginRight => &mut fields.margin_right,
        P::MarginBottom => &mut fields.margin_bottom,
        P::Width => &mut fields.width,
        P::Height => &mut fields.height,
        P::MinWidth => &mut fields.min_width,
        P::MinHeight => &mut fields.min_height,
        P::MaxWidth => &mut fields.max_width,
        P::MaxHeight => &mut fields.max_height,
        _ => unreachable!("not an inset, a margin or a size"),
    }
}

/// The entry of `position-try-fallbacks` for an option; 0 is the box's own
/// style.
fn pick_option(style: &ComputedStyle, index: usize) -> Option<(usize, PositionTry)> {
    let index = index.checked_sub(1)?;
    Some((index, style.position_try_fallbacks.get(index)?.clone()))
}

/// Whether the box moves along with its anchor in an axis: when its area,
/// `anchor-center` or a function of an inset looks at the default anchor.
fn follows(moved: &Movable, axis: usize, default: Option<&str>) -> bool {
    let looks_at_default = |text: &str| {
        let names = div_style::names_in_functions(text);
        names.is_empty() || names.iter().any(|name| Some(name.as_str()) == default)
    };
    moved.area.is_some()
        || moved.alignment[axis].1
        || [axis, axis + 2]
            .into_iter()
            .any(|side| match &moved.insets[side] {
                Value::Functions(text) => looks_at_default(text),
                Value::Computed(_) => false,
            })
}

/// The box between a style's insets in its area, in the padding box of the
/// containing block. `rect` is where the box is: without either inset, it
/// starts there.
fn inset_area(style: &ComputedStyle, facts: &Facts, rect: Option<Edges>) -> Edges {
    let area = style.anchored.as_ref().map_or([0.0; 4], |one| one.area);
    let [top, right, bottom, left] = area.map(f64::from);
    let size = [facts.size.0, facts.size.1];
    let (low, high) = ([left, top], [size[0] - right, size[1] - bottom]);
    let insets = [(&style.left, &style.right), (&style.top, &style.bottom)];
    let mut result = [0.0; 4];
    for axis in 0..2 {
        let space = high[axis] - low[axis];
        let used = |length: &Length| {
            if length.is_auto() {
                0.0
            } else {
                f64::from(div_style::transform_length_for_reference_box(
                    *length,
                    space as f32,
                ))
            }
        };
        let (first, last) = insets[axis];
        result[axis] = low[axis] + used(first);
        result[axis + 2] = high[axis] - used(last);
        if let Some(rect) = rect.filter(|_| first.is_auto() && last.is_auto()) {
            result[axis] = rect[axis];
        }
    }
    result
}

fn map_rect(rect: Edges, map: impl Fn(f64, f64) -> Option<(f64, f64)>) -> Edges {
    let corners = [
        (rect[0], rect[1]),
        (rect[2], rect[1]),
        (rect[2], rect[3]),
        (rect[0], rect[3]),
    ]
    .map(|(x, y)| map(x, y).unwrap_or((x, y)));
    let xs = corners.map(|corner| corner.0);
    let ys = corners.map(|corner| corner.1);
    let least = |values: [f64; 4]| values.into_iter().fold(f64::INFINITY, f64::min);
    let most = |values: [f64; 4]| values.into_iter().fold(f64::NEG_INFINITY, f64::max);
    [least(xs), least(ys), most(xs), most(ys)]
}

/// Note where each node of `out` has its boxes.
fn find_paths<'a>(fragment: &'a Fragment, path: &mut Vec<&'a Fragment>, out: &mut Paths<'a>) {
    path.push(fragment);
    if fragment.owns_element_box() {
        if let Some(paths) = out.get_mut(&fragment.node_id) {
            paths.push(path.clone());
        }
    }
    for child in &fragment.children {
        find_paths(child, path, out);
    }
    path.pop();
}
