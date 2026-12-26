//! `@starting-style`: the style an element's first transitions start from
//! (CSS Transitions 2, section 2.3), and the time a closing dialog or popover
//! stays in the top layer because its `overlay` changes with a transition
//! (CSS Positioned Layout 4, section 3.2).

use div_dom::NodeId;
use div_style::selector::PseudoElement;
use div_style::{
    AnimationOptions, ComputedStyle, Display, FillMode, PropertyKeyframes, TransitionBehavior,
    TransitionTarget,
};

use crate::css_animations::CssEffect;
use crate::{AnimationId, Engine, EngineError, NodeHandle};

/// An element that left the top layer and may still be drawn in it.
pub(crate) struct LeavingElement {
    element: NodeHandle,
    /// The effect that times its `overlay` transition, once the style change
    /// event has seen that it has one.
    clock: Option<AnimationId>,
}

/// The delay and the duration in milliseconds that `style` gives a change of
/// `overlay`, a discrete property.
fn overlay_transition(style: &ComputedStyle) -> Option<(f64, f64)> {
    let index = style
        .transition_property
        .values()
        .iter()
        .rposition(|target| match target {
            TransitionTarget::All => true,
            TransitionTarget::None => false,
            TransitionTarget::Property(name) => name.eq_ignore_ascii_case("overlay"),
        })?;
    let delay = style.transition_delay.at(index).0;
    let duration = style.transition_duration.at(index).0.max(0.0);
    (style.transition_behavior.at(index) == TransitionBehavior::AllowDiscrete
        && duration + delay > 0.0)
        .then_some((delay, duration))
}

impl Engine {
    /// The style with the rules of `@starting-style`, for an element that is
    /// rendered for the first time. `None` when no such rule matches.
    pub(crate) fn starting_style(
        &self,
        node: NodeId,
        index: u32,
    ) -> Result<Option<ComputedStyle>, EngineError> {
        let (owner, pseudo) = match self.backdrop_origin(node) {
            Some(origin) => (
                self.handle_for_slot(self.node_slots[&origin]),
                Some(PseudoElement::Backdrop),
            ),
            None => (self.handle_for_slot(index), None),
        };
        if !self.has_starting_style(owner, pseudo)? {
            return Ok(None);
        }
        let parent_node = self.style_parent(node);
        let parent = match self.css_after_change(parent_node)? {
            Some(parent) => parent,
            None if parent_node.is_none() => ComputedStyle::initial(),
            None => self.document.node(parent_node).computed_style().clone(),
        };
        self.unanimated_style_with(node, index, &parent, true)
            .map(Some)
    }

    /// `element` leaves the top layer: it stays in it until the next style
    /// change event has looked at its `overlay` transition.
    pub(crate) fn note_top_layer_exit(&mut self, element: NodeHandle) {
        self.top_layer_exits
            .retain(|leaving| leaving.element != element);
        self.top_layer_exits.push(LeavingElement {
            element,
            clock: None,
        });
    }

    /// The elements that are drawn in the top layer after they left it.
    pub(crate) fn leaving_top_layer(&self) -> impl Iterator<Item = NodeHandle> + '_ {
        self.top_layer_exits.iter().map(|leaving| leaving.element)
    }

    /// Start the `overlay` transitions of the elements that left the top
    /// layer, and let go of those whose transition is over.
    pub(crate) fn settle_top_layer_exits(&mut self) -> Result<(), EngineError> {
        if self.top_layer_exits.is_empty() {
            return Ok(());
        }
        let mut kept = Vec::new();
        let mut released = false;
        for mut leaving in std::mem::take(&mut self.top_layer_exits) {
            let stays = match self.resolve(leaving.element) {
                Ok(node) if self.node_is_connected(node) => {
                    !self.top_layer().contains(&leaving.element)
                        && !self.is_popover_showing(leaving.element)?
                        && self.css_ancestors_rendered(node)
                        && self.document.node(node).computed_style().display != Display::None
                }
                _ => false,
            };
            let clock = match leaving.clock {
                _ if !stays => None,
                Some(clock) => self
                    .animations
                    .get(&clock)
                    .is_some_and(|effect| !effect.ended)
                    .then_some(clock),
                None => {
                    let node = self.resolve(leaving.element)?;
                    let timing = overlay_transition(self.document.node(node).computed_style());
                    timing
                        .map(|(delay_ms, duration_ms)| {
                            self.insert_css_effect(
                                leaving.element,
                                PropertyKeyframes::clock(),
                                AnimationOptions {
                                    delay_ms,
                                    duration_ms,
                                    fill: FillMode::Backwards,
                                    ..AnimationOptions::default()
                                },
                                CssEffect::silent_transition(),
                            )
                        })
                        .transpose()?
                }
            };
            if clock.is_some() {
                leaving.clock = clock;
                kept.push(leaving);
                continue;
            }
            if let Some(clock) = leaving.clock {
                self.animations.remove(&clock);
            }
            released = true;
        }
        self.top_layer_exits = kept;
        if released {
            self.note_top_layer_boxes_change();
        }
        Ok(())
    }
}
