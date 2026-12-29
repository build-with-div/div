//! The HTML `dialog` element: its open and modal state, the top layer it
//! enters as a modal dialog, and the inert scope a modal dialog creates.
//!
//! The behaviour follows the HTML Standard, "The `dialog` element" (4.11.4)
//! and "Modal dialogs and inert subtrees" (6.3.1), and CSS Positioned Layout
//! Module Level 4, "Top Layer" (3). Events, close requests and user
//! activation belong to the frontend, which calls these methods between its
//! own steps.
//!
//! An element that asks to leave the top layer is no longer one of
//! [`Engine::top_layer`]. It is still drawn there while a transition of
//! `overlay` holds it back (`starting_style.rs`).

use std::collections::HashMap;

use div_geometry::Length;
use div_style::selector::{
    AttributeMatcher, AttributeSelector, Compound, PseudoClass, Selector, SimpleSelector,
};
use div_style::stylesheet::{CascadeOrigin, StyleRule, StyleSheet};
use div_style::{
    parse_literal, parse_value, Declaration, InvalidationClass, LengthValue, Style, StyleProperty,
    StyleValue,
};

use crate::rule_cascade::StyleSheetError;
use crate::{Engine, EngineError, NodeHandle};

/// The user-agent rules for `dialog`, as `(selector, declarations)` pairs.
///
/// Source: HTML Standard, section 15.3.3 "Flow content",
/// <https://html.spec.whatwg.org/multipage/rendering.html> (Living Standard,
/// last updated 9 December 2026). The rules are adapted from it. The WHATWG
/// states that its text is under CC BY 4.0, and that portions incorporated
/// into source code are under the BSD 3-Clause License. The notice is in
/// `licensing/notices/whatwg-html.txt`.
///
/// The rules use the properties and values the engine has:
///
/// - the logical `inset-*` properties are the physical sides they are in a
///   horizontal writing mode;
/// - `border: solid` is the longhands it sets, with `medium` as 3 pixels.
///
/// The maximum sizes of `dialog:modal` and the rules for `::backdrop` are in
/// the top layer's sheet (`top_layer.rs`).
///
/// `tools/wpt/port_wpt.py` reads this literal: each piece of a `concat!` ends
/// at a declaration boundary, and every selector starts with the element.
pub(crate) const DIALOG_USER_AGENT_RULES: &[(&str, &str)] = &[
    ("dialog:not([open])", "display: none"),
    (
        "dialog",
        concat!(
            "display: block; position: absolute; left: 0; right: 0; ",
            "width: fit-content; height: fit-content; margin: auto; ",
            "border-top-style: solid; border-right-style: solid; ",
            "border-bottom-style: solid; border-left-style: solid; ",
            "border-top-width: 3; border-right-width: 3; ",
            "border-bottom-width: 3; border-left-width: 3; ",
            "padding: 1em; background-color: Canvas; color: CanvasText",
        ),
    ),
    (
        "dialog:modal",
        "position: fixed; overflow: auto; top: 0; bottom: 0",
    ),
];

/// The text `divui` gives for a node that is not a `dialog` element.
const NOT_A_DIALOG: &str = "not a dialog";

/// `showModal()` on a dialog that `show()` or the `open` attribute opened.
///
/// The text is Chromium 147's, recorded in
/// `tests/fidelity/fixtures/dialog-messages-v1`.
const SHOW_MODAL_WHILE_OPEN: &str = "The dialog is already open as a non-modal dialog, and \
                                     therefore cannot be opened as a modal dialog.";

/// `showModal()` on a dialog outside the document.
///
/// The text is Chromium 147's, recorded in
/// `tests/fidelity/fixtures/dialog-messages-v1`.
const SHOW_MODAL_DISCONNECTED: &str = "The element is not in a Document.";

/// `show()` on a dialog that `showModal()` opened.
///
/// The text is Chromium 147's, recorded in
/// `tests/fidelity/fixtures/dialog-messages-v1`.
const SHOW_WHILE_MODAL: &str = "The dialog is already open as a modal dialog, and therefore \
                                cannot be opened as a non-modal dialog.";

/// What a `dialog` element remembers besides its attributes. An element
/// without an entry in [`TopLayer::dialogs`] has the initial state.
#[derive(Debug, Default, Clone)]
pub(crate) struct DialogState {
    /// The element's "is modal" flag. Removing the `open` attribute leaves it
    /// set.
    modal: bool,
    /// The last value `returnValue` was set to; at first the empty string.
    return_value: String,
    /// The element's "previously focused element", which closing the dialog
    /// focuses again. The node may be gone by then.
    previously_focused: Option<NodeHandle>,
}

/// The document's top layer (CSS Positioned Layout 4, section 3) and the
/// state of its `dialog` elements.
#[derive(Debug, Default)]
pub(crate) struct TopLayer {
    /// Dialog state by the element's slot index.
    pub(crate) dialogs: HashMap<u32, DialogState>,
    /// The elements in the top layer, the last one on top. Only modal dialogs
    /// enter it.
    pub(crate) elements: Vec<NodeHandle>,
    /// Whether the document has adopted [`dialog_user_agent_sheet`].
    pub(crate) sheet_adopted: bool,
}

/// [`DIALOG_USER_AGENT_RULES`] as a style sheet of the user-agent origin.
pub(crate) fn dialog_user_agent_sheet() -> Result<StyleSheet, EngineError> {
    DIALOG_USER_AGENT_RULES.iter().try_fold(
        StyleSheet::new(CascadeOrigin::UserAgent),
        |sheet, (selector, declarations)| {
            let selector = user_agent_selector(selector)?;
            let declarations = user_agent_declarations(declarations)?;
            Ok(sheet.with_rule(StyleRule::new(vec![selector], declarations)))
        },
    )
}

/// The selector of a rule in [`DIALOG_USER_AGENT_RULES`]. The parser for all
/// selectors is compiled into the style macros only, so this reads the forms
/// the rules use: a type selector, alone or with one of two pseudo-classes.
fn user_agent_selector(text: &str) -> Result<Selector, EngineError> {
    let (element, state) = text.split_at(text.find(':').unwrap_or(text.len()));
    let mut simple = vec![SimpleSelector::Tag(element.to_owned())];
    match state {
        "" => {}
        ":modal" => simple.push(SimpleSelector::PseudoClass(PseudoClass::Modal)),
        ":not([open])" => {
            let open = SimpleSelector::Attribute(AttributeSelector {
                name: "open".to_owned(),
                matcher: AttributeMatcher::Present,
                case_insensitive: false,
            });
            simple.push(SimpleSelector::PseudoClass(PseudoClass::Not(
                vec![compound_selector(vec![open])].into(),
            )));
        }
        _ => {
            return Err(EngineError::Render(format!(
                "the dialog user-agent sheet cannot read the selector `{text}`"
            )))
        }
    }
    Ok(compound_selector(simple))
}

fn compound_selector(simple: Vec<SimpleSelector>) -> Selector {
    Selector {
        subject: Compound { simple },
        ancestors: Vec::new(),
        pseudo_element: None,
    }
}

/// The declarations of a rule in [`DIALOG_USER_AGENT_RULES`].
fn user_agent_declarations(text: &str) -> Result<Style, EngineError> {
    let mut style = Style::default();
    for declaration in text.split(';') {
        let unreadable = || {
            EngineError::Render(format!(
                "the dialog user-agent sheet cannot read the declaration `{}`",
                declaration.trim()
            ))
        };
        let (name, value) = declaration.split_once(':').ok_or_else(unreadable)?;
        let property = StyleProperty::from_css_name(name.trim()).ok_or_else(unreadable)?;
        let value = match value.trim() {
            // A computed length the literal parser has no keyword for.
            "fit-content" => StyleValue::Length(LengthValue::from(Length::fit_content())),
            // The element's `color-scheme` decides a system colour, so the
            // literal parser does not read it.
            color @ ("Canvas" | "CanvasText") => {
                parse_value(property, color).map_err(|_| unreadable())?
            }
            literal => parse_literal(property, literal).map_err(|_| unreadable())?,
        };
        style = style.with_declaration(Declaration { property, value });
    }
    Ok(style)
}

fn adoption_error(error: StyleSheetError) -> EngineError {
    match error {
        StyleSheetError::Engine(error) => error,
        StyleSheetError::PropertyType { property } => EngineError::PropertyType { property },
        error => EngineError::Render(error.to_string()),
    }
}

impl Engine {
    /// Whether the node is a `dialog` element.
    pub fn is_dialog(&self, handle: NodeHandle) -> Result<bool, EngineError> {
        Ok(self.local_name(handle)? == Some("dialog"))
    }

    /// Whether the node is a `dialog` element with an `open` attribute (HTML
    /// Standard, "The `dialog` element").
    pub fn is_dialog_open(&self, handle: NodeHandle) -> Result<bool, EngineError> {
        Ok(self.is_dialog(handle)? && self.attribute(handle, "open")?.is_some())
    }

    /// Whether the node is a `dialog` element whose "is modal" flag is set,
    /// which is what `:modal` matches. The flag outlives the `open` attribute:
    /// only closing the dialog or taking it out of the document clears it
    /// (HTML Standard, "The `dialog` element").
    pub fn is_modal_dialog(&self, handle: NodeHandle) -> Result<bool, EngineError> {
        self.resolve(handle)?;
        Ok(self
            .top_layer
            .dialogs
            .get(&handle.index)
            .is_some_and(|state| state.modal))
    }

    /// The elements in the document's top layer, the last one on top (CSS
    /// Positioned Layout 4, "Top Layer").
    pub fn top_layer(&self) -> &[NodeHandle] {
        &self.top_layer.elements
    }

    /// The modal dialog that blocks the document: the topmost `dialog` in the
    /// top layer (HTML Standard, "Modal dialogs and inert subtrees").
    pub fn active_modal_dialog(&self) -> Option<NodeHandle> {
        self.top_layer.elements.last().copied()
    }

    /// The part of the document that is not inert, if a modal dialog or
    /// [`Engine::set_modal_root`] limits it: the blocking dialog, or a modal
    /// root inside that dialog, which narrows it further.
    pub(crate) fn inert_scope(&self) -> Option<NodeHandle> {
        match (self.active_modal_dialog(), self.modal_root) {
            (Some(dialog), Some(root)) if self.subtree_contains(dialog, root) => Some(root),
            (Some(dialog), _) => Some(dialog),
            (None, root) => root,
        }
    }

    /// Whether the node is inert: it is in the document, a modal dialog or a
    /// modal root limits what the user can reach, and the node is neither
    /// that element nor inside it (HTML Standard, "Modal dialogs and inert
    /// subtrees"). A node outside the document is not inert. A scroll button
    /// goes with the element that generates it.
    ///
    /// A node with the `inert` attribute, or inside an element that has it, is
    /// inert wherever it is. So is what is in a popover or modal dialog that
    /// has closed, or in an element that `display: none` hides, and is still
    /// drawn while a transition ends.
    pub fn is_inert(&self, handle: NodeHandle) -> bool {
        // What is in a scroll button goes with that element too.
        let handle = self.public_event_target(handle);
        if self.has_inert_attribute(handle)
            || self.leaves_top_layer(handle)
            || self.leaves_by_transition(handle)
        {
            return true;
        }
        let Some(scope) = self.inert_scope() else {
            return false;
        };
        let node = self
            .scroll_buttons
            .bindings
            .get(&handle)
            .map_or(handle, |button| button.origin);
        self.is_connected(node).is_ok_and(|connected| connected)
            && !self.subtree_contains(scope, node)
    }

    /// The dialog's `returnValue`: the last value it was set to, at first the
    /// empty string (HTML Standard, "The `dialog` element").
    pub fn dialog_return_value(&self, handle: NodeHandle) -> Result<&str, EngineError> {
        self.require_dialog(handle)?;
        Ok(self
            .top_layer
            .dialogs
            .get(&handle.index)
            .map_or("", |state| state.return_value.as_str()))
    }

    /// Set the dialog's `returnValue` (HTML Standard, "The `dialog` element",
    /// `returnValue`).
    pub fn set_dialog_return_value(
        &mut self,
        handle: NodeHandle,
        value: &str,
    ) -> Result<(), EngineError> {
        self.require_dialog(handle)?;
        self.dialog_state_mut(handle).return_value = value.to_owned();
        Ok(())
    }

    /// Open the dialog as `show()` does, without the events: set the `open`
    /// attribute, remember the focused element and run the dialog focusing
    /// steps (HTML Standard, "The `dialog` element", `show()`).
    ///
    /// A dialog that is already open as a non-modal dialog is left as it is.
    /// One that is open as a modal dialog is an
    /// [`EngineError::InvalidState`].
    pub fn show_dialog(&mut self, handle: NodeHandle) -> Result<(), EngineError> {
        self.require_dialog(handle)?;
        if self.is_dialog_open(handle)? {
            return if self.is_modal_dialog(handle)? {
                Err(EngineError::InvalidState(SHOW_WHILE_MODAL))
            } else {
                Ok(())
            };
        }
        self.set_attribute(handle, "open", "")?;
        self.dialog_state_mut(handle).previously_focused = self.focused;
        self.run_dialog_focusing_steps(handle)
    }

    /// The checks `showModal()` makes before it changes anything (HTML
    /// Standard, "show a modal dialog"): the dialog must not be open as a
    /// non-modal dialog, and must be in the document. One that is already open
    /// as a modal dialog passes; showing it again does nothing.
    pub fn check_show_modal(&self, handle: NodeHandle) -> Result<(), EngineError> {
        self.require_dialog(handle)?;
        if self.is_dialog_open(handle)? {
            return if self.is_modal_dialog(handle)? {
                Ok(())
            } else {
                Err(EngineError::InvalidState(SHOW_MODAL_WHILE_OPEN))
            };
        }
        if self.is_connected(handle)? {
            Ok(())
        } else {
            Err(EngineError::InvalidState(SHOW_MODAL_DISCONNECTED))
        }
    }

    /// Open the dialog as `showModal()` does, without the events: set the
    /// `open` attribute and the "is modal" flag, put the dialog in the top
    /// layer, remember the focused element and run the dialog focusing steps
    /// (HTML Standard, "show a modal dialog").
    ///
    /// The dialog goes on top of the top layer unless it is already there. A
    /// dialog whose `open` attribute was removed is, and keeps its place.
    ///
    /// The errors are those of [`Engine::check_show_modal`]. A dialog that is
    /// already open as a modal dialog is left as it is.
    pub fn show_modal(&mut self, handle: NodeHandle) -> Result<(), EngineError> {
        self.check_show_modal(handle)?;
        if self.is_dialog_open(handle)? {
            return Ok(());
        }
        self.set_attribute(handle, "open", "")?;
        if !self.top_layer.elements.contains(&handle) {
            self.top_layer.elements.push(handle);
            self.note_top_layer_entry(handle);
        }
        let focused = self.focused;
        let state = self.dialog_state_mut(handle);
        state.modal = true;
        state.previously_focused = focused;
        self.note_modality_change();
        self.run_dialog_focusing_steps(handle)
    }

    /// Close the dialog, without the events: remove the `open` attribute, take
    /// a modal dialog out of the top layer, set the return value if one is
    /// given, and give focus back to the element that had it before the dialog
    /// opened (HTML Standard, "close the dialog").
    ///
    /// Focus returns only from a modal dialog, or when it is inside the
    /// dialog. Returns whether the dialog was open; one that is not is left as
    /// it is.
    pub fn close_dialog(
        &mut self,
        handle: NodeHandle,
        return_value: Option<&str>,
    ) -> Result<bool, EngineError> {
        self.require_dialog(handle)?;
        if !self.is_dialog_open(handle)? {
            return Ok(false);
        }
        self.remove_attribute(handle, "open")?;
        let state = self.dialog_state_mut(handle);
        let was_modal = std::mem::take(&mut state.modal);
        let previously_focused = state.previously_focused.take();
        if let Some(value) = return_value {
            state.return_value = value.to_owned();
        }
        if was_modal {
            self.top_layer.elements.retain(|element| *element != handle);
            self.note_top_layer_exit(handle);
            self.note_modality_change();
        }
        if let Some(element) = previously_focused {
            let focus_is_inside = self
                .focused
                .is_some_and(|focused| self.subtree_contains(handle, focused));
            if was_modal || focus_is_inside {
                // Focusability reads the style and layout of the page without
                // the dialog.
                self.update()?;
                self.run_focusing_steps(element)?;
            }
        }
        Ok(true)
    }

    /// The document has a `dialog` element: adopt the user-agent rules for it,
    /// once for each document.
    pub(crate) fn note_dialog_created(&mut self) -> Result<(), EngineError> {
        if !self.top_layer.sheet_adopted {
            self.adopt_style_sheet(&dialog_user_agent_sheet()?)
                .map_err(adoption_error)?;
            self.adopt_top_layer_user_agent_sheet()?;
            self.top_layer.sheet_adopted = true;
        }
        Ok(())
    }

    /// These nodes left the document. Each dialog among them leaves the top
    /// layer and is no longer modal; its `open` attribute and return value
    /// stay (HTML Standard, the `dialog` element's removing steps).
    pub(crate) fn note_top_layer_removal(&mut self, handles: &[NodeHandle]) {
        let elements = std::mem::take(&mut self.top_layer.elements);
        let (removed, kept): (Vec<_>, Vec<_>) = elements
            .into_iter()
            .partition(|element| handles.contains(element));
        self.top_layer.elements = kept;
        if removed.is_empty() {
            return;
        }
        for handle in removed {
            self.dialog_state_mut(handle).modal = false;
        }
        self.note_modality_change();
    }

    /// `child` is about to move to another place in the tree. A move removes
    /// the subtree and inserts it again, so the removing steps run for each
    /// dialog in it.
    pub(crate) fn note_top_layer_move(&mut self, child: NodeHandle) {
        let moved: Vec<_> = self
            .top_layer
            .elements
            .iter()
            .copied()
            .filter(|element| self.subtree_contains(child, *element))
            .collect();
        self.note_top_layer_removal(&moved);
    }

    /// The node in this slot is destroyed, and its dialog state with it.
    pub(crate) fn forget_dialog_state(&mut self, index: u32) {
        self.top_layer.dialogs.remove(&index);
    }

    fn require_dialog(&self, handle: NodeHandle) -> Result<(), EngineError> {
        if self.is_dialog(handle)? {
            Ok(())
        } else {
            Err(EngineError::InvalidInput(NOT_A_DIALOG))
        }
    }

    fn dialog_state_mut(&mut self, handle: NodeHandle) -> &mut DialogState {
        self.top_layer.dialogs.entry(handle.index).or_default()
    }

    /// A dialog became modal or stopped being modal: `:modal` matches
    /// differently, and other nodes are inert.
    fn note_modality_change(&mut self) {
        self.note_selector_state_change();
        self.mark_dirty(InvalidationClass::Accessibility);
        self.note_top_layer_boxes_change();
    }

    /// HTML Standard, "dialog focusing steps": focus the dialog's focus
    /// delegate, or the dialog itself when it has none.
    ///
    /// The standard first chooses the dialog when it has the `autofocus`
    /// attribute itself. In the recorded case with that attribute, Chrome 147
    /// focuses the delegate all the same, so it is not read here.
    ///
    /// The standard also leaves the focus where it is when neither the dialog
    /// nor anything in it can take focus, because the dialog is inert or not
    /// rendered. Chrome 147 then leaves no element focused.
    fn run_dialog_focusing_steps(&mut self, dialog: NodeHandle) -> Result<(), EngineError> {
        if !self.is_connected(dialog)? {
            return Ok(());
        }
        // The new `open` and modal state decide what is rendered, and a
        // scroller's focusability reads layout.
        self.update()?;
        let control = self.dialog_focus_delegate(dialog)?.unwrap_or(dialog);
        if self.is_focusable(control) {
            self.run_focusing_steps(control)
        } else {
            self.focused.map_or(Ok(()), |focused| self.blur(focused))
        }
    }

    /// HTML Standard, "focus delegate", for a `dialog`: the first focusable
    /// descendant with the `autofocus` attribute, else the first focusable
    /// descendant, both in tree order.
    ///
    /// The standard passes over a descendant that sequential navigation skips
    /// because its `tabindex` is negative. Chrome 147 takes it. A scroll
    /// container that is focusable only because it overflows counts in the
    /// standard too ("get the focusable area"), whatever is inside it.
    ///
    /// The standard has no rule for a dialog inside the dialog, so that
    /// follows Chrome 147: an open nested dialog is itself a candidate, a
    /// closed one is passed over, and nothing inside either is a candidate.
    /// The closed one is passed over only because it has `display: none`,
    /// which keeps it from taking focus. This module's tests hold the recorded
    /// cases.
    fn dialog_focus_delegate(&self, dialog: NodeHandle) -> Result<Option<NodeHandle>, EngineError> {
        let mut first_focusable = None;
        let mut pending = self.children(dialog)?;
        pending.reverse();
        while let Some(node) = pending.pop() {
            if self.is_focusable(node) {
                if self.attribute(node, "autofocus")?.is_some() {
                    return Ok(Some(node));
                }
                first_focusable = first_focusable.or(Some(node));
            }
            if !self.is_dialog(node)? {
                pending.extend(self.children(node)?.into_iter().rev());
            }
        }
        Ok(first_focusable)
    }

    /// HTML Standard, "focusing steps": focus the element, or do nothing when
    /// it cannot take focus or no longer exists.
    fn run_focusing_steps(&mut self, element: NodeHandle) -> Result<(), EngineError> {
        match self.focus(element) {
            Err(EngineError::NotFocusable | EngineError::StaleHandle) => Ok(()),
            result => result,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_dom::ElementTag;
    use div_geometry::ViewportMetrics;
    use div_style::selector_parser::parse_selector_list;
    use div_style::{Color, Display, Overflow, Position, RendererStyleValue, Visibility};

    fn engine() -> Engine {
        Engine::new(ViewportMetrics::from_logical_size(800.0, 600.0, 1.0).unwrap()).unwrap()
    }

    fn child(engine: &mut Engine, parent: NodeHandle, tag: ElementTag) -> NodeHandle {
        let node = engine.create_native_element(tag).unwrap();
        engine.append_child(parent, node).unwrap();
        node
    }

    fn detached_dialog(engine: &mut Engine) -> NodeHandle {
        engine
            .create_native_element_named(ElementTag::Div, "dialog")
            .unwrap()
    }

    fn dialog(engine: &mut Engine, parent: NodeHandle) -> NodeHandle {
        let node = detached_dialog(engine);
        engine.append_child(parent, node).unwrap();
        node
    }

    /// A dialog with one button in it.
    fn dialog_with_button(engine: &mut Engine, parent: NodeHandle) -> (NodeHandle, NodeHandle) {
        let dialog = dialog(engine, parent);
        let button = child(engine, dialog, ElementTag::Button);
        (dialog, button)
    }

    #[test]
    fn every_user_agent_selector_reads_as_the_full_parser_reads_it() {
        for (selector, declarations) in DIALOG_USER_AGENT_RULES {
            assert_eq!(
                vec![user_agent_selector(selector).unwrap()],
                parse_selector_list(selector, None).unwrap(),
                "{selector}"
            );
            assert_eq!(
                user_agent_declarations(declarations)
                    .unwrap()
                    .declarations()
                    .len(),
                declarations.split(';').count(),
                "{selector}"
            );
        }
        dialog_user_agent_sheet().unwrap();
    }

    #[test]
    fn the_exception_messages_are_chromium_s() {
        let recording: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fidelity/fixtures/dialog-messages-v1/chromium-linux.json"
        ))
        .unwrap();
        for (case, method, message) in [
            (
                "showModal_open_nonmodal",
                "showModal",
                SHOW_MODAL_WHILE_OPEN,
            ),
            (
                "showModal_disconnected",
                "showModal",
                SHOW_MODAL_DISCONNECTED,
            ),
            ("show_open_modal", "show", SHOW_WHILE_MODAL),
        ] {
            let exception = &recording["cases"]["results"][case];
            assert_eq!(exception["name"], "InvalidStateError", "{case}");
            assert_eq!(
                exception["message"],
                format!("Failed to execute '{method}' on 'HTMLDialogElement': {message}"),
                "{case}"
            );
        }
    }

    #[test]
    fn a_rule_the_sheet_cannot_read_is_an_error() {
        assert!(user_agent_selector("dialog:hover").is_err());
        for declarations in ["display", "no-such-property: 1", "position: nowhere"] {
            assert!(
                user_agent_declarations(declarations).is_err(),
                "{declarations}"
            );
        }
    }

    #[test]
    fn the_first_dialog_brings_the_user_agent_rules() {
        let mut engine = engine();
        let root = engine.root();
        child(&mut engine, root, ElementTag::Div);
        assert!(!engine.top_layer.sheet_adopted);
        let node = dialog(&mut engine, root);
        assert!(engine.top_layer.sheet_adopted);
        assert_eq!(engine.computed_style(node).unwrap().display, Display::None);

        engine.show_dialog(node).unwrap();
        engine.update().unwrap();
        let style = engine.computed_style(node).unwrap();
        assert_eq!(style.display, Display::Block);
        assert_eq!(style.position, Position::Absolute);
        assert_eq!(style.width, Length::fit_content());
        assert_eq!(style.height, Length::fit_content());
        assert_eq!(style.border_top_width, 3);
        assert_eq!(style.padding_left, Length::px(16.0));
        assert_eq!(
            style.background_color,
            Color::from_rgba8(255, 255, 255, 255)
        );

        engine.close_dialog(node, None).unwrap();
        engine.show_modal(node).unwrap();
        engine.update().unwrap();
        let style = engine.computed_style(node).unwrap();
        assert_eq!(style.position, Position::Fixed);
        assert_eq!(style.overflow_y, Overflow::Auto);
    }

    #[test]
    fn a_modal_dialog_is_no_taller_than_the_viewport() {
        let mut engine = engine();
        let root = engine.root();
        let node = dialog(&mut engine, root);
        let tall = child(&mut engine, node, ElementTag::Div);
        engine
            .set_attribute(tall, "style", "height: 2000px")
            .unwrap();
        engine.show_modal(node).unwrap();
        let bounds = engine.bounds(node).unwrap().unwrap();
        assert_eq!((bounds.y, bounds.height), (0.0, 600.0));
    }

    #[test]
    fn showing_an_open_dialog_the_other_way_is_an_invalid_state() {
        let mut engine = engine();
        let root = engine.root();
        let node = dialog(&mut engine, root);

        engine.show_dialog(node).unwrap();
        engine.show_dialog(node).unwrap();
        let refused = Err(EngineError::InvalidState(SHOW_MODAL_WHILE_OPEN));
        assert_eq!(engine.check_show_modal(node), refused);
        assert_eq!(engine.show_modal(node), refused);
        assert!(!engine.is_modal_dialog(node).unwrap());

        assert!(engine.close_dialog(node, None).unwrap());
        engine.show_modal(node).unwrap();
        engine.show_modal(node).unwrap();
        assert_eq!(engine.top_layer(), [node]);
        assert_eq!(
            engine.show_dialog(node),
            Err(EngineError::InvalidState(SHOW_WHILE_MODAL))
        );
        assert!(engine.is_modal_dialog(node).unwrap());
    }

    #[test]
    fn a_dialog_outside_the_document_opens_only_as_a_non_modal_dialog() {
        let mut engine = engine();
        let node = detached_dialog(&mut engine);
        assert_eq!(
            engine.show_modal(node),
            Err(EngineError::InvalidState(SHOW_MODAL_DISCONNECTED))
        );
        assert!(!engine.is_dialog_open(node).unwrap());
        engine.show_dialog(node).unwrap();
        assert!(engine.is_dialog_open(node).unwrap());
        assert_eq!(engine.focused(), None);
    }

    #[test]
    fn other_elements_are_not_dialogs() {
        let mut engine = engine();
        let root = engine.root();
        let node = child(&mut engine, root, ElementTag::Div);
        engine.set_attribute(node, "open", "").unwrap();
        assert!(!engine.is_dialog(node).unwrap());
        assert!(!engine.is_dialog_open(node).unwrap());
        assert!(!engine.is_modal_dialog(node).unwrap());
        let refused = EngineError::InvalidInput(NOT_A_DIALOG);
        assert_eq!(engine.show_dialog(node), Err(refused.clone()));
        assert_eq!(engine.show_modal(node), Err(refused.clone()));
        assert_eq!(engine.close_dialog(node, None), Err(refused.clone()));
        assert_eq!(engine.dialog_return_value(node), Err(refused.clone()));
        assert_eq!(engine.set_dialog_return_value(node, "x"), Err(refused));
    }

    #[test]
    fn closing_sets_the_return_value_only_when_one_is_given() {
        let mut engine = engine();
        let root = engine.root();
        let node = dialog(&mut engine, root);
        assert_eq!(engine.dialog_return_value(node).unwrap(), "");
        assert!(!engine.close_dialog(node, Some("ignored")).unwrap());
        assert_eq!(engine.dialog_return_value(node).unwrap(), "");

        engine.show_dialog(node).unwrap();
        assert!(engine.close_dialog(node, Some("first")).unwrap());
        assert_eq!(engine.dialog_return_value(node).unwrap(), "first");
        engine.show_modal(node).unwrap();
        assert!(engine.close_dialog(node, None).unwrap());
        assert_eq!(engine.dialog_return_value(node).unwrap(), "first");
        engine.set_dialog_return_value(node, "set").unwrap();
        assert_eq!(engine.dialog_return_value(node).unwrap(), "set");
    }

    #[test]
    fn focus_enters_the_dialog_and_comes_back() {
        let mut engine = engine();
        let root = engine.root();
        let opener = child(&mut engine, root, ElementTag::Button);
        let (node, first) = dialog_with_button(&mut engine, root);
        let preferred = child(&mut engine, node, ElementTag::Button);
        engine.focus(opener).unwrap();

        engine.show_modal(node).unwrap();
        assert_eq!(engine.focused(), Some(first));
        engine.close_dialog(node, None).unwrap();
        assert_eq!(engine.focused(), Some(opener));

        engine.set_attribute(preferred, "autofocus", "").unwrap();
        engine.show_modal(node).unwrap();
        assert_eq!(engine.focused(), Some(preferred));
        engine.close_dialog(node, None).unwrap();
        assert_eq!(engine.focused(), Some(opener));

        // A control that `tabindex` takes out of sequential navigation is
        // still the first focusable one.
        engine.remove_attribute(preferred, "autofocus").unwrap();
        engine.set_attribute(first, "tabindex", "-1").unwrap();
        engine.show_modal(node).unwrap();
        assert_eq!(engine.focused(), Some(first));
    }

    /// What a dialog focuses when Tab skips its first focusable descendant,
    /// recorded from Chrome 147.0.7727.50 on 26 December 2026
    /// (`tests/fidelity/fixtures/dialog-focus-v1`). `show()` and `showModal()`
    /// gave the same result in every case.
    #[test]
    fn the_first_focusable_descendant_takes_focus_even_when_tab_skips_it() {
        // (case, first element, in a span as a link, its tabindex, what follows)
        let cases = [
            (
                "div, button",
                ElementTag::Div,
                false,
                "-1",
                Some(ElementTag::Button),
            ),
            (
                "button, button",
                ElementTag::Button,
                false,
                "-1",
                Some(ElementTag::Button),
            ),
            ("div alone", ElementTag::Div, false, "-1", None),
            (
                "link in a span, input",
                ElementTag::Span,
                true,
                "-1",
                Some(ElementTag::Input),
            ),
            (
                "control",
                ElementTag::Div,
                false,
                "0",
                Some(ElementTag::Button),
            ),
        ];
        for (case, tag, link, tabindex, following) in cases {
            for modal in [true, false] {
                let mut engine = engine();
                let root = engine.root();
                let node = dialog(&mut engine, root);
                let first = if link {
                    let span = child(&mut engine, node, ElementTag::Span);
                    let link = engine.create_native_element_named(tag, "a").unwrap();
                    engine.append_child(span, link).unwrap();
                    engine.set_attribute(link, "href", "#x").unwrap();
                    link
                } else {
                    child(&mut engine, node, tag)
                };
                engine.set_attribute(first, "tabindex", tabindex).unwrap();
                if let Some(following) = following {
                    child(&mut engine, node, following);
                }

                if modal {
                    engine.show_modal(node).unwrap();
                } else {
                    engine.show_dialog(node).unwrap();
                }
                assert_eq!(engine.focused(), Some(first), "{case}, modal: {modal}");
            }
        }
    }

    /// What `show()` focuses while another dialog is modal, recorded from
    /// Chrome 147.0.7727.50 on 26 December 2026
    /// (`tests/fidelity/fixtures/dialog-focus-v1`).
    #[test]
    fn a_dialog_that_opens_inert_leaves_nothing_focused() {
        for inside_the_modal_dialog in [false, true] {
            let mut engine = engine();
            let root = engine.root();
            let (modal, modal_button) = dialog_with_button(&mut engine, root);
            let parent = if inside_the_modal_dialog { modal } else { root };
            let (opened, button) = dialog_with_button(&mut engine, parent);
            engine.show_modal(modal).unwrap();
            assert_eq!(engine.focused(), Some(modal_button));

            engine.show_dialog(opened).unwrap();
            assert!(engine.is_dialog_open(opened).unwrap());
            assert_eq!(engine.is_inert(opened), !inside_the_modal_dialog);
            assert_eq!(engine.focused(), inside_the_modal_dialog.then_some(button));
        }
    }

    /// A child of the outer dialog in a recorded case.
    #[derive(Clone, Copy)]
    enum Part {
        /// The nested dialog, with its own `autofocus` attribute or not.
        Nested {
            open: bool,
            autofocus: bool,
            content: Content,
        },
        Button,
        AutofocusButton,
        Text,
    }

    #[derive(Clone, Copy)]
    enum Content {
        Button,
        AutofocusButton,
        Text,
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Focused {
        Outer,
        Nested,
        ButtonOutsideNested,
    }

    fn button(engine: &mut Engine, parent: NodeHandle, autofocus: bool) -> NodeHandle {
        let button = child(engine, parent, ElementTag::Button);
        if autofocus {
            engine.set_attribute(button, "autofocus", "").unwrap();
        }
        button
    }

    fn paragraph(engine: &mut Engine, parent: NodeHandle) {
        let paragraph = child(engine, parent, ElementTag::Div);
        let text = engine.create_text("text").unwrap();
        engine.append_child(paragraph, text).unwrap();
    }

    /// What a dialog that is not rendered leaves focused when it opens,
    /// recorded from Chrome 147.0.7727.50 on 26 December 2026
    /// (`tests/fidelity/fixtures/dialog-focus-v1`, group `not_rendered`, the
    /// cases without another modal dialog).
    #[test]
    fn a_dialog_that_is_not_rendered_leaves_nothing_focused() {
        let none = Some((StyleProperty::Display, StyleValue::from(Display::None)));
        let hidden = Some((
            StyleProperty::Visibility,
            StyleValue::Renderer(RendererStyleValue::Visibility(Visibility::Hidden)),
        ));
        // (style of the dialog, whether a button is in it, `showModal()`)
        let cases = [
            (none.clone(), true, false),
            (hidden, true, false),
            (none.clone(), false, false),
            (none, true, true),
            (None, true, false),
        ];
        for (style, has_button, modal) in cases {
            let case = format!("{style:?}, button: {has_button}, modal: {modal}");
            let rendered = style.is_none();
            let mut engine = engine();
            let root = engine.root();
            let outside = child(&mut engine, root, ElementTag::Button);
            let node = dialog(&mut engine, root);
            if let Some((property, value)) = style {
                engine.set_property(node, property, value).unwrap();
            }
            let inside = has_button.then(|| button(&mut engine, node, false));
            engine.focus(outside).unwrap();

            if modal {
                engine.show_modal(node).unwrap();
            } else {
                engine.show_dialog(node).unwrap();
            }
            assert!(engine.is_dialog_open(node).unwrap(), "{case}");
            let expected = if rendered { inside } else { None };
            assert_eq!(engine.focused(), expected, "{case}");
        }
    }

    /// What a dialog focuses when another dialog is inside it, recorded from
    /// Chrome 147.0.7727.50 on 25 December 2026
    /// (`tests/fidelity/fixtures/dialog-focus-v1`). `show()` and `showModal()`
    /// gave the same result in every case.
    #[test]
    fn a_dialog_inside_a_dialog_takes_focus_as_chrome_gives_it() {
        use Content as C;
        use Focused::{ButtonOutsideNested, Nested, Outer};
        use Part::{AutofocusButton, Button, Text};

        let closed = |content| Part::Nested {
            open: false,
            autofocus: false,
            content,
        };
        let open = |content| Part::Nested {
            open: true,
            autofocus: false,
            content,
        };
        let open_with_autofocus = Part::Nested {
            open: true,
            autofocus: true,
            content: C::Button,
        };
        // (case, `autofocus` on the outer dialog, its children, focused)
        let cases: [(&str, bool, Vec<Part>, Focused); 15] = [
            (
                "closed-inner-autofocus-then-button",
                false,
                vec![closed(C::AutofocusButton), Button],
                ButtonOutsideNested,
            ),
            (
                "closed-inner-autofocus-only",
                false,
                vec![closed(C::AutofocusButton)],
                Outer,
            ),
            (
                "closed-inner-button-then-button",
                false,
                vec![closed(C::Button), Button],
                ButtonOutsideNested,
            ),
            (
                "closed-inner-button-only",
                false,
                vec![closed(C::Button)],
                Outer,
            ),
            (
                "open-inner-autofocus-then-button",
                false,
                vec![open(C::AutofocusButton), Button],
                Nested,
            ),
            (
                "open-inner-autofocus-only",
                false,
                vec![open(C::AutofocusButton)],
                Nested,
            ),
            (
                "open-inner-button-then-button",
                false,
                vec![open(C::Button), Button],
                Nested,
            ),
            (
                "open-inner-button-only",
                false,
                vec![open(C::Button)],
                Nested,
            ),
            (
                "button-then-closed-inner-autofocus",
                false,
                vec![Button, closed(C::AutofocusButton)],
                ButtonOutsideNested,
            ),
            (
                "button-then-open-inner-autofocus",
                false,
                vec![Button, open(C::AutofocusButton)],
                ButtonOutsideNested,
            ),
            (
                "outer-autofocus-attr-with-open-inner-autofocus",
                true,
                vec![open(C::AutofocusButton), Button],
                Nested,
            ),
            (
                "inner-dialog-autofocus-attr",
                false,
                vec![open_with_autofocus, Button],
                Nested,
            ),
            (
                "autofocus-after-open-inner",
                false,
                vec![open(C::Button), AutofocusButton],
                ButtonOutsideNested,
            ),
            (
                "autofocus-after-closed-inner",
                false,
                vec![closed(C::Button), AutofocusButton],
                ButtonOutsideNested,
            ),
            ("no-focusable", false, vec![open(C::Text), Text], Nested),
        ];

        for (case, outer_autofocus, parts, expected) in cases {
            for modal in [true, false] {
                let mut engine = engine();
                let root = engine.root();
                let outer = dialog(&mut engine, root);
                if outer_autofocus {
                    engine.set_attribute(outer, "autofocus", "").unwrap();
                }
                let mut roles = HashMap::from([(outer, Outer)]);
                let mut nested = None;
                for part in &parts {
                    match *part {
                        Part::Nested {
                            open,
                            autofocus,
                            content,
                        } => {
                            let inner = dialog(&mut engine, outer);
                            for (name, present) in [("open", open), ("autofocus", autofocus)] {
                                if present {
                                    engine.set_attribute(inner, name, "").unwrap();
                                }
                            }
                            match content {
                                C::Button => {
                                    button(&mut engine, inner, false);
                                }
                                C::AutofocusButton => {
                                    button(&mut engine, inner, true);
                                }
                                C::Text => paragraph(&mut engine, inner),
                            }
                            roles.insert(inner, Nested);
                            nested = Some((inner, open));
                        }
                        Button | AutofocusButton => {
                            let autofocus = matches!(part, AutofocusButton);
                            let outside = button(&mut engine, outer, autofocus);
                            roles.insert(outside, ButtonOutsideNested);
                        }
                        Text => paragraph(&mut engine, outer),
                    }
                }

                if modal {
                    engine.show_modal(outer).unwrap();
                } else {
                    engine.show_dialog(outer).unwrap();
                }
                let focused = engine.focused().and_then(|node| roles.get(&node).copied());
                assert_eq!(focused, Some(expected), "{case}, modal: {modal}");
                let (inner, open) = nested.unwrap();
                assert_eq!(engine.is_dialog_open(inner).unwrap(), open, "{case}");
            }
        }
    }

    /// A box with a definite size.
    fn sized_box(engine: &mut Engine, parent: NodeHandle, width: f32, height: f32) -> NodeHandle {
        let node = child(engine, parent, ElementTag::Div);
        for (property, value) in [
            (StyleProperty::Width, width),
            (StyleProperty::Height, height),
        ] {
            engine
                .set_property(node, property, LengthValue::px(value).into())
                .unwrap();
        }
        node
    }

    /// What a dialog focuses when it holds a scroll container, recorded from
    /// Chrome 147.0.7727.50 on 26 December 2026
    /// (`tests/fidelity/fixtures/dialog-focus-v1`). `show()` and `showModal()`
    /// gave the same result in every case. Boxes of a fixed width stand for
    /// the recorded text, so that no font decides what overflows.
    #[test]
    fn an_overflowing_scroll_container_in_a_dialog_takes_focus_itself() {
        // (case, content width, button inside, button after, container focused)
        let cases = [
            ("a", 600.0, false, true, true),
            ("b", 600.0, true, true, true),
            ("c", 600.0, false, false, true),
            ("control", 30.0, false, true, false),
        ];
        for (case, content_width, button_inside, button_after, container_focused) in cases {
            for modal in [true, false] {
                let mut engine = engine();
                let root = engine.root();
                let node = dialog(&mut engine, root);
                let container = sized_box(&mut engine, node, 120.0, 40.0);
                for property in [StyleProperty::OverflowX, StyleProperty::OverflowY] {
                    engine
                        .set_property(container, property, Overflow::Auto.into())
                        .unwrap();
                }
                if button_inside {
                    button(&mut engine, container, false);
                }
                sized_box(&mut engine, container, content_width, 10.0);
                let after = button_after.then(|| button(&mut engine, node, false));

                if modal {
                    engine.show_modal(node).unwrap();
                } else {
                    engine.show_dialog(node).unwrap();
                }
                let expected = if container_focused {
                    Some(container)
                } else {
                    after
                };
                assert_eq!(engine.focused(), expected, "{case}, modal: {modal}");
            }
        }
    }

    #[test]
    fn a_non_modal_dialog_returns_focus_only_when_it_has_it() {
        let mut engine = engine();
        let root = engine.root();
        let opener = child(&mut engine, root, ElementTag::Button);
        let outside = child(&mut engine, root, ElementTag::Button);
        let (node, inside) = dialog_with_button(&mut engine, root);

        engine.focus(opener).unwrap();
        engine.show_dialog(node).unwrap();
        assert_eq!(engine.focused(), Some(inside));
        engine.close_dialog(node, None).unwrap();
        assert_eq!(engine.focused(), Some(opener));

        engine.show_dialog(node).unwrap();
        engine.focus(outside).unwrap();
        engine.close_dialog(node, None).unwrap();
        assert_eq!(engine.focused(), Some(outside));
    }

    #[test]
    fn closing_survives_the_loss_of_the_previously_focused_element() {
        let mut engine = engine();
        let root = engine.root();
        let opener = child(&mut engine, root, ElementTag::Button);
        let (node, _) = dialog_with_button(&mut engine, root);
        engine.focus(opener).unwrap();
        engine.show_modal(node).unwrap();
        engine.remove(opener).unwrap();
        assert!(engine.close_dialog(node, None).unwrap());
        assert_ne!(engine.focused(), Some(opener));
    }

    #[test]
    fn the_topmost_modal_dialog_makes_the_rest_of_the_document_inert() {
        let mut engine = engine();
        let root = engine.root();
        let outside = child(&mut engine, root, ElementTag::Button);
        let holder = child(&mut engine, root, ElementTag::Div);
        let (outer, outer_button) = dialog_with_button(&mut engine, holder);
        let (inner, inner_button) = dialog_with_button(&mut engine, root);
        let detached = engine.create_native_element(ElementTag::Button).unwrap();

        engine.show_dialog(outer).unwrap();
        assert_eq!(engine.active_modal_dialog(), None);
        assert!(!engine.is_inert(outside));
        engine.close_dialog(outer, None).unwrap();

        engine.show_modal(outer).unwrap();
        for node in [root, holder, outside, inner, inner_button] {
            assert!(engine.is_inert(node));
        }
        for node in [outer, outer_button, detached] {
            assert!(!engine.is_inert(node));
        }
        assert_eq!(engine.focus(outside), Err(EngineError::NotFocusable));

        engine.show_modal(inner).unwrap();
        assert_eq!(engine.top_layer(), [outer, inner]);
        assert_eq!(engine.active_modal_dialog(), Some(inner));
        assert!(engine.is_inert(outer_button));
        assert!(!engine.is_inert(inner_button));

        engine.close_dialog(inner, None).unwrap();
        assert_eq!(engine.active_modal_dialog(), Some(outer));
        assert_eq!(engine.focused(), Some(outer_button));
        engine.close_dialog(outer, None).unwrap();
        assert_eq!(engine.active_modal_dialog(), None);
        assert!(!engine.is_inert(outside));
    }

    #[test]
    fn a_modal_root_narrows_the_scope_of_the_dialog_around_it() {
        let mut engine = engine();
        let root = engine.root();
        let elsewhere = child(&mut engine, root, ElementTag::Div);
        let node = dialog(&mut engine, root);
        let part = child(&mut engine, node, ElementTag::Div);

        engine.set_modal_root(Some(elsewhere)).unwrap();
        assert_eq!(engine.inert_scope(), Some(elsewhere));
        engine.show_modal(node).unwrap();
        assert_eq!(engine.inert_scope(), Some(node));
        engine.set_modal_root(Some(part)).unwrap();
        assert_eq!(engine.inert_scope(), Some(part));
        assert!(engine.is_inert(node));
    }

    #[test]
    fn removing_the_open_attribute_leaves_the_dialog_modal_and_in_place() {
        let mut engine = engine();
        let root = engine.root();
        let first = dialog(&mut engine, root);
        let second = dialog(&mut engine, root);
        engine.show_modal(first).unwrap();
        engine.show_modal(second).unwrap();

        engine.remove_attribute(first, "open").unwrap();
        assert!(engine.is_modal_dialog(first).unwrap());
        assert_eq!(engine.top_layer(), [first, second]);
        assert!(!engine.close_dialog(first, None).unwrap());

        engine.show_modal(first).unwrap();
        assert!(engine.is_dialog_open(first).unwrap());
        assert_eq!(engine.top_layer(), [first, second]);
    }

    #[test]
    fn a_dialog_that_leaves_or_moves_in_the_document_is_no_longer_modal() {
        let mut engine = engine();
        let root = engine.root();
        let holder = child(&mut engine, root, ElementTag::Div);
        let after = child(&mut engine, root, ElementTag::Div);
        let node = dialog(&mut engine, holder);
        engine.set_dialog_return_value(node, "kept").unwrap();

        type Change = fn(&mut Engine, [NodeHandle; 3]);
        let changes: [Change; 3] = [
            |engine, [root, holder, _]| engine.append_or_move_child(root, holder).unwrap(),
            |engine, [root, holder, after]| engine.insert_before(root, holder, after).unwrap(),
            |engine, [_, holder, _]| engine.detach(holder).unwrap(),
        ];
        for change in changes {
            engine.show_modal(node).unwrap();
            assert!(engine.is_modal_dialog(node).unwrap());
            change(&mut engine, [root, holder, after]);
            assert!(engine.is_dialog_open(node).unwrap());
            assert!(!engine.is_modal_dialog(node).unwrap());
            assert!(engine.top_layer().is_empty());
            assert!(!engine.is_inert(after));
            assert_eq!(engine.dialog_return_value(node).unwrap(), "kept");
            engine.close_dialog(node, None).unwrap();
        }
    }

    #[test]
    fn a_new_dialog_in_a_reused_slot_starts_from_the_initial_state() {
        let mut engine = engine();
        let root = engine.root();
        let node = dialog(&mut engine, root);
        engine.set_dialog_return_value(node, "old").unwrap();
        engine.show_modal(node).unwrap();
        engine.remove(node).unwrap();
        assert!(engine.top_layer().is_empty());
        assert!(engine.top_layer.dialogs.is_empty());
        assert_eq!(engine.is_modal_dialog(node), Err(EngineError::StaleHandle));

        let next = dialog(&mut engine, root);
        assert!(!engine.is_modal_dialog(next).unwrap());
        assert_eq!(engine.dialog_return_value(next).unwrap(), "");
    }
}
