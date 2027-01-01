//! CSS Transitions and CSS Animations: they are started, updated and
//! canceled here from the elements' computed styles, and run as effects of
//! the same engine that runs `Engine::animate`.
//!
//! Every published style change is noted with the style the element had
//! before it. The next `update()` is the style change event: each changed
//! element, ancestors first, has its transitions and animations compared
//! with its style, and new effects take part in the frame that follows.

use crate::animation::{AnimationInstance, RetainedAnimationTimeline};
use crate::rule_cascade::longhand_properties;
use crate::{AnimationEventKind, AnimationId, AnimationTimeline, Engine, EngineError, NodeHandle};
use div_dom::NodeId;
use div_style::selector::PseudoElement;
use div_style::{
    interpolable, is_animation_control, transition_properties, value_from_computed,
    AnimationDuration, AnimationOptions, AnimationPhase, AnimationTimelineValue,
    AuthoredStyleDeclarations, CanonicalStyleFields, ComputedStyle, CssKeyframe, Display, Easing,
    FillMode, Keyframes, PlayState, PropertyKeyframes, RendererStyleValue, StyleProperty,
    StyleValue, TransitionBehavior, TransitionTarget,
};
use std::collections::{BTreeMap, HashMap, HashSet};

/// The kind of a CSS transition or animation event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CssAnimationEventKind {
    TransitionRun,
    TransitionStart,
    TransitionEnd,
    TransitionCancel,
    AnimationStart,
    AnimationIteration,
    AnimationEnd,
    AnimationCancel,
}

impl CssAnimationEventKind {
    /// The DOM event type.
    pub fn event_type(self) -> &'static str {
        match self {
            Self::TransitionRun => "transitionrun",
            Self::TransitionStart => "transitionstart",
            Self::TransitionEnd => "transitionend",
            Self::TransitionCancel => "transitioncancel",
            Self::AnimationStart => "animationstart",
            Self::AnimationIteration => "animationiteration",
            Self::AnimationEnd => "animationend",
            Self::AnimationCancel => "animationcancel",
        }
    }

    pub fn is_transition(self) -> bool {
        matches!(
            self,
            Self::TransitionRun
                | Self::TransitionStart
                | Self::TransitionEnd
                | Self::TransitionCancel
        )
    }
}

/// An event of a CSS transition or animation, for the host to dispatch.
#[derive(Debug, Clone, PartialEq)]
pub struct CssAnimationEvent {
    pub target: NodeHandle,
    /// The generated pseudo-element selector, or empty for an element.
    pub pseudo_element: &'static str,
    pub kind: CssAnimationEventKind,
    /// The transition's property, or the animation's `@keyframes` name.
    pub name: String,
    /// The DOM's `elapsedTime`, in seconds.
    pub elapsed_time: f64,
    /// When the event was due on the document timeline, in microseconds,
    /// and its effect's place: they order the events of one frame.
    due: (i64, u64),
}

/// How an effect belongs to a CSS transition or animation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CssEffect {
    transition: bool,
    /// The animation's place in `animation-name`.
    order: usize,
    /// The effect whose events are the transition's or animation's.
    reports: bool,
    /// Started between two frames: its time begins at the next one.
    awaits_frame: bool,
}

impl CssEffect {
    /// A transition whose events are not reported.
    pub(crate) fn silent_transition() -> Self {
        Self {
            transition: true,
            order: 0,
            reports: false,
            awaits_frame: false,
        }
    }

    pub(crate) fn is_transition(self) -> bool {
        self.transition
    }

    /// Transitions compose below CSS animations, and those below
    /// `Engine::animate`, which has no `CssEffect`.
    pub(crate) fn composite_order(css: Option<Self>) -> (u8, usize) {
        match css {
            Some(css) if css.transition => (0, 0),
            Some(css) => (1, css.order),
            None => (2, 0),
        }
    }
}

struct Transition {
    property: StyleProperty,
    effect: AnimationId,
    end: StyleValue,
    /// CSS Transitions 1, section 3.1.
    reversing_adjusted_start: StyleValue,
    reversing_shortening_factor: f64,
}

struct CssAnimation {
    name: String,
    clock: AnimationId,
    effects: Vec<AnimationId>,
    options: AnimationOptions,
    timeline: RetainedAnimationTimeline,
    keyframes: Vec<PropertyKeyframes>,
}

#[derive(Default)]
struct ElementEffects {
    transitions: Vec<Transition>,
    /// The end values of completed transitions.
    completed: Vec<(StyleProperty, StyleValue)>,
    animations: Vec<CssAnimation>,
}

impl ElementEffects {
    fn is_empty(&self) -> bool {
        self.transitions.is_empty() && self.completed.is_empty() && self.animations.is_empty()
    }
}

/// An `@keyframes` rule of an adopted sheet.
pub(crate) struct CompiledKeyframes {
    pub(crate) name: String,
    pub(crate) frames: Vec<(Vec<f64>, AuthoredStyleDeclarations)>,
    pub(crate) layer: Option<usize>,
    pub(crate) media: Vec<div_style::media_query::MediaQueryListData>,
}

/// Membership in the current style change event. A queued descendant
/// may still receive changes while its ancestors settle.
#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub(super) enum Visit {
    #[default]
    Idle,
    Queued,
    Settled,
}

#[derive(Default)]
pub(crate) struct CssAnimations {
    /// The elements whose style changed since the last style change event,
    /// with the style before the change; `None` when there was none.
    changed: HashMap<NodeHandle, Option<Box<ComputedStyle>>>,
    elements: HashMap<NodeHandle, ElementEffects>,
    events: Vec<CssAnimationEvent>,
    between_frames: bool,
    pub(crate) timeline_names: crate::css_timelines::TimelineNames,
    pub(crate) scoped_timelines: crate::css_timelines::ScopedTimelines,
}

impl CssAnimations {
    /// How many entries it holds, for tests that look for leaks.
    pub(crate) fn retained(&self) -> usize {
        self.changed.len() + self.elements.len() + self.events.len()
    }

    pub(crate) fn note_created(&mut self, handle: NodeHandle) {
        self.changed.insert(handle, None);
    }

    pub(crate) fn has_events(&self) -> bool {
        !self.events.is_empty()
    }
}

/// The properties a transition or a keyframe can set, one per value.
fn animatable_longhands() -> &'static [StyleProperty] {
    static LONGHANDS: std::sync::OnceLock<Vec<StyleProperty>> = std::sync::OnceLock::new();
    LONGHANDS.get_or_init(|| {
        longhand_properties()
            .iter()
            .copied()
            .filter(|property| {
                !is_animation_control(*property)
                    && !matches!(
                        property,
                        StyleProperty::Direction
                            | StyleProperty::UnicodeBidi
                            | StyleProperty::WritingMode
                            | StyleProperty::TextOrientation
                    )
            })
            .collect()
    })
}

/// The animatable longhands that `property`'s fields cover.
fn covered_longhands(property: StyleProperty) -> Vec<StyleProperty> {
    let fields = CanonicalStyleFields::for_property(property);
    if animatable_longhands().contains(&property) {
        return vec![property];
    }
    animatable_longhands()
        .iter()
        .copied()
        .filter(|longhand| fields.union(CanonicalStyleFields::for_property(*longhand)) == fields)
        .collect()
}

/// The longhands `property` sets on an element with this style. A
/// flow-relative name sets the side it means there.
fn longhands_on(property: StyleProperty, style: &ComputedStyle) -> Vec<StyleProperty> {
    let side = property.physical(style.writing_mode, style.direction);
    covered_longhands(side.unwrap_or(property))
}

/// The CSS name events report. A corner radius is one CSS property with two
/// internal axes.
fn event_name(property: StyleProperty) -> &'static str {
    let name = property.metadata().css_name;
    if property.radius_axis_coordinates().is_some() {
        name.trim_end_matches("-x").trim_end_matches("-y")
    } else {
        name
    }
}

impl Engine {
    /// Take the transition and animation events since the last call, in the
    /// order they are dispatched in.
    pub fn drain_css_animation_events(&mut self) -> Vec<CssAnimationEvent> {
        let mut events = std::mem::take(&mut self.css_animations.events);
        events.sort_by_key(|event| event.due);
        events
    }

    /// Tell the engine whether a frame is being produced. A transition or
    /// animation that starts between two frames begins its time at the next
    /// frame, not at the last one's time.
    pub fn set_between_frames(&mut self, between: bool) {
        self.css_animations.between_frames = between;
    }

    /// Note that `handle`'s style is replaced, before it is.
    pub(crate) fn note_css_style_change(&mut self, handle: NodeHandle, node: NodeId) {
        let css = &mut self.css_animations;
        let slot = &self.slots[handle.index as usize];
        if slot.css_visit == Visit::Settled {
            return;
        }
        let rendered = !slot.unrendered;
        css.changed.entry(handle).or_insert_with(|| {
            rendered.then(|| Box::new(self.document.node(node).computed_style().clone()))
        });
    }

    /// Look at `node` and its descendants in the next style change event.
    pub(crate) fn note_css_subtree(&mut self, node: NodeId) {
        let mut stack = Vec::new();
        let mut first = Some(node);
        while let Some(node) = first.take().or_else(|| stack.pop()) {
            if let Some(index) = self.node_slots.get(&node) {
                let handle = self.handle_for_slot(*index);
                if self.slots[*index as usize].css_visit != Visit::Settled {
                    self.css_animations.changed.entry(handle).or_insert(None);
                }
            }
            stack.extend(self.document.children(node));
        }
    }

    /// Look at `node`'s children: whether it is rendered changed.
    fn note_css_children(&mut self, node: NodeId) {
        for child in self.document.children(node) {
            if let Some(index) = self.node_slots.get(&child) {
                let handle = self.handle_for_slot(*index);
                if self.slots[*index as usize].css_visit != Visit::Settled {
                    self.css_animations.changed.entry(handle).or_insert(None);
                }
            }
        }
    }

    /// The after-change style of `node` when it differs from the style it
    /// has now: a running transition's end value in place of its current
    /// one, inherited by the descendants (CSS Transitions 1, section 3).
    pub(crate) fn css_after_change(
        &self,
        node: NodeId,
    ) -> Result<Option<ComputedStyle>, EngineError> {
        if node.is_none() {
            return Ok(None);
        }
        let Some(index) = self.node_slots.get(&node).copied() else {
            return Ok(None);
        };
        if let Some(parent) = self.css_after_change(self.style_parent(node))? {
            return self.unanimated_style_under(node, index, &parent).map(Some);
        }
        let Some(effects) = self
            .css_animations
            .elements
            .get(&self.handle_for_slot(index))
            .filter(|effects| !effects.transitions.is_empty())
        else {
            return Ok(None);
        };
        let mut style = self.document.node(node).computed_style().clone();
        for transition in &effects.transitions {
            let property = transition.property;
            div_style::apply_to_computed(
                &mut style,
                property,
                &transition.end,
                self.css_viewport(),
            )
            .map_err(|_| EngineError::PropertyType { property })?;
        }
        style.resolve_current_color_dependencies();
        Ok(Some(style))
    }

    /// The adopted `@keyframes` rules changed.
    pub(crate) fn note_css_keyframes_change(&mut self) {
        let named: Vec<NodeHandle> = self
            .node_slots
            .iter()
            .filter(|(node, _)| {
                !self
                    .document
                    .node(**node)
                    .computed_style()
                    .animation_name
                    .is_initial()
            })
            .map(|(_, index)| self.handle_for_slot(*index))
            .collect();
        for handle in named {
            self.css_animations.changed.entry(handle).or_insert(None);
        }
        if self.has_backdrop_motion() {
            self.mark_backdrops_dirty();
        }
    }

    /// Elements left the document: their effects are canceled, and they are
    /// first styled again when they return. Returns whether there were any;
    /// the elements then still have the value of the last frame.
    pub(crate) fn forget_css_effects(&mut self, handles: &[NodeHandle]) -> bool {
        let mut canceled = false;
        for handle in handles {
            canceled |= self.cancel_css_effects(*handle);
            self.css_animations.changed.remove(handle);
            if self.resolve(*handle).is_ok() {
                self.slots[handle.index as usize].unrendered = true;
            }
        }
        canceled
    }

    /// Drop what is kept for a freed handle.
    pub(crate) fn release_css_state(&mut self, handle: NodeHandle) {
        self.css_animations.changed.remove(&handle);
        self.css_animations.elements.remove(&handle);
    }

    /// The elements with animations or transitions that have no box: they or
    /// an element around them is `display: none`.
    pub(crate) fn effects_without_a_box(&self) -> Vec<NodeHandle> {
        let has_no_box = |handle: &NodeHandle| {
            self.resolve(*handle).is_ok_and(|node| {
                self.document.node(node).computed_style().display == Display::None
                    || !self.css_ancestors_rendered(node)
            })
        };
        let handles = self.css_animations.elements.keys().copied();
        let mut found: Vec<_> = handles.filter(has_no_box).collect();
        found.sort_by_key(|handle| handle.index);
        found
    }

    /// The elements with transitions, which paper doesn't have: it shows what
    /// they lead to (`print-state-v1`).
    pub(crate) fn nodes_in_transition(&self) -> Vec<NodeId> {
        let effects = self.css_animations.elements.iter();
        let in_transition = effects.filter(|(_, effects)| !effects.transitions.is_empty());
        in_transition
            .filter_map(|(handle, _)| self.resolve(*handle).ok())
            .filter(|node| self.backdrop_origin(*node).is_none())
            .collect()
    }

    /// End the animations and transitions of elements that had no box while
    /// the document was laid out for paper. At the next update their
    /// animations start again and their transitions don't, `@starting-style`
    /// or not (`print-state-v1`).
    pub(crate) fn cancel_effects_later(&mut self, handles: &[NodeHandle]) {
        let mut nodes = Vec::new();
        for handle in handles {
            self.cancel_css_effects(*handle);
            // Without a style before the change no transition starts.
            self.css_animations.changed.insert(*handle, None);
            match self.resolve(*handle) {
                Ok(node) if self.backdrop_origin(node).is_none() => nodes.push(node),
                _ => self.mark_backdrops_dirty(),
            }
        }
        self.restyle_elements_later(nodes);
    }

    fn cancel_css_effects(&mut self, handle: NodeHandle) -> bool {
        let Some(effects) = self.css_animations.elements.remove(&handle) else {
            return false;
        };
        for transition in effects.transitions {
            self.cancel_css_effect(transition.effect, event_name(transition.property));
        }
        for animation in effects.animations {
            self.cancel_css_effect(animation.clock, &animation.name);
            for effect in animation.effects {
                self.animations.remove(&effect);
            }
        }
        true
    }

    /// Whether `handle` is in an element whose `display` is on its way to
    /// `none` with a transition.
    pub(crate) fn leaves_by_transition(&self, handle: NodeHandle) -> bool {
        let gone = |end: &StyleValue| {
            matches!(
                end,
                StyleValue::Display(Display::None)
                    | StyleValue::Renderer(RendererStyleValue::Display(Display::None))
            )
        };
        let mut node = match self.resolve(handle) {
            Ok(node) if !self.css_animations.elements.is_empty() => node,
            _ => return false,
        };
        while !node.is_none() {
            let effects = self
                .node_handle(node)
                .and_then(|element| self.css_animations.elements.get(&element));
            if effects.is_some_and(|effects| {
                effects.transitions.iter().any(|transition| {
                    transition.property == StyleProperty::Display && gone(&transition.end)
                })
            }) {
                return true;
            }
            node = self.document.node(node).parent;
        }
        false
    }

    fn cancel_css_effect(&mut self, id: AnimationId, name: &str) {
        let Some(instance) = self.animations.remove(&id) else {
            return;
        };
        let Some(css) = instance.css else { return };
        if instance.last_phase == Some(AnimationPhase::After) {
            return;
        }
        let elapsed = self.cancel_elapsed_time(&instance) / 1000.0;
        self.push_css_event(CssAnimationEvent {
            target: instance.target,
            pseudo_element: "",
            kind: if css.transition {
                CssAnimationEventKind::TransitionCancel
            } else {
                CssAnimationEventKind::AnimationCancel
            },
            name: name.to_owned(),
            elapsed_time: elapsed,
            due: (i64::MIN, event_rank(css, id)),
        });
    }

    fn push_css_event(&mut self, mut event: CssAnimationEvent) {
        if let Ok(node) = self.resolve(event.target) {
            if let Some(origin) = self.backdrop_origin(node) {
                let Some(&index) = self.node_slots.get(&origin) else {
                    return;
                };
                event.target = self.handle_for_slot(index);
                event.pseudo_element = "::backdrop";
            } else if let Some((origin, pseudo)) = self.generated_box(node) {
                let Some(&index) = self.node_slots.get(&origin) else {
                    return;
                };
                event.target = self.handle_for_slot(index);
                event.pseudo_element = match pseudo {
                    PseudoElement::After => "::after",
                    _ => "::before",
                };
            }
        }
        // The two axes of a corner radius are one transition to the page.
        let events = &mut self.css_animations.events;
        let repeated = event.kind.is_transition()
            && events.iter().any(|other| {
                (
                    other.target,
                    other.pseudo_element,
                    other.kind,
                    &other.name,
                    other.due.0,
                ) == (
                    event.target,
                    event.pseudo_element,
                    event.kind,
                    &event.name,
                    event.due.0,
                )
            });
        if !repeated {
            events.push(event);
        }
    }

    /// Give a sampled effect's events to the page: CSS effects report
    /// transition and animation events, the others the engine's.
    pub(crate) fn publish_effect_events(&mut self, events: Vec<crate::AnimationEvent>) {
        for event in events {
            let Some(css) = self
                .animations
                .get(&event.animation)
                .and_then(|instance| instance.css)
            else {
                self.animation_events.push(event);
                continue;
            };
            if !css.reports {
                continue;
            }
            let instance = &self.animations[&event.animation];
            // `+ 0.0` drops the sign of a zero delay.
            let elapsed_time = event.elapsed_time_ms / 1000.0 + 0.0;
            let due = due(
                instance.start_time_seconds + instance.timing_seconds.delay + elapsed_time,
                event_rank(css, event.animation),
            );
            use CssAnimationEventKind as Kind;
            let kind = match (css.transition, event.kind) {
                (true, AnimationEventKind::Start) => Kind::TransitionStart,
                (true, AnimationEventKind::End) => Kind::TransitionEnd,
                (true, _) => continue,
                (false, AnimationEventKind::Start) => Kind::AnimationStart,
                (false, AnimationEventKind::Iteration) => Kind::AnimationIteration,
                (false, AnimationEventKind::End) => Kind::AnimationEnd,
                (false, AnimationEventKind::Cancel) => Kind::AnimationCancel,
            };
            let effects = self.css_animations.elements.get_mut(&event.target);
            let name = if css.transition {
                event_name(event.property).to_owned()
            } else {
                effects
                    .as_ref()
                    .and_then(|effects| {
                        effects
                            .animations
                            .iter()
                            .find(|animation| animation.clock == event.animation)
                    })
                    .map(|animation| animation.name.clone())
                    .unwrap_or_default()
            };
            if kind == Kind::TransitionEnd {
                if let Some(effects) = effects {
                    if let Some(position) = effects
                        .transitions
                        .iter()
                        .position(|transition| transition.effect == event.animation)
                    {
                        let done = effects.transitions.remove(position);
                        effects.completed.push((done.property, done.end));
                    }
                }
                self.animations.remove(&event.animation);
                if event.property == StyleProperty::Display {
                    if let Ok(node) = self.resolve(event.target) {
                        self.note_css_subtree(node);
                    }
                }
            }
            self.push_css_event(CssAnimationEvent {
                target: event.target,
                pseudo_element: "",
                kind,
                name,
                elapsed_time,
                due,
            });
        }
    }

    /// Begin the time of the effects that started between frames.
    pub(crate) fn start_awaiting_css_effects(&mut self) {
        let now = self.animation_time_ms / 1000.0;
        for instance in self.animations.values_mut() {
            if let Some(css) = instance.css.as_mut().filter(|css| css.awaits_frame) {
                css.awaits_frame = false;
                if instance.options.play_state == PlayState::Running {
                    let held = instance.hold_time_seconds.take().unwrap_or(0.0);
                    instance.start_time_seconds = now - held;
                }
            }
        }
    }

    /// Bring every computed style up to date, as reading one does in a page:
    /// pending selector changes, then the transitions and animations they
    /// start.
    pub fn flush_style(&mut self) -> Result<(), EngineError> {
        self.synchronize_font_collection()?;
        self.apply_pending_selector_restyle()?;
        self.settle_styles()
    }

    /// The style change event of CSS Transitions 1, section 3.
    pub(crate) fn update_css_animations(&mut self) -> Result<(), EngineError> {
        if !self.css_animations.changed.is_empty() {
            self.settle_css_changes()?;
        }
        self.settle_top_layer_exits()
    }

    fn settle_css_changes(&mut self) -> Result<(), EngineError> {
        let _answers = self.tree_answers.keep();
        // Ancestors first: a descendant inherits from the style its
        // ancestor has once that one's effects have started.
        let mut queue: BTreeMap<usize, Vec<(NodeHandle, Option<Box<ComputedStyle>>)>> =
            BTreeMap::new();
        let mut touched = Vec::with_capacity(self.css_animations.changed.len());
        let mut backdrops = Vec::new();
        let result = self.settle_css_queue(&mut queue, &mut touched, &mut backdrops);
        // Clear both queued and settled slots even when refreshing a
        // level fails. Retired slots reset their own state on release.
        for index in touched {
            if let Some(slot) = self.slots.get_mut(index as usize) {
                slot.css_visit = Visit::Idle;
            }
        }
        self.css_animations.changed.extend(backdrops);
        result
    }

    fn settle_css_queue(
        &mut self,
        queue: &mut BTreeMap<usize, Vec<(NodeHandle, Option<Box<ComputedStyle>>)>>,
        touched: &mut Vec<u32>,
        backdrops: &mut Vec<(NodeHandle, Option<Box<ComputedStyle>>)>,
    ) -> Result<(), EngineError> {
        loop {
            for (handle, before) in std::mem::take(&mut self.css_animations.changed) {
                let Ok(node) = self.resolve(handle) else {
                    continue;
                };
                if self.backdrop_origin(node).is_some() {
                    backdrops.push((handle, before));
                    continue;
                }
                let visit = &mut self.slots[handle.index as usize].css_visit;
                if *visit != Visit::Idle {
                    continue;
                }
                *visit = Visit::Queued;
                touched.push(handle.index);
                let mut depth = 0;
                let mut current = self.document.node(node).parent;
                while !current.is_none() {
                    depth += 1;
                    current = self.document.node(current).parent;
                }
                queue.entry(depth).or_default().push((handle, before));
            }
            let Some((_, mut level)) = queue.pop_first() else {
                return Ok(());
            };
            level.sort_by_key(|(handle, _)| handle.index);
            let mut restyled = Vec::new();
            for (handle, before) in level {
                if self.settle_css_element(handle, before.as_deref())? {
                    restyled.push(handle);
                }
                if self.resolve(handle).is_ok() {
                    self.slots[handle.index as usize].css_visit = Visit::Settled;
                }
            }
            self.refresh_sampled_targets(&restyled)?;
        }
    }

    /// Backdrops settle after their origin, using the same effect machinery
    /// but their own before-change style and rendered state.
    pub(crate) fn settle_backdrop_css(
        &mut self,
        handle: NodeHandle,
        node: NodeId,
        changed: bool,
        previously_rendered: bool,
        before: &ComputedStyle,
    ) -> Result<bool, EngineError> {
        if previously_rendered {
            self.slots[handle.index as usize].unrendered = false;
        }
        let queued = self.css_animations.changed.remove(&handle).is_some();
        let rendered = self.css_ancestors_rendered(node)
            && self.slots[handle.index as usize]
                .animation_base_style
                .as_ref()
                .is_some_and(|base| base.display != Display::None);
        if changed || queued || rendered == self.slots[handle.index as usize].unrendered {
            self.settle_css_element(handle, Some(before))
        } else {
            Ok(false)
        }
    }

    pub(crate) fn css_ancestors_rendered(&self, node: NodeId) -> bool {
        let mut current = if let Some(origin) = self.backdrop_origin(node) {
            if self.document.node(origin).computed_style().display == Display::None {
                return false;
            }
            origin
        } else {
            node
        };
        loop {
            let parent = self.document.node(current).parent;
            if parent.is_none() {
                return current == self.document.root();
            }
            if self.document.node(parent).computed_style().display == Display::None {
                return false;
            }
            current = parent;
        }
    }

    /// Bring one element's transitions and animations up to date. Returns
    /// whether its effects changed.
    fn settle_css_element(
        &mut self,
        handle: NodeHandle,
        before: Option<&ComputedStyle>,
    ) -> Result<bool, EngineError> {
        let node = self.resolve(handle)?;
        let after = match &self.slots[handle.index as usize].animation_base_style {
            Some(base) => {
                let mut base = base.clone();
                base.resolve_current_color_dependencies();
                self.adjust_native_control_style(handle.index, node, &mut base);
                Some(base)
            }
            None => None,
        };
        let style = after
            .as_ref()
            .unwrap_or(self.document.node(node).computed_style());
        let hidden = style.display == Display::None;
        let has_effects = self.css_animations.elements.contains_key(&handle);
        let configured = has_effects
            || !style.transition_duration.is_initial()
            || !style.transition_delay.is_initial()
            || !style.animation_name.is_initial();
        let attached = self.css_ancestors_rendered(node);
        let style = after
            .as_ref()
            .unwrap_or(self.document.node(node).computed_style());
        let keeps_display = configured
            && hidden
            && attached
            && (before.is_some_and(|before| {
                before.display != Display::None
                    && self
                        .matched_transitions(style)
                        .get(&(StyleProperty::Display as u16))
                        .is_some_and(|index| {
                            style.transition_behavior.at(*index)
                                == TransitionBehavior::AllowDiscrete
                                && combined_duration(style, *index) > 0.0
                        })
            }) || self
                .css_animations
                .elements
                .get(&handle)
                .is_some_and(|effects| {
                    effects
                        .transitions
                        .iter()
                        .any(|transition| transition.property == StyleProperty::Display)
                }));
        if !attached || (hidden && !keeps_display) {
            if !std::mem::replace(&mut self.slots[handle.index as usize].unrendered, true) {
                self.note_css_children(node);
            }
            return Ok(self.cancel_css_effects(handle));
        }
        let first = std::mem::take(&mut self.slots[handle.index as usize].unrendered);
        if first {
            self.note_css_children(node);
        }
        if !configured {
            return Ok(false);
        }
        let style = after.unwrap_or_else(|| self.document.node(node).computed_style().clone());
        let mut changed = self.settle_css_animations(handle, node, &style)?;
        // A parent's new transition gives the parent, and so what a child
        // inherits, its old value back. Chromium 147 then leaves the child's
        // style alone, and the child's own transition starts one frame later,
        // once the inherited value moves (`css-animations-v1`).
        let unmoved = !first && !has_effects && before == Some(&style);
        // An element that is rendered for the first time has a style to
        // change from only with `@starting-style`.
        let starting = if first {
            self.starting_style(node, handle.index)?
        } else {
            None
        };
        let before = if first { starting.as_ref() } else { before };
        if (!first || starting.is_some()) && !unmoved {
            let inherited = self.css_after_change(self.style_parent(node))?;
            let after = match &inherited {
                Some(parent) => self.unanimated_style_under(node, handle.index, parent)?,
                None => style,
            };
            changed |= self.settle_transitions(handle, node, before, &after)?;
        }
        if self
            .css_animations
            .elements
            .get(&handle)
            .is_some_and(ElementEffects::is_empty)
        {
            self.css_animations.elements.remove(&handle);
        }
        Ok(changed)
    }

    /// The properties `transition-property` names, each with the position of
    /// the last item that names it.
    fn matched_transitions(&self, style: &ComputedStyle) -> BTreeMap<u16, usize> {
        let mut matched = BTreeMap::new();
        for (index, target) in style.transition_property.values().iter().enumerate() {
            match target {
                TransitionTarget::None => {}
                TransitionTarget::All => {
                    for property in animatable_longhands() {
                        matched.insert(*property as u16, index);
                    }
                }
                TransitionTarget::Property(name) => {
                    for property in transition_properties(name) {
                        for longhand in longhands_on(property, style) {
                            matched.insert(longhand as u16, index);
                        }
                    }
                }
            }
        }
        matched
    }

    fn settle_transitions(
        &mut self,
        handle: NodeHandle,
        node: NodeId,
        before: Option<&ComputedStyle>,
        after: &ComputedStyle,
    ) -> Result<bool, EngineError> {
        let running = self
            .css_animations
            .elements
            .get(&handle)
            .is_some_and(|effects| {
                !effects.transitions.is_empty() || !effects.completed.is_empty()
            });
        let enabled = (0..after.transition_property.count())
            .any(|index| combined_duration(after, index) > 0.0);
        if !running && (!enabled || before.is_none()) {
            return Ok(false);
        }
        let matched = self.matched_transitions(after);
        let mut effects = self
            .css_animations
            .elements
            .remove(&handle)
            .unwrap_or_default();
        // A running CSS animation gives both styles its value.
        let animated: HashSet<StyleProperty> = effects
            .animations
            .iter()
            .flat_map(|animation| animation.keyframes.iter().map(PropertyKeyframes::property))
            .collect();
        let current = self.document.node(node).computed_style().clone();
        let mut changed = false;
        effects.completed.retain(|(property, end)| {
            matched.contains_key(&(*property as u16))
                && *end == value_from_computed(after, *property)
        });
        let mut kept = Vec::new();
        let mut planned = Vec::new();
        for transition in std::mem::take(&mut effects.transitions) {
            let property = transition.property;
            let end = value_from_computed(after, property);
            let Some(index) = matched.get(&(property as u16)).copied() else {
                self.cancel_css_effect(transition.effect, event_name(property));
                changed = true;
                continue;
            };
            if transition.end == end {
                kept.push(transition);
                continue;
            }
            changed = true;
            let progress = self
                .animations
                .get(&transition.effect)
                .map_or(0.0, |effect| {
                    effect.last_sample.map_or(0.0, |sample| sample.progress())
                });
            let start = value_from_computed(&current, property);
            self.cancel_css_effect(transition.effect, event_name(property));
            if start == end
                || combined_duration(after, index) <= 0.0
                || !may_transition(property, &start, &end, after, index)
            {
                continue;
            }
            planned.push(if transition.reversing_adjusted_start == end {
                let factor = (progress * transition.reversing_shortening_factor + 1.0
                    - transition.reversing_shortening_factor)
                    .abs()
                    .clamp(0.0, 1.0);
                (property, index, start, end, transition.end, factor)
            } else {
                (property, index, start.clone(), end, start, 1.0)
            });
        }
        if let Some(before) = before.filter(|_| enabled) {
            for (property, index) in &matched {
                let property = StyleProperty::from_u16(*property).expect("matched property");
                if combined_duration(after, *index) <= 0.0 || animated.contains(&property) {
                    continue;
                }
                let start = value_from_computed(before, property);
                let end = value_from_computed(after, property);
                if start == end
                    || kept.iter().any(|running| running.property == property)
                    || planned.iter().any(|(planned, ..)| *planned == property)
                    || effects.completed.iter().any(|(done, _)| *done == property)
                    || !may_transition(property, &start, &end, after, *index)
                {
                    continue;
                }
                planned.push((property, *index, start.clone(), end, start, 1.0));
            }
        }
        planned.sort_by_key(|(property, ..)| property.metadata().css_name);
        effects.transitions = kept;
        for (property, index, start, end, reversing_adjusted_start, factor) in planned {
            changed = true;
            let delay = after.transition_delay.at(index).0;
            let options = AnimationOptions {
                delay_ms: if delay < 0.0 { delay * factor } else { delay },
                duration_ms: after.transition_duration.at(index).0.max(0.0) * factor,
                fill: FillMode::Backwards,
                easing: after.transition_timing_function.at(index),
                ..AnimationOptions::default()
            };
            let keyframes =
                PropertyKeyframes::typed(property, Keyframes::from_values(start, end.clone()))
                    .map_err(EngineError::from)?;
            let elapsed_time = (-options.delay_ms).clamp(0.0, options.duration_ms) / 1000.0 + 0.0;
            let effect = self.insert_css_effect(
                handle,
                keyframes,
                options,
                CssEffect {
                    transition: true,
                    order: 0,
                    reports: true,
                    awaits_frame: false,
                },
            )?;
            self.push_css_event(CssAnimationEvent {
                target: handle,
                pseudo_element: "",
                kind: CssAnimationEventKind::TransitionRun,
                name: event_name(property).to_owned(),
                elapsed_time,
                due: due(self.animation_time_ms / 1000.0, effect.0),
            });
            effects.transitions.push(Transition {
                property,
                effect,
                end,
                reversing_adjusted_start,
                reversing_shortening_factor: factor,
            });
        }
        let started: Vec<AnimationId> = effects
            .transitions
            .iter()
            .map(|transition| transition.effect)
            .collect();
        self.css_animations.elements.insert(handle, effects);
        if changed {
            self.sample_animation_ids(started, None)?;
        }
        Ok(changed)
    }

    /// Match the running animations with `animation-name` (CSS Animations 2,
    /// section 4.2): an animation goes on while its name stays, and takes
    /// changed timing and keyframes.
    fn settle_css_animations(
        &mut self,
        handle: NodeHandle,
        node: NodeId,
        style: &ComputedStyle,
    ) -> Result<bool, EngineError> {
        let mut old = match self.css_animations.elements.get_mut(&handle) {
            Some(effects) => std::mem::take(&mut effects.animations),
            None => Vec::new(),
        };
        if old.is_empty() && style.animation_name.is_initial() {
            return Ok(false);
        }
        let mut changed = false;
        let mut animations = Vec::new();
        let names = style.animation_name.values();
        for (index, name) in names.iter().enumerate().rev() {
            let Some(name) = &name.0 else { continue };
            let Some(keyframes) = self.resolve_css_keyframes(handle, node, name, index, style)?
            else {
                continue;
            };
            let timeline = self.css_animation_timeline(handle, style, index);
            let duration = style.animation_duration.at(index);
            // Without a duration the animation takes its whole range, and a
            // delay in time has no meaning there (Web Animations 2,
            // "Normalize specified timing"). The range scales the duration.
            let (delay_ms, duration_ms) =
                if duration == AnimationDuration::Auto && !timeline.is_document() {
                    (0.0, 1.0)
                } else {
                    (style.animation_delay.at(index).0, duration.milliseconds())
                };
            let options = AnimationOptions {
                delay_ms,
                duration_ms,
                iterations: style.animation_iteration_count.at(index),
                direction: style.animation_direction.at(index),
                fill: style.animation_fill_mode.at(index),
                play_state: match style.animation_timeline.at(index) {
                    AnimationTimelineValue::None => PlayState::Paused,
                    _ => style.animation_play_state.at(index),
                },
                composite: style.animation_composition.at(index),
                ..AnimationOptions::default()
            };
            let css = |reports| CssEffect {
                transition: false,
                order: index,
                reports,
                awaits_frame: false,
            };
            let running = old
                .iter()
                .rposition(|animation| animation.name == *name)
                .map(|position| old.remove(position));
            let mut animation = match running {
                Some(running) => {
                    let clock = self.animations.get_mut(&running.clock).expect("live clock");
                    let moved = clock.css.is_some_and(|css| css.order != index);
                    if let Some(css) = &mut clock.css {
                        css.order = index;
                    }
                    if running.options == options
                        && running.keyframes == keyframes
                        && running.timeline == timeline
                        && !moved
                    {
                        animations.push(running);
                        continue;
                    }
                    let now = self.animation_time_ms / 1000.0;
                    if running.timeline != timeline
                        || (running.options != options && !timeline.is_document())
                    {
                        let clock = clock.rebound(options.clone(), timeline, now);
                        self.animations.insert(running.clock, clock);
                    } else if running.options != options {
                        clock.retime(options.clone(), now);
                    }
                    running
                }
                None => CssAnimation {
                    name: name.clone(),
                    clock: self.insert_css_effect_on(
                        handle,
                        PropertyKeyframes::clock(),
                        options.clone(),
                        css(true),
                        timeline,
                    )?,
                    effects: Vec::new(),
                    options: options.clone(),
                    timeline,
                    keyframes: Vec::new(),
                },
            };
            changed = true;
            for effect in animation.effects.drain(..) {
                self.animations.remove(&effect);
            }
            let clock = self.animations[&animation.clock].clone();
            for property in &keyframes {
                let mut instance = clock.clone();
                instance.keyframes = property.clone();
                if let Some(css) = &mut instance.css {
                    css.reports = false;
                }
                animation.effects.push(self.store_css_effect(instance));
            }
            animation.options = options;
            animation.timeline = timeline;
            animation.keyframes = keyframes;
            animations.push(animation);
        }
        animations.reverse();
        for animation in old {
            changed = true;
            self.cancel_css_effect(animation.clock, &animation.name);
            for effect in animation.effects {
                self.animations.remove(&effect);
            }
        }
        let mut sampled: Vec<AnimationId> = Vec::new();
        for animation in &animations {
            sampled.push(animation.clock);
            sampled.extend(&animation.effects);
        }
        self.css_animations
            .elements
            .entry(handle)
            .or_default()
            .animations = animations;
        if changed {
            self.sample_animation_ids(sampled, None)?;
        }
        Ok(changed)
    }

    /// The keyframes of the last `@keyframes` rule with this name, computed
    /// for the element, one list per property. `None` without such a rule.
    fn resolve_css_keyframes(
        &self,
        handle: NodeHandle,
        node: NodeId,
        name: &str,
        index: usize,
        style: &ComputedStyle,
    ) -> Result<Option<Vec<PropertyKeyframes>>, EngineError> {
        let Some(rule) = self.rule_set.keyframes(name, &self.media_values()) else {
            return Ok(None);
        };
        let default = style.animation_timing_function.at(index);
        let parent_node = self.style_parent(node);
        let mut parent = if parent_node.is_none() {
            ComputedStyle::initial()
        } else {
            self.document.node(parent_node).computed_style().clone()
        };
        // A keyframe's `var()` reads the element's own custom properties.
        parent.update_derived(|fields| {
            fields.custom_properties = style.custom_properties.clone();
            fields.page_color = style.color;
        });
        // An effect gives way to the user's own colours, not its keyframes:
        // descendants can keep the page's (`force_effect`).
        let mut style = style.clone();
        if self.document.forced_colors.is_some() {
            style.update_derived(|fields| {
                fields.forced_color_adjust = div_style::ForcedColorAdjust::None;
            });
        }
        let style = &style;
        let is_root = node == self.rem_root();
        let root_font = if is_root {
            ComputedStyle::initial().font_size
        } else {
            self.document
                .node(self.rem_root())
                .computed_style()
                .font_size
        };
        let resolved = self.resolve(handle).ok();
        debug_assert_eq!(resolved, Some(node));
        let mut properties: BTreeMap<u16, Vec<CssKeyframe>> = BTreeMap::new();
        for (offsets, declarations) in &rule.frames {
            let mut computed = self.resolve_native_declarations(
                style.clone(),
                declarations,
                &parent,
                root_font,
                self.css_viewport(),
                is_root,
            )?;
            computed.resolve_current_color_dependencies();
            let declares = |property: StyleProperty| {
                declarations
                    .contributions()
                    .iter()
                    .any(|contribution| contribution.property() == property)
            };
            let easing: Easing = if declares(StyleProperty::AnimationTimingFunction) {
                computed.animation_timing_function.at(0)
            } else {
                default.clone()
            };
            let composite = declares(StyleProperty::AnimationComposition)
                .then(|| computed.animation_composition.at(0));
            for contribution in declarations.contributions() {
                for property in longhands_on(contribution.property(), &style) {
                    let value = value_from_computed(&computed, property);
                    let keyframes = properties.entry(property as u16).or_default();
                    for offset in offsets {
                        keyframes.retain(|keyframe| keyframe.offset != *offset);
                        let position =
                            keyframes.partition_point(|keyframe| keyframe.offset < *offset);
                        keyframes.insert(
                            position,
                            CssKeyframe {
                                offset: *offset,
                                value: value.clone(),
                                easing: Some(easing.clone()),
                                composite,
                            },
                        );
                    }
                }
            }
        }
        Ok(Some(
            properties
                .into_iter()
                .filter_map(|(property, keyframes)| {
                    PropertyKeyframes::css(
                        StyleProperty::from_u16(property).expect("keyframe property"),
                        keyframes,
                        &default,
                    )
                })
                .collect(),
        ))
    }

    pub(crate) fn insert_css_effect(
        &mut self,
        target: NodeHandle,
        keyframes: PropertyKeyframes,
        options: AnimationOptions,
        css: CssEffect,
    ) -> Result<AnimationId, EngineError> {
        let document = RetainedAnimationTimeline::Legacy(AnimationTimeline::Document);
        self.insert_css_effect_on(target, keyframes, options, css, document)
    }

    fn insert_css_effect_on(
        &mut self,
        target: NodeHandle,
        keyframes: PropertyKeyframes,
        options: AnimationOptions,
        mut css: CssEffect,
        timeline: RetainedAnimationTimeline,
    ) -> Result<AnimationId, EngineError> {
        let node = self.resolve(target)?;
        options.validate().map_err(EngineError::from)?;
        if self.slots[target.index as usize]
            .animation_base_style
            .is_none()
        {
            let base = self.unanimated_style(node, target.index)?;
            self.slots[target.index as usize].animation_base_style = Some(base);
        }
        if !timeline.is_document() {
            let mut instance =
                AnimationInstance::on_css_timeline(target, keyframes, options, timeline);
            instance.css = Some(css);
            return Ok(self.store_css_effect(instance));
        }
        css.awaits_frame = self.css_animations.between_frames;
        let mut instance = AnimationInstance::on_document_timeline(
            target,
            keyframes,
            options,
            self.animation_time_ms / 1000.0,
        );
        if css.awaits_frame {
            instance.hold_time_seconds = Some(0.0);
        }
        instance.css = Some(css);
        Ok(self.store_css_effect(instance))
    }

    fn store_css_effect(&mut self, instance: AnimationInstance) -> AnimationId {
        let properties = self.slots[instance.target.index as usize]
            .animation_properties
            .get_or_insert_default();
        std::sync::Arc::make_mut(properties).extend(
            instance
                .keyframes
                .effect_properties()
                .iter()
                .map(|property| *property as u16),
        );
        let id = AnimationId(self.next_animation_id);
        self.next_animation_id = self.next_animation_id.wrapping_add(1).max(1);
        self.animations.insert(id, instance);
        id
    }

    /// Whether a transition gives `property` its value. Transitions rank
    /// above `!important` declarations, animations below them.
    pub(crate) fn transition_sets(&self, index: u32, property: StyleProperty) -> bool {
        let target = self.handle_for_slot(index);
        self.animations
            .for_target(target)
            .map(|(_, instance)| instance)
            .filter(|instance| {
                instance.last_sample.is_some()
                    && instance.keyframes.effect_properties().contains(&property)
            })
            .max_by_key(|instance| CssEffect::composite_order(instance.css))
            .is_some_and(|instance| instance.css.is_some_and(|css| css.transition))
    }
}

/// The events of one time go by effect: transitions in the order they
/// started, then animations by their place in `animation-name`.
fn event_rank(css: CssEffect, id: AnimationId) -> u64 {
    if css.transition {
        id.0
    } else {
        u64::MAX / 2 + css.order as u64
    }
}

fn due(seconds: f64, rank: u64) -> (i64, u64) {
    ((seconds * 1e6).round() as i64, rank)
}

fn combined_duration(style: &ComputedStyle, index: usize) -> f64 {
    style.transition_duration.at(index).0.max(0.0) + style.transition_delay.at(index).0
}

fn may_transition(
    property: StyleProperty,
    from: &StyleValue,
    to: &StyleValue,
    style: &ComputedStyle,
    index: usize,
) -> bool {
    interpolable(property, from, to)
        || style.transition_behavior.at(index) == TransitionBehavior::AllowDiscrete
}
