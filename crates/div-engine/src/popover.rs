//! The `popover` attribute, engine side: popover state, the showing
//! popovers in the top layer, and the helper algorithms of the HTML
//! Standard's "The popover attribute" section (WHATWG HTML Living Standard,
//! <https://html.spec.whatwg.org/multipage/popover.html>, © WHATWG, CC BY
//! 4.0, as last updated 21 December 2026). Written from the specification
//! and recordings of pinned Chromium 147
//! (`tests/fidelity/fixtures/popover-v1/chromium-windows.json`).
//!
//! The show and hide algorithms fire `beforetoggle` synchronously and run
//! again after its listeners, so they are divui's (`popover_element.rs`),
//! built on the primitives here. Removal from the document hides a popover
//! without events, which needs no listener, so it is here
//! ([`Engine::hide_popover_without_events`]).
//!
//! The top layer keeps modal dialogs in `dialog.rs` and popovers here; the
//! order both entered it decides how they stack
//! ([`Engine::rendering_top_layer`]).

use std::collections::{HashMap, HashSet};

use div_dom::{ElementTag, Namespace};
use div_style::selector::{
    AttributeMatcher, AttributeSelector, Compound, PseudoClass, Selector, SimpleSelector,
};
use div_style::stylesheet::{CascadeOrigin, StyleRule, StyleSheet};
use div_style::{Declaration, Length, LengthValue, StyleProperty};

use crate::{Engine, EngineError, FocusOrigin, NodeHandle};

/// The `popover` attribute's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopoverState {
    /// No `popover` attribute.
    NoPopover,
    /// `auto` or the empty string.
    Auto,
    /// `manual`, or any value that is not a keyword.
    Manual,
    /// `hint`.
    Hint,
}

/// The stack a showing popover was opened in ("opened in popover mode").
/// A manual popover has none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopoverMode {
    Auto,
    Hint,
}

/// What `popovertargetaction` asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopoverTargetAction {
    Toggle,
    Show,
    Hide,
}

/// "Check popover validity": whether a show or hide may go ahead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopoverValidity {
    Valid,
    /// Already in the state asked for: nothing to do, and no error.
    AlreadyInState,
    /// No `popover` attribute: `NotSupportedError`.
    NotAPopover,
    /// `InvalidStateError`: not connected for a show, or a modal dialog.
    InvalidState,
}

/// The `[popover]` rules of the HTML Standard's rendering section (15.3.3),
/// adapted as `dialog.rs` adapts the dialog rules, with their selectors in
/// [`popover_user_agent_selectors`]. Gaps shared with the
/// dialog: `border: solid`'s medium width is 3px. `fit-content` width
/// and height are added as values below.
const POPOVER_USER_AGENT_RULES: &[(&str, &str)] = &[
    (
        "[popover]",
        concat!(
            "position: fixed; top: 0; right: 0; bottom: 0; left: 0; margin: auto; ",
            "border-top-style: solid; border-top-width: 3; border-top-color: currentcolor; ",
            "border-right-style: solid; border-right-width: 3; border-right-color: currentcolor; ",
            "border-bottom-style: solid; border-bottom-width: 3; border-bottom-color: currentcolor; ",
            "border-left-style: solid; border-left-width: 3; border-left-color: currentcolor; ",
            "padding: 0.25em; overflow: auto; color: CanvasText; background-color: Canvas",
        ),
    ),
    ("[popover]:not(:popover-open):not(dialog[open])", "display: none"),
    ("dialog:popover-open", "display: block"),
];

/// A popover's `::backdrop` over the shared backdrop rules: transparent, and
/// never hit (`pointer-events: none !important`, applied after author
/// rules).
pub(crate) const POPOVER_BACKDROP_DECLARATIONS: &str = "pointer-events: none";

/// The selectors of [`POPOVER_USER_AGENT_RULES`], in order, as values: the
/// selector parser exists only at macro time.
fn popover_user_agent_selectors() -> [Selector; 3] {
    let compound = |simple: Vec<SimpleSelector>| Selector {
        subject: Compound { simple },
        ancestors: Vec::new(),
        pseudo_element: None,
    };
    let attribute = |name: &str| {
        SimpleSelector::Attribute(AttributeSelector {
            name: name.to_owned(),
            matcher: AttributeMatcher::Present,
            case_insensitive: false,
        })
    };
    let dialog = || SimpleSelector::Tag("dialog".to_owned());
    let popover_open = || SimpleSelector::PseudoClass(PseudoClass::PopoverOpen);
    [
        compound(vec![attribute("popover")]),
        compound(vec![
            attribute("popover"),
            SimpleSelector::PseudoClass(PseudoClass::Not(
                vec![compound(vec![popover_open()])].into(),
            )),
            SimpleSelector::PseudoClass(PseudoClass::Not(
                vec![compound(vec![dialog(), attribute("open")])].into(),
            )),
        ]),
        compound(vec![dialog(), popover_open()]),
    ]
}

fn popover_user_agent_sheet() -> Result<StyleSheet, EngineError> {
    let mut sheet = StyleSheet::new(CascadeOrigin::UserAgent);
    let selectors = popover_user_agent_selectors();
    for (index, ((_, block), selector)) in
        POPOVER_USER_AGENT_RULES.iter().zip(selectors).enumerate()
    {
        let selectors = vec![selector];
        let mut declarations = crate::top_layer::user_agent_declarations(block)?
            .declarations()
            .to_vec();
        if index == 0 {
            for property in [StyleProperty::Width, StyleProperty::Height] {
                declarations.push(Declaration {
                    property,
                    value: LengthValue::Computed(Length::fit_content()).into(),
                });
            }
        }
        sheet.push(StyleRule::new(
            selectors,
            declarations.into_iter().collect(),
        ));
    }
    Ok(sheet)
}

/// A showing popover.
#[derive(Debug, Clone, Copy)]
struct Showing {
    mode: Option<PopoverMode>,
    /// The "popover trigger": the source it was shown from.
    trigger: Option<NodeHandle>,
}

/// The document's popover state.
#[derive(Debug, Default)]
pub(crate) struct Popovers {
    /// Showing popovers, in the order they entered the top layer.
    showing: Vec<(NodeHandle, Showing)>,
    previously_focused: HashMap<NodeHandle, NodeHandle>,
    /// Popovers whose show or hide is running (each element's "popover
    /// showing or hiding").
    busy: HashSet<NodeHandle>,
    hint_stack_parent: Option<NodeHandle>,
    /// When each top-layer element (a modal dialog or a popover) last
    /// entered the top layer.
    entered: HashMap<NodeHandle, u64>,
    next_entry: u64,
    sheet_adopted: bool,
}

impl Popovers {
    /// How many entries it holds, for tests that look for leaks.
    pub(crate) fn retained(&self) -> usize {
        self.showing.len() + self.previously_focused.len() + self.busy.len() + self.entered.len()
    }
}

impl Engine {
    /// The `popover` attribute's state on an HTML element.
    pub fn popover_state(&self, handle: NodeHandle) -> Result<PopoverState, EngineError> {
        if self.namespace(handle)? != Some(Namespace::Html) {
            return Ok(PopoverState::NoPopover);
        }
        Ok(match self.attribute(handle, "popover")? {
            None => PopoverState::NoPopover,
            Some(value) if value.is_empty() || value.eq_ignore_ascii_case("auto") => {
                PopoverState::Auto
            }
            Some(value) if value.eq_ignore_ascii_case("hint") => PopoverState::Hint,
            Some(_) => PopoverState::Manual,
        })
    }

    /// Whether the popover is showing (`:popover-open`).
    pub fn is_popover_showing(&self, handle: NodeHandle) -> Result<bool, EngineError> {
        self.resolve(handle)?;
        Ok(self.showing_entry(handle).is_some())
    }

    fn showing_entry(&self, handle: NodeHandle) -> Option<Showing> {
        self.popovers
            .showing
            .iter()
            .find(|(popover, _)| *popover == handle)
            .map(|(_, showing)| *showing)
    }

    /// The stack a showing popover was opened in.
    pub fn popover_mode(&self, handle: NodeHandle) -> Option<PopoverMode> {
        self.showing_entry(handle).and_then(|showing| showing.mode)
    }

    /// The "showing auto popover list" or "showing hint popover list", in
    /// top-layer order.
    pub fn showing_popovers(&self, mode: PopoverMode) -> Vec<NodeHandle> {
        self.popovers
            .showing
            .iter()
            .filter(|(_, showing)| showing.mode == Some(mode))
            .map(|(popover, _)| *popover)
            .collect()
    }

    /// "Topmost auto or hint popover".
    pub fn topmost_auto_or_hint_popover(&self) -> Option<NodeHandle> {
        self.showing_popovers(PopoverMode::Hint)
            .last()
            .or(self.showing_popovers(PopoverMode::Auto).last())
            .copied()
    }

    /// "Check popover validity". `expected_showing` is whether the caller
    /// is about to hide it.
    pub fn check_popover_validity(
        &self,
        handle: NodeHandle,
        expected_showing: bool,
    ) -> Result<PopoverValidity, EngineError> {
        if self.popover_state(handle)? == PopoverState::NoPopover {
            return Ok(PopoverValidity::NotAPopover);
        }
        if self.is_popover_showing(handle)? != expected_showing {
            return Ok(PopoverValidity::AlreadyInState);
        }
        if (!expected_showing && !self.is_connected(handle)?)
            || (self.is_dialog(handle)? && self.is_modal_dialog(handle)?)
        {
            return Ok(PopoverValidity::InvalidState);
        }
        Ok(PopoverValidity::Valid)
    }

    /// Start a show or hide: returns whether one was already running for
    /// this popover ("nestedShow", "nestedHide").
    pub fn begin_popover_show_or_hide(&mut self, handle: NodeHandle) -> bool {
        !self.popovers.busy.insert(handle)
    }

    /// The show's or hide's cleanup steps.
    pub fn end_popover_show_or_hide(&mut self, handle: NodeHandle, nested: bool) {
        if !nested {
            self.popovers.busy.remove(&handle);
        }
    }

    pub fn hint_stack_parent(&self) -> Option<NodeHandle> {
        self.popovers.hint_stack_parent
    }

    pub fn set_hint_stack_parent(&mut self, parent: Option<NodeHandle>) {
        self.popovers.hint_stack_parent = parent;
    }

    /// "Nearest inclusive open popover": `node` or its nearest ancestor
    /// that is a showing auto or hint popover.
    pub fn nearest_inclusive_open_popover(&self, node: NodeHandle) -> Option<NodeHandle> {
        let mut current = Some(node);
        while let Some(candidate) = current {
            if self.popover_mode(candidate).is_some() {
                return Some(candidate);
            }
            current = self.parent(candidate).ok().flatten();
        }
        None
    }

    /// "Nearest inclusive target popover": the showing auto or hint popover
    /// that `node` or its nearest ancestor is the invoker of.
    fn nearest_inclusive_target_popover(&self, node: NodeHandle) -> Option<NodeHandle> {
        let mut current = Some(node);
        while let Some(candidate) = current {
            if let Ok(Some(target)) = self.popover_target_element(candidate) {
                if self.popover_mode(target).is_some() {
                    return Some(target);
                }
            }
            current = self.parent(candidate).ok().flatten();
        }
        None
    }

    /// "Popover stack position": hints above every auto popover, 0 for
    /// anything not in either stack.
    fn popover_stack_position(&self, popover: Option<NodeHandle>) -> usize {
        let Some(popover) = popover else {
            return 0;
        };
        let auto = self.showing_popovers(PopoverMode::Auto);
        let hint = self.showing_popovers(PopoverMode::Hint);
        if let Some(index) = hint.iter().position(|item| *item == popover) {
            return index + auto.len() + 1;
        }
        auto.iter()
            .position(|item| *item == popover)
            .map_or(0, |index| index + 1)
    }

    /// "Topmost clicked popover": the popover a press on `node` is inside,
    /// directly or through an invoker.
    pub fn topmost_clicked_popover(&self, node: NodeHandle) -> Option<NodeHandle> {
        let open = self.nearest_inclusive_open_popover(node);
        let target = self.nearest_inclusive_target_popover(node);
        if self.popover_stack_position(open) > self.popover_stack_position(target) {
            open
        } else {
            target
        }
    }

    /// "Topmost popover ancestor" of a popover about to show: the highest
    /// showing auto or hint popover that holds it in the tree or holds its
    /// `source`.
    pub fn topmost_popover_ancestor(
        &self,
        new_popover: NodeHandle,
        source: Option<NodeHandle>,
    ) -> Option<NodeHandle> {
        let mut positions = self.showing_popovers(PopoverMode::Auto);
        positions.extend(self.showing_popovers(PopoverMode::Hint));
        let position = |popover: NodeHandle| positions.iter().position(|item| *item == popover);
        let mut topmost: Option<NodeHandle> = None;
        let mut check = |candidate: Option<NodeHandle>| {
            let Some(ancestor) =
                candidate.and_then(|node| self.nearest_inclusive_open_popover(node))
            else {
                return;
            };
            if ancestor == new_popover {
                return;
            }
            if topmost.is_none_or(|current| position(current) < position(ancestor)) {
                topmost = Some(ancestor);
            }
        };
        check(self.parent(new_popover).ok().flatten());
        check(source);
        topmost
    }

    /// Whether `handle` is a button for `popovertarget`: a `button`, or an
    /// `input` in the Submit, Reset, Image or Button state.
    fn is_popover_invoker_kind(&self, handle: NodeHandle) -> Result<bool, EngineError> {
        if self.namespace(handle)? != Some(Namespace::Html) {
            return Ok(false);
        }
        Ok(match self.element_tag(handle)? {
            ElementTag::Button => true,
            ElementTag::Input => matches!(
                self.input_type(handle)?,
                Some("submit" | "reset" | "image" | "button")
            ),
            _ => false,
        })
    }

    /// "Get the popover target element": the popover a button's
    /// `popovertarget` names, unless the button is disabled or a form's
    /// submit button.
    pub fn popover_target_element(
        &self,
        handle: NodeHandle,
    ) -> Result<Option<NodeHandle>, EngineError> {
        if !self.is_popover_invoker_kind(handle)? || self.is_effectively_disabled(handle)? {
            return Ok(None);
        }
        if self.associated_form(handle)?.is_some() && self.is_submit_button(handle)? {
            return Ok(None);
        }
        let Some(id) = self.attribute(handle, "popovertarget")? else {
            return Ok(None);
        };
        let Some(target) = self.element_in_tree_by_id(handle, id)? else {
            return Ok(None);
        };
        if self.popover_state(target)? == PopoverState::NoPopover {
            return Ok(None);
        }
        Ok(Some(target))
    }

    /// The `popovertarget` button a click on `target` activates, with its
    /// popover: the nearest inclusive ancestor that is a button. `None` when
    /// that button has no popover target, and for a click inside a popover
    /// that sits inside its own button.
    pub fn popover_invoker_for_click(
        &self,
        target: NodeHandle,
    ) -> Result<Option<(NodeHandle, NodeHandle)>, EngineError> {
        let mut current = Some(target);
        while let Some(node) = current {
            if self.is_popover_invoker_kind(node)? {
                let Some(popover) = self.popover_target_element(node)? else {
                    return Ok(None);
                };
                let inside = self.subtree_contains(popover, target)
                    && popover != node
                    && self.subtree_contains(node, popover);
                return Ok((!inside).then_some((node, popover)));
            }
            current = self.parent(node)?;
        }
        Ok(None)
    }

    /// The first element with `id` in `handle`'s tree, in tree order.
    fn element_in_tree_by_id(
        &self,
        handle: NodeHandle,
        id: &str,
    ) -> Result<Option<NodeHandle>, EngineError> {
        if id.is_empty() {
            return Ok(None);
        }
        let mut stack = vec![self.tree_root(handle)?];
        while let Some(node) = stack.pop() {
            if self.local_name(node)?.is_some() && self.attribute(node, "id")? == Some(id) {
                return Ok(Some(node));
            }
            stack.extend(self.children(node)?.into_iter().rev());
        }
        Ok(None)
    }

    /// `popovertargetaction`: a missing or unknown value toggles.
    pub fn popover_target_action(
        &self,
        handle: NodeHandle,
    ) -> Result<PopoverTargetAction, EngineError> {
        Ok(match self.attribute(handle, "popovertargetaction")? {
            Some(value) if value.eq_ignore_ascii_case("show") => PopoverTargetAction::Show,
            Some(value) if value.eq_ignore_ascii_case("hide") => PopoverTargetAction::Hide,
            _ => PopoverTargetAction::Toggle,
        })
    }

    /// Adopt the popover user agent rules once an element has a `popover`
    /// attribute.
    pub(crate) fn note_popover_attribute(&mut self) -> Result<(), EngineError> {
        if self.popovers.sheet_adopted {
            return Ok(());
        }
        // `dialog:popover-open` comes after `dialog:not([open])`, so the
        // dialog rules are adopted first.
        self.note_dialog_created()?;
        let sheet = popover_user_agent_sheet()?;
        self.adopt_style_sheet(&sheet)
            .map_err(|_| EngineError::InvalidInput("the popover user agent sheet is rejected"))?;
        self.popovers.sheet_adopted = true;
        Ok(())
    }

    /// Record that `handle` entered the top layer now; the rendering order
    /// of modal dialogs and popovers follows it.
    pub(crate) fn note_top_layer_entry(&mut self, handle: NodeHandle) {
        self.backdrops.entering.insert(handle);
        self.popovers.next_entry += 1;
        self.popovers
            .entered
            .insert(handle, self.popovers.next_entry);
    }

    /// The top layer as it renders, bottom to top: modal dialogs and
    /// showing popovers, in the order they entered it. One that is closing
    /// stays in its place while a transition of `overlay` keeps it there.
    pub fn rendering_top_layer(&self) -> Vec<NodeHandle> {
        let mut elements: Vec<NodeHandle> = self.top_layer().to_vec();
        for (popover, _) in &self.popovers.showing {
            if !elements.contains(popover) {
                elements.push(*popover);
            }
        }
        for leaving in self.leaving_top_layer() {
            if !elements.contains(&leaving) {
                elements.push(leaving);
            }
        }
        elements.sort_by_key(|element| self.popovers.entered.get(element).copied().unwrap_or(0));
        elements
    }

    /// The show algorithm's top-layer steps: add the popover to the top
    /// layer as showing, opened in `mode`, from `trigger`.
    pub fn enter_popover(
        &mut self,
        handle: NodeHandle,
        mode: Option<PopoverMode>,
        trigger: Option<NodeHandle>,
    ) -> Result<(), EngineError> {
        self.resolve(handle)?;
        self.popovers
            .showing
            .retain(|(popover, _)| *popover != handle);
        self.popovers
            .showing
            .push((handle, Showing { mode, trigger }));
        self.note_top_layer_entry(handle);
        self.note_popover_change();
        Ok(())
    }

    /// The popover trigger of a showing popover.
    pub fn popover_trigger(&self, handle: NodeHandle) -> Option<NodeHandle> {
        self.showing_entry(handle)
            .and_then(|showing| showing.trigger)
    }

    pub fn set_popover_previously_focused(
        &mut self,
        handle: NodeHandle,
        previous: Option<NodeHandle>,
    ) {
        match previous {
            Some(previous) => {
                self.popovers.previously_focused.insert(handle, previous);
            }
            None => {
                self.popovers.previously_focused.remove(&handle);
            }
        }
    }

    /// The hide algorithm's top-layer steps: take the popover out of the
    /// top layer and mark it hidden. Returns its previously focused
    /// element, which it forgets.
    pub fn leave_popover(&mut self, handle: NodeHandle) -> Option<NodeHandle> {
        self.note_top_layer_exit(handle);
        self.popovers
            .showing
            .retain(|(popover, _)| *popover != handle);
        if self.popovers.hint_stack_parent == Some(handle)
            || self.showing_popovers(PopoverMode::Hint).is_empty()
        {
            self.popovers.hint_stack_parent = None;
        }
        self.note_popover_change();
        self.popovers.previously_focused.remove(&handle)
    }

    /// "Popover focusing steps": focus the popover if it has `autofocus`,
    /// else its first focusable descendant with `autofocus`; otherwise
    /// leave focus where it is.
    pub fn popover_focusing_steps(&mut self, handle: NodeHandle) -> Result<(), EngineError> {
        self.update()?;
        let control = if self.attribute(handle, "autofocus")?.is_some() {
            Some(handle)
        } else {
            let mut found = None;
            let mut stack: Vec<NodeHandle> = self.children(handle)?.into_iter().rev().collect();
            while let Some(node) = stack.pop() {
                if self.local_name(node)?.is_some()
                    && self.attribute(node, "autofocus")?.is_some()
                    && self.is_focusable(node)
                {
                    found = Some(node);
                    break;
                }
                stack.extend(self.children(node)?.into_iter().rev());
            }
            found
        };
        if let Some(control) = control.filter(|control| self.is_focusable(*control)) {
            self.focus_with_origin(control, FocusOrigin::Script)?;
        }
        Ok(())
    }

    /// Focus `previous`, as the hide algorithm's last step does, when
    /// focus is inside `popover`.
    pub fn restore_popover_focus(
        &mut self,
        popover: NodeHandle,
        previous: NodeHandle,
    ) -> Result<(), EngineError> {
        let focus_inside = self
            .focused
            .is_some_and(|focused| self.subtree_contains(popover, focused));
        if focus_inside && self.resolve(previous).is_ok() {
            match self.focus_with_origin(previous, FocusOrigin::Script) {
                Ok(_) | Err(EngineError::NotFocusable) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    /// The hide algorithm with `fireEvents` false: for removal from the
    /// document, and for popovers a hide skips. Popovers above it in its
    /// stacks are hidden first, the same way.
    pub fn hide_popover_without_events(
        &mut self,
        handle: NodeHandle,
        focus_previous: bool,
    ) -> Result<(), EngineError> {
        if !self.is_popover_showing(handle)? {
            return Ok(());
        }
        let nested = self.begin_popover_show_or_hide(handle);
        let result = self.hide_popover_without_events_steps(handle, focus_previous);
        self.end_popover_show_or_hide(handle, nested);
        result
    }

    fn hide_popover_without_events_steps(
        &mut self,
        handle: NodeHandle,
        focus_previous: bool,
    ) -> Result<(), EngineError> {
        if self.popover_mode(handle).is_some() {
            if self.showing_popovers(PopoverMode::Hint).contains(&handle) {
                self.hide_popover_stack_without_events(Some(handle), PopoverMode::Hint)?;
            }
            if self.hint_stack_parent() == Some(handle) {
                self.hide_popover_stack_without_events(None, PopoverMode::Hint)?;
            }
            if self.showing_popovers(PopoverMode::Auto).contains(&handle) {
                self.hide_popover_stack_without_events(Some(handle), PopoverMode::Auto)?;
            }
        }
        if !self.is_popover_showing(handle)? {
            return Ok(());
        }
        let previous = self.leave_popover(handle);
        if let Some(previous) = previous.filter(|_| focus_previous) {
            self.restore_popover_focus(handle, previous)?;
        }
        Ok(())
    }

    /// "Hide popover stack until" `endpoint` without events.
    fn hide_popover_stack_without_events(
        &mut self,
        endpoint: Option<NodeHandle>,
        mode: PopoverMode,
    ) -> Result<(), EngineError> {
        loop {
            let list = self.showing_popovers(mode);
            let keep = endpoint
                .and_then(|endpoint| list.iter().position(|item| *item == endpoint))
                .map_or(0, |index| index + 1);
            let Some(&top) = list.get(keep..).and_then(<[NodeHandle]>::last) else {
                return Ok(());
            };
            self.hide_popover_without_events(top, false)?;
            if self.is_popover_showing(top)? {
                return Ok(());
            }
        }
    }

    /// A removed subtree's showing popovers hide, without events or focus
    /// return (the HTML element removing steps).
    pub(crate) fn note_popover_removal(&mut self, handles: &[NodeHandle]) {
        let removed: Vec<NodeHandle> = self
            .popovers
            .showing
            .iter()
            .map(|(popover, _)| *popover)
            .filter(|popover| handles.contains(popover))
            .collect();
        for popover in removed {
            // A removed handle no longer resolves, so its stack is walked
            // from the lists alone.
            let above: Vec<NodeHandle> = self
                .popovers
                .showing
                .iter()
                .map(|(item, _)| *item)
                .skip_while(|item| *item != popover)
                .skip(1)
                .filter(|item| self.popover_mode(*item).is_some())
                .collect();
            for item in above.into_iter().rev() {
                if self.resolve(item).is_ok() {
                    let _ = self.hide_popover_without_events(item, false);
                }
            }
            self.leave_popover(popover);
        }
        self.popovers
            .entered
            .retain(|element, _| !handles.contains(element));
    }

    /// Moving a node removes and inserts it: a showing popover at or under
    /// `moved` hides without events.
    pub(crate) fn note_popover_move(&mut self, moved: NodeHandle) {
        let leaving: Vec<NodeHandle> = self
            .popovers
            .showing
            .iter()
            .map(|(popover, _)| *popover)
            .filter(|popover| self.subtree_contains(moved, *popover))
            .collect();
        for popover in leaving.into_iter().rev() {
            let _ = self.hide_popover_without_events(popover, false);
        }
    }

    /// The top layer or `:popover-open` changed.
    fn note_popover_change(&mut self) {
        self.note_selector_state_change();
        self.note_top_layer_boxes_change();
    }
}
