//! Run-time writes of an element's own declarations as one step (RFC 0014
//! step 5): custom properties, CSS-wide keywords, `var()` and whole blocks.
//!
//! A write stages every declaration, resolves the cascade once and then
//! marks only what the new computed styles changed. Writing 60 theme tokens
//! on one element is therefore one restyle of its subtree, and elements that
//! use none of them are not painted or laid out again.

use crate::custom_properties::is_cascade_value;
use crate::ink_changes::hover_follows_change;
use crate::rule_cascade::StyleAttribute;
use crate::{Engine, EngineError, NodeHandle};
use div_dom::NodeId;
use div_style::{
    AuthoredStyleDeclarations, ComputedStyle, InvalidationClass, Style, StyleProperty,
};

impl Engine {
    /// Set `style`'s declarations on the element, in order: standard ones,
    /// CSS-wide keywords, values with `var()` and custom properties. All of
    /// them apply, or none and an error. Returns whether anything changed.
    pub fn apply_style(&mut self, handle: NodeHandle, style: &Style) -> Result<bool, EngineError> {
        let node = self.resolve(handle)?;
        let mut candidate = self.slots[handle.index as usize].authored.editable();
        let mut written = Vec::new();
        for declaration in style.declarations() {
            if !is_cascade_value(&declaration.value)
                && !div_style::value_matches_property(declaration.property, &declaration.value)
            {
                return Err(EngineError::PropertyType {
                    property: declaration.property,
                });
            }
            if candidate
                .try_set_validated(declaration.property, declaration.value.clone())
                .map_err(|_| EngineError::AllocationFailure)?
            {
                written.push(declaration.property);
            }
        }
        let mut custom = false;
        for declaration in style.custom_declarations() {
            custom |= candidate
                .try_set_custom(declaration.clone())
                .map_err(|_| EngineError::AllocationFailure)?;
        }
        let properties: Vec<_> = style.declarations().iter().map(|d| d.property).collect();
        let names: Vec<_> = style
            .custom_declarations()
            .iter()
            .map(|declaration| declaration.name().as_str())
            .collect();
        let attribute = self.style_attribute_without(handle, &properties, &names);
        if attribute.is_some() {
            // An unchanged own value can apply now.
            written = properties;
            custom |= !names.is_empty();
        }
        if written.is_empty() && !custom {
            return Ok(false);
        }
        self.replace_authored(handle, node, candidate, attribute, &written, custom)?;
        Ok(true)
    }

    /// Remove the element's declaration of a custom property, its `style`
    /// attribute's included. The name includes the leading `--`. Returns
    /// false if there was none.
    pub fn remove_custom_property(
        &mut self,
        handle: NodeHandle,
        name: &str,
    ) -> Result<bool, EngineError> {
        self.remove_declarations(handle, &[], &[name])
    }

    /// Remove the element's declarations of `properties` and of the custom
    /// properties `custom`, its `style` attribute's included, as one step.
    pub fn remove_declarations(
        &mut self,
        handle: NodeHandle,
        properties: &[StyleProperty],
        custom: &[&str],
    ) -> Result<bool, EngineError> {
        let node = self.resolve(handle)?;
        let mut candidate = self.slots[handle.index as usize].authored.editable();
        let mut removed = Vec::new();
        for &property in properties {
            if candidate.remove(property) {
                removed.push(property);
            }
        }
        let mut custom_removed = false;
        for name in custom {
            custom_removed |= candidate.remove_custom(name);
        }
        let attribute = self.style_attribute_without(handle, properties, custom);
        if attribute.is_some() {
            removed = properties.to_vec();
            custom_removed |= !custom.is_empty();
        }
        if removed.is_empty() && !custom_removed {
            return Ok(false);
        }
        self.replace_authored(handle, node, candidate, attribute, &removed, custom_removed)?;
        Ok(true)
    }

    fn replace_authored(
        &mut self,
        handle: NodeHandle,
        node: NodeId,
        candidate: AuthoredStyleDeclarations,
        attribute: Option<std::sync::Arc<StyleAttribute>>,
        written: &[StyleProperty],
        custom: bool,
    ) -> Result<(), EngineError> {
        let previous = self.replace_inline_block(handle, candidate, attribute);
        if self.styles_wait(node) {
            return Ok(());
        }
        let updates = match self.prepare_native_cascade(node) {
            Ok(updates) => updates,
            Err(error) => {
                self.restore_inline_block(handle, previous);
                return Err(error);
            }
        };
        let viewport = self.css_viewport();
        let mut changes = Vec::new();
        let mut hover_moves = false;
        for update in updates.iter() {
            hover_moves |= hover_follows_change(update.old_style(self), &update.style);
            if update.node == node {
                changes.extend(
                    written
                        .iter()
                        .filter(|&&property| {
                            property != StyleProperty::Transform
                                || div_style::value_from_computed(update.old_style(self), property)
                                    != div_style::value_from_computed(&update.style, property)
                        })
                        .map(|property| (property.metadata().invalidation, node)),
                );
            }
            if custom {
                changes.extend(
                    computed_change(update.old_style(self), &update.style, viewport)
                        .map(|class| (class, update.node)),
                );
            }
        }
        self.publish_prepared_native_cascade(updates);
        if hover_moves {
            self.scroll_motion.moved += 1;
        }
        self.dirty.hit_test |= !changes.is_empty();
        for (class, node) in changes {
            self.mark_dirty_node(class, node);
        }
        Ok(())
    }
}

/// What a change from `old` to `new` invalidates, or `None` when only the
/// custom properties differ. A change of painted properties only, which
/// accounts for the whole difference, repaints; any other change (a size, or
/// a pseudo-element's style) invalidates the subtree.
fn computed_change(
    old: &ComputedStyle,
    new: &ComputedStyle,
    viewport: (f32, f32),
) -> Option<InvalidationClass> {
    let mut probe = old.clone();
    let custom = new.custom_properties.clone();
    probe.update_derived(|fields| fields.custom_properties = custom);
    if probe == *new {
        return None;
    }
    let mut strongest = InvalidationClass::Composite;
    for property in (1..).map_while(StyleProperty::from_u16) {
        let value = div_style::value_from_computed(new, property);
        if value == div_style::value_from_computed(old, property) {
            continue;
        }
        strongest = strongest.max(property.metadata().invalidation);
        if strongest > InvalidationClass::Paint
            || div_style::apply_to_computed(&mut probe, property, &value, viewport).is_err()
        {
            return Some(InvalidationClass::Subtree);
        }
    }
    probe.resolve_current_color_dependencies();
    if probe == *new {
        Some(strongest)
    } else {
        Some(InvalidationClass::Subtree)
    }
}
