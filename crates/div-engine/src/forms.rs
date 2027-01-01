//! Native form ownership, labels, form buttons and reset, and ordered radio
//! registration over the retained tree.

use crate::selector_match::TEXT_FIELD_TYPES;
use crate::{Engine, EngineError, NodeHandle};
use div_dom::{ElementTag, FormControlRole, NodeId};
use div_style::InvalidationClass;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RadioGroupScope {
    Document,
    Form(NodeHandle),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RadioAssociation {
    scope: Option<RadioGroupScope>,
    name: String,
}

/// What a click that no listener cancelled does through a label, a form
/// button or a summary: the target itself, or the nearest ancestor that acts
/// on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickActivation {
    /// A label clicks its control.
    Label { control: NodeHandle },
    /// `submitter`, a submit button, submits its form.
    Submit {
        form: NodeHandle,
        submitter: NodeHandle,
    },
    /// A reset button resets its form.
    Reset { form: NodeHandle },
    /// A summary opens or closes its details.
    Details { details: NodeHandle },
}

/// What Enter does in the focused element, once no listener cancelled its
/// `keypress`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnterKeyAction {
    /// Nothing: a select, or no form control.
    None,
    /// A textarea inserts a line break.
    LineBreak,
    /// A button, and an input that opens a chooser, is clicked.
    Click,
    /// The summary that has the focus, or that is around the element that has
    /// it, is clicked, or the `details` that shows a summary line of its own.
    OpenDetails { summary: NodeHandle },
    /// Any other input submits its form implicitly. A text field commits its
    /// edit first.
    Submit { text_field: bool },
}

/// How a form submits when Enter is pressed in one of its fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImplicitSubmission {
    /// By a click on its first submit button.
    Click(NodeHandle),
    /// Without a submitter: the form has no submit button.
    Submit(NodeHandle),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FormButton {
    Submit,
    Reset,
}

/// Labels (HTML Standard, "The label element"). What the standard leaves to
/// the platform is Chromium 147's, recorded in `forms-activation-v1`.
impl Engine {
    pub(crate) fn is_label(&self, handle: NodeHandle) -> Result<bool, EngineError> {
        Ok(self.local_name(handle)? == Some("label"))
    }

    /// HTML's labelable elements: the form controls that a label can name.
    fn is_labelable(&self, handle: NodeHandle) -> Result<bool, EngineError> {
        Ok(match self.local_name(handle)? {
            Some("button" | "meter" | "output" | "progress" | "select" | "textarea") => true,
            Some("input") => self.input_type(handle)? != Some("hidden"),
            _ => false,
        })
    }

    /// The control `label` names, as the DOM's `HTMLLabelElement.control`:
    /// the element whose ID is its `for`, if that is labelable, or without a
    /// `for` its first labelable descendant. `None` for any other element.
    pub fn labeled_control(&self, label: NodeHandle) -> Result<Option<NodeHandle>, EngineError> {
        if !self.is_label(label)? {
            return Ok(None);
        }
        if let Some(id) = self.attribute(label, "for")? {
            if !self.is_connected(label)? {
                return Ok(None);
            }
            let Some(control) = self.element_by_id(id) else {
                return Ok(None);
            };
            return Ok(self.is_labelable(control)?.then_some(control));
        }
        let mut stack = self.children(label)?;
        stack.reverse();
        while let Some(node) = stack.pop() {
            if self.is_labelable(node)? {
                return Ok(Some(node));
            }
            stack.extend(self.children(node)?.into_iter().rev());
        }
        Ok(None)
    }

    /// Whether a label among `nodes` names `control`.
    pub(crate) fn is_labeled_by_any(
        &self,
        control: NodeHandle,
        nodes: &[NodeHandle],
    ) -> Result<bool, EngineError> {
        if !self.is_labelable(control)? {
            return Ok(false);
        }
        for &node in nodes {
            // Comparing the ID first avoids a search of the document.
            if self.is_label(node)?
                && self
                    .attribute(node, "for")?
                    .is_none_or(|id| self.attribute(control, "id") == Ok(Some(id)))
                && self.labeled_control(node)? == Some(control)
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// HTML's interactive content, whose clicks a label around it leaves
    /// alone. A `tabindex` does not make an element interactive.
    fn is_interactive_content(&self, handle: NodeHandle) -> Result<bool, EngineError> {
        Ok(match self.local_name(handle)? {
            Some("button" | "details" | "embed" | "iframe" | "label" | "select" | "textarea") => {
                true
            }
            Some("a") => self.attribute(handle, "href")?.is_some(),
            Some("img" | "object") => self.attribute(handle, "usemap")?.is_some(),
            Some("audio" | "video") => self.attribute(handle, "controls")?.is_some(),
            Some("input") => self.input_type(handle)? != Some("hidden"),
            _ => false,
        })
    }

    /// What an uncancelled click on `target` does through a label or a form
    /// button. A label does nothing when the click is on interactive content
    /// inside it or on its own control, or when its control is disabled.
    pub fn click_activation(
        &self,
        target: NodeHandle,
    ) -> Result<Option<ClickActivation>, EngineError> {
        let path = self.path_to_root(target)?;
        let mut in_interactive_content = false;
        for &node in &path {
            if !in_interactive_content {
                if let Some(control) = self.labeled_control(node)? {
                    if !path.contains(&control) && !self.is_effectively_disabled(control)? {
                        return Ok(Some(ClickActivation::Label { control }));
                    }
                }
            }
            if let Some(button) = self.form_button(node)? {
                if !self.is_effectively_disabled(node)? {
                    return Ok(self.form_owner(node)?.map(|form| match button {
                        FormButton::Submit => ClickActivation::Submit {
                            form,
                            submitter: node,
                        },
                        FormButton::Reset => ClickActivation::Reset { form },
                    }));
                }
            }
            in_interactive_content |= self.is_interactive_content(node)?;
        }
        Ok(self
            .details_clicked_from(target)?
            .map(|details| ClickActivation::Details { details }))
    }
}

/// Submission and reset (HTML Standard, "Form submission", "Implicit
/// submission" and "Resetting a form").
impl Engine {
    fn form_button(&self, handle: NodeHandle) -> Result<Option<FormButton>, EngineError> {
        Ok(match self.element_tag(handle)? {
            // A missing or unknown type submits.
            ElementTag::Button => match self.attribute(handle, "type")? {
                Some(kind) if kind.eq_ignore_ascii_case("button") => None,
                Some(kind) if kind.eq_ignore_ascii_case("reset") => Some(FormButton::Reset),
                _ => Some(FormButton::Submit),
            },
            ElementTag::Input => match self.input_type(handle)? {
                Some("submit" | "image") => Some(FormButton::Submit),
                Some("reset") => Some(FormButton::Reset),
                _ => None,
            },
            _ => None,
        })
    }

    /// Whether the element is one of HTML's submit buttons, disabled or not.
    pub fn is_submit_button(&self, handle: NodeHandle) -> Result<bool, EngineError> {
        Ok(self.form_button(handle)? == Some(FormButton::Submit))
    }

    /// Whether the element is an `output`, which has a form owner but is not
    /// a control: it takes no input and submits nothing.
    pub fn is_output(&self, handle: NodeHandle) -> Result<bool, EngineError> {
        Ok(self.local_name(handle)? == Some("output"))
    }

    /// The `output` elements that `form` owns, in tree order.
    pub fn form_outputs(&self, form: NodeHandle) -> Result<Vec<NodeHandle>, EngineError> {
        let mut outputs = Vec::new();
        let mut pending = vec![self.tree_root(form)?];
        while let Some(node) = pending.pop() {
            if self.is_output(node)? && self.form_owner(node)? == Some(form) {
                outputs.push(node);
            }
            pending.extend(self.children(node)?.into_iter().rev());
        }
        Ok(outputs)
    }

    /// The controls that `form` owns, in tree order.
    pub(crate) fn form_controls(&self, form: NodeHandle) -> Result<Vec<NodeHandle>, EngineError> {
        let mut controls = Vec::new();
        let mut stack = vec![self.tree_root(form)?];
        while let Some(node) = stack.pop() {
            if self.controls.contains_key(&node.index) && self.associated_form(node)? == Some(form)
            {
                controls.push(node);
            }
            stack.extend(self.children(node)?.into_iter().rev());
        }
        Ok(controls)
    }

    fn is_text_field(&self, handle: NodeHandle) -> Result<bool, EngineError> {
        Ok(self
            .input_type(handle)?
            .is_some_and(|kind| TEXT_FIELD_TYPES.contains(&kind)))
    }

    /// What Enter does in `handle`.
    pub fn enter_key_action(&self, handle: NodeHandle) -> Result<EnterKeyAction, EngineError> {
        Ok(match self.element_tag(handle)? {
            ElementTag::Button => EnterKeyAction::Click,
            ElementTag::TextArea => EnterKeyAction::LineBreak,
            ElementTag::Input => match self.input_type(handle)? {
                Some("button" | "submit" | "reset" | "image" | "color" | "file") => {
                    EnterKeyAction::Click
                }
                _ => EnterKeyAction::Submit {
                    text_field: self.is_text_field(handle)?,
                },
            },
            _ if self.is_link(handle) => EnterKeyAction::Click,
            _ => match self.details_key_target(handle)? {
                Some(summary) => EnterKeyAction::OpenDetails { summary },
                None => EnterKeyAction::None,
            },
        })
    }

    /// How Enter in `field` submits its form: through the first submit
    /// button the form owns, and not at all when that one is disabled. A form
    /// without one submits only from a text field that is its only text
    /// field; disabled text fields count.
    pub fn implicit_submission(
        &self,
        field: NodeHandle,
    ) -> Result<Option<ImplicitSubmission>, EngineError> {
        let Some(form) = self.associated_form(field)? else {
            return Ok(None);
        };
        let mut text_fields = 0;
        for control in self.form_controls(form)? {
            if self.is_submit_button(control)? {
                return Ok((!self.is_effectively_disabled(control)?)
                    .then_some(ImplicitSubmission::Click(control)));
            }
            text_fields += usize::from(self.is_text_field(control)?);
        }
        Ok((text_fields == 1 && self.is_text_field(field)?)
            .then_some(ImplicitSubmission::Submit(form)))
    }

    /// Remember the authored `value` and `selected` that a reset restores.
    /// The control's live state is written to the same attributes, but not
    /// through here.
    pub(crate) fn note_control_default(
        &mut self,
        handle: NodeHandle,
        name: &str,
        value: Option<&str>,
    ) {
        if let Some(control) = self.controls.get_mut(&handle.index) {
            match name {
                "value" if control.role != div_dom::FormControlRole::TextArea => {
                    control.default_value = value.map(str::to_owned);
                }
                "selected" => control.default_selected = value.is_some(),
                _ => {}
            }
        }
    }

    /// Whether the `value` attribute is only the control's default now, as
    /// HTML's dirty value flag says for a text field, a range,
    /// a color and a date. Its live value then stays when the attribute
    /// changes. For the other controls the attribute is the value.
    pub(crate) fn value_attribute_is_default(&self, handle: NodeHandle) -> bool {
        use div_dom::FormControlRole as Role;
        self.controls.get(&handle.index).is_some_and(|control| {
            control.value_dirty
                && matches!(
                    control.role,
                    Role::TextInput | Role::Range | Role::ColorInput | Role::DateInput
                )
        }) && !matches!(self.input_type(handle), Ok(Some("hidden" | "image")))
    }

    /// Give every control that `form` owns, disabled ones included, its
    /// default state back. A checkbox stays indeterminate, and a hidden input
    /// and a button keep their value.
    pub fn reset_form_controls(&mut self, form: NodeHandle) -> Result<(), EngineError> {
        let controls = self.form_controls(form)?;
        for &control in &controls {
            match self.element_tag(control)? {
                ElementTag::Input => match self.input_type(control)? {
                    Some("checkbox" | "radio") => self.reset_checkedness(control)?,
                    Some("hidden" | "button" | "submit" | "reset" | "image") => {}
                    _ => self.reset_control_value(control)?,
                },
                ElementTag::TextArea => self.reset_control_value(control)?,
                ElementTag::Select => self.reset_select(control)?,
                _ => {}
            }
        }
        // After every radio, because checking one marks its group as changed.
        for control in controls {
            self.clean_checkedness(control);
            self.set_invalid_reported(control, false);
            // Chrome 147 keeps that of a box (`selectors-cascade-v1`).
            if !matches!(self.input_type(control)?, Some("checkbox" | "radio")) {
                self.set_user_validity(control, false);
            }
        }
        Ok(())
    }

    /// The options take their authored selectedness, and the select the value
    /// of the option that leaves selected. Div also takes a `value` attribute
    /// on the select, which stands when no option has `selected`.
    fn reset_select(&mut self, select: NodeHandle) -> Result<(), EngineError> {
        self.reset_control_value(select)?;
        self.settle(select)?;
        let options = self.list_of_options(select)?;
        for &option in &options {
            if let Some(control) = self.controls.get_mut(&option.index) {
                let selected = control.default_selected;
                control.selected = selected;
                self.sync_bool_attribute(option, "selected", selected);
            }
        }
        let authored_value = self
            .control_state(select)?
            .is_some_and(|control| control.default_value.is_some());
        if authored_value
            && !options
                .iter()
                .any(|option| self.controls[&option.index].default_selected)
        {
            return Ok(());
        }
        if let Some(&option) = self.selected_options(select)?.first() {
            let value = self.option_value(option)?;
            return self.set_control_value(select, value);
        }
        Ok(())
    }
}

impl Engine {
    /// Query the current associated form without layout or mutation.
    /// Non-form-associated native kinds return `None`. Detached controls use
    /// their nearest form ancestor; connected explicit associations use the
    /// first ID match, which must itself be a form. Invalid handles fail.
    pub fn associated_form(&self, handle: NodeHandle) -> Result<Option<NodeHandle>, EngineError> {
        if self.is_output(handle)? {
            return self.form_owner(handle);
        }
        let tag = self.element_tag(handle)?;
        if !matches!(
            tag,
            ElementTag::Input
                | ElementTag::Button
                | ElementTag::Select
                | ElementTag::TextArea
                | ElementTag::Fieldset
                | ElementTag::Object
        ) {
            return Ok(None);
        }
        self.form_owner(handle)
    }

    pub(crate) fn form_owner(&self, handle: NodeHandle) -> Result<Option<NodeHandle>, EngineError> {
        self.resolve(handle)?;
        if let Some(id) = self.attribute(handle, "form")? {
            if self.is_connected(handle)? {
                return Ok(self
                    .element_by_id(id)
                    .filter(|candidate| self.element_tag(*candidate) == Ok(ElementTag::Form)));
            }
        }
        let mut current = self.parent(handle)?;
        while let Some(parent) = current {
            if self.element_tag(parent)? == ElementTag::Form {
                return Ok(Some(parent));
            }
            current = self.parent(parent)?;
        }
        Ok(None)
    }

    fn radio_association(
        &self,
        handle: NodeHandle,
    ) -> Result<Option<RadioAssociation>, EngineError> {
        self.resolve(handle)?;
        if !self
            .controls
            .get(&handle.index)
            .is_some_and(|c| c.role == FormControlRole::Radio)
        {
            return Ok(None);
        }
        let scope = if let Some(form) = self.form_owner(handle)? {
            Some(RadioGroupScope::Form(form))
        } else if self.is_connected(handle)? {
            Some(RadioGroupScope::Document)
        } else {
            None
        };
        Ok(Some(RadioAssociation {
            scope,
            name: self.attribute(handle, "name")?.unwrap_or_default().into(),
        }))
    }

    /// Keep registration state through removal and insertion separately.
    /// Scanning only the final tree loses temporary form-owner transitions and
    /// makes the first checked descendant win rather than the last inserted one.
    pub(crate) fn reset_radio_association(
        &mut self,
        handle: NodeHandle,
    ) -> Result<(), EngineError> {
        let Some(association) = self.radio_association(handle)? else {
            self.radio_associations.remove(&handle.index);
            return Ok(());
        };
        if self.radio_associations.get(&handle.index) == Some(&association) {
            return Ok(());
        }
        self.radio_associations.remove(&handle.index);
        if association.scope.is_some()
            && !association.name.is_empty()
            && self.controls[&handle.index].checked
        {
            let peers: Vec<_> = self
                .radio_associations
                .iter()
                .filter(|(_, peer)| {
                    peer.scope == association.scope && peer.name == association.name
                })
                .map(|(index, _)| self.handle_for_slot(*index))
                .collect();
            for peer in peers {
                if self.controls[&peer.index].checked {
                    self.set_checked_internal(peer, false);
                    self.mark_dirty(InvalidationClass::Paint);
                }
            }
        }
        self.radio_associations.insert(handle.index, association);
        Ok(())
    }

    pub(crate) fn radio_peers_to_uncheck(
        &self,
        handle: NodeHandle,
    ) -> Result<Vec<NodeHandle>, EngineError> {
        let Some(association) = self.radio_association(handle)? else {
            return Ok(Vec::new());
        };
        if association.name.is_empty() {
            return Ok(Vec::new());
        }
        if association.scope.is_none() {
            // An unowned detached radio has no managed group. Its checked
            // setter clears the first checked peer in detached tree order.
            return Ok(self
                .radio_group_members(handle)?
                .into_iter()
                .find(|peer| *peer != handle && self.controls[&peer.index].checked)
                .into_iter()
                .collect());
        }
        Ok(self
            .radio_associations
            .iter()
            .filter(|(index, peer)| {
                **index != handle.index
                    && peer.scope == association.scope
                    && peer.name == association.name
            })
            .map(|(index, _)| self.handle_for_slot(*index))
            .collect())
    }

    fn reset_radio_id_observers(
        &mut self,
        ids: &[&str],
        excluded: &[NodeHandle],
    ) -> Result<(), EngineError> {
        if ids.is_empty() {
            return Ok(());
        }
        let mut candidates: Vec<_> = self.radio_associations.keys().copied().collect();
        candidates.sort_unstable();
        for id in ids.iter().filter(|id| !id.is_empty()) {
            for index in &candidates {
                let handle = self.handle_for_slot(*index);
                if !excluded.contains(&handle)
                    && self.is_connected(handle)?
                    && self.attribute(handle, "form")? == Some(*id)
                {
                    self.reset_radio_association(handle)?;
                }
            }
        }
        Ok(())
    }

    pub(crate) fn radio_id_targets_changed(&mut self, ids: &[&str]) -> Result<(), EngineError> {
        self.reset_radio_id_observers(ids, &[])
    }

    fn radio_tree_change(&mut self, node: NodeId, inserting: bool) -> Result<(), EngineError> {
        // No control can become a radio during a tree walk. There are
        // also no existing form associations to update for an ID change.
        if self.controls.is_empty() && self.radio_associations.is_empty() {
            return Ok(());
        }
        let mut handles = Vec::new();
        let mut ids = Vec::new();
        let mut stack = vec![node];
        while let Some(node) = stack.pop() {
            if let Some(index) = self.node_slots.get(&node) {
                handles.push(self.handle_for_slot(*index));
            }
            if let Some(id) = self
                .document
                .attribute(node, "id")
                .filter(|id| !id.is_empty())
            {
                if !ids.iter().any(|candidate| candidate == id) {
                    ids.push(id.to_owned());
                }
            }
            let start = stack.len();
            stack.extend(self.document.children(node));
            stack[start..].reverse();
        }
        let ids: Vec<_> = ids.iter().map(String::as_str).collect();
        if inserting {
            self.reset_radio_id_observers(&ids, &handles)?;
        }
        for handle in &handles {
            self.reset_radio_association(*handle)?;
        }
        if !inserting {
            self.reset_radio_id_observers(&ids, &handles)?;
        }
        Ok(())
    }

    pub(crate) fn reconcile_radio_subtree(&mut self, node: NodeId) -> Result<(), EngineError> {
        self.radio_tree_change(node, true)
    }

    pub(crate) fn remove_radio_subtree(&mut self, node: NodeId) -> Result<(), EngineError> {
        self.radio_tree_change(node, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ViewportMetrics;
    #[test]
    fn association_queries_reject_foreign_stale_handles_and_empty_ids() {
        let viewport = ViewportMetrics::from_logical_size(320., 200., 1.).unwrap();
        let mut engine = Engine::new(viewport).unwrap();
        let other = Engine::new(viewport).unwrap();
        let input = engine.create_element(ElementTag::Input).unwrap();
        assert_eq!(
            other.associated_form(input),
            Err(EngineError::WrongDocument)
        );
        let form = engine.create_element(ElementTag::Form).unwrap();
        engine.set_attribute(form, "id", "").unwrap();
        engine.append_child(engine.root(), form).unwrap();
        engine.set_attribute(input, "form", "").unwrap();
        engine.append_child(engine.root(), input).unwrap();
        assert_eq!(engine.element_by_id(""), None);
        assert_eq!(engine.associated_form(input).unwrap(), None);
        engine.remove(input).unwrap();
        assert_eq!(engine.associated_form(input), Err(EngineError::StaleHandle));
    }
    #[test]
    fn inserting_nested_siblings_in_order_keeps_the_last_checked_radio() {
        let mut app =
            Engine::new(ViewportMetrics::from_logical_size(80., 80., 1.).unwrap()).unwrap();
        let group = app.create_element(ElementTag::Div).unwrap();
        let row = app.create_element(ElementTag::Div).unwrap();
        app.append_child(group, row).unwrap();
        assert!(app.controls.is_empty() && app.radio_associations.is_empty());
        let mut radios = Vec::new();
        for parent in [row, row, group] {
            let radio = app.create_element(ElementTag::Input).unwrap();
            app.set_attribute(radio, "name", "choice").unwrap();
            app.set_attribute(radio, "type", "radio").unwrap();
            app.set_checked(radio, true).unwrap();
            app.append_child(parent, radio).unwrap();
            radios.push(radio);
        }
        app.append_child(app.root(), group).unwrap();
        assert_eq!(app.radio_associations.len(), 3);
        assert_eq!(
            radios
                .into_iter()
                .map(|handle| app.controls[&handle.index].checked)
                .collect::<Vec<_>>(),
            [false, false, true]
        );
    }

    #[test]
    fn removing_and_reusing_native_slots_drops_radio_registration() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(320., 200., 1.).unwrap()).unwrap();
        let input = engine.create_element(ElementTag::Input).unwrap();
        engine.set_attribute(input, "type", "radio").unwrap();
        engine.set_attribute(input, "name", "g").unwrap();
        engine.append_child(engine.root(), input).unwrap();
        engine.set_checked(input, true).unwrap();
        assert_eq!(engine.radio_associations.len(), 1);
        engine.remove(input).unwrap();
        assert!(engine.radio_associations.is_empty());
        let replacement = engine.create_element(ElementTag::Input).unwrap();
        assert_eq!(replacement.index, input.index);
        assert_ne!(replacement.generation, input.generation);
        assert!(!engine.controls[&replacement.index].checked);
        assert!(engine.radio_associations.is_empty());
    }
}
