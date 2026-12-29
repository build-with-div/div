//! A filled effect can keep the same transform or opacity long after its
//! active interval ends. Carry the interval separately from the CSS value.

use super::{CascadeUpdate, Engine};
use div_style::{AnimationPhase, ComputedStyle, InvalidationClass, StyleProperty as P};

impl Engine {
    pub(super) fn note_raster_effect(&self, index: u32, property: P, style: &mut ComputedStyle) {
        let moves = matches!(property, P::Transform | P::Translate | P::Rotate | P::Scale);
        if !moves && property != P::Opacity {
            return;
        }
        let active = self
            .animations
            .for_target(self.handle_for_slot(index))
            .any(|(_, effect)| {
                effect.last_phase == Some(AnimationPhase::Active)
                    && !effect.ended
                    && effect.keyframes.effect_properties().contains(&property)
            });
        if active {
            style.update_derived(|s| {
                if moves {
                    s.active_transform_animation = true;
                } else {
                    s.active_opacity_animation = true;
                }
            });
        }
    }

    pub(super) fn invalidate_raster_effects(&mut self, update: &CascadeUpdate) {
        let old = update.old_style(self);
        if old.active_transform_animation != update.style.active_transform_animation
            || old.active_opacity_animation != update.style.active_opacity_animation
        {
            self.mark_dirty_node(InvalidationClass::Paint, update.node);
        }
    }
}
