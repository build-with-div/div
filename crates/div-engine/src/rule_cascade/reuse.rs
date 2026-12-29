//! Reuse the result of resolving a rule sequence. Matching still runs for
//! each node, as do all adjustments that read that node or its ancestors.
use super::{Cascaded, Matched, StyleChange};
use crate::{Engine, EngineError};
use div_dom::NodeId;
use div_geometry::RasterConfiguration;
use div_style::{AuthoredStyleDeclarations, CanonicalStyleFields, ComputedStyle};
use std::{borrow::Cow, cell::RefCell, collections::HashMap, sync::Arc};

const LIMIT: usize = 512;

// Addresses only index the maps. Each entry keeps the corresponding
// allocations alive, and writing to a shared style detaches its fields.
fn address(style: &ComputedStyle) -> usize {
    std::ptr::from_ref(&**style) as usize
}

#[derive(Default)]
pub(super) struct Reuse {
    bases: RefCell<HashMap<Key, Arc<Base>>>,
    pseudos: RefCell<HashMap<usize, Carried>>,
    changes: RefCell<HashMap<(usize, usize), Change>>,
}

impl Reuse {
    // Rebuilding sheets and evaluating media both re-register properties.
    pub(super) fn clear(&mut self) {
        self.bases.get_mut().clear();
        self.pseudos.get_mut().clear();
    }
}

#[derive(PartialEq, Eq, Hash)]
struct Key {
    parent: usize,
    source: usize,
    control: bool,
    rules: Vec<Matched>,
    // Distinguish common inline colors and lengths such as row offsets.
    // Full declaration equality below decides whether a bucket can be used.
    inline: Option<[u32; 4]>,
}

#[derive(PartialEq)]
struct Context {
    viewport: (f32, f32),
    raster: RasterConfiguration,
    scale: f64,
    zoom: f64,
    dark: bool,
    browser: bool,
    fonts: u64,
    root_font: f32,
    root: usize,
}

pub(crate) struct Base {
    _parent: ComputedStyle,
    _source: ComputedStyle,
    _root: ComputedStyle,
    context: Context,
    authored: AuthoredStyleDeclarations,
    attribute: Option<Box<super::StyleAttribute>>,
    author_frame: bool,
    declarations: AuthoredStyleDeclarations,
    important: CanonicalStyleFields,
    pub(crate) style: ComputedStyle,
}

impl Base {
    pub(crate) fn cascade(&self) -> Cascaded<'_> {
        Cascaded {
            declarations: Cow::Borrowed(&self.declarations),
            important: self.important,
            author_frame: self.author_frame,
        }
    }
}

struct Change {
    _old: ComputedStyle,
    _new: ComputedStyle,
    viewport: (f32, f32),
    change: StyleChange,
}

impl Engine {
    pub(super) fn shared_change(&self, old: &ComputedStyle, new: &ComputedStyle) -> StyleChange {
        if div_dom::one_allocation(old, new) {
            return StyleChange::None;
        }
        let key = (address(old), address(new));
        let viewport = self.css_viewport();
        let changes = &self.rule_set.reuse.changes;
        if let Some(hit) = changes
            .borrow()
            .get(&key)
            .filter(|hit| hit.viewport == viewport)
        {
            return hit.change.clone();
        }
        let change = if placeholder_ink(old, new) {
            StyleChange::Ink
        } else {
            self.style_change(old, new)
        };
        let mut map = changes.borrow_mut();
        if map.len() >= LIMIT {
            map.clear();
        }
        map.insert(
            key,
            Change {
                _old: old.clone(),
                _new: new.clone(),
                viewport,
                change: change.clone(),
            },
        );
        change
    }

    pub(super) fn single_restyle_leaf(&self, node: NodeId) -> bool {
        node != self.rem_root()
            && self.document.children(node).next().is_none()
            && self.owned_buttons(node).is_empty()
    }

    pub(crate) fn shared_base(
        &self,
        index: u32,
        node: NodeId,
        parent: &ComputedStyle,
        root_font: f32,
    ) -> Result<Option<Arc<Base>>, EngineError> {
        let slot = &self.slots[index as usize];
        if node == self.rem_root()
            || slot.native_source.is_snapshot()
            || self.document.node(node).namespace != div_dom::Namespace::Html
            || !slot.presentational_hints.is_empty()
            || slot.animation_base_style.is_some()
            || self.printing.is_some()
            || self.user_palette().is_some()
            || self.position_try_rule(node).is_some()
            || self.html_hints(node)?.is_some()
        {
            return Ok(None);
        }
        let source = slot.native_source.style();
        let root = self.document.node(self.rem_root()).computed_style();
        let key = Key {
            parent: address(parent),
            source: address(source),
            control: self.controls.contains_key(&index),
            inline: (!slot.authored.is_empty() || slot.style_attribute.is_some()).then(|| {
                slot.authored
                    .contributions()
                    .iter()
                    .find_map(|one| match one.value() {
                        div_style::StyleValue::Color(c) => {
                            Some([c.r, c.g, c.b, c.a].map(f32::to_bits))
                        }
                        div_style::StyleValue::Length(div_style::LengthValue::Computed(length)) => {
                            Some([
                                one.property() as u32,
                                length.value().to_bits(),
                                length.calc_offset().to_bits(),
                                0,
                            ])
                        }
                        _ => None,
                    })
                    .unwrap_or_default()
            }),
            rules: if self.rule_set.is_empty() {
                Vec::new()
            } else {
                let (handle, pseudo) = match self.generated_box(node) {
                    Some((origin, pseudo)) => {
                        (self.handle_for_slot(self.node_slots[&origin]), Some(pseudo))
                    }
                    None => (self.handle_for_slot(index), None),
                };
                self.matched_rules(handle, pseudo, false)?
            },
        };
        let context = Context {
            viewport: self.css_viewport(),
            raster: self.raster_configuration,
            scale: self.viewport.device_scale_factor(),
            zoom: self.document.zoom(),
            dark: self.prefers_dark_boxes(),
            browser: self.browser_defaults(),
            fonts: self.font_collection().generation(),
            root_font,
            root: address(root),
        };
        let bases = &self.rule_set.reuse.bases;
        if let Some(hit) = bases.borrow().get(&key).filter(|hit| {
            let declarations = |a: &super::StyleAttribute, b: &super::StyleAttribute| {
                a.normal == b.normal && a.important == b.important
            };
            hit.context == context
                && hit.authored == slot.authored
                && match (&hit.attribute, &slot.style_attribute) {
                    (None, None) => true,
                    (Some(a), Some(b)) => declarations(a, b),
                    _ => false,
                }
        }) {
            // Container length tracking is sticky for the life of the rule
            // table. Image usage, in contrast, is collected repeatedly.
            self.want_css_images(&hit.style);
            return Ok(Some(hit.clone()));
        }
        // With no sheet or attribute the slot already holds the live
        // field masks. Folding it as a fresh declaration block would
        // restore removed longhands of partially overridden shorthands.
        let cascade = if self.rule_set.is_empty() && slot.style_attribute.is_none() {
            self.cascaded_declarations(index)?
        } else {
            self.cascade_matched(index, &key.rules)?
        };
        let mut style = source.clone();
        style.set_raster_context(context.raster, context.scale);
        style.inherit_properties_from(parent);
        let style = self.resolve_native_declarations(
            style,
            &cascade.declarations,
            parent,
            root_font,
            context.viewport,
            false,
        )?;
        let entry = Arc::new(Base {
            _parent: parent.clone(),
            _source: source.clone(),
            _root: root.clone(),
            context,
            authored: slot.authored.clone(),
            attribute: slot.style_attribute.clone(),
            author_frame: cascade.author_frame,
            declarations: cascade.declarations.into_owned(),
            important: cascade.important,
            style,
        });
        let mut map = bases.borrow_mut();
        if map.len() >= LIMIT {
            map.clear();
        }
        map.insert(key, entry.clone());
        Ok(Some(entry))
    }
}

// A placeholder can inherit the new color, including through currentColor.
// Its geometry is still valid only when both changes are confined to ink.
fn placeholder_ink(old: &ComputedStyle, new: &ComputedStyle) -> bool {
    use crate::ink_changes::differ_in_ink;
    let (Some(before), Some(after)) = (&old.placeholder_style, &new.placeholder_style) else {
        return false;
    };
    if div_dom::same_style(before, after) || !differ_in_ink(before, after) {
        return false;
    }
    let mut copy = old.clone();
    copy.update_derived(|fields| fields.placeholder_style = new.placeholder_style.clone());
    differ_in_ink(&copy, new)
}

// Each base belongs to exactly one resolution context. The adjustments
// after the cascade and the rules of the pseudos can still vary by node.
struct Carried {
    _base: Arc<Base>,
    origin: ComputedStyle,
    rules: [Vec<Matched>; 4],
    style: ComputedStyle,
}

impl Engine {
    pub(crate) fn shared_pseudos(
        &self,
        index: u32,
        origin: ComputedStyle,
        root_font: f32,
        viewport: (f32, f32),
        base: Option<&Arc<Base>>,
    ) -> Result<ComputedStyle, EngineError> {
        use crate::generated_boxes::CARRIED;
        let Some(base) = base.filter(|_| {
            self.slots[index as usize]
                .authored_pseudo
                .iter()
                .all(Option::is_none)
        }) else {
            return self.resolve_authored_pseudo_styles(index, origin, root_font, viewport);
        };
        let mut rules: [Vec<Matched>; 4] = Default::default();
        for (target, pseudo) in CARRIED.into_iter().enumerate() {
            if self.rule_set.styles_pseudo_element(pseudo) {
                rules[target] =
                    self.matched_rules(self.handle_for_slot(index), Some(pseudo), false)?;
            }
        }
        if rules.iter().all(Vec::is_empty) {
            return Ok(origin);
        }
        let key = Arc::as_ptr(base) as usize;
        let cache = &self.rule_set.reuse.pseudos;
        if let Some(hit) = cache
            .borrow()
            .get(&key)
            .filter(|hit| hit.rules == rules && div_dom::same_style(&hit.origin, &origin))
        {
            let style = &hit.style;
            for (matched, pseudo) in rules.iter().zip([
                &style.first_line_style,
                &style.first_letter_style,
                &style.marker_style,
                &style.placeholder_style,
            ]) {
                if !matched.is_empty() {
                    if let Some(pseudo) = pseudo {
                        self.want_css_images(pseudo);
                    }
                }
            }
            return Ok(style.clone());
        }
        let style =
            self.resolve_authored_pseudo_styles(index, origin.clone(), root_font, viewport)?;
        let mut map = cache.borrow_mut();
        if map.len() >= LIMIT {
            map.clear();
        }
        map.insert(
            key,
            Carried {
                _base: base.clone(),
                origin,
                rules,
                style: style.clone(),
            },
        );
        Ok(style)
    }
}
