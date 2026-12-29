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

/// A popover or modal dialog that closed and may still be drawn.
pub(crate) struct LeavingElement {
    element: NodeHandle,
    stage: Stage,
}

/// Where a [`LeavingElement`] is drawn.
#[derive(Clone, Copy)]
enum Stage {
    /// In the top layer: no style change event has looked at it yet.
    Closed,
    /// In the top layer until the effect that times its `overlay` transition
    /// is over.
    Overlay(AnimationId),
    /// In its place on the page, until its `display` transition is over.
    Page,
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
            None => match self.generated_box(node) {
                Some((origin, pseudo)) => {
                    (self.handle_for_slot(self.node_slots[&origin]), Some(pseudo))
                }
                None => (self.handle_for_slot(index), None),
            },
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
        // One that opened and closed again before a style change event looked
        // at it starts a new transition.
        let known = |leaving: &LeavingElement| leaving.element == element;
        if let Some(index) = self.top_layer_exits.iter().position(known) {
            if let Stage::Overlay(clock) = self.top_layer_exits.remove(index).stage {
                self.animations.remove(&clock);
            }
        }
        self.top_layer_exits.push(LeavingElement {
            element,
            stage: Stage::Closed,
        });
    }

    /// These nodes left the document. Those that still leave the top layer
    /// are out of it at once (HTML Standard, "remove an element from the top
    /// layer immediately", in the removing steps of dialogs and popovers).
    pub(crate) fn forget_leaving_elements(&mut self, handles: &[NodeHandle]) {
        let (gone, left): (Vec<_>, Vec<_>) = std::mem::take(&mut self.top_layer_exits)
            .into_iter()
            .partition(|leaving| handles.contains(&leaving.element));
        self.top_layer_exits = left;
        for leaving in &gone {
            if let Stage::Overlay(clock) = leaving.stage {
                self.animations.remove(&clock);
            }
        }
        if !gone.is_empty() {
            self.note_top_layer_boxes_change();
        }
    }

    /// The elements that are drawn in the top layer after they left it.
    pub(crate) fn leaving_top_layer(&self) -> impl Iterator<Item = NodeHandle> + '_ {
        self.top_layer_exits
            .iter()
            .filter(|leaving| !matches!(leaving.stage, Stage::Page))
            .map(|leaving| leaving.element)
    }

    /// Whether a transition of `overlay` keeps `element` in the top layer
    /// after it closed; its backdrop stays with it.
    pub(crate) fn is_held_by_overlay(&self, element: NodeHandle) -> bool {
        self.top_layer_exits
            .iter()
            .any(|leaving| leaving.element == element && matches!(leaving.stage, Stage::Overlay(_)))
    }

    /// Whether `handle` is in a popover or modal dialog that closed and is
    /// still drawn. The pointer goes through it (`visual-effects-v1`,
    /// `popovers`), but not through one that is open again.
    pub(crate) fn leaves_top_layer(&self, handle: NodeHandle) -> bool {
        self.top_layer_exits.iter().any(|leaving| {
            self.subtree_contains(leaving.element, handle)
                && !self.is_in_top_layer(leaving.element)
                && !self.is_dialog_open(leaving.element).unwrap_or(false)
        })
    }

    fn is_in_top_layer(&self, element: NodeHandle) -> bool {
        self.top_layer().contains(&element) || self.is_popover_showing(element).unwrap_or(false)
    }

    /// Start the `overlay` transitions of the elements that left the top
    /// layer, and let go of those whose transitions are over.
    pub(crate) fn settle_top_layer_exits(&mut self) -> Result<(), EngineError> {
        let mut moved = false;
        for leaving in std::mem::take(&mut self.top_layer_exits) {
            let stage = self.next_exit_stage(&leaving)?;
            if let Stage::Overlay(clock) = leaving.stage {
                if !matches!(stage, Some(Stage::Overlay(_))) {
                    self.animations.remove(&clock);
                }
            }
            moved |=
                !matches!(leaving.stage, Stage::Page) && !matches!(stage, Some(Stage::Overlay(_)));
            if let Some(stage) = stage {
                self.top_layer_exits.push(LeavingElement {
                    element: leaving.element,
                    stage,
                });
            }
        }
        if moved {
            self.note_top_layer_boxes_change();
        }
        Ok(())
    }

    /// Where `leaving` is drawn from now on. `None` when it is not drawn, or
    /// when it is open again.
    fn next_exit_stage(&mut self, leaving: &LeavingElement) -> Result<Option<Stage>, EngineError> {
        let element = leaving.element;
        let Ok(node) = self.resolve(element) else {
            return Ok(None);
        };
        if self.is_in_top_layer(element)
            || !self.node_is_connected(node)
            || !self.css_ancestors_rendered(node)
        {
            return Ok(None);
        }
        let style = self.document.node(node).computed_style();
        if style.display == Display::None {
            return Ok(None);
        }
        let clock = match leaving.stage {
            Stage::Closed => match overlay_transition(style) {
                Some((delay_ms, duration_ms)) => Some(self.insert_css_effect(
                    element,
                    PropertyKeyframes::clock(),
                    AnimationOptions {
                        delay_ms,
                        duration_ms,
                        fill: FillMode::Backwards,
                        ..AnimationOptions::default()
                    },
                    CssEffect::silent_transition(),
                )?),
                None => None,
            },
            Stage::Overlay(clock) => Some(clock).filter(|clock| {
                let effect = self.animations.get(clock);
                effect.is_some_and(|effect| !effect.ended)
            }),
            Stage::Page => None,
        };
        if let Some(clock) = clock {
            return Ok(Some(Stage::Overlay(clock)));
        }
        let after = self.css_after_change(node)?;
        Ok(after
            .is_some_and(|after| after.display == Display::None)
            .then_some(Stage::Page))
    }
}

#[cfg(test)]
mod tests {
    use div_dom::ElementTag;
    use div_geometry::ViewportMetrics;
    use div_style::stylesheet::StyleSheet;

    use super::*;

    #[test]
    fn a_popover_toggled_between_frames_leaves_no_effect_behind() {
        let viewport = ViewportMetrics::from_logical_size(400.0, 400.0, 1.0).unwrap();
        let mut engine = Engine::new(viewport).unwrap();
        let (sheet, report) = StyleSheet::from_css(
            "div { display: block; \
             transition: overlay 100ms allow-discrete, display 100ms allow-discrete }",
        );
        assert!(report.is_empty(), "{report:?}");
        engine.adopt_style_sheet(&sheet).unwrap();
        let popover = engine.create_native_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), popover).unwrap();
        engine.set_attribute(popover, "popover", "manual").unwrap();
        let frame = |engine: &mut Engine, time| {
            engine.set_animation_time(time).unwrap();
            engine.update().unwrap();
        };
        engine.enter_popover(popover, None, None).unwrap();
        frame(&mut engine, 0.0);
        engine.leave_popover(popover);
        frame(&mut engine, 10.0);
        assert_eq!(engine.animations.keys().count(), 1);
        engine.enter_popover(popover, None, None).unwrap();
        engine.leave_popover(popover);
        frame(&mut engine, 20.0);
        assert_eq!(engine.animations.keys().count(), 1);
        frame(&mut engine, 500.0);
        frame(&mut engine, 510.0);
        assert_eq!(engine.animations.keys().count(), 0);
    }

    /// A menu with an anchor makes the engine place the top layer again before
    /// it looks at what has left it.
    #[test]
    fn a_popover_removed_while_it_leaves_is_out_of_the_top_layer() {
        let viewport = ViewportMetrics::from_logical_size(400.0, 400.0, 1.0).unwrap();
        let mut engine = Engine::new(viewport).unwrap();
        let (sheet, report) = StyleSheet::from_css(
            "div { display: block; \
             transition: overlay 100ms allow-discrete, display 100ms allow-discrete } \
             #button { anchor-name: --button; height: 10px } \
             #menu { position: absolute; position-anchor: --button; top: anchor(bottom) }",
        );
        assert!(report.is_empty(), "{report:?}");
        engine.adopt_style_sheet(&sheet).unwrap();
        let root = engine.root();
        let mut time = 0.0;
        let mut frame = |engine: &mut Engine| {
            time += 10.0;
            engine.set_animation_time(time).unwrap();
            engine.update().unwrap();
        };
        for frames_between in 0..3 {
            let page = engine.create_native_element(ElementTag::Div).unwrap();
            for id in ["button", "menu"] {
                let element = engine.create_native_element(ElementTag::Div).unwrap();
                engine.set_attribute(element, "id", id).unwrap();
                engine.append_child(page, element).unwrap();
            }
            let popover = engine.create_native_element(ElementTag::Div).unwrap();
            engine.set_attribute(popover, "popover", "manual").unwrap();
            engine.append_child(page, popover).unwrap();
            engine.append_child(root, page).unwrap();
            engine.enter_popover(popover, None, None).unwrap();
            frame(&mut engine);
            engine.leave_popover(popover);
            for _ in 0..frames_between {
                frame(&mut engine);
            }
            engine.remove(page).unwrap();
            assert!(engine.rendering_top_layer().is_empty());
            frame(&mut engine);
            assert_eq!(engine.animations.keys().count(), 0);
        }
    }
}
