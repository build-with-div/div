//! Permanent declaration-free source, distinct from effect presentation/cache.
use crate::custom_properties::is_cascade_value;
use crate::{Engine, EngineError};
use div_dom::NodeId;
use div_style::{
    AuthoredStyleDeclarations, CanonicalStyleFields, ComputedStyle, Display, Style, StyleProperty,
    StyleValue,
};
use std::collections::{HashMap, HashSet};

mod raster_effects;

pub(crate) struct CascadeUpdate {
    pub(crate) node: NodeId,
    pub(crate) index: u32,
    /// The style without effects, for a node that keeps one
    /// (`Slot::animation_base_style`).
    pub(crate) base: Option<ComputedStyle>,
    pub(crate) style: ComputedStyle,
    /// [`div_dom::NodeData::svg_declared`].
    pub(crate) svg_declared: u32,
}

/// Keep a single unpublished change on the stack. A subtree still
/// stages all its changes before publication so a failure is atomic.
pub(crate) enum CascadeUpdates {
    One(CascadeUpdate),
    Tree(Vec<CascadeUpdate>),
}

impl CascadeUpdates {
    pub(crate) fn iter(&self) -> std::slice::Iter<'_, CascadeUpdate> {
        match self {
            Self::One(update) => std::slice::from_ref(update).iter(),
            Self::Tree(updates) => updates.iter(),
        }
    }
}

impl IntoIterator for CascadeUpdates {
    type Item = CascadeUpdate;
    type IntoIter =
        std::iter::Chain<std::option::IntoIter<CascadeUpdate>, std::vec::IntoIter<CascadeUpdate>>;

    fn into_iter(self) -> Self::IntoIter {
        let (one, tree) = match self {
            Self::One(update) => (Some(update), Vec::new()),
            Self::Tree(updates) => (None, updates),
        };
        one.into_iter().chain(tree)
    }
}

impl CascadeUpdate {
    /// The style the node has until the update is published.
    pub(crate) fn old_style<'a>(&self, engine: &'a Engine) -> &'a ComputedStyle {
        engine.document.node(self.node).computed_style()
    }
}

#[derive(Clone)]
pub(crate) enum NativeStyleSource {
    /// Constructor/engine inputs inherit through the ordinary native cascade.
    Defaults(ComputedStyle),
    /// An explicitly supplied computed input retains its snapshot policy.
    Snapshot(ComputedStyle),
}

impl NativeStyleSource {
    pub(crate) fn style(&self) -> &ComputedStyle {
        match self {
            Self::Defaults(style) | Self::Snapshot(style) => style,
        }
    }

    pub(crate) fn style_mut(&mut self) -> &mut ComputedStyle {
        match self {
            Self::Defaults(style) | Self::Snapshot(style) => style,
        }
    }

    pub(crate) fn is_snapshot(&self) -> bool {
        matches!(self, Self::Snapshot(_))
    }
}

impl Engine {
    /// Resolve the affected physical and origin-owned dependency closure before
    /// publishing any style. No
    /// callback runs here. A type/reservation error leaves document styles and
    /// effect caches unchanged so source mutators can roll back their input.
    pub(crate) fn publish_native_cascade(&mut self, root: NodeId) -> Result<(), EngineError> {
        if self.styles_wait(root) {
            return Ok(());
        }
        let updates = self.prepare_native_cascade(root)?;
        self.publish_prepared_native_cascade(updates);
        Ok(())
    }

    /// Resolve the same cascade without publishing it. Timeline controls stage
    /// every affected root before committing an instance or any style/events.
    pub(crate) fn prepare_native_cascade(
        &self,
        root: NodeId,
    ) -> Result<CascadeUpdates, EngineError> {
        self.prepare_native_cascade_roots(&[root])
    }

    pub(crate) fn prepare_native_cascade_roots(
        &self,
        roots: &[NodeId],
    ) -> Result<CascadeUpdates, EngineError> {
        self.prepare_native_cascade_nodes(roots, true)
    }

    /// Resolve one element against its parent's published style, without
    /// its descendants. `None` for a node without a slot.
    pub(crate) fn prepare_native_cascade_element(
        &self,
        node: NodeId,
    ) -> Result<Option<CascadeUpdate>, EngineError> {
        Ok(self
            .prepare_native_cascade_nodes(&[node], false)?
            .into_iter()
            .next())
    }

    fn prepare_native_cascade_nodes(
        &self,
        roots: &[NodeId],
        descend: bool,
    ) -> Result<CascadeUpdates, EngineError> {
        let _places = self.sibling_index.keep();
        let _answers = self.tree_answers.keep();
        let initial = ComputedStyle::initial();
        let viewport = self.css_viewport();
        // A single element cannot depend on another staged result.
        // Keep the usual walk for connected subtrees, generated buttons
        // and the root whose font can also affect detached trees.
        let single = match roots {
            [root] => {
                !descend
                    || (*root != self.rem_root()
                        && self.scroll_buttons.directions.is_empty()
                        && self.document.children(*root).next().is_none())
            }
            _ => false,
        };
        let mut first = roots.first().copied();
        let mut pending: Vec<_> = roots.iter().skip(1).rev().copied().collect();
        let mut updates: Vec<CascadeUpdate> = Vec::new();
        let mut staged: HashMap<NodeId, usize> = HashMap::new();
        let mut shared = div_dom::SharedStyles::default();
        let mut visited = HashSet::new();
        while let Some(node) = first.take().or_else(|| pending.pop()) {
            if visited.contains(&node) || self.backdrop_origin(node).is_some() {
                continue;
            }
            if !single {
                visited
                    .try_reserve(1)
                    .map_err(|_| EngineError::AllocationFailure)?;
                visited.insert(node);
            }
            if let Some(index) = self.node_slots.get(&node).copied() {
                let slot = &self.slots[index as usize];
                let parent_node = self
                    .scroll_buttons
                    .bindings
                    .get(&self.handle_for_slot(index))
                    .and_then(|binding| self.resolve(binding.origin).ok())
                    .unwrap_or(self.document.node(node).parent);
                let parent = if parent_node.is_none() {
                    self.root_parent.as_deref().unwrap_or(&initial)
                } else if let Some(position) = staged.get(&parent_node) {
                    &updates[*position].style
                } else {
                    self.document.node(parent_node).computed_style()
                };
                let root_font = if node == self.rem_root() {
                    initial.font_size
                } else if let Some(position) = staged.get(&self.rem_root()) {
                    updates[*position].style.em_size()
                } else {
                    self.document
                        .node(self.rem_root())
                        .computed_style()
                        .em_size()
                };
                let shared_base = self.shared_base(index, node, parent, root_font)?;
                let inherited;
                let mut parent = parent;
                let (cascaded, mut base) = if let Some(entry) = &shared_base {
                    (entry.cascade(), entry.style.clone())
                } else {
                    let mut source = slot.native_source.style().clone();
                    source.set_raster_context(
                        self.raster_configuration,
                        self.viewport.device_scale_factor(),
                    );
                    let mut cascaded = self.cascaded_declarations(index)?;
                    if let Some(rule) = self.position_try_rule(node) {
                        // A fallback's rule goes over the author's declarations
                        // and under the important ones (CSS Anchor Positioning 1,
                        // section 5.2).
                        let important: Vec<_> = cascaded
                            .declarations
                            .contributions()
                            .iter()
                            .filter(|one| one.fields().intersects(cascaded.important))
                            .cloned()
                            .collect();
                        let declarations = cascaded.declarations.to_mut();
                        for contribution in rule.contributions().iter().chain(&important) {
                            declarations
                                .try_set_validated(
                                    contribution.property(),
                                    contribution.value().clone(),
                                )
                                .map_err(|_| EngineError::AllocationFailure)?;
                        }
                    }
                    if !slot.native_source.is_snapshot() {
                        if node == self.rem_root() {
                            inherited = self.root_inherits(&cascaded.declarations, parent);
                            parent = &inherited;
                        }
                        source.inherit_properties_from(parent);
                    }
                    let base = self.resolve_native_declarations(
                        source,
                        &cascaded.declarations,
                        parent,
                        root_font,
                        viewport,
                        node == self.rem_root(),
                    )?;
                    (cascaded, base)
                };
                self.centre_header_cell(node, &cascaded.declarations, parent, &mut base);
                let kept_base = slot.animation_base_style.is_some().then(|| base.clone());
                let mut style = self.compose_css_effects(
                    index, node, base, parent, root_font, viewport, &cascaded,
                )?;
                self.adjust_native_control_style(index, node, &mut style);
                self.set_native_frame(node, cascaded.author_frame, &mut style);
                self.hide_box_without_content(node, &mut style);
                self.blockify(node, &mut style, |ancestor| match staged.get(&ancestor) {
                    Some(position) => updates[*position].style.display,
                    None => self.document.node(ancestor).computed_style().display,
                });
                div_style::decorations::propagate(&mut style, parent);
                self.set_container_axes(node, &mut style, parent);
                self.place_against_anchor(node, &mut style)?;
                // CSS Overflow 3: `visible` or `clip` beside a scrolling value
                // computes to `auto` or `hidden`, so `getComputedStyle` reports
                // the pair layout uses.
                let (overflow_x, overflow_y) = div_layout::computed_overflow_pair(&style);
                if (overflow_x, overflow_y) != (style.overflow_x, style.overflow_y) {
                    style.update_derived(|fields| {
                        fields.overflow_x = overflow_x;
                        fields.overflow_y = overflow_y;
                    });
                }
                let pseudo_root_font = if node == self.rem_root() {
                    style.em_size()
                } else {
                    root_font
                };
                let style = self.shared_pseudos(
                    index,
                    style,
                    pseudo_root_font,
                    viewport,
                    shared_base.as_ref(),
                )?;
                if !single {
                    updates
                        .try_reserve(1)
                        .map_err(|_| EngineError::AllocationFailure)?;
                    staged
                        .try_reserve(1)
                        .map_err(|_| EngineError::AllocationFailure)?;
                    staged.insert(node, updates.len());
                }
                let update = CascadeUpdate {
                    node,
                    index,
                    base: kept_base,
                    // Most nodes keep the style they had.
                    style: (self.document.known_style(&style))
                        .unwrap_or_else(|| shared.share(style)),
                    svg_declared: if self.document.node(node).namespace == div_dom::Namespace::Svg {
                        div_paint::svg_declared_properties(&cascaded.declarations)
                    } else {
                        0
                    },
                };
                if single {
                    return Ok(CascadeUpdates::One(update));
                }
                updates.push(update);
            }
            if single || !descend {
                continue;
            }
            // Every tree's `rem`, `rlh` and so on follow the document
            // element, the detached trees and its siblings included.
            if node == self.rem_root()
                && staged.get(&node).is_some_and(|position| {
                    root_units_differ(
                        updates[*position].old_style(self),
                        &updates[*position].style,
                    )
                })
            {
                let document_root = self.document.root();
                let others: Vec<_> = self
                    .slots
                    .iter()
                    .filter_map(|slot| slot.node)
                    .filter(|&other| {
                        let parent = self.document.node(other).parent;
                        other != document_root && (parent.is_none() || parent == document_root)
                    })
                    .collect();
                pending
                    .try_reserve(others.len())
                    .map_err(|_| EngineError::AllocationFailure)?;
                pending.extend(others.into_iter().rev());
            }
            let children: Vec<_> = self.document.children(node).collect();
            let owned_buttons = self.owned_buttons(node);
            pending
                .try_reserve(children.len() + owned_buttons.len())
                .map_err(|_| EngineError::AllocationFailure)?;
            pending.extend(children.into_iter().rev());
            // Buttons inherit from their origin even when their retained boxes
            // are siblings or detached. Visit them after staging that origin;
            // the visited set removes their duplicate physical-tree entries.
            pending.extend(owned_buttons.into_iter().rev());
        }
        Ok(CascadeUpdates::Tree(updates))
    }

    /// Resolve and apply an effect stack over an already cascaded base, for
    /// both ordinary boxes and the separately rendered top-layer backdrop.
    pub(crate) fn compose_css_effects(
        &self,
        index: u32,
        node: NodeId,
        base: ComputedStyle,
        parent: &ComputedStyle,
        root_font: f32,
        viewport: (f32, f32),
        cascaded: &crate::rule_cascade::Cascaded<'_>,
    ) -> Result<ComputedStyle, EngineError> {
        // Animations rank below `!important` declarations.
        let font_effects: Vec<_> = self
            .animation_values_for_node(index, &base, parent, root_font, viewport, true)
            .into_iter()
            .filter(|(property, _)| {
                !cascaded
                    .important
                    .intersects(CanonicalStyleFields::for_property(*property))
                    || self.transition_sets(index, *property)
            })
            .collect();
        let mut style = if font_effects.is_empty() {
            base
        } else {
            let mut declarations = cascaded.declarations.clone().into_owned();
            for (property, value) in font_effects {
                if let Some(kept) = declarations.kept_mut() {
                    kept.try_set_validated(property, value.clone())
                        .map_err(|_| EngineError::AllocationFailure)?;
                }
                declarations
                    .try_set_validated(property, value)
                    .map_err(|_| EngineError::AllocationFailure)?;
            }
            self.resolve_native_declarations(
                base,
                &declarations,
                parent,
                root_font,
                viewport,
                node == self.rem_root(),
            )?
        };
        let own = self.document.forced_colors.map(|_| style.clone());
        let effects =
            self.animation_values_for_node(index, &style, parent, root_font, viewport, false);
        let animated = !effects.is_empty();
        if animated {
            style.part_authored_boxes();
        }
        for (property, value) in effects {
            if cascaded
                .important
                .intersects(CanonicalStyleFields::for_property(property))
                && !self.transition_sets(index, property)
            {
                continue;
            }
            let value = match &own {
                Some(own) => self.force_effect(property, value, own, &mut style),
                None => Some(value),
            };
            let Some(value) = value else { continue };
            self.note_raster_effect(index, property, &mut style);
            div_style::apply_to_computed(&mut style, property, &value, viewport)
                .map_err(|_| EngineError::PropertyType { property })?;
        }
        if animated {
            style.compose_authored_boxes();
        }
        style.resolve_current_color_dependencies();
        Ok(style)
    }

    pub(crate) fn publish_prepared_native_cascade(&mut self, updates: CascadeUpdates) {
        let _answers = self.tree_answers.keep();
        for update in updates {
            self.note_resolved_selector_state(update.index);
            self.invalidate_transform_containing_block_change(
                update.node,
                update.old_style(self).has_transform_containing_block(),
                &update.style,
            );
            self.invalidate_translucent_group_change(&update);
            self.invalidate_raster_effects(&update);
            let changed_properties = self.slots[update.index as usize]
                .animation_properties
                .clone();
            for &id in changed_properties
                .iter()
                .flat_map(|properties| properties.iter())
            {
                let property = StyleProperty::from_u16(id).expect("animated property");
                if div_style::value_from_computed(update.old_style(self), property)
                    != div_style::value_from_computed(&update.style, property)
                {
                    self.mark_property_dirty(property, update.node);
                }
            }
            let has_effect_owner = self
                .animations
                .has_target(self.handle_for_slot(update.index));
            let changed = match &self.slots[update.index as usize].animation_base_style {
                Some(base) => Some(base) != update.base.as_ref(),
                None => !div_dom::same_style(update.old_style(self), &update.style),
            };
            if changed {
                self.note_css_style_change(self.handle_for_slot(update.index), update.node);
            }
            let slot = &mut self.slots[update.index as usize];
            if slot.animation_base_style.is_some() {
                slot.animation_base_style = update.base.filter(|_| has_effect_owner);
                if !has_effect_owner {
                    slot.animation_properties = None;
                }
            }
            self.document
                .install_computed_style(update.node, update.style);
            self.note_generated_boxes(update.node);
            if self.document.node(update.node).svg_declared != update.svg_declared {
                self.document.node_mut(update.node).svg_declared = update.svg_declared;
            }
        }
    }

    /// Lays out again when `update` makes a box translucent, or opaque again,
    /// and the box holds an absolutely positioned one that a box further out
    /// places: layout puts that one into the group. Other changes of
    /// `opacity`, each step of a fade among them, need no layout.
    fn invalidate_translucent_group_change(&mut self, update: &CascadeUpdate) {
        let places = |style: &ComputedStyle| {
            style.position.is_positioned()
                || style.has_transform_containing_block()
                || style.has_layout_containment()
        };
        let was_translucent = update.old_style(self).opacity < 1.0;
        if self.dirty.layout
            || was_translucent == (update.style.opacity < 1.0)
            || places(&update.style)
            || self.document.children(update.node).next().is_none()
        {
            return;
        }
        let mut open = vec![update.node];
        while let Some(parent) = open.pop() {
            for child in self.document.children(parent) {
                let style = &self.document.node(child).style;
                if style.position == div_style::Position::Absolute {
                    self.mark_dirty(div_style::InvalidationClass::Layout);
                    return;
                }
                if !places(style) {
                    open.push(child);
                }
            }
        }
    }

    /// This is a creation input, never an authored declaration. Alias/native
    /// constructors call it before exposing a handle or starting any effects.
    pub(crate) fn set_native_display_default(
        &mut self,
        handle: crate::NodeHandle,
        display: Display,
    ) -> Result<(), EngineError> {
        self.set_native_defaults(handle, |style| style.display = display)
    }

    /// Change the style an element's native kind starts from, before any
    /// declaration.
    pub(crate) fn set_native_defaults(
        &mut self,
        handle: crate::NodeHandle,
        update: impl FnOnce(&mut div_style::ComputedStyleFields),
    ) -> Result<(), EngineError> {
        let node = self.resolve(handle)?;
        let slot = &mut self.slots[handle.index as usize];
        let contributions = slot.authored.contributions();
        debug_assert!(contributions.is_empty());
        debug_assert!(slot.animation_base_style.is_none());
        let source = slot.native_source.style_mut();
        source.update_derived(update);
        *source = self.document.share_style(source.clone());
        // Native control adjustments remain derived, but must be applied
        // before a native constructor exposes the handle (for example textarea).
        self.publish_native_cascade(node)
    }

    pub(crate) fn canonical_declarations(
        declarations: &Style,
    ) -> Result<AuthoredStyleDeclarations, EngineError> {
        let mut canonical = AuthoredStyleDeclarations::default();
        for declaration in declarations.declarations() {
            // A CSS-wide keyword or `var()` is resolved when the style is
            // computed (RFC 0014 step 4).
            if !is_cascade_value(&declaration.value)
                && !div_style::value_matches_property(declaration.property, &declaration.value)
            {
                return Err(EngineError::PropertyType {
                    property: declaration.property,
                });
            }
            canonical
                .try_set_validated(declaration.property, declaration.value.clone())
                .map_err(|_| EngineError::AllocationFailure)?;
        }
        for declaration in declarations.custom_declarations() {
            canonical
                .try_set_custom(declaration.clone())
                .map_err(|_| EngineError::AllocationFailure)?;
        }
        Ok(canonical)
    }

    /// Build the unanimated native cascade without using current presentation
    /// as the source. Explicit snapshot inputs keep their inheritance policy.
    pub(crate) fn unanimated_style(
        &self,
        node: NodeId,
        index: u32,
    ) -> Result<ComputedStyle, EngineError> {
        let cascaded = self.cascaded_declarations(index)?;
        self.resolve_native_source(node, index, &cascaded.declarations)
    }

    /// The style a renderer snapshot freezes: the native source and the
    /// slot's own declarations (`set_property`), resolved as the cascade
    /// resolves them. Declarations from matched stylesheet rules,
    /// presentational hints and the `style` attribute are left out: they stay
    /// live and cascade above the snapshot, so one whose rule stops matching
    /// (a closed dialog's `display: none`, for example) leaves nothing behind.
    pub(crate) fn snapshot_base_style(
        &self,
        node: NodeId,
        index: u32,
    ) -> Result<ComputedStyle, EngineError> {
        let slot = &self.slots[index as usize];
        self.resolve_native_source(node, index, &slot.authored)
    }

    /// The native source with `declarations` resolved over it, against the
    /// node's style parent, the root font and the viewport.
    fn resolve_native_source(
        &self,
        node: NodeId,
        index: u32,
        declarations: &AuthoredStyleDeclarations,
    ) -> Result<ComputedStyle, EngineError> {
        let initial = ComputedStyle::initial();
        let parent_node = self
            .scroll_buttons
            .bindings
            .get(&self.handle_for_slot(index))
            .and_then(|binding| self.resolve(binding.origin).ok())
            .unwrap_or(self.document.node(node).parent);
        let parent = if parent_node.is_none() {
            initial.clone()
        } else {
            self.document.node(parent_node).computed_style().clone()
        };
        self.resolve_native_source_under(node, index, declarations, &parent)
    }

    /// The style without effects of an element whose parent's style is
    /// `parent`, as the cascade adjusts it, from the rules for `purpose`.
    pub(crate) fn unanimated_style_under(
        &self,
        node: NodeId,
        index: u32,
        parent: &ComputedStyle,
    ) -> Result<ComputedStyle, EngineError> {
        self.unanimated_style_with(node, index, parent, false)
    }

    /// The same, with `starting` also the rules inside `@starting-style`.
    pub(crate) fn unanimated_style_with(
        &self,
        node: NodeId,
        index: u32,
        parent: &ComputedStyle,
        starting: bool,
    ) -> Result<ComputedStyle, EngineError> {
        if let Some(origin) = self.backdrop_origin(node) {
            let handle = self.handle_for_slot(self.node_slots[&origin]);
            let cascaded = self.backdrop_declarations_with(handle, starting)?;
            return self.resolve_backdrop_base(parent, &cascaded.declarations);
        }
        let cascaded = self.cascaded_declarations_with(index, starting)?;
        let mut style =
            self.resolve_native_source_under(node, index, &cascaded.declarations, parent)?;
        style.resolve_current_color_dependencies();
        self.adjust_native_control_style(index, node, &mut style);
        self.set_native_frame(node, cascaded.author_frame, &mut style);
        Ok(style)
    }

    fn resolve_native_source_under(
        &self,
        node: NodeId,
        index: u32,
        declarations: &AuthoredStyleDeclarations,
        parent: &ComputedStyle,
    ) -> Result<ComputedStyle, EngineError> {
        let slot = &self.slots[index as usize];
        let root_font = if node == self.rem_root() {
            ComputedStyle::initial().font_size
        } else {
            self.document
                .node(self.rem_root())
                .computed_style()
                .em_size()
        };
        let mut style = slot.native_source.style().clone();
        style.set_raster_context(
            self.raster_configuration,
            self.viewport.device_scale_factor(),
        );
        let inherited;
        let mut parent = parent;
        if !slot.native_source.is_snapshot() {
            if node == self.rem_root() {
                inherited = self.root_inherits(declarations, parent);
                parent = &inherited;
            }
            style.inherit_properties_from(parent);
        }
        let mut style = self.resolve_native_declarations(
            style,
            declarations,
            parent,
            root_font,
            self.css_viewport(),
            node == self.rem_root(),
        )?;
        self.centre_header_cell(node, declarations, &parent, &mut style);
        Ok(style)
    }

    /// Validate before reserving/committing ownership. The returned candidate
    /// is unpublished; an error leaves the Slot and document untouched.
    pub(crate) fn staged_authored_property(
        &mut self,
        handle: crate::NodeHandle,
        property: StyleProperty,
        value: StyleValue,
    ) -> Result<Option<AuthoredStyleDeclarations>, EngineError> {
        self.resolve(handle)?;
        // Both the attribute parser and this setter run the same
        // context-free check before publishing to the document's table.
        // Repeating a checked value need not construct a temporary style.
        let values = self.rule_set.inline_values();
        if !is_cascade_value(&value)
            && !values.repeats(property, &value)
            && !div_style::value_matches_property(property, &value)
        {
            return Err(EngineError::PropertyType { property });
        }
        self.slots[handle.index as usize]
            .authored
            .try_with_validated(values, property, value)
            .map_err(|_| EngineError::AllocationFailure)
    }
}

/// Whether the units that refer to the document element's font (`rem`, `rlh`,
/// `rex`, `rch`) can differ between two of its styles.
fn root_units_differ(old: &ComputedStyle, new: &ComputedStyle) -> bool {
    old.font_size != new.font_size
        || old.em_size() != new.em_size()
        || old.line_height != new.line_height
        || old.font_family != new.font_family
        || old.font_weight != new.font_weight
        || old.font_style != new.font_style
        || old.font_stretch != new.font_stretch
}
