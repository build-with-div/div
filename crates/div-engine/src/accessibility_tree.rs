//! Builds the AccessKit tree from the document.
//!
//! Every element has a node, so that its identity stays while its role
//! changes; one that says nothing is a `GenericContainer`, which screen
//! readers never see. Hidden content keeps its nodes with the hidden flag.

use crate::accessibility::{dialog_reports_modal, node_id};
use crate::accessibility_nodes::Nodes;
use crate::accessible_name::NameSource;
use crate::aria::Semantics;
use crate::text_runs::text_runs;
use crate::{Engine, EngineError, NodeHandle};
use accesskit::{
    Action, AriaCurrent, AutoComplete, HasPopup, Invalid, Live, Node, NodeId, Orientation, Role,
    SortDirection, Toggled,
};
use div_dom::{ElementTag, FormControlRole, Namespace, NodeId as DomNodeId, PseudoElementKind};
use div_style::ListStyleType;
use std::collections::{HashMap, HashSet};

#[path = "accessibility_editing_value.rs"]
mod accessibility_editing_value;

/// The limits and the value of a range control.
pub(crate) struct Range {
    pub now: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    step: Option<f64>,
}

/// What a node's place in the tree tells it.
#[derive(Clone, Copy)]
struct Place {
    node: DomNodeId,
    /// Something around it is hidden.
    hidden: bool,
    /// An element around it already says its text: the text of a button is
    /// the button's name, and a screen reader must not read it twice.
    said: bool,
    /// The element around it that an adapter can read the text of.
    reads: DomNodeId,
    /// The app has hidden something around it with `set_accessibility_hidden`.
    silent: bool,
}

/// The id of a list item's marker.
fn marker_id(handle: NodeHandle) -> NodeId {
    NodeId(node_id(handle).0 | (1_u64 << 62))
}

/// Whether a role is one control whose contents are only its look.
fn is_single_control(role: Role) -> bool {
    matches!(
        role,
        Role::Button
            | Role::CheckBox
            | Role::Image
            | Role::ListBoxOption
            | Role::Math
            | Role::MenuItemCheckBox
            | Role::MenuItemRadio
            | Role::Meter
            | Role::ProgressIndicator
            | Role::RadioButton
            | Role::ScrollBar
            | Role::Slider
            | Role::Splitter
            | Role::Switch
            | Role::Tab
    )
}

fn number(value: Option<&str>) -> Option<f64> {
    let value: f64 = value?.trim().parse().ok()?;
    value.is_finite().then_some(value)
}

/// A count or index written as a positive whole number.
fn clamp_range(now: f64, min: Option<f64>, max: Option<f64>) -> f64 {
    let now = min.map_or(now, |min| now.max(min));
    max.filter(|max| min.is_none_or(|min| min <= *max))
        .map_or(now, |max| now.min(max))
}

fn count(value: Option<&str>) -> Option<usize> {
    value?.trim().parse().ok().filter(|value| *value > 0)
}

impl Engine {
    pub(crate) fn build_accessibility_nodes(&self) -> Result<Nodes, EngineError> {
        let semantics = Semantics::new(self);
        let owners = semantics.owners();
        let mut static_runs = crate::static_text_runs::static_text_runs(&semantics);
        let mut nodes = Nodes::with_capacity(semantics.order.len() + static_runs.len());
        // The nodes a screen reader can reach.
        let mut shown = HashSet::new();
        let root = self.resolve(self.root())?;
        let mut stack = vec![Place {
            node: root,
            hidden: false,
            said: false,
            reads: root,
            silent: false,
        }];
        let mut order = Vec::new();
        // The runs of the page's text that a screen reader gets, in order.
        let mut read = Vec::new();
        while let Some(place) = stack.pop() {
            let Some(handle) = semantics.handle(place.node) else {
                continue;
            };
            let id = node_id(handle);
            let hidden = place.hidden || semantics.hides_subtree(place.node);
            if !hidden {
                shown.insert(id);
            }
            order.push(id);
            if self.document.node(place.node).tag == ElementTag::Text {
                let mut node = semantics.text_node(place);
                let mut runs = static_runs.remove(&place.node).unwrap_or_default();
                if place.said {
                    for run in &mut runs {
                        run.place.whole = place.reads;
                    }
                }
                if hidden || place.silent || node.is_hidden() {
                    // An adapter reads each run below an element, a hidden one
                    // too.
                    node.set_role(Role::Label);
                    node.clear_character_lengths();
                    nodes.insert(id, node);
                    continue;
                }
                if runs.is_empty() {
                    if place.said {
                        node = Node::new(Role::GenericContainer);
                    }
                    nodes.insert(id, node);
                    continue;
                }
                if place.said && runs.len() == 1 {
                    // The text is one run itself.
                    let run = runs.remove(0);
                    read.push((id, run.place));
                    nodes.insert(id, run.node);
                    continue;
                }
                if place.said {
                    // Only its lines are to be read, not the text as a whole.
                    let bounds = node.bounds();
                    node = Node::new(Role::GenericContainer);
                    if let Some(bounds) = bounds {
                        node.set_bounds(bounds);
                    }
                }
                if node.bounds().is_none() {
                    // A text has no box of its own, only its lines have.
                    let lines = runs.iter().filter_map(|run| run.node.bounds());
                    if let Some(bounds) = lines.reduce(|a, b| a.union(b)) {
                        node.set_bounds(bounds);
                    }
                }
                node.set_children(runs.iter().map(|run| run.id).collect::<Vec<_>>());
                nodes.insert(id, node);
                read.extend(runs.iter().map(|run| (run.id, run.place)));
                nodes.extend(runs.into_iter().map(|run| (run.id, run.node)));
                continue;
            }
            let role = semantics.role(place.node);
            let (mut node, name) = semantics.element_node(place.node, handle, role)?;
            let api_hides = semantics.api_hides(place.node);
            if api_hides || semantics.hides_subtree(place.node) {
                node.set_hidden();
            }
            let children = semantics.children(place.node, handle, &owners)?;
            let mut child_ids = Vec::with_capacity(children.len() + 1);
            if let Some(marker) = semantics.list_marker(place.node, role) {
                let id = marker_id(handle);
                child_ids.push(id);
                nodes.insert(id, marker);
            }
            for (id, mut run) in semantics.entered_text(place.node, handle, &mut node) {
                // A field without text has an empty run for its caret. In a
                // text around the field AccessKit goes back and forth over
                // one for ever, so there it has a line break of no width.
                if place.reads != root && run.value().unwrap_or_default().is_empty() {
                    crate::static_text_runs::end_paragraph(&mut run);
                }
                child_ids.push(id);
                nodes.insert(id, run);
            }
            let said = is_single_control(role)
                || name == NameSource::Contents
                || place.said && role == Role::GenericContainer
                || is_text_box(role);
            let reads = if is_read_as_text(role) {
                place.node
            } else {
                place.reads
            };
            for child in children.iter().rev() {
                stack.push(Place {
                    node: *child,
                    hidden,
                    said,
                    reads,
                    silent: place.silent || api_hides,
                });
            }
            child_ids.extend(
                children
                    .iter()
                    .filter_map(|child| semantics.handle(*child))
                    .map(node_id),
            );
            node.set_children(child_ids);
            nodes.insert(id, node);
        }
        crate::static_text_runs::join(&read, &mut nodes);
        // A platform adapter looks up what a relation names, so a relation
        // may only name nodes that are there.
        for id in &order {
            let Some(node) = nodes.get(id) else { continue };
            let present = |targets: &[NodeId]| -> Vec<NodeId> {
                targets
                    .iter()
                    .copied()
                    .filter(|target| nodes.contains_key(target))
                    .collect()
            };
            let keep = |targets: &[NodeId]| -> Vec<NodeId> {
                targets
                    .iter()
                    .copied()
                    .filter(|target| shown.contains(target))
                    .collect()
            };
            let relations = [
                keep(node.controls()),
                present(node.labelled_by()),
                present(node.described_by()),
                keep(node.details()),
                keep(node.flow_to()),
                keep(node.owns()),
            ];
            let active = node.active_descendant().filter(|id| shown.contains(id));
            let error = node.error_message().filter(|id| shown.contains(id));
            let Some(node) = nodes.get_mut(id) else {
                continue;
            };
            let [controls, labelled_by, described_by, details, flow_to, owns] = relations;
            node.set_controls(controls);
            node.set_labelled_by(labelled_by);
            node.set_described_by(described_by);
            node.set_details(details);
            node.set_flow_to(flow_to);
            node.set_owns(owns);
            match active {
                Some(active) => node.set_active_descendant(active),
                None => node.clear_active_descendant(),
            }
            match error {
                Some(error) => node.set_error_message(error),
                None => node.clear_error_message(),
            }
        }
        semantics.number_sets(&order, &shown, &mut nodes);
        let announcements = self.announcements.nodes();
        if let Some(window) = nodes.get_mut(&node_id(self.root())) {
            for (id, _) in &announcements {
                window.push_child(*id);
            }
            nodes.extend(announcements);
        }
        Ok(nodes)
    }
}

/// A role AccessKit lets a screen reader read the text in, but for the texts
/// themselves.
fn is_read_as_text(role: Role) -> bool {
    is_text_box(role)
        || matches!(
            role,
            Role::Document
                | Role::Terminal
                | Role::SpinButton
                | Role::NumberInput
                | Role::PasswordInput
                | Role::EmailInput
                | Role::PhoneNumberInput
                | Role::UrlInput
                | Role::DateInput
                | Role::DateTimeInput
                | Role::WeekInput
                | Role::MonthInput
                | Role::TimeInput
        )
}

/// A role whose contents are the text a user edits.
fn is_text_box(role: Role) -> bool {
    matches!(
        role,
        Role::TextInput
            | Role::MultilineTextInput
            | Role::SearchInput
            | Role::EditableComboBox
            | Role::ComboBox
    )
}

impl Semantics<'_> {
    /// The new parent of each element that an `aria-owns` moves.
    fn owners(&self) -> HashMap<DomNodeId, DomNodeId> {
        let mut owners = HashMap::new();
        for owner in &self.order {
            if self.attribute(*owner, "aria-owns").is_none() || self.is_hidden(*owner) {
                continue;
            }
            for owned in self.references(*owner, "aria-owns") {
                let circular = owned == *owner
                    || self.ancestors(*owner).any(|node| node == owned)
                    || std::iter::successors(owners.get(owner), |node| owners.get(*node))
                        .any(|node| *node == owned);
                if !circular {
                    owners.entry(owned).or_insert(*owner);
                }
            }
        }
        owners
    }

    fn children(
        &self,
        node: DomNodeId,
        handle: NodeHandle,
        owners: &HashMap<DomNodeId, DomNodeId>,
    ) -> Result<Vec<DomNodeId>, EngineError> {
        // The text of a text field is its value, that of an option its name,
        // and a gauge has text only for browsers that can't draw it.
        if matches!(
            self.native_control(node),
            Some(
                FormControlRole::TextInput
                    | FormControlRole::TextArea
                    | FormControlRole::Option
                    | FormControlRole::Meter
                    | FormControlRole::Progress
            )
        ) {
            return Ok(Vec::new());
        }
        let engine = self.engine;
        let closed_details =
            self.tag_name(node) == Some("details") && self.attribute(node, "open").is_none();
        let mut boxes = engine.presentation_children(handle)?;
        let generated = |kind| {
            self.document
                .children(node)
                .find(|child| self.document.node(*child).pseudo_kind == Some(kind))
                .and_then(|child| self.handle(child))
        };
        if let Some(before) = generated(PseudoElementKind::Before) {
            boxes.insert(0, before);
        }
        boxes.extend(generated(PseudoElementKind::After));
        let mut children = Vec::new();
        for child in boxes {
            let child_node = engine.resolve(child)?;
            // Inert content leaves the tree; its ancestors of the modal
            // dialog stay, to hold it (RFC 0015, Proposal 4).
            let inert = engine.is_inert(child)
                && !engine
                    .inert_scope()
                    .is_some_and(|scope| engine.subtree_contains(child, scope));
            let is_text = self.document.node(child_node).tag == ElementTag::Text;
            // The label of an option group is the group's name.
            if self.native_control(node) == Some(FormControlRole::OptGroup)
                && self.native_control(child_node) != Some(FormControlRole::Option)
            {
                continue;
            }
            if inert
                || self.attribute(child_node, "inert").is_some()
                || engine.is_unboxed_svg_content(child_node)
                || closed_details && !self.is_disclosure(child_node)
                || is_text && (!self.shows_text(child_node) || self.repeats_checkable(child_node))
                || owners.contains_key(&child_node)
            {
                continue;
            }
            children.push(child_node);
        }
        if self.attribute(node, "aria-owns").is_some() {
            for owned in self.references(node, "aria-owns") {
                if owners.get(&owned) == Some(&node) && !children.contains(&owned) {
                    children.push(owned);
                }
            }
        }
        Ok(children)
    }

    pub(crate) fn shows_text(&self, text: DomNodeId) -> bool {
        // The words in an SVG `title` or `desc` are not on the page.
        let in_svg = self.parent(text).is_some_and(|parent| {
            let data = self.document.node(parent);
            data.namespace == Namespace::Svg
                && !matches!(data.local_name(), Some("text" | "tspan" | "textPath"))
        });
        !in_svg && self.texts.contains_key(&text)
    }

    fn text_node(&self, place: Place) -> Node {
        let text = self.texts.get(&place.node).map_or("", String::as_str);
        let mut node = if place.said {
            // A run is no element of its own to a screen reader.
            let mut node = Node::new(Role::TextRun);
            node.set_character_lengths(crate::text_runs::character_lengths(text));
            node
        } else {
            Node::new(Role::Label)
        };
        node.set_value(text);
        if self.is_invisible(place.node) {
            node.set_hidden();
        }
        if let Some(bounds) = self.engine.accessibility_bounds(place.node) {
            node.set_bounds(bounds);
        }
        node
    }

    fn api_hides(&self, node: DomNodeId) -> bool {
        self.engine_semantics(node)
            .and_then(|semantics| semantics.hidden)
            .unwrap_or(false)
    }

    fn list_marker(&self, node: DomNodeId, role: Role) -> Option<Node> {
        let style = &self.document.node(node).style;
        if !style.has_list_marker() || role == Role::DisclosureTriangle {
            return None;
        }
        let kind = style.list_style_type;
        let text = match kind {
            _ if style.marker_content().is_some() => self.document.list_marker_text(node, kind)?,
            ListStyleType::Disc => "\u{2022} ".to_owned(),
            ListStyleType::Circle => "\u{25e6} ".to_owned(),
            ListStyleType::Square => "\u{25a0} ".to_owned(),
            kind => self.document.list_marker_text(node, kind)?,
        };
        // Outside a list item the marker is only text.
        let mut marker = Node::new(if role == Role::GenericContainer {
            Role::Label
        } else {
            Role::ListMarker
        });
        if role == Role::GenericContainer {
            marker.set_value(text);
        } else {
            marker.set_label(text);
        }
        if self.is_invisible(node) {
            marker.set_hidden();
        }
        Some(marker)
    }

    /// The runs of the text in a text field.
    fn entered_text(
        &self,
        node: DomNodeId,
        handle: NodeHandle,
        field: &mut Node,
    ) -> Vec<(NodeId, Node)> {
        match self.native_control(node) {
            Some(FormControlRole::TextInput | FormControlRole::TextArea) => {}
            Some(FormControlRole::Button) if self.tag_name(node) == Some("input") => {
                let text = self.name(node, Role::Button).text;
                let mut run = Node::new(Role::TextRun);
                run.set_character_lengths(crate::text_runs::character_lengths(&text));
                run.set_value(text);
                return vec![(crate::accessibility::text_node_id(handle), run)];
            }
            _ => return Vec::new(),
        }
        let Some(control) = self.control(node) else {
            return Vec::new();
        };
        text_runs(self.engine, field, handle, control, node)
    }

    fn element_node(
        &self,
        node: DomNodeId,
        handle: NodeHandle,
        role: Role,
    ) -> Result<(Node, NameSource), EngineError> {
        let engine = self.engine;
        let mut result = Node::new(role);
        let element = self.document.node(node);
        let semantics = self.engine_semantics(node);
        // Hidden elements have no name of their own to say.
        let source = if self.is_invisible(node) && !self.hides_subtree(node) {
            result = Node::new(Role::GenericContainer);
            NameSource::None
        } else {
            let name = self.name(node, role);
            let (description, described_by) = self.description(node, &name);
            if !name.text.is_empty() {
                result.set_label(name.text.as_str());
            }
            if !description.is_empty() {
                result.set_description(description);
            }
            result.set_labelled_by(self.ids(&name.labelled_by));
            result.set_described_by(self.ids(&described_by));
            name.source
        };
        if let Some(id) = self.attribute(node, "id").filter(|id| !id.is_empty()) {
            result.set_html_id(id);
        }
        if let Some(language) = self.attribute(node, "lang").filter(|lang| !lang.is_empty()) {
            result.set_language(language);
        }
        if let Some(bounds) = engine.accessibility_bounds(node) {
            result.set_bounds(bounds);
        }
        self.set_relations(node, &mut result);
        self.set_states(node, role, &mut result);
        self.set_live_region(node, role, &mut result);
        self.set_table_place(node, role, &mut result);

        let in_modal_state =
            engine.modal_root == Some(handle) || engine.top_layer().contains(&handle);
        let is_dialog =
            engine.is_dialog(handle)? || matches!(role, Role::Dialog | Role::AlertDialog);
        if if is_dialog {
            dialog_reports_modal(role, in_modal_state, self.attribute(node, "aria-modal"))
        } else {
            in_modal_state
        } {
            result.set_modal();
        }

        let disabled = self.is_disabled(node);
        if disabled {
            result.set_disabled();
        }
        if self.is_focusable(node) {
            result.add_action(Action::Focus);
            result.add_action(Action::Blur);
        }
        if role != Role::GenericContainer && self.parent(node).is_some() {
            result.add_action(Action::ScrollIntoView);
        }
        if !disabled {
            self.set_actions(node, handle, role, &mut result)?;
        }
        // Text that only repeats a range's number says nothing more.
        let repeats = |value: &str| {
            result.numeric_value().is_some() && value.trim().parse().ok() == result.numeric_value()
        };
        let value = semantics.and_then(|semantics| semantics.value.as_deref());
        if let Some(value) = value.filter(|value| !repeats(value)) {
            result.set_value(value);
        }
        if self.may_scroll(node) {
            engine.set_accessibility_scroll(node, element, &mut result);
        }
        Ok((result, source))
    }

    fn ids(&self, nodes: &[DomNodeId]) -> Vec<NodeId> {
        nodes
            .iter()
            .filter_map(|node| self.handle(*node))
            .map(node_id)
            .collect()
    }

    fn set_relations(&self, node: DomNodeId, result: &mut Node) {
        let from_attribute = |name| self.ids(&self.references(node, name));
        let mut controls = from_attribute("aria-controls");
        let mut details = from_attribute("aria-details");
        if let Some(semantics) = self.engine_semantics(node) {
            // An app may say it both ways.
            let add = |list: &mut Vec<NodeId>, more: &[NodeHandle]| {
                for id in more.iter().copied().map(node_id) {
                    if !list.contains(&id) {
                        list.push(id);
                    }
                }
            };
            add(&mut controls, &semantics.controls);
            add(&mut details, &semantics.details);
        }
        result.set_controls(controls);
        result.set_details(details);
        result.set_flow_to(from_attribute("aria-flowto"));
        result.set_owns(from_attribute("aria-owns"));
        let chosen = (self.native_control(node) == Some(FormControlRole::Select)
            && self.is_list_select(node))
        .then(|| {
            self.descendants(node).into_iter().find(|option| {
                self.native_control(*option) == Some(FormControlRole::Option)
                    && self.is_chosen(*option)
            })
        })
        .flatten();
        if let Some(chosen) = chosen {
            if let Some(id) = self.ids(&[chosen]).first() {
                result.set_active_descendant(*id);
            }
        } else if let Some(active) = from_attribute("aria-activedescendant").first() {
            result.set_active_descendant(*active);
        }
        if self.invalid(node).is_some() {
            if let Some(message) = from_attribute("aria-errormessage").first() {
                result.set_error_message(*message);
            }
        }
    }

    fn invalid(&self, node: DomNodeId) -> Option<Invalid> {
        if self
            .handle(node)
            .is_some_and(|field| self.engine.reported_invalid(field))
        {
            return Some(Invalid::True);
        }
        // A required checkbox that is not checked is invalid even before a check.
        if self.native_control(node) == Some(FormControlRole::Checkbox)
            && self.attribute(node, "required").is_some()
            && self.control(node).is_some_and(|control| !control.checked)
        {
            return Some(Invalid::True);
        }
        Some(match self.aria(node, "aria-invalid")? {
            "false" => return None,
            "spelling" => Invalid::Spelling,
            "grammar" => Invalid::Grammar,
            _ => Invalid::True,
        })
    }

    fn set_states(&self, node: DomNodeId, role: Role, result: &mut Node) {
        let control = self.control(node);
        let native = self.native_control(node);
        let word = |name| self.aria(node, name).map(str::to_ascii_lowercase);

        if let Some(level) = self.level(node, role) {
            result.set_level(level - 1);
        }
        if let Some(expanded) = self.expanded(node, role) {
            result.set_expanded(expanded);
        }
        if let Some(popup) = self.popup(node, role) {
            result.set_has_popup(popup);
        }
        if let Some(toggled) = self.toggled(node, role) {
            result.set_toggled(toggled);
        }
        if let Some(selected) = self.selected(node, role) {
            result.set_selected(selected);
        }
        if let Some(invalid) = self.invalid(node) {
            result.set_invalid(invalid);
        }
        let form_field = native.is_some();
        if form_field && self.attribute(node, "required").is_some()
            || takes_required(role) && self.aria_flag(node, "aria-required") == Some(true)
        {
            result.set_required();
        }
        if form_field && self.attribute(node, "readonly").is_some()
            || takes_read_only(role) && self.aria_flag(node, "aria-readonly") == Some(true)
        {
            result.set_read_only();
        }
        let multiple = match role {
            Role::ListBox if native == Some(FormControlRole::Select) => {
                self.attribute(node, "multiple").is_some()
            }
            Role::Grid | Role::ListBox | Role::TabList | Role::Tree | Role::TreeGrid => {
                self.aria_flag(node, "aria-multiselectable") == Some(true)
            }
            _ => false,
        };
        if multiple {
            result.set_multiselectable();
        }
        if let Some(orientation) = self.orientation(node, role) {
            result.set_orientation(orientation);
        }
        if self.aria_flag(node, "aria-busy") == Some(true) {
            result.set_busy();
        }
        if let Some(current) = word("aria-current").filter(|word| word != "false") {
            result.set_aria_current(match current.as_str() {
                "page" => AriaCurrent::Page,
                "step" => AriaCurrent::Step,
                "location" => AriaCurrent::Location,
                "date" => AriaCurrent::Date,
                "time" => AriaCurrent::Time,
                _ => AriaCurrent::True,
            });
        }
        let completes = match word("aria-autocomplete").as_deref() {
            Some("inline") => Some(AutoComplete::Inline),
            Some("list") => Some(AutoComplete::List),
            Some("both") => Some(AutoComplete::Both),
            _ => None,
        };
        if let Some(completes) = completes.filter(|_| is_text_box(role)) {
            result.set_auto_complete(completes);
        }
        if matches!(role, Role::ColumnHeader | Role::RowHeader) {
            match word("aria-sort").as_deref() {
                Some("ascending") => result.set_sort_direction(SortDirection::Ascending),
                Some("descending") => result.set_sort_direction(SortDirection::Descending),
                Some("other") => result.set_sort_direction(SortDirection::Other),
                _ => {}
            }
        }
        // WAI-ARIA 1.3 has each braille attribute stand beside the spoken one.
        let has_name = result.label().is_some_and(|label| !label.trim().is_empty());
        if let Some(text) = self.aria(node, "aria-braillelabel").filter(|_| has_name) {
            result.set_braille_label(text);
        }
        if let Some(text) = self.aria(node, "aria-roledescription") {
            if let Some(braille) = self.aria(node, "aria-brailleroledescription") {
                result.set_braille_role_description(braille);
            }
            result.set_role_description(text);
        }
        if let Some(keys) = self.aria(node, "aria-keyshortcuts") {
            result.set_keyboard_shortcut(keys);
        }
        if let Some(key) = self
            .attribute(node, "accesskey")
            .filter(|key| !key.is_empty())
        {
            result.set_access_key(key);
        }
        if role == Role::Link {
            if let Some(url) = self.attribute(node, "href") {
                result.set_url(url);
            }
        }
        if let Some(range) = self.range(node, role) {
            if let Some(now) = range.now {
                result.set_numeric_value(now);
            }
            if let Some(min) = range.min {
                result.set_min_numeric_value(min);
            }
            if let Some(max) = range.max {
                result.set_max_numeric_value(max);
            }
            if let Some(step) = range.step {
                result.set_numeric_value_step(step);
            }
            if let Some(text) = self.aria(node, "aria-valuetext") {
                result.set_value(text);
            }
        } else if let Some(value) = self
            .editing_host_value(node)
            .or_else(|| self.text_value(node, role))
        {
            result.set_value(value);
        }
        let hint = control
            .map(|control| control.placeholder.as_str())
            .filter(|hint| !hint.is_empty())
            .or_else(|| self.aria(node, "aria-placeholder"));
        if let Some(hint) = hint.filter(|_| is_text_box(role) || form_field) {
            result.set_placeholder(hint);
        }
    }

    /// One-based, as `aria-level` counts.
    fn level(&self, node: DomNodeId, role: Role) -> Option<usize> {
        let authored = self.aria(node, "aria-level").map(|level| {
            // A level that is no positive number counts as the first.
            level.trim().parse::<usize>().unwrap_or(1).max(1)
        });
        let depth = |container: fn(Role) -> bool| {
            self.ancestors(node)
                .filter(|node| container(self.role(*node)))
                .count()
        };
        match role {
            Role::Heading => authored.or_else(|| {
                Some(match self.tag_name(node) {
                    Some("h1") => 1,
                    Some("h3") => 3,
                    Some("h4") => 4,
                    Some("h5") => 5,
                    Some("h6") => 6,
                    _ => 2,
                })
            }),
            Role::ListItem => authored.or_else(|| Some(depth(|role| role == Role::List).max(1))),
            Role::TreeItem => authored.or_else(|| Some(depth(|role| role == Role::TreeItem) + 1)),
            Role::Comment => authored.or_else(|| Some(depth(|role| role == Role::Comment) + 1)),
            Role::Row => authored,
            _ => None,
        }
    }

    fn expanded(&self, node: DomNodeId, role: Role) -> Option<bool> {
        if role == Role::DisclosureTriangle {
            let details = self.details_of(node)?;
            return Some(self.attribute(details, "open").is_some());
        }
        if role == Role::ComboBox && self.native_control(node) == Some(FormControlRole::Select) {
            return Some(self.control(node)?.open);
        }
        let supported = matches!(
            role,
            Role::Application
                | Role::Button
                | Role::CheckBox
                | Role::ColumnHeader
                | Role::ComboBox
                | Role::EditableComboBox
                | Role::GridCell
                | Role::Link
                | Role::ListBox
                | Role::MenuItem
                | Role::MenuItemCheckBox
                | Role::MenuItemRadio
                | Role::Row
                | Role::RowHeader
                | Role::Switch
                | Role::Tab
                | Role::TreeItem
        );
        supported
            .then(|| self.aria_flag(node, "aria-expanded"))
            .flatten()
    }

    fn popup(&self, node: DomNodeId, role: Role) -> Option<HasPopup> {
        let authored = self
            .aria(node, "aria-haspopup")
            .map(str::to_ascii_lowercase);
        match authored.as_deref() {
            Some("true" | "menu") => Some(HasPopup::Menu),
            Some("listbox") => Some(HasPopup::Listbox),
            Some("tree") => Some(HasPopup::Tree),
            Some("grid") => Some(HasPopup::Grid),
            Some("dialog") => Some(HasPopup::Dialog),
            Some("false") => None,
            _ if role == Role::ComboBox
                && self.native_control(node) == Some(FormControlRole::Select) =>
            {
                Some(HasPopup::Menu)
            }
            _ if matches!(role, Role::ComboBox | Role::EditableComboBox) => Some(HasPopup::Listbox),
            _ => None,
        }
    }

    fn toggled(&self, node: DomNodeId, role: Role) -> Option<Toggled> {
        if matches!(
            self.native_control(node),
            Some(FormControlRole::Checkbox | FormControlRole::Radio)
        ) {
            let control = self.control(node)?;
            return Some(if control.indeterminate && role == Role::CheckBox {
                Toggled::Mixed
            } else {
                control.checked.into()
            });
        }
        let name = match role {
            Role::Button => "aria-pressed",
            Role::CheckBox
            | Role::Switch
            | Role::RadioButton
            | Role::MenuItemCheckBox
            | Role::MenuItemRadio
            | Role::ListBoxOption
            | Role::TreeItem => "aria-checked",
            _ => return None,
        };
        let mixed = matches!(role, Role::Button | Role::CheckBox | Role::MenuItemCheckBox)
            || matches!(role, Role::ListBoxOption | Role::TreeItem);
        match self.aria(node, name) {
            Some(value) if value.eq_ignore_ascii_case("mixed") => Some(if mixed {
                Toggled::Mixed
            } else {
                Toggled::False
            }),
            Some(value) => Some((!value.eq_ignore_ascii_case("false")).into()),
            // A checkbox without a state is one that is not checked. An
            // option or tree item without one has no box to check.
            None if matches!(role, Role::Button | Role::ListBoxOption | Role::TreeItem) => None,
            None => Some(Toggled::False),
        }
    }

    fn selected(&self, node: DomNodeId, role: Role) -> Option<bool> {
        if self.native_control(node) == Some(FormControlRole::Option) {
            return Some(self.is_chosen(node));
        }
        let implied = matches!(role, Role::ListBoxOption | Role::Tab | Role::TreeItem);
        if !implied
            && !matches!(
                role,
                Role::GridCell | Role::Row | Role::ColumnHeader | Role::RowHeader
            )
        {
            return None;
        }
        if let Some(selected) = self.aria_flag(node, "aria-selected") {
            return Some(selected);
        }
        if !implied {
            return None;
        }
        // Where no item says whether it is selected, the focused one is.
        let container = self.ancestors(node).find(|node| {
            matches!(
                self.role(*node),
                Role::ListBox | Role::TabList | Role::Tree | Role::ComboBox
            )
        });
        let Some(container) = container else {
            return Some(false);
        };
        let known = self.explicit_selection.borrow().get(&container).copied();
        if self.aria_flag(container, "aria-multiselectable") == Some(true) {
            return None;
        }
        let explicit = known.unwrap_or_else(|| {
            self.descendants(container)
                .into_iter()
                .any(|item| self.role(item) == role && self.aria(item, "aria-selected").is_some())
        });
        self.explicit_selection
            .borrow_mut()
            .insert(container, explicit);
        if explicit {
            return None;
        }
        let active = self.focused == Some(node)
            || self.focused.is_some_and(|focused| {
                self.references(focused, "aria-activedescendant").first() == Some(&node)
            });
        Some(active)
    }

    fn orientation(&self, node: DomNodeId, role: Role) -> Option<Orientation> {
        let default = match role {
            Role::Slider | Role::Splitter | Role::TabList | Role::Toolbar | Role::MenuBar => {
                Some(Orientation::Horizontal)
            }
            Role::ScrollBar | Role::ListBox | Role::Tree | Role::Menu => {
                Some(Orientation::Vertical)
            }
            Role::ComboBox | Role::EditableComboBox | Role::RadioGroup | Role::TreeGrid => None,
            _ => return None,
        };
        if self.native_control(node).is_some() {
            return default;
        }
        match self
            .aria(node, "aria-orientation")
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("horizontal") => Some(Orientation::Horizontal),
            Some("vertical") => Some(Orientation::Vertical),
            _ => default,
        }
    }

    pub fn range(&self, node: DomNodeId, role: Role) -> Option<Range> {
        let (default_min, default_max) = match role {
            Role::Slider | Role::ScrollBar | Role::ProgressIndicator | Role::Meter => {
                (Some(0.0), Some(100.0))
            }
            // A separator that takes focus is a splitter with a position.
            Role::Splitter if self.is_focusable(node) => (Some(0.0), Some(100.0)),
            Role::SpinButton => (None, None),
            _ => return None,
        };
        let min = number(self.aria(node, "aria-valuemin"));
        let max = number(self.aria(node, "aria-valuemax"));
        let now = self
            .aria(node, "aria-valuenow")
            .map(|now| number(Some(now)).unwrap_or(0.0));
        if let Some(mut range) = self.native_range(node, role) {
            // Explicit ARIA values override the corresponding HTML defaults.
            range.min = min.or(range.min);
            range.max = max.or(range.max);
            if let Some(now) = now {
                range.now = Some(clamp_range(now, range.min, range.max));
            }
            return Some(range);
        }
        let min = min.or(default_min);
        let max = max.or(default_max);
        let now = now.or_else(|| match role {
            Role::Slider | Role::ScrollBar | Role::Splitter => Some((min? + max?) / 2.0),
            Role::Meter => Some(0.0),
            _ => None,
        });
        Some(Range {
            now: now.map(|now| clamp_range(now, min, max)),
            min,
            max,
            step: None,
        })
    }

    fn native_range(&self, node: DomNodeId, role: Role) -> Option<Range> {
        let control = self.control(node);
        match (self.native_control(node), role) {
            (Some(FormControlRole::Range), Role::Slider) => {
                let control = control?;
                Some(Range {
                    now: Some(control.value.parse().unwrap_or(control.min)),
                    min: Some(control.min),
                    max: Some(control.max),
                    step: Some(control.step),
                })
            }
            (Some(FormControlRole::Progress), Role::ProgressIndicator) => {
                let max = number(self.attribute(node, "max"))
                    .filter(|max| *max > 0.0)
                    .unwrap_or(1.0);
                Some(Range {
                    now: number(self.attribute(node, "value")).map(|now| now.clamp(0.0, max)),
                    min: Some(0.0),
                    max: Some(max),
                    step: None,
                })
            }
            (Some(FormControlRole::Meter), Role::Meter) => {
                let min = number(self.attribute(node, "min")).unwrap_or(0.0);
                let max = number(self.attribute(node, "max")).unwrap_or(1.0).max(min);
                let now = number(self.attribute(node, "value")).unwrap_or(0.0);
                Some(Range {
                    now: Some(now.clamp(min, max)),
                    min: Some(min),
                    max: Some(max),
                    step: None,
                })
            }
            (Some(FormControlRole::TextInput), Role::SpinButton)
                if self.input_type(node).as_deref() == Some("number") =>
            {
                Some(Range {
                    now: number(control.map(|control| control.value.as_str())),
                    min: number(self.attribute(node, "min")),
                    max: number(self.attribute(node, "max")),
                    step: number(self.attribute(node, "step")),
                })
            }
            _ => None,
        }
    }

    fn set_live_region(&self, node: DomNodeId, role: Role, result: &mut Node) {
        let implied = match role {
            Role::Alert => (Live::Assertive, true),
            Role::Status => (Live::Polite, true),
            Role::Log => (Live::Polite, false),
            _ => (Live::Off, false),
        };
        let authored = self.aria(node, "aria-live").map(str::to_ascii_lowercase);
        let live = match authored.as_deref() {
            Some("assertive") => Some(Live::Assertive),
            Some("off") => Some(Live::Off),
            // Chromium passes an unknown word on; it is a live region.
            Some(_) => Some(Live::Polite),
            None => (implied.0 != Live::Off).then_some(implied.0),
        };
        let live = self
            .engine_semantics(node)
            .and_then(|semantics| semantics.live)
            .or(live);
        let Some(live) = live else { return };
        result.set_live(live);
        if live != Live::Off && self.aria_flag(node, "aria-atomic").unwrap_or(implied.1) {
            result.set_live_atomic();
        }
    }

    /// Whether the element, or a group it is in, says it is disabled.
    fn is_disabled(&self, node: DomNodeId) -> bool {
        let says = |node| self.aria_flag(node, "aria-disabled") == Some(true);
        // A disabled `fieldset` disables what is in it, and is a group itself.
        self.native_control(node) != Some(FormControlRole::Fieldset)
            && self.tag_name(node) != Some("fieldset")
            && self.document.effective_form_control_disabled(node)
            || says(node)
            || (self.is_focusable(node) || self.native_control(node).is_some())
                && self.ancestors(node).any(says)
    }

    fn set_actions(
        &self,
        node: DomNodeId,
        handle: NodeHandle,
        role: Role,
        result: &mut Node,
    ) -> Result<(), EngineError> {
        let native = self.native_control(node);
        let clickable = matches!(
            role,
            Role::Button
                | Role::CheckBox
                | Role::ComboBox
                | Role::DisclosureTriangle
                | Role::Link
                | Role::ListBoxOption
                | Role::MenuItem
                | Role::MenuItemCheckBox
                | Role::MenuItemRadio
                | Role::RadioButton
                | Role::Switch
                | Role::Tab
                | Role::TreeItem
        ) || matches!(
            native,
            Some(
                FormControlRole::Button
                    | FormControlRole::Checkbox
                    | FormControlRole::Radio
                    | FormControlRole::Select
                    | FormControlRole::Option
            )
        );
        if clickable {
            result.add_action(Action::Click);
        }
        match result.is_expanded() {
            Some(true) => result.add_action(Action::Collapse),
            Some(false) => result.add_action(Action::Expand),
            None => {}
        }
        match native {
            Some(FormControlRole::TextInput | FormControlRole::TextArea) => {
                if self.engine.can_edit_text(handle)? {
                    result.add_action(Action::SetValue);
                    result.add_action(Action::ReplaceSelectedText);
                }
                result.add_action(Action::SetTextSelection);
            }
            Some(FormControlRole::Select) => {
                result.add_action(Action::Increment);
                result.add_action(Action::Decrement);
            }
            Some(FormControlRole::Range) => {
                result.add_action(Action::Increment);
                result.add_action(Action::Decrement);
                result.add_action(Action::SetValue);
            }
            _ if matches!(role, Role::Slider | Role::SpinButton | Role::Splitter)
                && self.is_focusable(node)
                && !result.is_read_only() =>
            {
                result.add_action(Action::Increment);
                result.add_action(Action::Decrement);
            }
            _ => {}
        }
        Ok(())
    }

    /// Row and column numbers; AccessKit counts them from zero.
    fn set_table_place(&self, node: DomNodeId, role: Role, result: &mut Node) {
        let index = |name| count(self.aria(node, name)).map(|index| index - 1);
        let counted = || self.places.borrow().get(&node).copied();
        match role {
            Role::Table | Role::Grid | Role::TreeGrid => {
                let (rows, columns) = self.count_table(node);
                result.set_row_count(count(self.aria(node, "aria-rowcount")).unwrap_or(rows));
                result.set_column_count(count(self.aria(node, "aria-colcount")).unwrap_or(columns));
            }
            Role::Row => {
                if let Some(place) = index("aria-rowindex").or_else(counted) {
                    result.set_row_index(place);
                }
            }
            Role::Cell | Role::GridCell | Role::ColumnHeader | Role::RowHeader => {
                if let Some(place) = index("aria-colindex").or_else(counted) {
                    result.set_column_index(place);
                }
                let columns = self.span(node, "colspan", "aria-colspan");
                if columns > 1 {
                    result.set_column_span(columns);
                }
                let rows = self.span(node, "rowspan", "aria-rowspan");
                if rows > 1 {
                    result.set_row_span(rows);
                }
            }
            _ => {}
        }
    }

    /// Number the rows of a table and the cells of each, and return how many
    /// rows and columns there are. A cell that spans rows does not move the
    /// cells of the rows below it.
    fn count_table(&self, table: DomNodeId) -> (usize, usize) {
        let mut places = self.places.borrow_mut();
        let (mut rows, mut columns, mut column) = (0, 0, 0);
        for node in self.descendants(table) {
            let role = self.role(node);
            let is_cell = matches!(
                role,
                Role::Cell | Role::GridCell | Role::ColumnHeader | Role::RowHeader
            );
            if !is_cell && role != Role::Row || self.grid_of(node) != Some(table) {
                continue;
            }
            if is_cell {
                places.insert(node, column);
                column += self.span(node, "colspan", "aria-colspan");
                columns = columns.max(column);
            } else {
                places.insert(node, rows);
                rows += 1;
                column = 0;
            }
        }
        (rows, columns)
    }

    fn grid_of(&self, node: DomNodeId) -> Option<DomNodeId> {
        self.ancestors(node)
            .find(|node| matches!(self.role(*node), Role::Table | Role::Grid | Role::TreeGrid))
    }

    fn span(&self, cell: DomNodeId, html: &str, aria: &str) -> usize {
        count(self.attribute(cell, html))
            .or_else(|| count(self.aria(cell, aria)))
            .unwrap_or(1)
    }

    /// "2 of 5" for the items of lists, menus, tab lists and trees.
    fn number_sets(
        &self,
        order: &[NodeId],
        shown: &HashSet<NodeId>,
        nodes: &mut Nodes,
    ) {
        for id in order {
            let Some(container) = nodes.get(id) else {
                continue;
            };
            let role = container.role();
            if !matches!(
                role,
                Role::List
                    | Role::ListBox
                    | Role::ComboBox
                    | Role::Menu
                    | Role::MenuBar
                    | Role::RadioGroup
                    | Role::TabList
                    | Role::Tree
                    | Role::Group
            ) {
                continue;
            }
            let mut items = Vec::new();
            let mut stack: Vec<_> = container.children().iter().rev().copied().collect();
            while let Some(child) = stack.pop() {
                let Some(node) = nodes.get(&child).filter(|_| shown.contains(&child)) else {
                    continue;
                };
                let is_item = match role {
                    Role::List => node.role() == Role::ListItem,
                    Role::ListBox | Role::ComboBox => node.role() == Role::ListBoxOption,
                    Role::Menu | Role::MenuBar => matches!(
                        node.role(),
                        Role::MenuItem | Role::MenuItemCheckBox | Role::MenuItemRadio
                    ),
                    Role::RadioGroup => node.role() == Role::RadioButton,
                    Role::TabList => node.role() == Role::Tab,
                    _ => node.role() == Role::TreeItem,
                };
                if is_item {
                    items.push(child);
                } else if node.role() == Role::GenericContainer
                    || node.role() == Role::Group && !matches!(role, Role::Tree | Role::Group)
                {
                    stack.extend(node.children().iter().rev().copied());
                }
            }
            if items.is_empty() {
                continue;
            }
            let mut size = items.len();
            for (position, item) in items.iter().enumerate() {
                let dom = self
                    .engine
                    .handle_from_accessibility_id(*item)
                    .and_then(|handle| self.engine.resolve(handle))
                    .ok();
                let authored = |name| dom.and_then(|node| count(self.aria(node, name)));
                size = size.max(authored("aria-setsize").unwrap_or(0));
                let position = authored("aria-posinset").map_or(position, |place| place - 1);
                if let Some(node) = nodes.get_mut(item) {
                    node.set_position_in_set(position);
                }
            }
            if let Some(container) = nodes.get_mut(id) {
                container.set_size_of_set(size);
            }
        }
    }
}

fn takes_required(role: Role) -> bool {
    matches!(
        role,
        Role::CheckBox
            | Role::ColumnHeader
            | Role::ComboBox
            | Role::EditableComboBox
            | Role::GridCell
            | Role::ListBox
            | Role::MultilineTextInput
            | Role::RadioGroup
            | Role::RowHeader
            | Role::SearchInput
            | Role::SpinButton
            | Role::Switch
            | Role::TextInput
            | Role::Tree
            | Role::TreeGrid
    ) || is_native_text(role)
}

fn takes_read_only(role: Role) -> bool {
    matches!(
        role,
        Role::Grid
            | Role::MenuItemCheckBox
            | Role::MenuItemRadio
            | Role::Slider
            | Role::CheckBox
            | Role::ColumnHeader
            | Role::ComboBox
            | Role::EditableComboBox
            | Role::GridCell
            | Role::ListBox
            | Role::MultilineTextInput
            | Role::RadioGroup
            | Role::RowHeader
            | Role::SearchInput
            | Role::SpinButton
            | Role::Switch
            | Role::TextInput
            | Role::TreeGrid
    ) || is_native_text(role)
}

fn is_native_text(role: Role) -> bool {
    matches!(
        role,
        Role::EmailInput | Role::PasswordInput | Role::PhoneNumberInput | Role::UrlInput
    )
}
