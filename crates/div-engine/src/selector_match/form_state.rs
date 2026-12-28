//! The state of form controls that selectors read.
//!
//! HTML defines the form pseudo-classes for its elements in section 4.16.3
//! (`semantics-other.html`), on top of the states of the `input` element
//! (4.10.5, `input.html`), the `select`, `option` and `progress` elements
//! (4.10.7, 4.10.10 and 4.10.13, `form-elements.html`) and mutability and
//! disabled controls (4.10.18 and 4.10.19.5,
//! `form-control-infrastructure.html`). Selectors Level 4, section 12, names
//! the pseudo-classes and leaves their meaning for HTML to the host language.
//!
//! What pinned Chrome 147 matches is recorded in
//! `tests/fidelity/fixtures/form-pseudo-matrix-v1` (Linux, every input type,
//! scripted state changes) and `tests/fidelity/fixtures/form-state-pseudo-classes-v1`
//! (Windows, one tree of controls); the tests below replay both against these
//! functions. Where Chrome departs from the HTML text, the doc comment of the
//! rule says so.

use div_dom::ElementTag;

use super::{INPUT_TYPES, TEMPORAL_TYPES, TEXT_FIELD_TYPES};
use crate::{ControlState, EngineError, NodeHandle};

/// The keyword of an `input` element's type state, or `None` for any other
/// element.
///
/// HTML 4.10.5: `type` is an enumerated attribute whose keywords (the
/// keyword table at the start of that section) match ASCII
/// case-insensitively; a missing, empty or unknown value is the Text state.
/// `INPUT_TYPES` holds exactly the keywords of that table.
pub(super) fn input_type(tag: ElementTag, type_attribute: Option<&str>) -> Option<&'static str> {
    if tag != ElementTag::Input {
        return None;
    }
    let keyword = type_attribute.and_then(|value| {
        INPUT_TYPES
            .iter()
            .copied()
            .find(|keyword| keyword.eq_ignore_ascii_case(value))
    });
    Some(keyword.unwrap_or("text"))
}

/// Whether the `placeholder` attribute applies to an input of this type: the
/// Text, Search, Telephone, URL, Email, Password and Number states (HTML
/// 4.10.5, the summary table of attributes per state). These
/// are the types of `TEXT_FIELD_TYPES`.
fn placeholder_applies(input_type: &str) -> bool {
    TEXT_FIELD_TYPES.contains(&input_type)
}

/// Whether the `readonly` attribute applies to an input of this type: the
/// states of [`placeholder_applies`] and the Date, Month, Week, Time and Local
/// Date and Time states (the same table), which are `TEMPORAL_TYPES`.
fn readonly_applies(input_type: &str) -> bool {
    placeholder_applies(input_type) || TEMPORAL_TYPES.contains(&input_type)
}

/// Whether the `required` attribute applies to an input of this type: the
/// states of [`readonly_applies`] and Checkbox, Radio Button and File Upload
/// (the same table). Hidden, Range, Color and the buttons take none.
fn required_applies(input_type: &str) -> bool {
    readonly_applies(input_type) || matches!(input_type, "checkbox" | "radio" | "file")
}

/// `:checked` (HTML 4.16.3; Selectors 4, section 12.2.1).
///
/// A checkbox or radio button whose checkedness is true, and an `option`
/// whose selectedness is true. One rule follows Chrome rather than the HTML
/// text: a checkbox whose indeterminateness is true does not match, whatever
/// its checkedness (form-pseudo-matrix-v1, case `checkbox`: `a` checked, then
/// made indeterminate, matches only `:indeterminate`; `e`, checked and
/// disabled, likewise). A radio button's `indeterminate` flag changes
/// nothing (case `radio`, input `e`).
pub(super) fn appears_checked(
    input_type: Option<&str>,
    tag: ElementTag,
    control: Option<&ControlState>,
    option_selectedness: impl FnOnce() -> Result<bool, EngineError>,
) -> Result<bool, EngineError> {
    match (tag, input_type) {
        (ElementTag::Input, Some("checkbox")) => {
            Ok(control.is_some_and(|control| control.checked && !control.indeterminate))
        }
        (ElementTag::Input, Some("radio")) => Ok(control.is_some_and(|control| control.checked)),
        (ElementTag::Option, _) => option_selectedness(),
        _ => Ok(false),
    }
}

/// `:indeterminate` (HTML 4.16.3; Selectors 4, section 12.2.1).
///
/// - A checkbox whose indeterminateness is true.
/// - A radio button whose radio button group has no member whose checkedness
///   is true. The group holds the element itself, so a radio button that is
///   checked never matches and its group is not asked for.
/// - A `progress` element without a `value` attribute; an attribute whose
///   value does not parse still counts (form-state-pseudo-classes-v1, `p3`).
pub(super) fn appears_indeterminate<'a>(
    input_type: Option<&str>,
    tag: ElementTag,
    control: Option<&'a ControlState>,
    has_value_attribute: bool,
    radio_group: impl FnOnce() -> Result<Vec<NodeHandle>, EngineError>,
    control_of: impl Fn(NodeHandle) -> Option<&'a ControlState>,
) -> Result<bool, EngineError> {
    let checked = |control: Option<&ControlState>| control.is_some_and(|control| control.checked);
    match (tag, input_type) {
        (ElementTag::Input, Some("checkbox")) => {
            Ok(control.is_some_and(|control| control.indeterminate))
        }
        (ElementTag::Input, Some("radio")) => {
            if checked(control) {
                return Ok(false);
            }
            let group = radio_group()?;
            Ok(!group.into_iter().any(|member| checked(control_of(member))))
        }
        (ElementTag::Progress, _) => Ok(!has_value_attribute),
        _ => Ok(false),
    }
}

/// `:placeholder-shown` (HTML 4.16.3; Selectors 4, section 12.1.3).
///
/// An `input` to which `placeholder` applies, or a `textarea`, that has a
/// `placeholder` attribute presenting its text: the control's value is
/// empty. Any attribute value counts, the empty string and a lone line feed
/// included, and so do read-only and disabled controls
/// (form-pseudo-matrix-v1, case `text`, inputs `e` and `n`;
/// form-state-pseudo-classes-v1, `t6`, `t15`, `t16`). An element the engine
/// keeps no control state for has no value to show the placeholder in place
/// of, and does not match.
pub(super) fn placeholder_shown(
    input_type: Option<&str>,
    tag: ElementTag,
    has_placeholder_attribute: bool,
    control: Option<&ControlState>,
) -> bool {
    let applies = match tag {
        ElementTag::Input => input_type.is_some_and(placeholder_applies),
        ElementTag::TextArea => true,
        _ => false,
    };
    applies && has_placeholder_attribute && control.is_some_and(|control| control.value.is_empty())
}

/// `:read-write` for `input` and `textarea` (HTML 4.16.3; Selectors 4,
/// section 12.1.2).
///
/// An `input` to which `readonly` applies and that is mutable, which HTML
/// spells out as having no `readonly` attribute and not being disabled; a
/// `textarea` without `readonly` that is not disabled (HTML 4.10.11 and
/// 4.10.19.5). Every other element is
/// not, here; editing hosts are the caller's.
pub(super) fn read_write(
    input_type: Option<&str>,
    tag: ElementTag,
    has_readonly_attribute: bool,
    is_disabled: impl FnOnce() -> Result<bool, EngineError>,
) -> Result<bool, EngineError> {
    let applies = match tag {
        ElementTag::Input => input_type.is_some_and(readonly_applies),
        ElementTag::TextArea => true,
        _ => false,
    };
    if !applies || has_readonly_attribute {
        return Ok(false);
    }
    Ok(!is_disabled()?)
}

/// `:required` (HTML 4.16.3; Selectors 4, section 12.3.3).
///
/// An `input` to which `required` applies and that has the attribute, and a
/// `select` or `textarea` with the attribute. Read-only and disabled controls
/// match too (form-pseudo-matrix-v1, case `text`, inputs `k` and `l`).
pub(super) fn required(
    input_type: Option<&str>,
    tag: ElementTag,
    has_required_attribute: bool,
) -> bool {
    match tag {
        ElementTag::Input => has_required_attribute && input_type.is_some_and(required_applies),
        ElementTag::Select | ElementTag::TextArea => has_required_attribute,
        _ => false,
    }
}

/// Whether `option` is selected.
///
/// An option in a select's list of options is selected when it is among
/// [`selected_options`] of that select, which decides between options whose
/// flags are set in a single select. An option in no list (on its own, or in
/// a `datalist`) has only its own selectedness (form-pseudo-matrix-v1, case
/// `option-alone`).
///
/// Each call asks for the select's selected options, so asking this of every
/// option of one select takes time quadratic in its options unless the
/// caller keeps that answer for each select during a style pass.
pub(super) fn option_selectedness(
    option: NodeHandle,
    select: Option<NodeHandle>,
    option_control: Option<&ControlState>,
    selected_options: impl FnOnce(NodeHandle) -> Result<Vec<NodeHandle>, EngineError>,
) -> Result<bool, EngineError> {
    match select {
        Some(select) => Ok(selected_options(select)?.contains(&option)),
        None => Ok(option_control.is_some_and(|control| control.selected)),
    }
}

/// The options of a select that are selected, in tree order.
///
/// HTML 4.10.7, the select element:
///
/// - With `multiple`, every option whose selectedness flag is set.
/// - Without it, HTML has setting one option's selectedness unset the
///   others', and the selectedness setting algorithm keeps the last of
///   several in tree order. So the last flagged option is the selected one.
///   Unsetting the others when one is set is the caller's to keep: this
///   function reads the flags as they are.
/// - With no flagged option, the option that the select's own run of the
///   selectedness setting algorithm chose stays selected
///   (`select_control.settled_option`), also once the select shows more
///   options. When the engine's run chose none, or the select's selection was
///   set to nothing (`selectedIndex = -1` or a `value` no option has), none is
///   selected (form-pseudo-matrix-v1, case `select-single`, `a`).
/// - That holds with `multiple` too. Selectedness belongs to the option, so
///   adding `multiple` to a drop-down leaves its chosen option selected
///   (native-popups-v1 `lists-linux.json`, case `multiple`). The engine's
///   choice counts only while no option is flagged, as in a single select:
///   a later choice by the user or a program sets flags and drops it.
/// - When the chosen option has left the list of options, the list has lost
///   an option, which runs the algorithm again: a drop-down (display size 1)
///   selects its first enabled option, and a list box none. A select the
///   engine keeps no state for has had no run recorded, and is treated the
///   same way.
pub(super) fn selected_options<'a>(
    options: Vec<NodeHandle>,
    control_of: impl Fn(NodeHandle) -> Option<&'a ControlState>,
    multiple: bool,
    select_control: Option<&'a ControlState>,
    is_drop_down: bool,
    first_enabled_option: impl FnOnce() -> Result<Option<NodeHandle>, EngineError>,
) -> Result<Vec<NodeHandle>, EngineError> {
    let flagged = |option: &NodeHandle| control_of(*option).is_some_and(|control| control.selected);
    if multiple {
        let chosen: Vec<NodeHandle> = options.iter().copied().filter(flagged).collect();
        if !chosen.is_empty() {
            return Ok(chosen);
        }
    } else if let Some(last) = options.iter().rev().find(|option| flagged(*option)) {
        return Ok(vec![*last]);
    }
    // Whether the algorithm runs again here: the chosen option has left, or
    // no run is recorded.
    let rerun = match select_control {
        Some(control) => match control.settled_option {
            Some(settled) if options.contains(&settled) => return Ok(vec![settled]),
            Some(_) => true,
            None => false,
        },
        None => true,
    };
    if rerun && is_drop_down {
        return Ok(first_enabled_option()?.into_iter().collect());
    }
    Ok(Vec::new())
}

/// The first option in `select`'s list of options that is not disabled.
///
/// The walk is the one of [`list_of_options`], done with `first_child` and
/// `next_sibling` so that it ends at the answer: a select whose options are
/// removed from the front one at a time asks once per removal.
pub(super) fn first_enabled_option(
    select: NodeHandle,
    first_child: impl Fn(NodeHandle) -> Result<Option<NodeHandle>, EngineError>,
    next_sibling: impl Fn(NodeHandle) -> Result<Option<NodeHandle>, EngineError>,
    tag: impl Fn(NodeHandle) -> Result<ElementTag, EngineError>,
    is_disabled: impl Fn(NodeHandle) -> Result<bool, EngineError>,
) -> Result<Option<NodeHandle>, EngineError> {
    // The elements entered below `select`, each with whether it is an
    // `optgroup`, and how many of them are.
    let mut entered: Vec<(NodeHandle, bool)> = Vec::new();
    let mut groups = 0usize;
    let mut next = first_child(select)?;
    loop {
        let Some(node) = next else {
            let Some((parent, group)) = entered.pop() else {
                return Ok(None);
            };
            groups -= usize::from(group);
            next = next_sibling(parent)?;
            continue;
        };
        let node_tag = tag(node)?;
        let step = Step::of(node_tag, groups);
        if step == Step::Option && !is_disabled(node)? {
            return Ok(Some(node));
        }
        let child = if step == Step::Enter {
            first_child(node)?
        } else {
            None
        };
        match child {
            Some(child) => {
                let group = node_tag == ElementTag::OptGroup;
                groups += usize::from(group);
                entered.push((node, group));
                next = Some(child);
            }
            None => next = next_sibling(node)?,
        }
    }
}

/// The `select` whose list of options holds `option`, or `None`.
///
/// The ancestor-side reading of [`list_of_options`]: the nearest `select`
/// ancestor, unless an `option` lies between them, or two `optgroup`s do (the
/// inner one then has an `optgroup` ancestor below the select, whose
/// descendants the list skips). A `select` further up skips the nearer one's
/// descendants, so it never holds the option either.
pub(super) fn option_select(
    option: NodeHandle,
    parent: impl Fn(NodeHandle) -> Result<Option<NodeHandle>, EngineError>,
    tag: impl Fn(NodeHandle) -> Result<ElementTag, EngineError>,
) -> Result<Option<NodeHandle>, EngineError> {
    if tag(option)? != ElementTag::Option {
        return Ok(None);
    }
    let mut groups = 0;
    let mut current = parent(option)?;
    while let Some(node) = current {
        match tag(node)? {
            ElementTag::Select => return Ok(Some(node)),
            ElementTag::Option => return Ok(None),
            ElementTag::OptGroup => {
                groups += 1;
                if groups == 2 {
                    return Ok(None);
                }
            }
            _ => {}
        }
        current = parent(node)?;
    }
    Ok(None)
}

/// HTML's list of options of `select`, in tree order.
///
/// HTML 4.10.7, the steps that get a select's list of options: the `option`
/// descendants of the select in tree order, without the descendants of an
/// `option`, of a `select`, or of an `optgroup` that has another `optgroup`
/// between itself and the select. HTML also skips the descendants of `hr`,
/// `datalist` and `selectedcontent`; element tags do not tell those apart
/// from other elements, so their options count here.
pub(super) fn list_of_options(
    select: NodeHandle,
    children: impl Fn(NodeHandle) -> Result<Vec<NodeHandle>, EngineError>,
    tag: impl Fn(NodeHandle) -> Result<ElementTag, EngineError>,
) -> Result<Vec<NodeHandle>, EngineError> {
    let mut options = Vec::new();
    // The children still to visit at each level entered, with whether that
    // level's parent is an `optgroup`.
    let mut levels = vec![(children(select)?.into_iter(), false)];
    let mut groups = 0usize;
    while let Some((siblings, _)) = levels.last_mut() {
        let Some(node) = siblings.next() else {
            if let Some((_, group)) = levels.pop() {
                groups -= usize::from(group);
            }
            continue;
        };
        let node_tag = tag(node)?;
        match Step::of(node_tag, groups) {
            Step::Option => options.push(node),
            Step::Skip => {}
            Step::Enter => {
                let group = node_tag == ElementTag::OptGroup;
                groups += usize::from(group);
                levels.push((children(node)?.into_iter(), group));
            }
        }
    }
    Ok(options)
}

/// What the walk of [`list_of_options`] (HTML 4.10.7) does at one node.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    /// An `option`: it is in the list, and its descendants are not.
    Option,
    /// A node whose descendants the list skips: a `select`, an `optgroup`
    /// below another one, and text, which has none.
    Skip,
    /// Any other element: the walk goes on into its children.
    Enter,
}

impl Step {
    /// The step at a node of kind `tag` that has `groups` `optgroup`
    /// ancestors below the select.
    fn of(tag: ElementTag, groups: usize) -> Self {
        match tag {
            ElementTag::Option => Step::Option,
            ElementTag::Select | ElementTag::Text => Step::Skip,
            ElementTag::OptGroup if groups > 0 => Step::Skip,
            _ => Step::Enter,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use div_dom::ElementTag;
    use serde_json::Value;

    use crate::{ControlState, EngineError, NodeHandle};

    fn handle(index: usize) -> NodeHandle {
        NodeHandle {
            document: 7,
            index: index as u32,
            generation: 1,
        }
    }

    fn at(handle: NodeHandle) -> usize {
        handle.index as usize
    }

    /// No control state, for a `control_of` that is not asked.
    fn no_control<'a>(_: NodeHandle) -> Option<&'a ControlState> {
        None
    }

    /// One node of a model document: an element or a text node.
    struct Node {
        tag: ElementTag,
        name: String,
        attributes: Vec<(String, String)>,
        text: String,
        parent: Option<usize>,
        children: Vec<usize>,
        control: Option<ControlState>,
        /// HTML's dirty checkedness flag: a script set `checked`, so the
        /// `checked` attribute no longer moves it.
        checked_dirty: bool,
    }

    /// A small document with the inputs the engine gives these functions:
    /// the tree through the same kind of callbacks, attributes, and one
    /// `ControlState` per control. It stands in for the engine as the
    /// oracles' pages stand in for Chrome's DOM, so that each recorded case
    /// can be mapped to the inputs of these functions.
    #[derive(Default)]
    struct Doc {
        nodes: Vec<Node>,
    }

    fn tag_of(name: &str) -> ElementTag {
        match name {
            "input" => ElementTag::Input,
            "textarea" => ElementTag::TextArea,
            "select" => ElementTag::Select,
            "option" => ElementTag::Option,
            "optgroup" => ElementTag::OptGroup,
            "progress" => ElementTag::Progress,
            "meter" => ElementTag::Meter,
            "fieldset" => ElementTag::Fieldset,
            "legend" => ElementTag::Legend,
            "button" => ElementTag::Button,
            "form" => ElementTag::Form,
            "html" => ElementTag::Html,
            "body" => ElementTag::Body,
            "span" | "a" | "label" | "output" => ElementTag::Span,
            // `div`, `p`, and `datalist`, which has no tag of its own.
            _ => ElementTag::Div,
        }
    }

    /// Decimal and hexadecimal character references, the only ones the
    /// recorded markup holds besides plain text.
    fn decode(text: &str) -> String {
        let mut out = String::new();
        let mut rest = text;
        while let Some(start) = rest.find("&#") {
            out.push_str(&rest[..start]);
            let after = &rest[start + 2..];
            let end = after.find(';').expect("a terminated reference");
            let number = match after[..end].strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16),
                None => after[..end].parse(),
            }
            .expect("a numeric reference");
            out.push(char::from_u32(number).expect("a scalar value"));
            rest = &after[end + 1..];
        }
        out.push_str(rest);
        out
    }

    /// The name and attributes inside `<...>`: `name`, `name=value`,
    /// `name="value"` and `name='value'`, names in lower case.
    fn parse_tag(body: &str) -> (String, Vec<(String, String)>) {
        let body = body.trim_end_matches('/');
        let end = body.find(char::is_whitespace).unwrap_or(body.len());
        let name = body[..end].to_ascii_lowercase();
        let mut rest = body[end..].trim_start();
        let mut attributes = Vec::new();
        while !rest.is_empty() {
            let end = rest
                .find(|c: char| c == '=' || c.is_whitespace())
                .unwrap_or(rest.len());
            let attribute = rest[..end].to_ascii_lowercase();
            rest = &rest[end..];
            let mut value = String::new();
            if let Some(after) = rest.strip_prefix('=') {
                let (raw, after) = match after.chars().next() {
                    Some(quote @ ('"' | '\'')) => {
                        let close = after[1..].find(quote).expect("a closing quote") + 1;
                        (&after[1..close], &after[close + 1..])
                    }
                    _ => {
                        let end = after.find(char::is_whitespace).unwrap_or(after.len());
                        (&after[..end], &after[end..])
                    }
                };
                value = decode(raw);
                rest = after;
            }
            attributes.push((attribute, value));
            rest = rest.trim_start();
        }
        (name, attributes)
    }

    impl Doc {
        fn add(&mut self, parent: Option<usize>, name: &str, tag: ElementTag) -> usize {
            let index = self.nodes.len();
            self.nodes.push(Node {
                tag,
                name: name.to_owned(),
                attributes: Vec::new(),
                text: String::new(),
                parent,
                children: Vec::new(),
                control: None,
                checked_dirty: false,
            });
            if let Some(parent) = parent {
                self.nodes[parent].children.push(index);
            }
            index
        }

        fn add_text(&mut self, parent: usize, text: &str) {
            let node = self.add(Some(parent), "#text", ElementTag::Text);
            self.nodes[node].text = text.to_owned();
        }

        /// Build `markup` below `parent` as the HTML parser would for the
        /// recorded pages: `option` and `optgroup` start tags close an open
        /// `option` (and an `optgroup` an open `optgroup`), an end tag
        /// closes up to its element, and `input` is void.
        fn parse(&mut self, parent: usize, markup: &str) {
            let mut open = vec![parent];
            let mut rest = markup;
            while !rest.is_empty() {
                let top = *open.last().unwrap();
                if let Some(after) = rest.strip_prefix("</") {
                    let end = after.find('>').unwrap();
                    let name = after[..end].trim().to_ascii_lowercase();
                    rest = &after[end + 1..];
                    if let Some(depth) = open
                        .iter()
                        .rposition(|&node| node != parent && self.nodes[node].name == name)
                    {
                        open.truncate(depth);
                    }
                } else if let Some(after) = rest.strip_prefix('<') {
                    let end = after.find('>').unwrap();
                    let (name, attributes) = parse_tag(&after[..end]);
                    rest = &after[end + 1..];
                    if matches!(name.as_str(), "option" | "optgroup")
                        && self.nodes[*open.last().unwrap()].name == "option"
                    {
                        open.pop();
                    }
                    if name == "optgroup" && self.nodes[*open.last().unwrap()].name == "optgroup" {
                        open.pop();
                    }
                    let node = self.add(Some(*open.last().unwrap()), &name, tag_of(&name));
                    self.nodes[node].attributes = attributes;
                    if name != "input" {
                        open.push(node);
                    }
                } else {
                    let end = rest.find('<').unwrap_or(rest.len());
                    self.add_text(top, &decode(&rest[..end]));
                    rest = &rest[end..];
                }
            }
        }

        /// Build one element of form-state-pseudo-classes-v1's fixture.
        fn build(&mut self, parent: usize, spec: &Value) {
            let name = spec["tag"].as_str().unwrap();
            let node = self.add(Some(parent), name, tag_of(name));
            for (attribute, value) in spec["attributes"].as_object().unwrap() {
                let value = value.as_str().unwrap().to_owned();
                self.nodes[node].attributes.push((attribute.clone(), value));
            }
            for child in spec["children"].as_array().unwrap() {
                self.build(node, child);
            }
        }

        /// The controls' state once the page is built: the default value,
        /// checkedness and selectedness from the attributes (a textarea's
        /// value is its text, without the line feed the parser drops after
        /// the start tag), then each select's own run of the selectedness
        /// setting algorithm, as the engine does when options are placed in
        /// it.
        fn start(&mut self) {
            for index in 0..self.nodes.len() {
                let tag = self.nodes[index].tag;
                let Some(mut control) = ControlState::for_tag(tag) else {
                    continue;
                };
                match tag {
                    ElementTag::Input => {
                        control.value = self.attribute(index, "value").unwrap_or("").to_owned();
                        control.checked = self.attribute(index, "checked").is_some();
                    }
                    ElementTag::TextArea => {
                        let text = self.text_content(index);
                        control.value = text.strip_prefix('\n').unwrap_or(&text).to_owned();
                    }
                    ElementTag::Option => {
                        control.selected = self.attribute(index, "selected").is_some();
                    }
                    _ => {}
                }
                self.nodes[index].control = Some(control);
            }
            for index in 0..self.nodes.len() {
                if self.nodes[index].tag == ElementTag::Select {
                    self.settle(index);
                }
            }
        }

        /// The engine's run of the selectedness setting algorithm for a
        /// select with no option chosen: a drop-down keeps its first enabled
        /// option.
        fn settle(&mut self, select: usize) {
            let first = if self.is_drop_down(select) {
                self.first_enabled_option(handle(select)).unwrap()
            } else {
                None
            };
            self.control_mut(select).settled_option = first;
        }

        fn control_mut(&mut self, index: usize) -> &mut ControlState {
            self.nodes[index].control.as_mut().expect("a control")
        }

        fn attribute(&self, index: usize, name: &str) -> Option<&str> {
            self.nodes[index]
                .attributes
                .iter()
                .find(|(attribute, _)| attribute == name)
                .map(|(_, value)| value.as_str())
        }

        fn by_id(&self, id: &str) -> usize {
            (0..self.nodes.len())
                .find(|&index| self.attribute(index, "id") == Some(id))
                .unwrap_or_else(|| panic!("no element `{id}`"))
        }

        fn text_content(&self, index: usize) -> String {
            let node = &self.nodes[index];
            if node.tag == ElementTag::Text {
                return node.text.clone();
            }
            node.children
                .iter()
                .map(|&child| self.text_content(child))
                .collect()
        }

        /// HTML 4.10.10: an option's `value`, else its text with
        /// ASCII whitespace stripped and collapsed.
        fn option_value(&self, index: usize) -> String {
            match self.attribute(index, "value") {
                Some(value) => value.to_owned(),
                None => self
                    .text_content(index)
                    .split_ascii_whitespace()
                    .collect::<Vec<_>>()
                    .join(" "),
            }
        }

        fn children(&self, node: NodeHandle) -> Result<Vec<NodeHandle>, EngineError> {
            Ok(self.nodes[at(node)]
                .children
                .iter()
                .map(|&child| handle(child))
                .collect())
        }

        fn first_child(&self, node: NodeHandle) -> Result<Option<NodeHandle>, EngineError> {
            Ok(self.nodes[at(node)]
                .children
                .first()
                .map(|&child| handle(child)))
        }

        fn next_sibling(&self, node: NodeHandle) -> Result<Option<NodeHandle>, EngineError> {
            let Some(parent) = self.nodes[at(node)].parent else {
                return Ok(None);
            };
            let siblings = &self.nodes[parent].children;
            let place = siblings
                .iter()
                .position(|&child| child == at(node))
                .unwrap();
            Ok(siblings.get(place + 1).map(|&next| handle(next)))
        }

        fn parent(&self, node: NodeHandle) -> Result<Option<NodeHandle>, EngineError> {
            Ok(self.nodes[at(node)].parent.map(handle))
        }

        fn tag(&self, node: NodeHandle) -> Result<ElementTag, EngineError> {
            Ok(self.nodes[at(node)].tag)
        }

        fn input_type(&self, index: usize) -> Option<&'static str> {
            super::input_type(self.nodes[index].tag, self.attribute(index, "type"))
        }

        /// HTML 4.10.19.5 and 4.10.10: a control with `disabled`, or inside a disabled
        /// `fieldset` but not in its first `legend`; an option with
        /// `disabled` or in a disabled `optgroup`.
        fn is_disabled(&self, index: usize) -> bool {
            if self.attribute(index, "disabled").is_some() {
                return true;
            }
            if self.nodes[index].tag == ElementTag::Option {
                return self.nodes[index].parent.is_some_and(|parent| {
                    self.nodes[parent].tag == ElementTag::OptGroup
                        && self.attribute(parent, "disabled").is_some()
                });
            }
            let (mut child, mut current) = (index, self.nodes[index].parent);
            while let Some(ancestor) = current {
                if self.nodes[ancestor].tag == ElementTag::Fieldset
                    && self.attribute(ancestor, "disabled").is_some()
                {
                    let legend = self.nodes[ancestor]
                        .children
                        .iter()
                        .copied()
                        .find(|&node| self.nodes[node].tag == ElementTag::Legend);
                    if legend != Some(child) {
                        return true;
                    }
                }
                child = ancestor;
                current = self.nodes[ancestor].parent;
            }
            false
        }

        /// HTML 4.10.7: display size 1 without `multiple`.
        fn is_drop_down(&self, select: usize) -> bool {
            let size = self.attribute(select, "size").and_then(|size| {
                let digits: String = size
                    .trim_start_matches(|c: char| c.is_ascii_whitespace())
                    .trim_start_matches('+')
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect();
                digits.parse::<u32>().ok()
            });
            self.attribute(select, "multiple").is_none() && size.unwrap_or(1) == 1
        }

        fn list_of_options(&self, select: NodeHandle) -> Result<Vec<NodeHandle>, EngineError> {
            super::list_of_options(select, |node| self.children(node), |node| self.tag(node))
        }

        fn first_enabled_option(
            &self,
            select: NodeHandle,
        ) -> Result<Option<NodeHandle>, EngineError> {
            super::first_enabled_option(
                select,
                |node| self.first_child(node),
                |node| self.next_sibling(node),
                |node| self.tag(node),
                |node| Ok(self.is_disabled(at(node))),
            )
        }

        fn option_select(&self, option: NodeHandle) -> Result<Option<NodeHandle>, EngineError> {
            super::option_select(option, |node| self.parent(node), |node| self.tag(node))
        }

        fn selected_options(&self, select: NodeHandle) -> Result<Vec<NodeHandle>, EngineError> {
            super::selected_options(
                self.list_of_options(select)?,
                |option| self.nodes[at(option)].control.as_ref(),
                self.attribute(at(select), "multiple").is_some(),
                self.nodes[at(select)].control.as_ref(),
                self.is_drop_down(at(select)),
                || self.first_enabled_option(select),
            )
        }

        fn option_selectedness(&self, option: NodeHandle) -> Result<bool, EngineError> {
            super::option_selectedness(
                option,
                self.option_select(option)?,
                self.nodes[at(option)].control.as_ref(),
                |select| self.selected_options(select),
            )
        }

        fn form_owner(&self, index: usize) -> Option<usize> {
            let mut current = self.nodes[index].parent;
            while let Some(ancestor) = current {
                if self.nodes[ancestor].tag == ElementTag::Form {
                    return Some(ancestor);
                }
                current = self.nodes[ancestor].parent;
            }
            None
        }

        /// HTML 4.10.5.1.16, the radio button group: the radio buttons with the same
        /// non-empty `name` and form owner in the tree; one without a name
        /// is alone.
        fn radio_group(&self, index: usize) -> Vec<NodeHandle> {
            let name = self.attribute(index, "name").unwrap_or("");
            if name.is_empty() {
                return vec![handle(index)];
            }
            (0..self.nodes.len())
                .filter(|&other| {
                    self.input_type(other) == Some("radio")
                        && self.attribute(other, "name") == Some(name)
                        && self.form_owner(other) == self.form_owner(index)
                })
                .map(handle)
                .collect()
        }

        /// A selection made by a script (`selectedIndex`, a select's
        /// `value`): the flags follow it and the select's own choice is
        /// dropped, as the engine's `choose_options` does.
        fn choose(&mut self, select: usize, chosen: Option<usize>) {
            let options = self.list_of_options(handle(select)).unwrap();
            for (place, option) in options.into_iter().enumerate() {
                let selected = Some(place) == chosen;
                self.control_mut(at(option)).selected = selected;
                self.set_attribute(at(option), "selected", selected.then_some(""));
            }
            self.control_mut(select).settled_option = None;
        }

        fn set_attribute(&mut self, index: usize, name: &str, value: Option<&str>) {
            let attributes = &mut self.nodes[index].attributes;
            attributes.retain(|(attribute, _)| attribute != name);
            if let Some(value) = value {
                attributes.push((name.to_owned(), value.to_owned()));
            }
        }

        /// `setAttribute` and `removeAttribute`: a checkbox or radio button
        /// whose checkedness is not dirty follows `checked`, and an option's
        /// flag follows `selected`.
        fn change_attribute(&mut self, index: usize, name: &str, value: Option<&str>) {
            self.set_attribute(index, name, value);
            let tag = self.nodes[index].tag;
            match name {
                "checked" if tag == ElementTag::Input && !self.nodes[index].checked_dirty => {
                    self.control_mut(index).checked = value.is_some();
                }
                "selected" if tag == ElementTag::Option => {
                    self.control_mut(index).selected = value.is_some();
                }
                _ => {}
            }
        }

        fn set_checked(&mut self, index: usize, checked: bool) {
            self.nodes[index].checked_dirty = true;
            if checked && self.input_type(index) == Some("radio") {
                for member in self.radio_group(index) {
                    self.control_mut(at(member)).checked = false;
                }
            }
            self.control_mut(index).checked = checked;
        }

        /// A property set by a script of form-pseudo-matrix-v1.
        fn set_property(&mut self, index: usize, property: &str, raw: &str) {
            let text = raw.trim_matches('\'');
            let flag = || match raw {
                "true" => true,
                "false" => false,
                other => panic!("`{other}` is not a boolean"),
            };
            match property {
                "checked" => self.set_checked(index, flag()),
                "indeterminate" => self.control_mut(index).indeterminate = flag(),
                "value" => match self.nodes[index].tag {
                    ElementTag::Select => {
                        let options = self.list_of_options(handle(index)).unwrap();
                        let found = options
                            .iter()
                            .position(|&option| self.option_value(at(option)) == text);
                        self.choose(index, found);
                    }
                    ElementTag::Progress => self.set_attribute(index, "value", Some(text)),
                    _ => self.control_mut(index).value = text.to_owned(),
                },
                "selectedIndex" => {
                    let place: i64 = raw.parse().unwrap();
                    self.choose(index, usize::try_from(place).ok());
                }
                // Setting an option's selectedness to true in a single
                // select unsets the others'.
                "selected" => {
                    let selected = flag();
                    let option = handle(index);
                    if let Some(select) = self.option_select(option).unwrap() {
                        if selected && self.attribute(at(select), "multiple").is_none() {
                            for other in self.list_of_options(select).unwrap() {
                                self.control_mut(at(other)).selected = false;
                            }
                        }
                    }
                    self.control_mut(index).selected = selected;
                }
                "disabled" => self.set_attribute(index, "disabled", flag().then_some("")),
                "readOnly" => self.set_attribute(index, "readonly", flag().then_some("")),
                "type" => self.set_attribute(index, "type", Some(text)),
                // Editing hosts are the caller's.
                "contentEditable" => {}
                other => panic!("no model of `{other}`"),
            }
        }

        /// One script of form-pseudo-matrix-v1, `$('id').…`.
        fn run(&mut self, script: &str) {
            let rest = script.strip_prefix("$('").unwrap();
            let (id, rest) = rest.split_once("')").unwrap();
            let index = self.by_id(id);
            let rest = rest.strip_prefix('.').unwrap();
            let strings: Vec<&str> = rest.split('\'').skip(1).step_by(2).collect();
            if rest.starts_with("setAttribute(") {
                self.change_attribute(index, strings[0], Some(strings[1]));
            } else if rest.starts_with("removeAttribute(") {
                self.change_attribute(index, strings[0], None);
            } else if rest.starts_with("setCustomValidity(") {
                // Validity is not decided here.
            } else {
                let (property, raw) = rest.split_once(" = ").unwrap();
                self.set_property(index, property, raw);
            }
        }

        /// The pseudo-classes of this file that hold for one element, in
        /// the order the oracles list them, each from the inputs the engine
        /// gives: `input_type`, the tag, the control state, the presence of
        /// attributes and the callbacks.
        fn ours(&self, index: usize) -> Result<Vec<&'static str>, EngineError> {
            let node = &self.nodes[index];
            let (tag, kind, control) = (node.tag, self.input_type(index), node.control.as_ref());
            let has = |name| self.attribute(index, name).is_some();
            let mut found = Vec::new();
            if super::appears_checked(kind, tag, control, || {
                self.option_selectedness(handle(index))
            })? {
                found.push(":checked");
            }
            if super::appears_indeterminate(
                kind,
                tag,
                control,
                has("value"),
                || Ok(self.radio_group(index)),
                |member| self.nodes[at(member)].control.as_ref(),
            )? {
                found.push(":indeterminate");
            }
            if super::required(kind, tag, has("required")) {
                found.push(":required");
            }
            if super::read_write(kind, tag, has("readonly"), || Ok(self.is_disabled(index)))? {
                found.push(":read-write");
            }
            if super::placeholder_shown(kind, tag, has("placeholder"), control) {
                found.push(":placeholder-shown");
            }
            Ok(found)
        }
    }

    const MINE: [&str; 5] = [
        ":checked",
        ":indeterminate",
        ":required",
        ":read-write",
        ":placeholder-shown",
    ];

    fn oracle(path: &str) -> Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fidelity/fixtures")
            .join(path);
        let text = std::fs::read_to_string(&path).expect("the oracle");
        serde_json::from_str(&text).expect("the oracle is JSON")
    }

    /// Replays form-pseudo-matrix-v1: every case's markup is built in a
    /// model document, its scripts change the model as they changed the DOM
    /// (`Doc::run`), and after each step each element's `:checked`,
    /// `:indeterminate`, `:required`, `:read-write` and `:placeholder-shown`
    /// come from these functions with the inputs the engine would pass.
    ///
    /// `:read-write` is compared on `input` and `textarea` only: the caller
    /// matches editing hosts (case `editable`). The other pseudo-classes of
    /// the record are decided elsewhere.
    #[test]
    fn the_matrix_matches_chromium() {
        let oracle = oracle("form-pseudo-matrix-v1/chromium-linux.json");
        let (mut checked, mut failures) = (0, Vec::new());
        for case in oracle["results"].as_array().unwrap() {
            let name = case["name"].as_str().unwrap();
            let mut doc = Doc::default();
            let container = doc.add(None, "div", ElementTag::Div);
            doc.parse(container, case["markup"].as_str().unwrap());
            doc.start();
            for step in case["steps"].as_array().unwrap() {
                if let Some(script) = step["script"].as_str() {
                    doc.run(script);
                }
                let matches = step["matches"].as_object().unwrap();
                let with_id = (0..doc.nodes.len())
                    .filter(|&index| index != container && doc.attribute(index, "id").is_some())
                    .count();
                assert_eq!(
                    matches.len(),
                    with_id,
                    "{name}: the model has every element"
                );
                for (id, list) in matches {
                    let index = doc.by_id(id);
                    let editable_here = matches!(
                        doc.nodes[index].tag,
                        ElementTag::Input | ElementTag::TextArea
                    );
                    let keep = |pseudo: &&str| {
                        MINE.contains(pseudo) && (editable_here || *pseudo != ":read-write")
                    };
                    let expected: Vec<&str> = list
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|pseudo| pseudo.as_str().unwrap())
                        .filter(keep)
                        .collect();
                    let ours: Vec<&str> =
                        doc.ours(index).unwrap().into_iter().filter(keep).collect();
                    checked += 1;
                    if ours != expected {
                        failures.push(format!(
                            "{name} after {}: {id}: Chromium {expected:?}, ours {ours:?}",
                            step["script"]
                        ));
                    }
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
        assert_eq!(checked, 1187, "the record's element checks");
    }

    /// Replays form-state-pseudo-classes-v1: the fixture tree is built in a
    /// model document, its changes applied (`checked`, `indeterminate` and
    /// `value` as properties, then attributes set and removed), and for
    /// each step the elements matching each single form pseudo-class of
    /// this file are compared, in document order, to what
    /// `querySelectorAll` returned. No element of this tree is an editing
    /// host, so `:read-write` is compared everywhere.
    #[test]
    fn the_windows_tree_matches_chromium() {
        let oracle = oracle("form-state-pseudo-classes-v1/chromium-windows.json");
        let mut doc = Doc::default();
        let html = doc.add(None, "html", ElementTag::Html);
        doc.set_attribute(html, "id", Some("html"));
        let body = doc.add(Some(html), "body", ElementTag::Body);
        doc.set_attribute(body, "id", Some("body"));
        for spec in oracle["fixture"].as_array().unwrap() {
            doc.build(body, spec);
        }
        doc.start();
        let mut failures = Vec::new();
        let steps = oracle["steps"].as_array().unwrap();
        assert!(steps.len() >= 10);
        for step in steps {
            for change in step["changes"].as_array().unwrap() {
                let change = change.as_array().unwrap();
                let index = doc.by_id(change[1].as_str().unwrap());
                let name = change[2].as_str().unwrap();
                match change[0].as_str().unwrap() {
                    "property" => {
                        let raw = match &change[3] {
                            Value::Bool(flag) => flag.to_string(),
                            Value::String(text) => format!("'{text}'"),
                            other => panic!("unexpected value {other}"),
                        };
                        doc.set_property(index, name, &raw);
                    }
                    "attribute" => {
                        doc.change_attribute(index, name, Some(change[3].as_str().unwrap()))
                    }
                    "remove" => doc.change_attribute(index, name, None),
                    other => panic!("unknown change `{other}`"),
                }
            }
            for pseudo in MINE {
                let expected: Vec<&str> = step["matches"][pseudo]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|id| id.as_str().unwrap())
                    .collect();
                let ours: Vec<&str> = (0..doc.nodes.len())
                    .filter(|&index| doc.ours(index).unwrap().contains(&pseudo))
                    .filter_map(|index| doc.attribute(index, "id"))
                    .collect();
                if ours != expected {
                    failures.push(format!(
                        "{}: {pseudo}: Chromium {expected:?}, ours {ours:?}",
                        step["step"]
                    ));
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// HTML 4.10.5: the keywords of the `type` attribute, in the order of
    /// that section's keyword table.
    const KEYWORDS: [&str; 22] = [
        "hidden",
        "text",
        "search",
        "tel",
        "url",
        "email",
        "password",
        "date",
        "month",
        "week",
        "time",
        "datetime-local",
        "number",
        "range",
        "color",
        "checkbox",
        "radio",
        "file",
        "submit",
        "image",
        "reset",
        "button",
    ];

    #[test]
    fn type_keywords_match_ascii_case_insensitively() {
        for keyword in KEYWORDS {
            let upper = keyword.to_ascii_uppercase();
            for written in [keyword, upper.as_str()] {
                assert_eq!(
                    super::input_type(ElementTag::Input, Some(written)),
                    Some(keyword)
                );
            }
        }
        // The missing value default and the invalid value default are the
        // Text state.
        for written in [
            None,
            Some(""),
            Some(" text"),
            Some("text "),
            Some("bogus"),
            Some("datetime"),
            Some("\u{212a}"),
            Some("ch\u{e9}ckbox"),
        ] {
            assert_eq!(super::input_type(ElementTag::Input, written), Some("text"));
        }
        // A capital I with a dot is no `i` to ASCII case-insensitivity.
        assert_eq!(
            super::input_type(ElementTag::Input, Some("rad\u{130}o")),
            Some("text")
        );
        for tag in [ElementTag::Button, ElementTag::Div, ElementTag::TextArea] {
            assert_eq!(super::input_type(tag, Some("text")), None);
        }
        let mut known: Vec<&str> = super::INPUT_TYPES.to_vec();
        let mut wanted = KEYWORDS.to_vec();
        known.sort_unstable();
        wanted.sort_unstable();
        assert_eq!(known, wanted);
    }

    /// HTML 4.10.5, the summary table: which states take
    /// `placeholder`, `readonly` and `required`.
    #[test]
    fn attributes_apply_as_the_summary_table_says() {
        let placeholder = [
            "text", "search", "tel", "url", "email", "password", "number",
        ];
        let temporal = ["date", "month", "week", "time", "datetime-local"];
        for keyword in KEYWORDS {
            let takes_placeholder = placeholder.contains(&keyword);
            let takes_readonly = takes_placeholder || temporal.contains(&keyword);
            let takes_required = takes_readonly || matches!(keyword, "checkbox" | "radio" | "file");
            assert_eq!(
                super::placeholder_applies(keyword),
                takes_placeholder,
                "{keyword}"
            );
            assert_eq!(
                super::readonly_applies(keyword),
                takes_readonly,
                "{keyword}"
            );
            assert_eq!(
                super::required_applies(keyword),
                takes_required,
                "{keyword}"
            );
            let kind = Some(keyword);
            assert_eq!(
                super::required(kind, ElementTag::Input, true),
                takes_required,
                "{keyword}"
            );
            assert!(!super::required(kind, ElementTag::Input, false));
            let writable = super::read_write(kind, ElementTag::Input, false, || Ok(false));
            assert_eq!(writable, Ok(takes_readonly), "{keyword}");
            let mut empty = ControlState::for_tag(ElementTag::Input).unwrap();
            empty.value.clear();
            assert_eq!(
                super::placeholder_shown(kind, ElementTag::Input, true, Some(&empty)),
                takes_placeholder,
                "{keyword}"
            );
        }
    }

    /// A model tree of the given shape: `(parent, tag, disabled)`, each
    /// parent an earlier node, node 0 being the root. Each node is appended
    /// as its parent's last child, so index order is tree order only when
    /// the shape lists the nodes in pre-order.
    fn tree(shape: &[(usize, ElementTag, bool)]) -> Doc {
        let mut doc = Doc::default();
        doc.add(None, "div", ElementTag::Div);
        for &(parent, tag, disabled) in shape {
            let node = doc.add(Some(parent), "", tag);
            if disabled {
                doc.set_attribute(node, "disabled", Some(""));
            }
        }
        doc
    }

    /// HTML 4.10.7, a select's list of options: option descendants in tree order,
    /// not inside an option, a nested select or an optgroup in an optgroup.
    #[test]
    fn the_list_of_options_follows_the_walk() {
        use ElementTag as Tag;
        let doc = tree(&[
            (0, Tag::Select, false),   // 1
            (1, Tag::Option, false),   // 2 in
            (1, Tag::OptGroup, false), // 3
            (3, Tag::Option, false),   // 4 in
            (3, Tag::OptGroup, false), // 5
            (5, Tag::Option, false),   // 6 out: optgroup in optgroup
            (3, Tag::Div, false),      // 7
            (7, Tag::Option, false),   // 8 in: one optgroup
            (1, Tag::Div, false),      // 9
            (9, Tag::Option, false),   // 10 in: below a div
            (9, Tag::Select, false),   // 11
            (11, Tag::Option, false),  // 12 in the inner select
            (1, Tag::Option, false),   // 13 in
            (13, Tag::Option, false),  // 14 out: inside an option
            (1, Tag::Text, false),     // 15
            (0, Tag::Option, false),   // 16 in no select
        ]);
        let list = |select| doc.list_of_options(handle(select)).unwrap();
        assert_eq!(list(1), [2, 4, 8, 10, 13].map(handle));
        assert_eq!(list(11), [handle(12)]);
        let owner = |option| doc.option_select(handle(option)).unwrap();
        for option in [2, 4, 8, 10, 13] {
            assert_eq!(owner(option), Some(handle(1)), "{option}");
        }
        assert_eq!(owner(12), Some(handle(11)));
        for outside in [6, 14, 16] {
            assert_eq!(owner(outside), None, "{outside}");
        }
        // Not an option at all.
        assert_eq!(owner(3), None);
        assert_eq!(owner(9), None);
    }

    /// On random trees, `list_of_options`, `option_select` and
    /// `first_enabled_option` tell the same story.
    #[test]
    fn the_walks_agree_on_random_trees() {
        use ElementTag as Tag;
        let kinds = [
            Tag::Div,
            Tag::OptGroup,
            Tag::Option,
            Tag::Select,
            Tag::Text,
            Tag::Option,
            Tag::OptGroup,
        ];
        let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
        let mut next = move |bound: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % bound as u64) as usize
        };
        for _ in 0..300 {
            let mut shape: Vec<(usize, ElementTag, bool)> = vec![(0, Tag::Select, false)];
            for _ in 0..next(40) {
                // A parent that can hold children: not text.
                let parent = loop {
                    let candidate = next(shape.len() + 1);
                    if candidate == 0 || shape[candidate - 1].1 != Tag::Text {
                        break candidate;
                    }
                };
                shape.push((parent, kinds[next(kinds.len())], next(3) == 0));
            }
            let doc = tree(&shape);
            // Random parents put later indices before earlier ones, so the
            // owned options are collected by a pre-order walk: tree order.
            let mut tree_order = Vec::with_capacity(doc.nodes.len());
            let mut pending = vec![0];
            while let Some(node) = pending.pop() {
                tree_order.push(node);
                pending.extend(doc.nodes[node].children.iter().rev());
            }
            for select in 1..doc.nodes.len() {
                if doc.nodes[select].tag != Tag::Select {
                    continue;
                }
                let list = doc.list_of_options(handle(select)).unwrap();
                let owned: Vec<NodeHandle> = tree_order
                    .iter()
                    .map(|&node| handle(node))
                    .filter(|&option| doc.option_select(option).unwrap() == Some(handle(select)))
                    .collect();
                assert_eq!(list, owned, "{shape:?}");
                let first = list
                    .iter()
                    .copied()
                    .find(|&option| !doc.is_disabled(at(option)));
                assert_eq!(doc.first_enabled_option(handle(select)).unwrap(), first);
            }
        }
    }

    /// A select whose options are removed from the front asks for its first
    /// enabled option each time; the walk ends there.
    #[test]
    fn the_first_enabled_option_ends_the_walk() {
        let mut shape = vec![(0, ElementTag::Select, false)];
        for place in 0..10_000 {
            shape.push((1, ElementTag::Option, place < 3));
        }
        let doc = tree(&shape);
        let (children, siblings) = (Cell::new(0), Cell::new(0));
        let first = super::first_enabled_option(
            handle(1),
            |node| {
                children.set(children.get() + 1);
                doc.first_child(node)
            },
            |node| {
                siblings.set(siblings.get() + 1);
                doc.next_sibling(node)
            },
            |node| doc.tag(node),
            |node| Ok(doc.is_disabled(at(node))),
        );
        assert_eq!(first, Ok(Some(handle(5))));
        assert_eq!((children.get(), siblings.get()), (1, 3));
    }

    /// The selection rules of `selected_options`, one input at a time.
    #[test]
    fn selected_options_follow_the_flags_then_the_selects_choice() {
        let options: Vec<NodeHandle> = (1..=4).map(handle).collect();
        let mut controls: Vec<ControlState> = (0..5)
            .map(|_| ControlState::for_tag(ElementTag::Option).unwrap())
            .collect();
        let mut select = ControlState::for_tag(ElementTag::Select).unwrap();
        let asked = Cell::new(0);
        let first_enabled = || {
            asked.set(asked.get() + 1);
            Ok(Some(handle(2)))
        };
        let run =
            |controls: &[ControlState], select: Option<&ControlState>, multiple, drop_down| {
                super::selected_options(
                    options.clone(),
                    |option| controls.get(at(option)),
                    multiple,
                    select,
                    drop_down,
                    first_enabled,
                )
            };
        // Nothing chosen and no run recorded by a tracked select: none.
        assert_eq!(run(&controls, Some(&select), false, true), Ok(vec![]));
        assert_eq!(asked.get(), 0);
        // The select's own choice, also once it shows more options.
        select.settled_option = Some(handle(3));
        assert_eq!(
            run(&controls, Some(&select), false, true),
            Ok(vec![handle(3)])
        );
        assert_eq!(
            run(&controls, Some(&select), false, false),
            Ok(vec![handle(3)])
        );
        // And once the select has become a multiple select.
        assert_eq!(
            run(&controls, Some(&select), true, false),
            Ok(vec![handle(3)])
        );
        // A choice that left the list: a drop-down runs the algorithm again.
        select.settled_option = Some(handle(9));
        assert_eq!(
            run(&controls, Some(&select), false, true),
            Ok(vec![handle(2)])
        );
        assert_eq!(asked.get(), 1);
        assert_eq!(run(&controls, Some(&select), false, false), Ok(vec![]));
        // An untracked drop-down has no run recorded.
        assert_eq!(run(&controls, None, false, true), Ok(vec![handle(2)]));
        assert_eq!(run(&controls, None, false, false), Ok(vec![]));
        assert_eq!(asked.get(), 2);
        // Flags win; a single select keeps the last flagged option.
        controls[2].selected = true;
        controls[4].selected = true;
        assert_eq!(
            run(&controls, Some(&select), false, true),
            Ok(vec![handle(4)])
        );
        assert_eq!(
            run(&controls, Some(&select), true, false),
            Ok(vec![handle(2), handle(4)])
        );
        // In a multiple select too, flags replace the select's own choice.
        select.settled_option = Some(handle(3));
        assert_eq!(
            run(&controls, Some(&select), true, false),
            Ok(vec![handle(2), handle(4)])
        );
        assert_eq!(asked.get(), 2);
    }

    /// native-popups-v1 `lists-linux.json`, case `multiple`: a drop-down
    /// whose options carry no `selected` settles on its first option; adding
    /// `multiple` keeps that option selected (`["a"]`), and the next choice
    /// replaces it (`["b"]` after ArrowDown, which chooses the next option).
    #[test]
    fn adding_multiple_keeps_the_settled_option() {
        let mut doc = Doc::default();
        let container = doc.add(None, "div", ElementTag::Div);
        doc.parse(
            container,
            "<select id=s><option id=o1 value=a>Apple<option id=o2 value=b>Banana\
             <option id=o3 value=c disabled>Blueberry<option id=o4 value=d>Cherry\
             <option id=o5>Citrus</select>",
        );
        doc.start();
        let select = doc.by_id("s");
        let ids = ["o1", "o2", "o3", "o4", "o5"].map(|id| handle(doc.by_id(id)));
        let selected = |doc: &Doc| {
            let list = doc.selected_options(handle(select)).unwrap();
            let each: Vec<bool> = ids
                .iter()
                .map(|&option| doc.option_selectedness(option).unwrap())
                .collect();
            (list, each)
        };
        let only = |place: usize| (0..5).map(|other| other == place).collect::<Vec<_>>();
        // Steps 0 to 2: a drop-down that settled on its first option.
        assert_eq!(selected(&doc), (vec![ids[0]], only(0)));
        // Steps 3 and 4: `multiple` added; the option stays selected.
        doc.change_attribute(select, "multiple", Some(""));
        assert!(!doc.is_drop_down(select));
        assert_eq!(selected(&doc), (vec![ids[0]], only(0)));
        // Step 5: ArrowDown chooses the next option.
        doc.choose(select, Some(1));
        assert_eq!(selected(&doc), (vec![ids[1]], only(1)));
    }

    #[test]
    fn option_selectedness_asks_its_select() {
        let mut flagged = ControlState::for_tag(ElementTag::Option).unwrap();
        flagged.selected = true;
        let plain = ControlState::for_tag(ElementTag::Option).unwrap();
        let option = handle(1);
        // On its own, the option's flag.
        assert_eq!(
            super::option_selectedness(option, None, Some(&flagged), |_| Ok(vec![])),
            Ok(true)
        );
        assert_eq!(
            super::option_selectedness(option, None, Some(&plain), |_| Ok(vec![option])),
            Ok(false)
        );
        assert_eq!(
            super::option_selectedness(option, None, None, |_| Ok(vec![option])),
            Ok(false)
        );
        // In a select, what the select selects.
        let select = Some(handle(9));
        assert_eq!(
            super::option_selectedness(option, select, Some(&flagged), |_| Ok(vec![handle(2)])),
            Ok(false)
        );
        assert_eq!(
            super::option_selectedness(option, select, Some(&plain), |_| Ok(vec![option])),
            Ok(true)
        );
    }

    /// A radio button that is itself checked does not ask for its group; a
    /// checkbox's flags and a progress element's attribute decide alone.
    #[test]
    fn indeterminate_rules() {
        let mut checked = ControlState::for_tag(ElementTag::Input).unwrap();
        checked.checked = true;
        let unchecked = ControlState::for_tag(ElementTag::Input).unwrap();
        let asked = Cell::new(false);
        let group = || {
            asked.set(true);
            Ok(vec![handle(1), handle(2)])
        };
        let radio = Some("radio");
        assert_eq!(
            super::appears_indeterminate(
                radio,
                ElementTag::Input,
                Some(&checked),
                false,
                group,
                no_control
            ),
            Ok(false)
        );
        assert!(!asked.get());
        let members = [&unchecked, &checked];
        let member = |node: NodeHandle| members.get(at(node) - 1).copied();
        assert_eq!(
            super::appears_indeterminate(
                radio,
                ElementTag::Input,
                Some(&unchecked),
                false,
                || Ok(vec![handle(1), handle(2)]),
                member
            ),
            Ok(false)
        );
        assert_eq!(
            super::appears_indeterminate(
                radio,
                ElementTag::Input,
                Some(&unchecked),
                false,
                || Ok(vec![handle(1)]),
                member
            ),
            Ok(true)
        );
        let mut mixed = ControlState::for_tag(ElementTag::Input).unwrap();
        mixed.indeterminate = true;
        mixed.checked = true;
        let checkbox = Some("checkbox");
        let input = ElementTag::Input;
        let no_group = || Ok(vec![]);
        assert_eq!(
            super::appears_indeterminate(
                checkbox,
                input,
                Some(&mixed),
                false,
                no_group,
                no_control
            ),
            Ok(true)
        );
        // Chrome: an indeterminate checkbox is not `:checked`.
        assert_eq!(
            super::appears_checked(checkbox, input, Some(&mixed), || Ok(true)),
            Ok(false)
        );
        // A radio button's indeterminate flag changes nothing.
        assert_eq!(
            super::appears_checked(radio, input, Some(&mixed), || Ok(false)),
            Ok(true)
        );
        for (has_value, wanted) in [(false, true), (true, false)] {
            assert_eq!(
                super::appears_indeterminate(
                    None,
                    ElementTag::Progress,
                    None,
                    has_value,
                    no_group,
                    no_control
                ),
                Ok(wanted)
            );
        }
        // A `value` attribute on anything else is no matter.
        assert_eq!(
            super::appears_indeterminate(
                None,
                ElementTag::Meter,
                None,
                false,
                no_group,
                no_control
            ),
            Ok(false)
        );
    }

    /// Every callback's error comes back unchanged.
    #[test]
    fn errors_come_back_unchanged() {
        let error = EngineError::StaleHandle;
        let fail_vec = || Err::<Vec<NodeHandle>, _>(EngineError::StaleHandle);
        let fail = |_: NodeHandle| Err::<Option<NodeHandle>, _>(EngineError::StaleHandle);
        let input = ElementTag::Input;
        let unchecked = ControlState::for_tag(input).unwrap();
        assert_eq!(
            super::appears_checked(None, ElementTag::Option, None, || Err(error.clone())),
            Err(error.clone())
        );
        assert_eq!(
            super::appears_indeterminate(
                Some("radio"),
                input,
                Some(&unchecked),
                false,
                fail_vec,
                |_| None
            ),
            Err(error.clone())
        );
        assert_eq!(
            super::read_write(Some("text"), input, false, || Err(error.clone())),
            Err(error.clone())
        );
        assert_eq!(
            super::option_selectedness(handle(1), Some(handle(2)), None, |_| fail_vec()),
            Err(error.clone())
        );
        assert_eq!(
            super::selected_options(vec![], no_control, false, None, true, || Err(error.clone())),
            Err(error.clone())
        );
        let tag = |_: NodeHandle| Ok(ElementTag::Option);
        let disabled = |_: NodeHandle| Ok(false);
        assert_eq!(
            super::first_enabled_option(handle(1), fail, fail, tag, disabled),
            Err(error.clone())
        );
        assert_eq!(
            super::first_enabled_option(
                handle(1),
                |_| Ok(Some(handle(2))),
                fail,
                tag,
                |_| Err(EngineError::StaleHandle)
            ),
            Err(error.clone())
        );
        assert_eq!(
            super::option_select(handle(1), fail, tag),
            Err(error.clone())
        );
        assert_eq!(
            super::option_select(handle(1), |_| Ok(None), |_| Err(EngineError::StaleHandle)),
            Err(error.clone())
        );
        assert_eq!(
            super::list_of_options(handle(1), |_| fail_vec(), tag),
            Err(error)
        );
    }
}
