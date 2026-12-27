//! `@container` rules and container query lengths (CSS Conditional Rules 5).
//!
//! A rule's condition depends on the size of a container, which layout
//! gives, and layout depends on the styles. So the engine keeps, for each
//! element that can be a container of a query, whether the query matches
//! it, and the cascade reads only that. At each update, before styles are
//! final, it lays the document out, evaluates the queries again and restyles
//! below the containers whose answers changed, until none does. Size
//! containment keeps a container's queried size independent of its contents,
//! so the loop is as long as containers are nested.

use std::cell::Cell;
use std::collections::HashMap;

use div_dom::NodeId;
use div_layout::Fragment;
use div_style::container_query::{ContainerFacts, ContainerQuery};
use div_style::math::MathResolver;
use div_style::{ComputedStyle, ContainerType};

use crate::element_dimensions::collect_boxes;
use crate::rule_cascade::RestyleScope;
use crate::{DirtyGenerations, Engine, EngineError};

/// Style queries can depend on each other through custom properties, so
/// nothing bounds the loop by itself.
const MAX_PASSES: usize = 32;

/// The distinct queries of the adopted sheets and what they gave.
#[derive(Default)]
pub(crate) struct ContainerTable {
    queries: Vec<ContainerQuery>,
    /// Per element that is a container of some query, each query's answer;
    /// `None` where the element is not a container of it.
    answers: HashMap<NodeId, Vec<Option<bool>>>,
    /// Whether any style has a container query length yet.
    lengths: Cell<bool>,
    /// The content box of each element that is a query container, as far as
    /// its containment goes, once `lengths` is set.
    axes: HashMap<NodeId, [Option<f32>; 2]>,
    /// What had been invalidated when the answers were last settled.
    settled: Option<DirtyGenerations>,
}

impl ContainerTable {
    /// Replace the queries and keep the answers to those that stay.
    pub(crate) fn set_queries(&mut self, queries: Vec<ContainerQuery>) {
        if queries == self.queries {
            return;
        }
        let old: Vec<Option<usize>> = queries
            .iter()
            .map(|query| self.queries.iter().position(|other| other == query))
            .collect();
        self.answers = std::mem::take(&mut self.answers)
            .into_iter()
            .map(|(node, answers)| {
                let answers = old.iter().map(|old| old.and_then(|old| answers[old]));
                (node, answers.collect())
            })
            .collect();
        self.queries = queries;
        self.settled = None;
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.queries.is_empty() && !self.lengths.get()
    }

    /// A style has a container query length.
    pub(crate) fn note_lengths(&self) {
        self.lengths.set(true);
    }
}

impl Engine {
    /// Whether every query of a rule matches the container it finds for
    /// `node`: the nearest ancestor that is one for the query, or for a
    /// pseudo-element the element itself.
    pub(crate) fn containers_match(&self, node: NodeId, pseudo: bool, queries: &[u32]) -> bool {
        queries.iter().all(|&query| {
            let mut current = if pseudo {
                node
            } else {
                self.document.node(node).parent
            };
            while !current.is_none() {
                if let Some(Some(answer)) = self
                    .rule_set
                    .containers
                    .answers
                    .get(&current)
                    .map(|answers| answers[query as usize])
                {
                    return answer;
                }
                current = self.document.node(current).parent;
            }
            false
        })
    }

    /// Bring the styles that read layout up to date with the layout they lead
    /// to: those of query containers' contents, and of boxes with anchors.
    pub(crate) fn settle_layout_reads(&mut self) -> Result<(), EngineError> {
        for _ in 0..MAX_PASSES {
            self.settle_container_queries()?;
            if !self.settle_anchored_boxes()? {
                break;
            }
        }
        Ok(())
    }

    /// Give a cascaded style the container sizes that its children's lengths
    /// refer to.
    pub(crate) fn set_container_axes(
        &self,
        node: NodeId,
        style: &mut ComputedStyle,
        parent: &ComputedStyle,
    ) {
        let own = self.rule_set.containers.axes.get(&node);
        let [width, height] = own.copied().unwrap_or_default();
        let axes = [
            width.or(parent.container_axes[0]),
            height.or(parent.container_axes[1]),
        ];
        if style.container_axes != axes {
            style.update_derived(|fields| fields.container_axes = axes);
        }
    }

    fn settle_container_queries(&mut self) -> Result<(), EngineError> {
        let table = &self.rule_set.containers;
        // A custom property that only a style query reads invalidates nothing.
        let reads_style = table.queries.iter().any(ContainerQuery::reads_style);
        let unchanged = (!self.dirty.visual() && self.latest_fragment.is_some())
            || table.settled == Some(self.dirty_generations);
        if table.is_empty() || (unchanged && !reads_style) {
            return Ok(());
        }
        let sizes = self
            .rule_set
            .containers
            .queries
            .iter()
            .any(|query| query.axes().any())
            || self.rule_set.containers.lengths.get();
        for _ in 0..MAX_PASSES {
            let laid_out;
            let fragment = match &self.latest_fragment {
                Some(fragment) if !sizes || !self.dirty.layout => Some(fragment.clone()),
                _ if !sizes => None,
                _ => {
                    laid_out = self.lay_out_for_containers()?;
                    Some(std::sync::Arc::new(laid_out))
                }
            };
            let answers = self.container_answers(fragment.as_deref());
            let old = std::mem::replace(&mut self.rule_set.containers.answers, answers);
            let axes = self.container_sizes(fragment.as_deref());
            let old_axes = std::mem::replace(&mut self.rule_set.containers.axes, axes);
            let new_axes = &self.rule_set.containers.axes;
            let resized = new_axes
                .iter()
                .filter(|(node, axes)| old_axes.get(node) != Some(axes))
                .map(|(node, _)| *node)
                .chain(
                    old_axes
                        .keys()
                        .filter(|node| !new_axes.contains_key(node))
                        .copied(),
                );
            let new = &self.rule_set.containers.answers;
            let changed: Vec<_> = new
                .iter()
                .filter(|(node, answers)| old.get(node) != Some(answers))
                .map(|(node, _)| *node)
                .chain(old.keys().filter(|node| !new.contains_key(node)).copied())
                .chain(resized)
                .filter(|node| self.node_slots.contains_key(node))
                .map(|node| (node, RestyleScope::Subtree))
                .collect();
            if changed.is_empty() {
                break;
            }
            self.restyle_scoped(changed)?;
            self.sync_generated_boxes()?;
        }
        self.rule_set.containers.settled = Some(self.dirty_generations);
        Ok(())
    }

    /// A layout with the styles as they are, for what the styles read of it.
    pub(crate) fn lay_out_for_containers(&mut self) -> Result<Fragment, EngineError> {
        let details = self.hide_closed_details_content();
        self.sync_top_layer_to_document()?;
        let svg = self.hide_unboxed_svg_content();
        self.relocate_owned_scroll_buttons()?;
        self.refresh_native_control_geometry();
        let (width, height) = self.device_viewport().logical_size();
        let root = &self.document.node(self.document.root()).style;
        let space = div_layout::ConstraintSpace::for_root_with_writing_direction(
            div_geometry::LayoutUnit::from_f64(width),
            div_geometry::LayoutUnit::from_f64(height),
            root.direction.writing_direction(root.writing_mode),
        );
        let fragment = div_layout::block_layout(&self.document, self.document.root(), &space);
        self.stats.layouts += 1;
        self.restore_unboxed_svg_content(svg);
        self.restore_closed_details_content(details);
        Ok(fragment)
    }

    fn container_answers(&self, fragment: Option<&Fragment>) -> HashMap<NodeId, Vec<Option<bool>>> {
        let mut out = HashMap::new();
        for &node in self.node_slots.keys() {
            let data = self.document.node(node);
            if data.local_name().is_none() && node != self.document.root() {
                continue;
            }
            let style = data.computed_style();
            let answers: Vec<_> = self
                .rule_set
                .containers
                .queries
                .iter()
                .map(|query| {
                    is_container(query, style).then(|| self.answer(query, node, style, fragment))
                })
                .collect();
            if answers.iter().any(Option::is_some) {
                out.insert(node, answers);
            }
        }
        out
    }

    /// The content box of each query container for container query lengths;
    /// only the inline size for `inline-size`.
    fn container_sizes(&self, fragment: Option<&Fragment>) -> HashMap<NodeId, [Option<f32>; 2]> {
        let mut out = HashMap::new();
        let Some(root) = fragment.filter(|_| self.rule_set.containers.lengths.get()) else {
            return out;
        };
        for &node in self.node_slots.keys() {
            let style = self.document.node(node).computed_style();
            let both = match style.container_type {
                ContainerType::Size => true,
                ContainerType::InlineSize => false,
                _ => continue,
            };
            let mut boxes = Vec::new();
            collect_boxes(root, node, &mut boxes);
            // Size containment has no effect on an inline box, a box without
            // a principal one is none.
            if boxes.is_empty() {
                continue;
            }
            let content = self.resize_observation_in(root, node).content_rect;
            let wide = both || style.writing_mode.is_horizontal();
            let high = both || !style.writing_mode.is_horizontal();
            out.insert(
                node,
                [
                    wide.then_some(content.width as f32),
                    high.then_some(content.height as f32),
                ],
            );
        }
        out
    }

    fn answer(
        &self,
        query: &ContainerQuery,
        node: NodeId,
        style: &ComputedStyle,
        fragment: Option<&Fragment>,
    ) -> bool {
        let size = fragment.filter(|_| query.axes().any()).and_then(|root| {
            let mut boxes = Vec::new();
            collect_boxes(root, node, &mut boxes);
            // Without a principal box, or for an inline one, size features
            // are unknown.
            boxes.first()?;
            let content = self.resize_observation_in(root, node).content_rect;
            Some((f64::from(content.width), f64::from(content.height)))
        });
        let registered = &self.rule_set.registered;
        query.matches(&ContainerFacts {
            size,
            writing_mode: style.writing_mode,
            lengths: self.container_lengths(style),
            custom: &|name| style.custom_property(name).map(str::to_owned),
            initial: &|name| registered.get(name)?.initial.clone(),
        })
    }

    /// What lengths in a container condition are relative to.
    fn container_lengths(&self, style: &ComputedStyle) -> MathResolver {
        let metrics = self.native_font_length_metrics(style);
        let root = self.document.node(self.rem_root()).computed_style();
        MathResolver {
            font_size: style.font_size,
            root_font_size: root.font_size,
            viewport: self.css_viewport(),
            ch: metrics.ch,
            ex: metrics.ex,
            lh: metrics.lh,
        }
    }
}

/// Whether an element with `style` is a container for `query`: it has the
/// name, and containment on every axis the query reads.
fn is_container(query: &ContainerQuery, style: &ComputedStyle) -> bool {
    if let Some(name) = &query.name {
        if !style.container_names.contains(name) {
            return false;
        }
    }
    let axes = query.axes();
    match style.container_type {
        ContainerType::Size => true,
        ContainerType::InlineSize => !axes.needs_block_axis(style.writing_mode),
        _ => !axes.any(),
    }
}
