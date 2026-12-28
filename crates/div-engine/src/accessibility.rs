//! Retained semantic tree and AccessKit translation.

use crate::{ActivationResult, ControlAdjustment, Engine, EngineError, FocusOrigin, NodeHandle};
use accesskit::{
    Action, ActionData, ActionRequest, Live, Node, NodeId, Rect, Role, TreeId, TreeInfo, TreeUpdate,
};
use div_dom::{ElementTag, FormControlRole, NodeId as DomNodeId};
use std::collections::HashMap;

mod scroll_offset;
use scroll_offset::whole_scroll_offset;

pub use accesskit::{
    Action as AccessibilityPlatformAction, ActionData as AccessibilityActionData,
    ActionRequest as AccessibilityActionRequest, Live as AccessibilityLive,
    Node as AccessibilityNode, NodeId as AccessibilityNodeId, Role as AccessibilityRole,
    Toggled as AccessibilityToggled, TreeUpdate as AccessibilityTreeUpdate,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessibilityRelation {
    LabelledBy,
    DescribedBy,
    Controls,
    Details,
}

/// Physical accessibility paging direction. Writing modes do not remap it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessibilityScrollDirection {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AccessibilityAction {
    Click,
    Focus,
    Blur,
    Increment,
    Decrement,
    Expand,
    Collapse,
    SetValue(String),
    ReplaceSelectedText(String),
    SetTextSelection {
        anchor: usize,
        focus: usize,
    },
    ScrollIntoView,
    ScrollBy {
        delta_x: f64,
        delta_y: f64,
    },
    SetScrollOffset {
        x: f64,
        y: f64,
    },
    /// Target-aware paging through the retained authored AX scroll box.
    ScrollPage {
        direction: AccessibilityScrollDirection,
    },
}

impl AccessibilityAction {
    /// Lower a physical platform scroll to a target-aware page request.
    /// Geometry is resolved when the shared Engine executes the action.
    pub fn directional_scroll(action: AccessibilityPlatformAction) -> Option<Self> {
        let direction = match action {
            Action::ScrollDown => AccessibilityScrollDirection::Down,
            Action::ScrollUp => AccessibilityScrollDirection::Up,
            Action::ScrollLeft => AccessibilityScrollDirection::Left,
            Action::ScrollRight => AccessibilityScrollDirection::Right,
            _ => return None,
        };
        Some(Self::ScrollPage { direction })
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct SemanticProperties {
    pub(crate) role: Option<Role>,
    pub(crate) label: Option<String>,
    pub(crate) description: Option<String>,
    pub(crate) value: Option<String>,
    pub(crate) live: Option<Live>,
    pub(crate) hidden: Option<bool>,
    pub(crate) labelled_by: Vec<NodeHandle>,
    pub(crate) described_by: Vec<NodeHandle>,
    pub(crate) controls: Vec<NodeHandle>,
    pub(crate) details: Vec<NodeHandle>,
}

impl SemanticProperties {
    pub(crate) fn remap_cloned_relations(&mut self, clones: &HashMap<NodeHandle, NodeHandle>) {
        for targets in [
            &mut self.labelled_by,
            &mut self.described_by,
            &mut self.controls,
            &mut self.details,
        ] {
            for target in targets {
                if let Some(clone) = clones.get(target) {
                    *target = *clone;
                }
            }
        }
    }
}

impl Engine {
    pub fn accessibility_node_id(&self, handle: NodeHandle) -> Result<NodeId, EngineError> {
        self.resolve(handle)?;
        Ok(node_id(handle))
    }

    pub fn set_accessibility_role(
        &mut self,
        handle: NodeHandle,
        role: Role,
    ) -> Result<(), EngineError> {
        self.resolve(handle)?;
        self.semantics.entry(handle.index).or_default().role = Some(role);
        self.mark_dirty(div_style::InvalidationClass::Accessibility);
        Ok(())
    }

    pub fn clear_accessibility_role(&mut self, handle: NodeHandle) -> Result<(), EngineError> {
        self.resolve(handle)?;
        if let Some(semantic) = self.semantics.get_mut(&handle.index) {
            semantic.role = None;
        }
        self.mark_dirty(div_style::InvalidationClass::Accessibility);
        Ok(())
    }

    pub fn set_accessibility_label(
        &mut self,
        handle: NodeHandle,
        label: impl Into<String>,
    ) -> Result<(), EngineError> {
        self.resolve(handle)?;
        self.semantics.entry(handle.index).or_default().label = Some(label.into());
        self.mark_dirty(div_style::InvalidationClass::Accessibility);
        Ok(())
    }

    /// The label [`set_accessibility_label`](Self::set_accessibility_label) set.
    pub fn accessibility_label(&self, handle: NodeHandle) -> Result<Option<&str>, EngineError> {
        self.resolve(handle)?;
        Ok(self
            .semantics
            .get(&handle.index)
            .and_then(|semantics| semantics.label.as_deref()))
    }

    pub fn set_accessibility_description(
        &mut self,
        handle: NodeHandle,
        description: impl Into<String>,
    ) -> Result<(), EngineError> {
        self.resolve(handle)?;
        self.semantics.entry(handle.index).or_default().description = Some(description.into());
        self.mark_dirty(div_style::InvalidationClass::Accessibility);
        Ok(())
    }

    pub fn set_accessibility_value(
        &mut self,
        handle: NodeHandle,
        value: impl Into<String>,
    ) -> Result<(), EngineError> {
        self.resolve(handle)?;
        self.semantics.entry(handle.index).or_default().value = Some(value.into());
        self.mark_dirty(div_style::InvalidationClass::Accessibility);
        Ok(())
    }

    pub fn set_accessibility_live(
        &mut self,
        handle: NodeHandle,
        live: Live,
    ) -> Result<(), EngineError> {
        self.resolve(handle)?;
        self.semantics.entry(handle.index).or_default().live = Some(live);
        self.mark_dirty(div_style::InvalidationClass::Accessibility);
        Ok(())
    }

    pub fn set_accessibility_hidden(
        &mut self,
        handle: NodeHandle,
        hidden: bool,
    ) -> Result<(), EngineError> {
        self.resolve(handle)?;
        self.semantics.entry(handle.index).or_default().hidden = Some(hidden);
        self.mark_dirty(div_style::InvalidationClass::Accessibility);
        Ok(())
    }

    pub fn set_accessibility_relation(
        &mut self,
        handle: NodeHandle,
        relation: AccessibilityRelation,
        targets: &[NodeHandle],
    ) -> Result<(), EngineError> {
        self.resolve(handle)?;
        for target in targets {
            self.resolve(*target)?;
        }
        let semantics = self.semantics.entry(handle.index).or_default();
        let destination = match relation {
            AccessibilityRelation::LabelledBy => &mut semantics.labelled_by,
            AccessibilityRelation::DescribedBy => &mut semantics.described_by,
            AccessibilityRelation::Controls => &mut semantics.controls,
            AccessibilityRelation::Details => &mut semantics.details,
        };
        destination.clear();
        destination.extend_from_slice(targets);
        self.mark_dirty(div_style::InvalidationClass::Accessibility);
        Ok(())
    }

    pub fn prefers_reduced_motion(&self) -> bool {
        self.reduced_motion
    }

    pub fn set_prefers_reduced_motion(&mut self, reduced: bool) {
        if self.reduced_motion != reduced {
            self.reduced_motion = reduced;
            self.mark_dirty(div_style::InvalidationClass::Accessibility);
            self.note_media_change();
            self.evaluate_match_media_lists();
            let _ = self.sample_animations();
        }
    }

    /// Return a full initial AccessKit tree or the smallest node replacement
    /// set that brings the previously returned tree up to date.
    pub fn accessibility_update(&mut self) -> Result<TreeUpdate, EngineError> {
        let semantic_dirty = self.dirty.accessibility || !self.accessibility_initialized;
        self.update()?;
        let current = if semantic_dirty {
            self.build_accessibility_nodes()?
        } else {
            std::mem::take(&mut self.accessibility_nodes)
        };
        let full = !self.accessibility_initialized;
        let mut nodes = Vec::new();
        if full {
            nodes.extend(current.iter().map(|(id, node)| (*id, node.clone())));
        } else if semantic_dirty {
            nodes.extend(
                current
                    .iter()
                    .filter(|(id, node)| self.accessibility_nodes.get(id) != Some(*node))
                    .map(|(id, node)| (*id, node.clone())),
            );
        }
        nodes.sort_by_key(|(id, _)| id.0);
        self.announcements.mark_told();
        self.accessibility_nodes = current;
        self.accessibility_initialized = true;
        self.dirty.accessibility = false;
        let root = node_id(self.root());
        Ok(TreeUpdate {
            nodes,
            tree: full.then(|| {
                let mut tree = TreeInfo::new(root);
                tree.toolkit_name = Some("Div".into());
                tree.toolkit_version = Some(env!("CARGO_PKG_VERSION").into());
                tree
            }),
            tree_id: TreeId::ROOT,
            // The tree must hold the focused node; inert content is not in it.
            focus: self
                .focused
                .map(node_id)
                .filter(|focused| self.accessibility_nodes.contains_key(focused))
                .unwrap_or(root),
        })
    }

    /// Whether the last [`Self::accessibility_update`] is out of date.
    pub fn has_accessibility_changes(&self) -> bool {
        self.dirty.accessibility
    }

    /// The next [`Self::accessibility_update`] holds the whole tree: who gets
    /// it does not know what the earlier ones said.
    pub fn restart_accessibility_updates(&mut self) {
        self.accessibility_initialized = false;
    }

    /// Return a complete owned semantic tree without consuming the incremental
    /// AccessKit update stream. Callers can compare successive snapshots.
    pub fn accessibility_snapshot(&mut self) -> Result<Vec<(NodeId, Node)>, EngineError> {
        self.update()?;
        let mut nodes: Vec<_> = self.build_accessibility_nodes()?.into_iter().collect();
        nodes.sort_by_key(|(id, _)| id.0);
        Ok(nodes)
    }

    /// What the tree says about one element now, or `None` for one that is
    /// not in the tree.
    pub fn accessibility_node(&mut self, handle: NodeHandle) -> Result<Option<Node>, EngineError> {
        self.update()?;
        Ok(self.build_accessibility_nodes()?.remove(&node_id(handle)))
    }

    /// Whether the engine itself does `action` on this element. The states
    /// that `aria-*` attributes give an element are its own code's to change.
    pub fn has_native_accessibility_action(
        &self,
        handle: NodeHandle,
        action: AccessibilityPlatformAction,
    ) -> Result<bool, EngineError> {
        let control = self.controls.get(&handle.index).map(|control| control.role);
        Ok(match action {
            Action::Expand | Action::Collapse => {
                control == Some(FormControlRole::Select)
                    || self.element_tag(handle)? == ElementTag::Details
            }
            Action::Increment | Action::Decrement => matches!(
                control,
                Some(FormControlRole::Select | FormControlRole::Range)
            ),
            _ => true,
        })
    }

    pub fn perform_accessibility_action(
        &mut self,
        handle: NodeHandle,
        action: AccessibilityAction,
    ) -> Result<ActivationResult, EngineError> {
        self.resolve(handle)?;
        if self.is_scroll_button(handle)? {
            self.update()?;
        }
        let disabled = self.is_effectively_disabled(handle)?;
        if disabled
            && matches!(
                action,
                AccessibilityAction::SetValue(_)
                    | AccessibilityAction::ReplaceSelectedText(_)
                    | AccessibilityAction::SetTextSelection { .. }
            )
        {
            return Err(EngineError::NotEditable);
        }
        if disabled
            && matches!(
                action,
                AccessibilityAction::Click
                    | AccessibilityAction::Increment
                    | AccessibilityAction::Decrement
                    | AccessibilityAction::Expand
                    | AccessibilityAction::Collapse
                    | AccessibilityAction::SetValue(_)
                    | AccessibilityAction::ReplaceSelectedText(_)
                    | AccessibilityAction::SetTextSelection { .. }
            )
        {
            return Ok(ActivationResult { changed: vec![] });
        }
        match action {
            AccessibilityAction::Click => self.activate(handle),
            AccessibilityAction::Focus => {
                self.focus_with_origin(handle, FocusOrigin::Accessibility)?;
                Ok(ActivationResult { changed: vec![] })
            }
            AccessibilityAction::Blur => {
                self.blur(handle)?;
                Ok(ActivationResult { changed: vec![] })
            }
            AccessibilityAction::Increment => self.adjust_control(handle, ControlAdjustment::Next),
            AccessibilityAction::Decrement => {
                self.adjust_control(handle, ControlAdjustment::Previous)
            }
            AccessibilityAction::Expand => {
                let expanded = true;
                if self.element_tag(handle)? == ElementTag::Details {
                    self.set_attribute(handle, "open", "")?;
                } else {
                    self.sync_bool_attribute(handle, "open", expanded);
                }
                if let Some(control) = self.controls.get_mut(&handle.index) {
                    control.open = expanded;
                }
                self.mark_dirty(div_style::InvalidationClass::Accessibility);
                Ok(ActivationResult {
                    changed: vec![handle],
                })
            }
            AccessibilityAction::Collapse => {
                let expanded = false;
                if self.element_tag(handle)? == ElementTag::Details {
                    self.remove_attribute(handle, "open")?;
                } else {
                    self.sync_bool_attribute(handle, "open", expanded);
                }
                if let Some(control) = self.controls.get_mut(&handle.index) {
                    control.open = expanded;
                }
                self.mark_dirty(div_style::InvalidationClass::Accessibility);
                Ok(ActivationResult {
                    changed: vec![handle],
                })
            }
            AccessibilityAction::SetValue(value) => {
                if self
                    .controls
                    .get(&handle.index)
                    .is_some_and(|control| is_editable(control.role))
                    && !self.can_edit_text(handle)?
                {
                    return Err(EngineError::NotEditable);
                }
                self.set_control_value(handle, value)?;
                Ok(ActivationResult {
                    changed: vec![handle],
                })
            }
            AccessibilityAction::ReplaceSelectedText(value) => {
                self.insert_text(handle, &value)?;
                Ok(ActivationResult {
                    changed: vec![handle],
                })
            }
            AccessibilityAction::SetTextSelection { anchor, focus } => {
                self.set_selection(handle, anchor, focus)?;
                Ok(ActivationResult { changed: vec![] })
            }
            AccessibilityAction::ScrollIntoView => {
                let node = self.resolve(handle)?;
                if self.document.node(node).tag == ElementTag::Text {
                    self.reveal_text(node)?;
                    return Ok(ActivationResult { changed: vec![] });
                }
                self.scroll_into_view(
                    handle,
                    crate::ScrollIntoViewOptions {
                        block: crate::ScrollAlignment::Nearest,
                        inline: crate::ScrollAlignment::Nearest,
                        ..Default::default()
                    },
                )?;
                Ok(ActivationResult { changed: vec![] })
            }
            AccessibilityAction::ScrollPage { direction } => {
                self.scroll_accessibility_page(handle, direction)?;
                Ok(ActivationResult { changed: vec![] })
            }
            AccessibilityAction::ScrollBy { delta_x, delta_y } => {
                let (x, y) = self.scroll_offset(handle)?;
                self.scroll_to(handle, x + delta_x, y + delta_y)?;
                Ok(ActivationResult { changed: vec![] })
            }
            AccessibilityAction::SetScrollOffset { x, y } => {
                self.scroll_to(handle, x, y)?;
                Ok(ActivationResult { changed: vec![] })
            }
        }
    }

    fn scroll_accessibility_page(
        &mut self,
        handle: NodeHandle,
        direction: AccessibilityScrollDirection,
    ) -> Result<(), EngineError> {
        let node = self.resolve(handle)?;
        if !self.node_is_connected(node) {
            return Ok(());
        }
        self.update()?;
        let Some(size) = self.retained_authored_box_size(node) else {
            return Ok(());
        };
        if size.width <= div_geometry::LayoutUnit::zero()
            || size.height <= div_geometry::LayoutUnit::zero()
        {
            return Ok(());
        }
        let Some(area) = self.retained_authored_scroll_area(node) else {
            return Ok(());
        };
        // AXObject::Scroll uses float bounds * 4 / 5 before ClampRound<int>.
        let page_x = (size.width.to_f32() * 4.0 / 5.0).round().max(1.0) as i32;
        let page_y = (size.height.to_f32() * 4.0 / 5.0).round().max(1.0) as i32;
        let (range_x, range_y) = area.limits();
        let initial = self.device_scroll_offset(handle)?;
        let (mut x, mut y) = whole_scroll_offset(initial);
        let min_x = range_x.0 as i32;
        let max_x = range_x.1 as i32;
        let min_y = range_y.0 as i32;
        let max_y = range_y.1 as i32;
        match direction {
            AccessibilityScrollDirection::Up => {
                if y == min_y {
                    return Ok(());
                }
                y = y.saturating_sub(page_y).max(min_y);
            }
            AccessibilityScrollDirection::Down => {
                if y == max_y {
                    return Ok(());
                }
                y = y.saturating_add(page_y).min(max_y);
            }
            AccessibilityScrollDirection::Left => {
                if x == min_x {
                    return Ok(());
                }
                x = x.saturating_sub(page_x).max(min_x);
            }
            AccessibilityScrollDirection::Right => {
                if x == max_x {
                    return Ok(());
                }
                x = x.saturating_add(page_x).min(max_x);
            }
        }
        // The instant AX programmatic route clamps/cancels through the same
        // retained state but does not select a new mandatory snap endpoint.
        // The early endpoint return above must not cancel an active animation.
        let (x, y) = area.clamp_offset(x as f64, y as f64);
        self.scroll_to_resolved(handle, x, y)
    }

    /// Validate and lower a platform AccessKit request to the engine's typed
    /// action vocabulary. Text offsets are converted from characters to UTF-8
    /// byte boundaries before entering the editing pipeline.
    pub fn accessibility_action_from_request(
        &self,
        request: &ActionRequest,
    ) -> Result<(NodeHandle, AccessibilityAction), EngineError> {
        if request.target_tree != TreeId::ROOT {
            return Err(EngineError::InvalidInput(
                "accessibility action targets a foreign tree",
            ));
        }
        let handle = self.handle_from_accessibility_id(request.target_node)?;
        let action = match request.action {
            Action::Click => AccessibilityAction::Click,
            Action::Focus => AccessibilityAction::Focus,
            Action::Blur => AccessibilityAction::Blur,
            Action::Collapse => AccessibilityAction::Collapse,
            Action::Expand => AccessibilityAction::Expand,
            Action::Decrement => AccessibilityAction::Decrement,
            Action::Increment => AccessibilityAction::Increment,
            Action::ReplaceSelectedText => match request.data.as_ref() {
                Some(ActionData::Value(value)) => {
                    AccessibilityAction::ReplaceSelectedText(value.to_string())
                }
                _ => return Err(EngineError::InvalidInput("accessibility action needs text")),
            },
            Action::ScrollIntoView => AccessibilityAction::ScrollIntoView,
            Action::ScrollDown | Action::ScrollUp | Action::ScrollLeft | Action::ScrollRight => {
                AccessibilityAction::directional_scroll(request.action).ok_or(
                    EngineError::InvalidInput("unknown directional accessibility action"),
                )?
            }
            Action::SetScrollOffset => match request.data.as_ref() {
                Some(ActionData::SetScrollOffset(point)) => AccessibilityAction::SetScrollOffset {
                    x: point.x,
                    y: point.y,
                },
                _ => {
                    return Err(EngineError::InvalidInput(
                        "accessibility action needs a scroll offset",
                    ))
                }
            },
            Action::SetTextSelection => match request.data.as_ref() {
                Some(ActionData::SetTextSelection(selection)) => {
                    let control = self
                        .controls
                        .get(&handle.index)
                        .ok_or(EngineError::NotEditable)?;
                    let offset = |position| {
                        crate::text_runs::value_offset(self, handle, control, position)
                            .ok_or(EngineError::InvalidSelection)
                    };
                    AccessibilityAction::SetTextSelection {
                        anchor: offset(&selection.anchor)?,
                        focus: offset(&selection.focus)?,
                    }
                }
                _ => {
                    return Err(EngineError::InvalidInput(
                        "accessibility action needs a text selection",
                    ))
                }
            },
            Action::SetValue => match request.data.as_ref() {
                Some(ActionData::Value(value)) => AccessibilityAction::SetValue(value.to_string()),
                Some(ActionData::NumericValue(value)) => {
                    AccessibilityAction::SetValue(value.to_string())
                }
                _ => {
                    return Err(EngineError::InvalidInput(
                        "accessibility action needs a value",
                    ))
                }
            },
            _ => {
                return Err(EngineError::InvalidInput(
                    "unsupported accessibility action",
                ))
            }
        };
        Ok((handle, action))
    }

    pub(crate) fn handle_from_accessibility_id(
        &self,
        id: NodeId,
    ) -> Result<NodeHandle, EngineError> {
        // The top bits mark the nodes that stand for a part of an element:
        // its first text run, a list item's marker, or a further run.
        let handle = if id.0 >> 62 == 3 {
            crate::text_runs::run_owner(self, id).ok_or(EngineError::StaleHandle)?
        } else {
            let raw = id.0 & !(3_u64 << 62);
            NodeHandle {
                document: self.id,
                index: (raw >> 32) as u32,
                generation: raw as u32,
            }
        };
        self.resolve(handle)?;
        Ok(handle)
    }

    /// The scroll position, limits and actions of a scroll container.
    pub(crate) fn set_accessibility_scroll(
        &self,
        dom_id: DomNodeId,
        data: &div_dom::NodeData,
        node: &mut Node,
    ) {
        if let Some(area) = self
            .retained_authored_scroll_area(dom_id)
            .filter(|area| area.is_scroll_container())
        {
            // AX lookup uses the authored layout box. Programmatic fieldset
            // scrolling delegates to its content, but the AX wrapper does not.
            let dimensions = self.retained_element_dimensions(dom_id);
            let user_scrollable = (area.overflow_x.is_scrollable()
                && dimensions[2] != dimensions[0])
                || (area.overflow_y.is_scrollable() && dimensions[3] != dimensions[1]);
            // Blink147 advertises every directional action once either axis
            // is user-scrollable. Hidden remains programmatic-only. Actions
            // execute target-aware physical pages through the shared Engine.
            if user_scrollable {
                node.add_action(Action::ScrollDown);
                node.add_action(Action::ScrollUp);
                node.add_action(Action::ScrollLeft);
                node.add_action(Action::ScrollRight);
            }
            let (x_range, y_range) = area.limits();
            node.set_scroll_x(self.css_scroll(data.scroll_left as f64));
            node.set_scroll_x_min(self.css_scroll(x_range.0));
            node.set_scroll_x_max(self.css_scroll(x_range.1));
            node.set_scroll_y(self.css_scroll(data.scroll_top as f64));
            node.set_scroll_y_min(self.css_scroll(y_range.0));
            node.set_scroll_y_max(self.css_scroll(y_range.1));
        }
    }

    pub(crate) fn accessibility_bounds(&self, dom_id: DomNodeId) -> Option<Rect> {
        if let Some(place) = self.canvas_focus_bounds(dom_id) {
            return Some(place);
        }
        self.node_bounds(dom_id).map(|bounds| {
            let bounds = self.css_rect(bounds);
            Rect::new(
                bounds.x as f64,
                bounds.y as f64,
                (bounds.x + bounds.width) as f64,
                (bounds.y + bounds.height) as f64,
            )
        })
    }
}

pub(crate) fn inferred_role(
    tag: ElementTag,
    control: Option<FormControlRole>,
    is_root: bool,
) -> Role {
    if is_root {
        return Role::Window;
    }
    if let Some(control) = control {
        return match control {
            FormControlRole::Button => Role::Button,
            FormControlRole::TextInput => Role::TextInput,
            FormControlRole::ColorInput => Role::ColorWell,
            FormControlRole::DateInput => Role::DateInput,
            FormControlRole::FileInput => Role::Button,
            FormControlRole::Checkbox => Role::CheckBox,
            FormControlRole::Radio => Role::RadioButton,
            FormControlRole::TextArea => Role::MultilineTextInput,
            FormControlRole::Select => Role::ComboBox,
            FormControlRole::Option => Role::ListBoxOption,
            FormControlRole::OptGroup => Role::Group,
            FormControlRole::Range => Role::Slider,
            FormControlRole::Meter => Role::Meter,
            FormControlRole::Progress => Role::ProgressIndicator,
            FormControlRole::Fieldset => Role::Group,
            FormControlRole::Legend => Role::Legend,
        };
    }
    match tag {
        ElementTag::Text => Role::TextRun,
        ElementTag::Break => Role::LineBreak,
        ElementTag::Image => Role::Image,
        ElementTag::Canvas => Role::Canvas,
        ElementTag::Svg => Role::SvgRoot,
        ElementTag::IFrame => Role::Iframe,
        ElementTag::Object | ElementTag::Embed => Role::EmbeddedObject,
        ElementTag::Audio => Role::Audio,
        ElementTag::Video => Role::Video,
        ElementTag::Table => Role::Table,
        ElementTag::TableCaption => Role::Caption,
        ElementTag::TableHead | ElementTag::TableBody | ElementTag::TableFoot => Role::RowGroup,
        ElementTag::TableRow => Role::Row,
        ElementTag::TableCell => Role::Cell,
        ElementTag::TableHeaderCell => Role::ColumnHeader,
        ElementTag::Details => Role::Details,
        ElementTag::Summary => Role::DisclosureTriangle,
        ElementTag::Form => Role::Form,
        ElementTag::Ruby => Role::Ruby,
        ElementTag::RubyText => Role::RubyAnnotation,
        _ => Role::GenericContainer,
    }
}

/// The role of an element the engine knows by its local name rather than its
/// tag. `aria.rs` handles the names whose role depends on where the element
/// stands. The site's element table reads this function.
pub(crate) fn named_role(local_name: &str) -> Option<Role> {
    match local_name {
        "a" => Some(Role::Link),
        "abbr" => Some(Role::Abbr),
        "address" => Some(Role::Group),
        "area" => Some(Role::Link),
        "article" => Some(Role::Article),
        "aside" => Some(Role::Complementary),
        "blockquote" => Some(Role::Blockquote),
        "code" => Some(Role::Code),
        "dd" => Some(Role::Definition),
        "del" => Some(Role::ContentDeletion),
        "dfn" => Some(Role::Term),
        "dialog" => Some(Role::Dialog),
        "dl" => Some(Role::DescriptionList),
        "dt" => Some(Role::Term),
        "em" => Some(Role::Emphasis),
        "fieldset" => Some(Role::Group),
        "figcaption" => Some(Role::FigureCaption),
        "figure" => Some(Role::Figure),
        "footer" => Some(Role::ContentInfo),
        "form" => Some(Role::Form),
        "h1" => Some(Role::Heading),
        "h2" => Some(Role::Heading),
        "h3" => Some(Role::Heading),
        "h4" => Some(Role::Heading),
        "h5" => Some(Role::Heading),
        "h6" => Some(Role::Heading),
        "header" => Some(Role::Banner),
        "hr" => Some(Role::Splitter),
        "ins" => Some(Role::ContentInsertion),
        "legend" => Some(Role::Legend),
        "li" => Some(Role::ListItem),
        "main" => Some(Role::Main),
        "mark" => Some(Role::Mark),
        "math" => Some(Role::Math),
        "menu" => Some(Role::List),
        "nav" => Some(Role::Navigation),
        "ol" => Some(Role::List),
        "output" => Some(Role::Status),
        "p" => Some(Role::Paragraph),
        "s" => Some(Role::ContentDeletion),
        "search" => Some(Role::Search),
        "section" => Some(Role::Region),
        "strong" => Some(Role::Strong),
        "time" => Some(Role::Time),
        "ul" => Some(Role::List),
        _ => None,
    }
}

/// The `modal` flag a `dialog` element reports, as Chromium 147 computes it.
/// Only a dialog role has the flag. `aria-modal` changes the flag and nothing
/// else: inertness follows `showModal()` alone. An empty value is no value,
/// `false` is matched without case, and any other value counts as true.
pub(crate) fn dialog_reports_modal(
    role: Role,
    in_modal_state: bool,
    aria_modal: Option<&str>,
) -> bool {
    if !matches!(role, Role::Dialog | Role::AlertDialog) {
        return false;
    }
    match aria_modal {
        None | Some("") => in_modal_state,
        Some(value) => !value.eq_ignore_ascii_case("false"),
    }
}

fn is_editable(role: FormControlRole) -> bool {
    matches!(role, FormControlRole::TextInput | FormControlRole::TextArea)
}

pub(crate) fn node_id(handle: NodeHandle) -> NodeId {
    NodeId(((handle.index as u64) << 32) | handle.generation as u64)
}

pub(crate) fn text_node_id(handle: NodeHandle) -> NodeId {
    NodeId(node_id(handle).0 | (1_u64 << 63))
}

#[cfg(test)]
mod tests {
    use super::*;
    use accesskit::{TextPosition, TextSelection, Toggled};
    use div_style::{Display, LengthValue, StyleProperty};

    fn mounted_control(engine: &mut Engine, tag: ElementTag) -> NodeHandle {
        let node = engine.create_element(tag).unwrap();
        engine.append_child(engine.root(), node).unwrap();
        engine
            .set_property(node, StyleProperty::Display, Display::Block.into())
            .unwrap();
        engine
            .set_property(node, StyleProperty::Width, LengthValue::px(80.0).into())
            .unwrap();
        engine
            .set_property(node, StyleProperty::Height, LengthValue::px(24.0).into())
            .unwrap();
        node
    }

    #[test]
    fn initial_tree_infers_control_semantics_bounds_and_stable_ids() {
        let mut engine =
            Engine::new(crate::ViewportMetrics::from_logical_size(200.0, 100.0, 1.0).unwrap())
                .unwrap();
        let checkbox = mounted_control(&mut engine, ElementTag::Input);
        engine.set_attribute(checkbox, "type", "checkbox").unwrap();
        engine.set_accessibility_label(checkbox, "Ship").unwrap();
        let update = engine.accessibility_update().unwrap();
        assert!(update.tree.is_some());
        assert_eq!(
            update.focus,
            engine.accessibility_node_id(engine.root()).unwrap()
        );
        let (_, node) = update
            .nodes
            .iter()
            .find(|(id, _)| *id == engine.accessibility_node_id(checkbox).unwrap())
            .unwrap();
        assert_eq!(node.role(), Role::CheckBox);
        assert_eq!(node.label(), Some("Ship"));
        assert!(node.bounds().is_some());
        assert!(node.supports_action(Action::Click));
    }

    #[test]
    fn cloned_subtree_relations_target_cloned_descendants() {
        let mut engine =
            Engine::new(crate::ViewportMetrics::from_logical_size(200.0, 100.0, 1.0).unwrap())
                .unwrap();
        let group = engine.create_element(ElementTag::Div).unwrap();
        let label = engine.create_element(ElementTag::Span).unwrap();
        engine.append_child(group, label).unwrap();
        // A label that says nothing names nothing.
        let words = engine.create_element(ElementTag::Text).unwrap();
        engine.set_text(words, "Fruit").unwrap();
        engine.append_child(label, words).unwrap();
        engine
            .set_accessibility_relation(group, AccessibilityRelation::LabelledBy, &[label])
            .unwrap();
        let cloned_group = engine.clone_subtree(group).unwrap();
        let cloned_label = engine.children(cloned_group).unwrap()[0];
        engine.append_child(engine.root(), cloned_group).unwrap();
        let snapshot = engine.accessibility_snapshot().unwrap();
        let cloned_id = engine.accessibility_node_id(cloned_group).unwrap();
        let label_id = engine.accessibility_node_id(cloned_label).unwrap();
        let (_, node) = snapshot.iter().find(|(id, _)| *id == cloned_id).unwrap();
        assert_eq!(node.labelled_by(), &[label_id]);
    }

    #[test]
    fn unchanged_updates_are_empty_and_actions_share_control_state() {
        let mut engine =
            Engine::new(crate::ViewportMetrics::from_logical_size(200.0, 100.0, 1.0).unwrap())
                .unwrap();
        let checkbox = mounted_control(&mut engine, ElementTag::Input);
        engine.set_attribute(checkbox, "type", "checkbox").unwrap();
        engine.accessibility_update().unwrap();
        let unchanged = engine.accessibility_update().unwrap();
        assert!(unchanged.nodes.is_empty());
        engine
            .perform_accessibility_action(checkbox, AccessibilityAction::Click)
            .unwrap();
        assert!(engine.control_state(checkbox).unwrap().unwrap().checked);
        let changed = engine.accessibility_update().unwrap();
        assert_eq!(changed.nodes.len(), 1);
        assert_eq!(changed.nodes[0].1.toggled(), Some(Toggled::True));
    }

    #[test]
    fn complete_snapshot_does_not_consume_incremental_updates() {
        let mut engine =
            Engine::new(crate::ViewportMetrics::from_logical_size(200.0, 100.0, 1.0).unwrap())
                .unwrap();
        let button = mounted_control(&mut engine, ElementTag::Button);
        engine.set_accessibility_label(button, "Run").unwrap();
        let id = engine.accessibility_node_id(button).unwrap();
        let snapshot = engine.accessibility_snapshot().unwrap();
        assert_eq!(
            snapshot
                .iter()
                .find(|(node_id, _)| *node_id == id)
                .unwrap()
                .1
                .label(),
            Some("Run")
        );
        assert!(engine.accessibility_update().unwrap().tree.is_some());

        engine.set_accessibility_label(button, "Stop").unwrap();
        let snapshot = engine.accessibility_snapshot().unwrap();
        assert_eq!(
            snapshot
                .iter()
                .find(|(node_id, _)| *node_id == id)
                .unwrap()
                .1
                .label(),
            Some("Stop")
        );
        let update = engine.accessibility_update().unwrap();
        assert_eq!(update.nodes.len(), 1);
        assert_eq!(update.nodes[0].0, id);
    }

    #[test]
    fn editable_controls_expose_text_runs_and_selection() {
        let mut engine =
            Engine::new(crate::ViewportMetrics::from_logical_size(200.0, 100.0, 1.0).unwrap())
                .unwrap();
        let input = mounted_control(&mut engine, ElementTag::Input);
        engine.set_control_value(input, "a👩‍💻").unwrap();
        engine.set_selection(input, 1, "a👩‍💻".len()).unwrap();
        let update = engine.accessibility_update().unwrap();
        let text = update
            .nodes
            .iter()
            .find(|(id, _)| *id == text_node_id(input))
            .unwrap();
        assert_eq!(text.1.role(), Role::TextRun);
        // AccessKit reads the selection from the field, not from its runs.
        let field = engine.accessibility_node(input).unwrap().unwrap();
        let selection = field.text_selection().unwrap();
        assert_eq!(selection.anchor.node, text_node_id(input));
        assert_eq!(selection.anchor.character_index, 1);
        assert_eq!(selection.focus.character_index, 2);
    }

    /// A screen reader asks for the line it reads, which is a run of the text.
    #[test]
    fn a_line_of_the_page_scrolls_its_text_into_view() {
        let mut engine =
            Engine::new(crate::ViewportMetrics::from_logical_size(200.0, 100.0, 1.0).unwrap())
                .unwrap();
        let scroller = engine.create_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), scroller).unwrap();
        let style = "display: block; height: 100px; overflow: auto";
        engine.set_attribute(scroller, "style", style).unwrap();
        let mut texts = Vec::new();
        for _ in 0..2 {
            let block = engine.create_element(ElementTag::Div).unwrap();
            engine.append_child(scroller, block).unwrap();
            let style = "display: block; height: 400px; white-space: pre";
            engine.set_attribute(block, "style", style).unwrap();
            let text = engine.create_text("one\ntwo").unwrap();
            engine.append_child(block, text).unwrap();
            texts.push(text);
        }
        let update = engine.accessibility_update().unwrap();
        for text in texts {
            let runs = (0..2).map(|index| crate::text_runs::run_id(text, index));
            for id in runs {
                assert!(update.nodes.iter().any(|(own, _)| *own == id));
                let request = ActionRequest {
                    action: Action::ScrollIntoView,
                    target_tree: TreeId::ROOT,
                    target_node: id,
                    data: None,
                };
                let (target, action) = engine.accessibility_action_from_request(&request).unwrap();
                assert_eq!(target, text);
                engine.perform_accessibility_action(target, action).unwrap();
            }
        }
        // The second text starts at 400.
        assert!(engine.scroll_offset(scroller).unwrap().1 > 300.0);
    }

    #[test]
    fn platform_requests_validate_ids_and_convert_character_offsets() {
        let mut engine =
            Engine::new(crate::ViewportMetrics::from_logical_size(200.0, 100.0, 1.0).unwrap())
                .unwrap();
        let input = mounted_control(&mut engine, ElementTag::Input);
        engine.set_control_value(input, "a👩‍💻z").unwrap();
        let request = ActionRequest {
            action: Action::SetTextSelection,
            target_tree: TreeId::ROOT,
            target_node: text_node_id(input),
            data: Some(ActionData::SetTextSelection(TextSelection {
                anchor: TextPosition {
                    node: text_node_id(input),
                    character_index: 1,
                },
                // The emoji is one character: AccessKit counts what the
                // caret steps over, not code points.
                focus: TextPosition {
                    node: text_node_id(input),
                    character_index: 2,
                },
            })),
        };
        let (target, action) = engine.accessibility_action_from_request(&request).unwrap();
        assert_eq!(target, input);
        assert_eq!(
            action,
            AccessibilityAction::SetTextSelection {
                anchor: 1,
                focus: "a👩‍💻".len(),
            }
        );
        engine.perform_accessibility_action(target, action).unwrap();
        assert_eq!(
            engine.control_state(input).unwrap().unwrap().selection(),
            (1, "a👩‍💻".len())
        );
    }
}
