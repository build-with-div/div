//! Reuse the result of resolving a rule sequence. Matching still runs for
//! each node, as do all adjustments that read that node or its ancestors.
use super::{Cascaded, Matched, StyleChange};
use crate::{Engine, EngineError};
use div_dom::NodeId;
use div_geometry::RasterConfiguration;
use div_style::{AuthoredStyleDeclarations, CanonicalStyleFields, ComputedStyle};
use std::{
    borrow::Cow,
    cell::{Cell, RefCell},
    collections::HashMap,
    sync::{Arc, LazyLock, Weak},
};

mod inline;

const LIMIT: usize = 512;
// Consecutive nodes often make the same transition. Keep a short
// history, since each distinct pair can pin two complete styles.
const CHANGE_LIMIT: usize = 64;

// Addresses only index the maps. Each entry keeps the corresponding
// allocations alive, and writing to a shared style detaches its fields.
fn address(style: &ComputedStyle) -> usize {
    std::ptr::from_ref(&**style) as usize
}

#[derive(Default)]
pub(super) struct Reuse {
    // Declaration blocks do not depend on the adopted sheets. The index
    // keeps no declarations alive after their last owner has gone.
    attributes: HashMap<Box<str>, Weak<super::StyleAttribute>>,
    blocks: HashMap<u64, Weak<AuthoredStyleDeclarations>>,
    values: div_style::SharedDeclarationValues,
    bases: RefCell<HashMap<Key, Memo>>,
    last_prune: Cell<u64>,
    pseudos: RefCell<HashMap<usize, Carried>>,
    changes: RefCell<HashMap<(usize, usize), Change>>,
}

/// Immutable declarations owned by a node. Most nodes have none. Every
/// edit starts with a private candidate, committed only after validation.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct StoredDeclarations(Option<Arc<AuthoredStyleDeclarations>>);

impl std::ops::Deref for StoredDeclarations {
    type Target = AuthoredStyleDeclarations;

    fn deref(&self) -> &Self::Target {
        static EMPTY: LazyLock<AuthoredStyleDeclarations> = LazyLock::new(Default::default);
        self.0.as_deref().unwrap_or(&EMPTY)
    }
}

impl StoredDeclarations {
    pub(crate) const EMPTY: Self = Self(None);

    pub(crate) fn editable(&self) -> AuthoredStyleDeclarations {
        (**self).clone()
    }
}

impl Reuse {
    // Parsing a style attribute reads only its source. Use the exact
    // text, including dropped declarations. Keep short keys for at most
    // one small group of repeated attributes. Edited copies never go in.
    pub(super) fn attribute(
        &mut self,
        text: &str,
    ) -> Result<Arc<super::StyleAttribute>, EngineError> {
        if text.len() > 1024 {
            return super::StyleAttribute::parse(text, &mut self.values).map(Arc::new);
        }
        if let Some(shared) = self.attributes.get(text).and_then(Weak::upgrade) {
            return Ok(shared);
        }
        let parsed = Arc::new(super::StyleAttribute::parse(text, &mut self.values)?);
        if self.attributes.len() >= 128 {
            self.attributes.clear();
        }
        self.attributes.insert(text.into(), Arc::downgrade(&parsed));
        Ok(parsed)
    }

    pub(super) fn store(&mut self, block: AuthoredStyleDeclarations) -> StoredDeclarations {
        let Some(hash) = inline::bucket(&block, None) else {
            // The cascade can carry other declarations even with no
            // winning properties of its own.
            return if block.user_agent().is_none() && block.kept().is_none() {
                StoredDeclarations::default()
            } else {
                StoredDeclarations(Some(Arc::new(block)))
            };
        };
        // Buckets omit some values, custom properties and shorthand masks.
        // Only the whole ordered declaration block can establish equality.
        if let Some(existing) = self.blocks.get(&hash).and_then(Weak::upgrade) {
            if *existing == block {
                return StoredDeclarations(Some(existing));
            }
        }
        let block = Arc::new(block);
        if self.blocks.len() >= LIMIT {
            self.blocks.clear();
        }
        self.blocks.insert(hash, Arc::downgrade(&block));
        StoredDeclarations(Some(block))
    }

    // Rebuilding sheets and evaluating media both re-register properties.
    pub(super) fn clear(&mut self) {
        self.bases.get_mut().clear();
        self.last_prune.set(0);
        self.pseudos.get_mut().clear();
    }
}

impl super::RuleSet {
    pub(crate) fn inline_values(&mut self) -> &mut div_style::SharedDeclarationValues {
        &mut self.reuse.values
    }

    // After a large subtree disappears, cached cascade results can be
    // the last owners of its styles and parsed declarations. The weak
    // indexes still serve the nodes that remain.
    pub(crate) fn discard_previous_styles(&mut self) {
        self.reuse.clear();
        self.reuse.changes.get_mut().clear();
        self.reuse.values = Default::default();
        self.reuse.blocks.retain(|_, v| v.strong_count() != 0);
        self.reuse.attributes.retain(|_, v| v.strong_count() != 0);
    }
}

#[derive(PartialEq, Eq, Hash)]
struct Key {
    parent: usize,
    source: usize,
    snapshot: bool,
    control: bool,
    rules: Vec<Matched>,
    // Distinguish common inline colors and lengths such as row offsets.
    // Full declaration equality below decides whether a bucket can be used.
    inline: Option<u64>,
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

// A retained cascade can own a full computed style and the rest of
// the declarations for a row that is no longer in the document.
struct Memo {
    base: Arc<Base>,
    layout: Cell<u64>,
}

pub(crate) struct Base {
    _parent: ComputedStyle,
    _source: ComputedStyle,
    _root: ComputedStyle,
    context: Context,
    authored: StoredDeclarations,
    attribute: Option<Arc<super::StyleAttribute>>,
    author_frame: bool,
    // The cascade often returns the inline block unchanged, even with
    // sheets present. Retain a separate copy only if the blocks differ.
    declarations: Option<AuthoredStyleDeclarations>,
    important: CanonicalStyleFields,
    pub(crate) style: ComputedStyle,
}

fn inline_block<'a>(
    authored: &'a StoredDeclarations,
    attribute: Option<&'a super::StyleAttribute>,
) -> &'a AuthoredStyleDeclarations {
    attribute.map_or(authored, |attr| &attr.normal)
}

impl Base {
    pub(crate) fn cascade(&self) -> Cascaded<'_> {
        let block = self
            .declarations
            .as_ref()
            .unwrap_or_else(|| inline_block(&self.authored, self.attribute.as_deref()));
        Cascaded {
            declarations: Cow::Borrowed(block),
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
        if map.len() >= CHANGE_LIMIT {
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
            || self.document.node(node).namespace != div_dom::Namespace::Html
            || !slot.presentational_hints.is_empty()
            || self.printing.is_some()
            || self.user_palette().is_some()
            || self.position_try_rule(node).is_some()
            || self.html_hints(node)?.is_some()
        {
            return Ok(None);
        }
        // Only the unanimated cascade is shared. The caller samples
        // each target's effects against this base and checks the
        // resulting style again before sharing any pseudo styles.
        let source = slot.native_source.style();
        let root = self.document.node(self.rem_root()).computed_style();
        let key = Key {
            parent: address(parent),
            source: address(source),
            snapshot: slot.native_source.is_snapshot(),
            control: self.controls.contains_key(&index),
            inline: inline::bucket(&slot.authored, slot.style_attribute.as_deref()),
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
        if let Some(memo) = bases.borrow().get(&key).filter(|memo| {
            let hit = &memo.base;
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
            memo.layout.set(self.stats.layouts);
            self.want_css_images(&memo.base.style);
            return Ok(Some(memo.base.clone()));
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
        // A snapshot freezes inherited values. Explicit declarations can
        // still read the parent, so its identity remains part of the key.
        if !key.snapshot {
            style.inherit_properties_from(parent);
        }
        let style = self.resolve_native_declarations(
            style,
            &cascade.declarations,
            parent,
            root_font,
            context.viewport,
            false,
        )?;
        let inline = inline_block(&slot.authored, slot.style_attribute.as_deref());
        let declarations =
            if std::ptr::eq(inline, &*cascade.declarations) || inline == &*cascade.declarations {
                None
            } else {
                let mut block = cascade.declarations.into_owned();
                block.shrink_to_fit();
                Some(block)
            };
        let entry = Arc::new(Base {
            _parent: parent.clone(),
            _source: source.clone(),
            _root: root.clone(),
            context,
            authored: slot.authored.clone(),
            attribute: slot.style_attribute.clone(),
            author_frame: cascade.author_frame,
            declarations,
            important: cascade.important,
            style,
        });
        let mut map = bases.borrow_mut();
        // Pseudos are looked up by base address. A displaced base can
        // never serve another lookup, even if the rules match again.
        // Drop its carried styles and the ancestors it keeps alive.
        let pseudos = &self.rule_set.reuse.pseudos;
        // Long lists can replace just a few rows at a time and
        // never hit the cleanup for a page replacement. On a miss,
        // occasionally drop cascades that went unused for several
        // layouts. Skip small tables and amortize each scan over
        // several layouts. The hard limit still covers cases where
        // layout never runs. Eviction only costs a fresh cascade.
        const RECENT: u64 = 4;
        const MINIMUM: usize = 48;
        let now = self.stats.layouts;
        let last = &self.rule_set.reuse.last_prune;
        if map.len() >= MINIMUM && now.saturating_sub(last.get()) >= RECENT {
            last.set(now);
            let mut carried = pseudos.borrow_mut();
            map.retain(|_, memo| {
                if now.saturating_sub(memo.layout.get()) <= RECENT {
                    return true;
                }
                carried.remove(&(Arc::as_ptr(&memo.base) as usize));
                false
            });
        }
        if map.len() >= LIMIT {
            map.clear();
            pseudos.borrow_mut().clear();
        }
        let memo = Memo {
            base: entry.clone(),
            layout: Cell::new(now),
        };
        if let Some(old) = map.insert(key, memo) {
            pseudos
                .borrow_mut()
                .remove(&(Arc::as_ptr(&old.base) as usize));
        }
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
        let Some(base) = base.filter(|_| self.slots[index as usize].authored_pseudo.is_none())
        else {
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

#[cfg(test)]
mod tests {
    use super::*;
    use div_dom::ElementTag;
    use div_geometry::ViewportMetrics;
    use div_style::{Edges, LengthValue, StyleProperty};

    #[test]
    fn the_same_source_can_inherit_or_keep_a_snapshot() {
        use div_style::Color;
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(320., 200., 1.).unwrap()).unwrap();
        let root = engine.root();
        engine
            .set_property(root, StyleProperty::Color, Color::RED.into())
            .unwrap();
        let live = engine.create_native_element(ElementTag::Span).unwrap();
        let frozen = engine.create_native_element(ElementTag::Span).unwrap();
        let source = engine.slots[live.index as usize]
            .native_source
            .style()
            .clone();
        let color = source.color;
        engine.install_derived_style(frozen, source).unwrap();
        for node in [live, frozen] {
            engine.append_child(root, node).unwrap();
        }
        assert!(div_dom::one_allocation(
            engine.slots[live.index as usize].native_source.style(),
            engine.slots[frozen.index as usize].native_source.style(),
        ));
        assert_ne!(color, Color::RED);
        assert_eq!(engine.computed_style(live).unwrap().color, Color::RED);
        assert_eq!(engine.computed_style(frozen).unwrap().color, color);
        engine
            .set_property(root, StyleProperty::Color, Color::GREEN.into())
            .unwrap();
        assert_eq!(engine.computed_style(live).unwrap().color, Color::GREEN);
        assert_eq!(engine.computed_style(frozen).unwrap().color, color);
    }

    #[test]
    fn repeated_declarations_share_until_edited() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(320., 200., 1.).unwrap()).unwrap();
        let a = engine.create_element(ElementTag::Div).unwrap();
        let b = engine.create_element(ElementTag::Div).unwrap();
        for node in [a, b] {
            engine.append_child(engine.root(), node).unwrap();
            engine
                .set_property(node, StyleProperty::Width, LengthValue::px(50.).into())
                .unwrap();
        }
        let original = engine.slots[a.index as usize].authored.clone();
        let live = |engine: &Engine| engine.slots[b.index as usize].authored.clone();
        assert!(std::ptr::eq(&*original, &*live(&engine)));
        let parent = engine.computed_style(engine.root()).unwrap();
        let base = engine
            .shared_base(
                b.index,
                engine.resolve(b).unwrap(),
                parent,
                parent.font_size,
            )
            .unwrap()
            .unwrap();
        assert!(std::ptr::eq(&*base.cascade().declarations, &*original));
        engine
            .set_property(b, StyleProperty::Width, LengthValue::px(10.).into())
            .unwrap();
        assert_ne!(*original, *live(&engine));
        assert_eq!(*original, *engine.slots[a.index as usize].authored);
        engine
            .set_property(b, StyleProperty::Width, LengthValue::px(50.).into())
            .unwrap();
        assert!(std::ptr::eq(&*original, &*live(&engine)));
        assert!(engine.remove_property(b, StyleProperty::Width).unwrap());
        assert!(live(&engine).0.is_none());
        assert!(!engine.slots[a.index as usize].authored.is_empty());
        assert!(std::ptr::eq(&*base.cascade().declarations, &*original));
    }

    #[test]
    fn the_bucket_cannot_restore_a_removed_longhand() {
        let mut reuse = Reuse::default();
        let mut block = AuthoredStyleDeclarations::default();
        block
            .try_set_validated(
                StyleProperty::Margin,
                Edges::all(LengthValue::Em(2.)).into(),
            )
            .unwrap();
        let full = reuse.store(block);
        let mut edited = full.editable();
        assert!(edited.remove(StyleProperty::MarginLeft));
        assert_eq!(inline::bucket(&full, None), inline::bucket(&edited, None));
        let partial = reuse.store(edited.clone());
        assert_eq!(*partial, edited);
        assert_ne!(*partial, *full);
        let weak = Arc::downgrade(partial.0.as_ref().unwrap());
        drop(partial);
        assert!(weak.upgrade().is_none());
        assert_eq!(*reuse.store(edited.clone()), edited);
    }

    #[test]
    fn shared_style_text_keeps_diagnostics_and_detaches_on_write() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(320., 200., 1.).unwrap()).unwrap();
        let a = engine.create_element(ElementTag::Div).unwrap();
        let b = engine.create_element(ElementTag::Div).unwrap();
        let text = "width: 40px !important; colr: red; --tag: 1";
        for node in [a, b] {
            engine.append_child(engine.root(), node).unwrap();
            engine.set_attribute(node, "style", text).unwrap();
        }
        let attr = |engine: &Engine, node: crate::NodeHandle| {
            engine.slots[node.index as usize]
                .style_attribute
                .as_ref()
                .unwrap()
                .clone()
        };
        let original = attr(&engine, a);
        assert!(Arc::ptr_eq(&original, &attr(&engine, b)));
        engine
            .set_property(a, StyleProperty::Width, LengthValue::px(30.).into())
            .unwrap();
        assert_eq!(engine.computed_style(a).unwrap().width.value(), 30.);
        assert_eq!(engine.computed_style(b).unwrap().width.value(), 40.);
        assert!(!Arc::ptr_eq(&original, &attr(&engine, a)));
        assert!(attr(&engine, a).rewritten);
        assert!(!attr(&engine, b).rewritten);
        engine.set_attribute(a, "style", text).unwrap();
        assert!(Arc::ptr_eq(&original, &attr(&engine, a)));
        assert_eq!(engine.computed_style(a).unwrap().width.value(), 40.);
        engine
            .set_attribute(a, "style", text.replace("colr: red", "colr: blue"))
            .unwrap();
        assert_eq!(
            engine.dropped_style_declarations(a).unwrap()[0].text,
            "colr: blue"
        );
        assert_eq!(
            engine.dropped_style_declarations(b).unwrap()[0].text,
            "colr: red"
        );
    }

    #[test]
    fn removing_a_page_releases_the_last_cached_declarations() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(320., 200., 1.).unwrap()).unwrap();
        let page = engine.create_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), page).unwrap();
        let mut attributes = Vec::new();
        for i in 1..=100 {
            let child = engine.create_element(ElementTag::Div).unwrap();
            engine.append_child(page, child).unwrap();
            engine
                .set_attribute(child, "style", format!("width:{i}px"))
                .unwrap();
            let attr = engine.slots[child.index as usize]
                .style_attribute
                .as_ref()
                .unwrap();
            attributes.push(Arc::downgrade(attr));
        }
        engine.scene().unwrap();
        assert!(attributes.iter().all(|w| w.upgrade().is_some()));
        engine.remove(page).unwrap();
        engine.scene().unwrap();
        assert!(attributes.iter().all(|w| w.upgrade().is_none()));
    }

    #[test]
    fn successive_layouts_keep_active_bases_and_release_stale_pseudo_styles() {
        use div_style::stylesheet::StyleSheet;
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(320., 200., 1.).unwrap()).unwrap();
        let (sheet, report) = StyleSheet::from_css("::placeholder { font-size: 2rem }");
        assert!(report.is_empty(), "{report}");
        engine.adopt_style_sheet(&sheet).unwrap();
        let fixed = engine.create_native_element(ElementTag::Div).unwrap();
        let row = engine.create_native_element(ElementTag::Div).unwrap();
        for node in [fixed, row] {
            engine.append_child(engine.root(), node).unwrap();
        }
        engine.set_attribute(fixed, "style", "width:110px").unwrap();
        engine.set_attribute(row, "style", "width:1px").unwrap();
        engine.scene().unwrap();

        let resolve = |engine: &Engine, node: crate::NodeHandle, width: f32| {
            let root = engine.computed_style(engine.root()).unwrap();
            let base = engine
                .shared_base(
                    node.index,
                    engine.resolve(node).unwrap(),
                    root,
                    root.font_size,
                )
                .unwrap()
                .unwrap();
            let style = engine
                .shared_pseudos(
                    node.index,
                    base.style.clone(),
                    root.font_size,
                    engine.css_viewport(),
                    Some(&base),
                )
                .unwrap();
            assert_eq!(style.width.value(), width);
            assert_eq!(
                style.placeholder_style.as_ref().unwrap().font_size,
                2. * root.font_size
            );
            Arc::downgrade(&base)
        };
        let hot = resolve(&engine, fixed, 110.);
        let stale = resolve(&engine, row, 1.);
        for width in 2..=100 {
            engine
                .set_attribute(row, "style", format!("width:{width}px"))
                .unwrap();
            engine.scene().unwrap();
            assert!(hot.ptr_eq(&resolve(&engine, fixed, 110.)));
            resolve(&engine, row, width as f32);
        }
        assert!(stale.upgrade().is_none());
        engine.set_attribute(row, "style", "width:1px").unwrap();
        engine.scene().unwrap();
        assert!(!stale.ptr_eq(&resolve(&engine, row, 1.)));
    }

    #[test]
    fn replacing_a_base_releases_its_carried_styles() {
        use div_style::stylesheet::StyleSheet;
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(320., 200., 1.).unwrap()).unwrap();
        let (sheet, report) = StyleSheet::from_css("::placeholder { font-size: 2rem }");
        assert!(report.is_empty(), "{report}");
        engine.adopt_style_sheet(&sheet).unwrap();
        let node = engine.create_native_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), node).unwrap();
        let parent = engine.computed_style(engine.root()).unwrap();
        let resolve = |size: f32| {
            let base = engine
                .shared_base(node.index, engine.resolve(node).unwrap(), parent, size)
                .unwrap()
                .unwrap();
            let style = engine
                .shared_pseudos(
                    node.index,
                    base.style.clone(),
                    size,
                    engine.css_viewport(),
                    Some(&base),
                )
                .unwrap();
            assert_eq!(
                style.placeholder_style.as_ref().unwrap().font_size,
                2. * size
            );
            Arc::downgrade(&base)
        };
        let first = resolve(17.);
        assert!(first.ptr_eq(&resolve(17.)));
        let second = resolve(21.);
        assert!(first.upgrade().is_none());
        assert!(second.upgrade().is_some());
    }

    #[test]
    fn only_an_unchanged_fold_borrows_the_inline_block() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(320., 200., 1.).unwrap()).unwrap();
        let node = engine.create_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), node).unwrap();
        let base = |engine: &Engine| {
            let parent = engine.computed_style(engine.root()).unwrap();
            engine
                .shared_base(
                    node.index,
                    engine.resolve(node).unwrap(),
                    parent,
                    parent.font_size,
                )
                .unwrap()
                .unwrap()
        };
        engine.set_attribute(node, "style", "width: 30px").unwrap();
        let first = base(&engine);
        assert!(first.declarations.is_none());
        assert!(std::ptr::eq(
            &first.attribute.as_ref().unwrap().normal,
            &*first.cascade().declarations
        ));
        engine
            .set_attribute(node, "style", "width: 30px; height: 40px !important")
            .unwrap();
        let second = base(&engine);
        assert!(second.declarations.is_some());
        assert_eq!(second.cascade().declarations.contributions().len(), 2);
        assert_eq!(first.cascade().declarations.contributions().len(), 1);
    }

    #[test]
    fn validation_tracks_the_property_value_and_last_live_owner() {
        use div_style::StyleValue;
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(320., 200., 1.).unwrap()).unwrap();
        let node = engine.create_element(ElementTag::Div).unwrap();
        let key = StyleProperty::ScrollPaddingTop;
        let valid = StyleValue::Length(LengthValue::px(8.0));
        let held = engine
            .staged_authored_property(node, key, valid.clone())
            .unwrap()
            .unwrap();
        assert!(engine.rule_set.inline_values().repeats(key, &valid));
        for (property, value) in [
            (StyleProperty::Color, valid.clone()),
            (key, StyleValue::Length(LengthValue::px(-2.))),
            (key, StyleValue::Length(LengthValue::px(f32::NAN))),
        ] {
            assert!(!engine.rule_set.inline_values().repeats(property, &value));
            assert!(!div_style::value_matches_property(property, &value));
            assert!(matches!(
                engine.staged_authored_property(node, property, value),
                Err(EngineError::PropertyType { .. })
            ));
        }
        assert!(engine.rule_set.inline_values().repeats(key, &valid));
        let another = engine
            .staged_authored_property(node, key, valid.clone())
            .unwrap()
            .unwrap();
        assert_eq!(held, another);
        drop(held);
        assert!(engine.rule_set.inline_values().repeats(key, &valid));
        drop(another);
        assert!(!engine.rule_set.inline_values().repeats(key, &valid));
    }

    #[test]
    fn a_shared_value_has_independent_field_ownership() {
        let mut reuse = Reuse::default();
        let mut make = |width| {
            let mut block = AuthoredStyleDeclarations::default();
            reuse
                .values
                .try_add(
                    &mut block,
                    StyleProperty::Margin,
                    Edges::all(LengthValue::Em(2.)).into(),
                )
                .unwrap();
            reuse
                .values
                .try_add(
                    &mut block,
                    StyleProperty::Width,
                    LengthValue::px(width).into(),
                )
                .unwrap();
            block
        };
        let full = make(100.);
        let mut changed = make(200.);
        let a = reuse.store(full);
        assert!(changed.remove(StyleProperty::MarginLeft));
        let b = reuse.store(changed);
        let first = &a.contributions()[0];
        let second = &b.contributions()[0];
        assert!(std::ptr::eq(first.value(), second.value()));
        assert_ne!(first.fields(), second.fields());
        assert_ne!(a.contributions()[1].value(), b.contributions()[1].value());
        let mut folded = AuthoredStyleDeclarations::default();
        folded.try_apply_validated(first).unwrap();
        assert!(std::ptr::eq(
            folded.contributions()[0].value(),
            first.value()
        ));
    }

    #[test]
    fn the_attribute_index_releases_its_values() {
        let mut reuse = Reuse::default();
        let text = "height: 6em";
        let first = reuse.attribute(text).unwrap();
        let weak = Arc::downgrade(&first);
        drop(first);
        assert!(weak.upgrade().is_none());
        let again = reuse.attribute(text).unwrap();
        assert!(!again.normal.is_empty());
        let long = " ".repeat(4096) + text;
        assert!(!reuse.attribute(&long).unwrap().normal.is_empty());
        assert_eq!(reuse.attributes.len(), 1);
        for n in 0..1024 {
            let _ = reuse.attribute(&format!("height:{n}px")).unwrap();
        }
        assert!(reuse.attributes.len() <= 128);
        assert!(!again.normal.is_empty());
    }
}
