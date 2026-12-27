//! Names and descriptions, by the Accessible Name and Description
//! Computation 1.2 and HTML-AAM 1.0, as Chromium 147 applies them in the
//! `accessibility-tree-v1` captures.

use crate::aria::Semantics;
use crate::rendered_text::separates_words;
use accesskit::Role;
use div_dom::{ElementTag, FormControlRole, Namespace, NodeId as DomNodeId, PseudoElementKind};

/// Where a name came from: what is left decides the description.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NameSource {
    None,
    Contents,
    Title,
    Caption,
    Other,
}

pub(crate) struct Name {
    pub text: String,
    pub source: NameSource,
    /// The elements the name was read from.
    pub labelled_by: Vec<DomNodeId>,
}

/// Runs of white space become one space. The ends keep theirs.
fn collapse(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    for character in text.chars() {
        if !character.is_whitespace() || character == '\u{a0}' {
            result.push(character);
        } else if !result.ends_with(' ') {
            result.push(' ');
        }
    }
    if result == " " {
        result.clear();
    }
    result
}

/// Text gathered from several elements, with a space between blocks.
#[derive(Default)]
struct Words {
    text: String,
    separate: bool,
    /// Blocks are lines of a value, not words of a name.
    lines: bool,
}

impl Words {
    fn push(&mut self, piece: &str) {
        if piece.is_empty() {
            return;
        }
        if self.separate
            && !self.text.is_empty()
            && !self.text.ends_with(char::is_whitespace)
            && !piece.starts_with(char::is_whitespace)
        {
            self.text.push(if self.lines { '\n' } else { ' ' });
        }
        self.separate = false;
        self.text.push_str(piece);
    }
}

/// How an element is reached while a name is put together.
#[derive(Clone, Copy)]
struct Walk {
    /// Through `aria-labelledby` or `aria-describedby`, which are not
    /// followed a second time.
    by_reference: bool,
    /// The element referred to is hidden, so what is hidden in it counts.
    hidden: bool,
    /// The control a `<label>` is read for; its value is no part of its name.
    skip: Option<DomNodeId>,
    /// Groups inside the root are items of their own.
    without_groups: bool,
    /// Keep the line breaks, for the value of a text field.
    lines: bool,
}

impl Walk {
    /// Through the contents of an element with this role.
    fn contents_of(role: Role) -> Self {
        Self {
            by_reference: false,
            hidden: false,
            skip: None,
            without_groups: matches!(role, Role::TreeItem | Role::MenuItem),
            lines: false,
        }
    }
}

pub(crate) fn names_from_contents(role: Role) -> bool {
    matches!(
        role,
        Role::Button
            | Role::Cell
            | Role::CheckBox
            | Role::ColumnHeader
            | Role::DefaultButton
            | Role::DisclosureTriangle
            | Role::GridCell
            | Role::Heading
            | Role::LayoutTableCell
            | Role::Link
            | Role::ListBoxOption
            | Role::Math
            | Role::MenuItem
            | Role::MenuItemCheckBox
            | Role::MenuItemRadio
            | Role::MenuListOption
            | Role::RadioButton
            | Role::RowHeader
            | Role::Switch
            | Role::Tab
            | Role::Term
            | Role::Tooltip
            | Role::TreeItem
    )
}

/// The roles that ARIA 1.2 gives no name. A `title` describes them instead.
fn prohibits_name(role: Role) -> bool {
    matches!(
        role,
        Role::Caption
            | Role::Code
            | Role::ContentDeletion
            | Role::ContentInsertion
            | Role::Emphasis
            | Role::GenericContainer
            | Role::Mark
            | Role::Paragraph
            | Role::Strong
            | Role::Suggestion
            | Role::Time
    )
}

fn is_text_entry(role: Role) -> bool {
    matches!(
        role,
        Role::TextInput
            | Role::MultilineTextInput
            | Role::SearchInput
            | Role::EmailInput
            | Role::PhoneNumberInput
            | Role::UrlInput
            | Role::NumberInput
            | Role::SpinButton
            | Role::PasswordInput
            | Role::EditableComboBox
            | Role::ComboBox
    )
}

fn filled(value: Option<&str>) -> Option<&str> {
    value.filter(|value| !value.trim().is_empty())
}

impl Semantics<'_> {
    pub fn name(&self, node: DomNodeId, role: Role) -> Name {
        let found = |text: String, source| Name {
            text,
            source,
            labelled_by: Vec::new(),
        };
        let semantics = self.engine_semantics(node);
        if let Some(label) = semantics.and_then(|semantics| semantics.label.clone()) {
            return found(label, NameSource::Other);
        }
        let mut references: Vec<_> = semantics
            .into_iter()
            .flat_map(|semantics| &semantics.labelled_by)
            .filter_map(|handle| self.engine.resolve(*handle).ok())
            .collect();
        if references.is_empty() {
            references = self.references(node, "aria-labelledby");
        }
        if !references.is_empty() {
            let text = self.referenced_text(&references);
            if !text.is_empty() {
                return Name {
                    text,
                    source: NameSource::Other,
                    labelled_by: references,
                };
            }
        }
        if let Some(label) = filled(self.attribute(node, "aria-label")) {
            return found(collapse(label), NameSource::Other);
        }
        if let Some(labels) = self.labels.get(&node) {
            let text = join(labels.iter().map(|label| self.label_text(*label, node)));
            if !text.is_empty() {
                return Name {
                    text,
                    source: NameSource::Other,
                    labelled_by: labels.clone(),
                };
            }
        }
        // An element without a role has no name of its own, but a `label` has.
        let nameless = role == Role::GenericContainer && self.tag_name(node) != Some("label");
        let native = (!nameless).then(|| self.native_name(node, role)).flatten();
        if let Some((text, source, from)) = native {
            if !text.is_empty() {
                return Name {
                    text,
                    source,
                    labelled_by: from.into_iter().collect(),
                };
            }
        }
        if names_from_contents(role)
            || role == Role::Row && self.is_in_grid(node)
            // A focused element that says nothing else is read out whole.
            || matches!(role, Role::GenericContainer | Role::Paragraph)
                && self.focused == Some(node)
        {
            let text = self.contents(node, role);
            if !text.is_empty() {
                return found(text, NameSource::Contents);
            }
        }
        let title = filled(self.attribute(node, "title"));
        if let Some(title) =
            title.filter(|_| !prohibits_name(role) || !nameless && role == Role::GenericContainer)
        {
            // An empty `alt` says that the picture has no name.
            if role != Role::Image || self.attribute(node, "alt") != Some("") {
                return found(collapse(title), NameSource::Title);
            }
        }
        if is_text_entry(role) {
            let hint = filled(self.attribute(node, "placeholder"))
                .or_else(|| filled(self.attribute(node, "aria-placeholder")));
            if let Some(hint) = hint {
                return found(collapse(hint), NameSource::Other);
            }
        }
        found(String::new(), NameSource::None)
    }

    pub fn description(&self, node: DomNodeId, name: &Name) -> (String, Vec<DomNodeId>) {
        let semantics = self.engine_semantics(node);
        if let Some(text) = semantics.and_then(|semantics| semantics.description.clone()) {
            return (text, Vec::new());
        }
        let mut references: Vec<_> = semantics
            .into_iter()
            .flat_map(|semantics| &semantics.described_by)
            .filter_map(|handle| self.engine.resolve(*handle).ok())
            .collect();
        if references.is_empty() {
            references = self.references(node, "aria-describedby");
        }
        if !references.is_empty() {
            let text = self.referenced_text(&references);
            if !text.is_empty() {
                return (text, references);
            }
        }
        if let Some(text) = filled(self.attribute(node, "aria-description")) {
            return (collapse(text), Vec::new());
        }
        if name.source != NameSource::Caption && self.tag_name(node) == Some("table") {
            if let Some(caption) = self.child_named(node, "caption") {
                let text = self.contents(caption, Role::Caption);
                if !text.is_empty() {
                    return (text, Vec::new());
                }
            }
        }
        if self.document.node(node).namespace == Namespace::Svg && !name.labelled_by.is_empty() {
            if let Some((text, ..)) = self.native_name(node, Role::Image) {
                return (text, Vec::new());
            }
        }
        if name.source != NameSource::Title {
            if let Some(title) = filled(self.attribute(node, "title")) {
                let title = collapse(title);
                if name.source != NameSource::Contents || title != name.text {
                    return (title, Vec::new());
                }
            }
        }
        (String::new(), Vec::new())
    }

    fn is_in_grid(&self, node: DomNodeId) -> bool {
        self.ancestors(node)
            .map(|node| self.role(node))
            .find(|role| matches!(role, Role::Table | Role::Grid | Role::TreeGrid))
            .is_some_and(|role| role != Role::Table)
    }

    fn child_named(&self, node: DomNodeId, name: &str) -> Option<DomNodeId> {
        self.document
            .children(node)
            .find(|child| self.tag_name(*child) == Some(name))
    }

    /// The name HTML gives an element, where it came from and the element it
    /// was read from.
    fn native_name(
        &self,
        node: DomNodeId,
        role: Role,
    ) -> Option<(String, NameSource, Option<DomNodeId>)> {
        let data = self.document.node(node);
        if data.namespace == Namespace::Svg {
            let title = self.document.children(node).find(|child| {
                let child = self.document.node(*child);
                child.namespace == Namespace::Svg && child.local_name() == Some("title")
            })?;
            return Some((self.raw_text(title), NameSource::Other, None));
        }
        let other = |text: &str| Some((collapse(text), NameSource::Other, None));
        match self.tag_name(node)? {
            "img" => other(self.attribute(node, "alt")?),
            "input" => {
                let default = match self.input_type(node).as_deref() {
                    Some("submit") => "Submit",
                    Some("reset") => "Reset",
                    Some("button") => "",
                    Some("file") => {
                        let many = self.attribute(node, "multiple").is_some();
                        return other(if many { "Choose Files" } else { "Choose File" });
                    }
                    _ => return None,
                };
                other(self.attribute(node, "value").unwrap_or(default))
            }
            "abbr" => Some((
                collapse(self.attribute(node, "title")?),
                NameSource::Title,
                None,
            )),
            "option" | "optgroup" => other(self.attribute(node, "label")?),
            "fieldset" if role == Role::Group => {
                let legend = self.child_named(node, "legend")?;
                Some((
                    self.contents(legend, Role::Legend),
                    NameSource::Other,
                    Some(legend),
                ))
            }
            "table" => {
                let caption = self.child_named(node, "caption")?;
                Some((
                    self.contents(caption, Role::Caption),
                    NameSource::Caption,
                    Some(caption),
                ))
            }
            _ => None,
        }
    }

    /// The text of the elements an ID list names, in the list's order.
    fn referenced_text(&self, nodes: &[DomNodeId]) -> String {
        // A modal dialog takes everything around it away, its label too.
        let there = nodes.iter().filter(|node| !self.is_inert(**node));
        join(there.map(|node| {
            let walk = Walk {
                by_reference: true,
                hidden: self.is_hidden(*node),
                skip: None,
                without_groups: false,
                lines: false,
            };
            match self.own_text(*node, walk) {
                Some(text) => collapse(&text),
                None => self.contents_with(*node, walk),
            }
        }))
    }

    fn label_text(&self, label: DomNodeId, control: DomNodeId) -> String {
        if let Some(text) = filled(self.attribute(label, "aria-label")) {
            return collapse(text);
        }
        self.contents_with(
            label,
            Walk {
                by_reference: true,
                hidden: false,
                skip: Some(control),
                without_groups: false,
                lines: false,
            },
        )
    }

    /// The name an element's contents give it.
    pub fn contents(&self, node: DomNodeId, role: Role) -> String {
        self.contents_with(node, Walk::contents_of(role))
    }

    fn contents_with(&self, root: DomNodeId, walk: Walk) -> String {
        enum Step {
            Enter(DomNodeId),
            Leave(DomNodeId, usize),
        }
        let mut words = Words {
            lines: walk.lines,
            ..Words::default()
        };
        let mut stack: Vec<_> = self
            .reading_order(root)
            .into_iter()
            .map(Step::Enter)
            .collect();
        stack.reverse();
        while let Some(step) = stack.pop() {
            let node = match step {
                Step::Enter(node) => node,
                Step::Leave(node, length) => {
                    if words.text.len() == length && !prohibits_name(self.role(node)) {
                        words.push(self.attribute(node, "title").unwrap_or(""));
                    }
                    words.separate |= separates_words(self.document, node);
                    continue;
                }
            };
            if walk.skip == Some(node) {
                continue;
            }
            let data = self.document.node(node);
            if data.tag == ElementTag::Text {
                if walk.hidden {
                    words.push(data.text.as_deref().unwrap_or(""));
                } else if !self.is_invisible(node) {
                    words.push(self.texts.get(&node).map_or("", String::as_str));
                }
                continue;
            }
            if data.tag == ElementTag::Break {
                words.push("\n");
                continue;
            }
            if !walk.hidden && self.hides_subtree(node) || self.attribute(node, "inert").is_some() {
                continue;
            }
            let role = self.role(node);
            if walk.without_groups && matches!(role, Role::Group | Role::Menu) {
                continue;
            }
            let separate = separates_words(self.document, node);
            words.separate |= separate;
            if let Some(text) = self.own_text(node, walk) {
                words.push(&text);
                words.separate |= separate;
                continue;
            }
            stack.push(Step::Leave(node, words.text.len()));
            let start = stack.len();
            stack.extend(self.reading_order(node).into_iter().map(Step::Enter));
            stack[start..].reverse();
        }
        if walk.lines {
            return words.text;
        }
        collapse(&words.text)
    }

    /// The children of an element as a name reads them. A box of generated
    /// text counts; other generated boxes don't.
    fn reading_order(&self, node: DomNodeId) -> Vec<DomNodeId> {
        self.document
            .children(node)
            .filter(|child| {
                matches!(
                    self.document.node(*child).pseudo_kind,
                    None | Some(PseudoElementKind::Before | PseudoElementKind::After)
                )
            })
            .collect()
    }

    /// The text an element stands for inside another name, or `None` where
    /// its contents are read.
    fn own_text(&self, node: DomNodeId, walk: Walk) -> Option<String> {
        let role = self.role(node);
        if let Some(value) = self.embedded_value(node, role) {
            return Some(value);
        }
        if !walk.by_reference {
            let references = self.references(node, "aria-labelledby");
            if !references.is_empty() {
                let text = self.referenced_text(&references);
                if !text.is_empty() {
                    return Some(text);
                }
            }
        }
        if let Some(label) = self
            .engine_semantics(node)
            .and_then(|semantics| semantics.label.clone())
        {
            return Some(label);
        }
        if let Some(label) = filled(self.attribute(node, "aria-label")) {
            return Some(collapse(label));
        }
        if role == Role::Image || self.input_type(node).is_some() {
            let name = self.native_name(node, role).map(|(text, ..)| text);
            return Some(name.filter(|name| !name.is_empty()).unwrap_or_else(|| {
                let title = filled(self.attribute(node, "title")).unwrap_or("");
                collapse(title)
            }));
        }
        None
    }

    /// The value of a control inside a name: "Flash the screen 5 times".
    fn embedded_value(&self, node: DomNodeId, role: Role) -> Option<String> {
        match role {
            Role::Slider
            | Role::ScrollBar
            | Role::ProgressIndicator
            | Role::Meter
            | Role::SpinButton => {
                if let Some(text) = filled(self.attribute(node, "aria-valuetext")) {
                    return Some(collapse(text));
                }
                self.range(node, role)
                    .and_then(|range| range.now)
                    .map(|value| value.to_string())
            }
            Role::ListBox if self.tag_name(node) != Some("select") => {
                let chosen: Vec<_> = self
                    .descendants(node)
                    .into_iter()
                    .filter(|option| {
                        self.role(*option) == Role::ListBoxOption
                            && self.aria_flag(*option, "aria-selected") == Some(true)
                    })
                    .collect();
                Some(join(
                    chosen
                        .iter()
                        .map(|option| self.contents(*option, Role::ListBoxOption)),
                ))
            }
            _ => self.text_value(node, role),
        }
    }

    /// The value of a control that holds text, as it is shown.
    pub fn text_value(&self, node: DomNodeId, role: Role) -> Option<String> {
        match self.native_control(node) {
            Some(FormControlRole::TextInput | FormControlRole::TextArea) => {
                let control = self.control(node)?;
                return Some(if control.password {
                    "\u{2022}".repeat(control.value.chars().count())
                } else {
                    control.value.clone()
                });
            }
            Some(FormControlRole::Select) if role == Role::ListBox => return None,
            Some(FormControlRole::Select) => {
                let chosen = self.descendants(node).into_iter().find(|option| {
                    self.native_control(*option) == Some(FormControlRole::Option)
                        && self.is_chosen(*option)
                });
                return match chosen {
                    Some(option) => Some(self.name(option, Role::ListBoxOption).text),
                    None => self.control(node).map(|control| control.value.clone()),
                };
            }
            Some(FormControlRole::FileInput) => {
                let chosen = self.control(node)?.value.clone();
                return Some(if chosen.is_empty() {
                    "No file chosen".to_owned()
                } else {
                    chosen
                });
            }
            Some(FormControlRole::DateInput | FormControlRole::ColorInput) => {
                return self.control(node).map(|control| control.value.clone())
            }
            _ => {}
        }
        matches!(
            role,
            Role::TextInput
                | Role::MultilineTextInput
                | Role::SearchInput
                | Role::ComboBox
                | Role::EditableComboBox
        )
        .then(|| {
            let mut walk = Walk::contents_of(role);
            walk.lines = true;
            self.contents_with(node, walk)
        })
    }

    /// Whether the text says again what the checkbox or radio button in the
    /// same `<label>` is called.
    pub fn repeats_checkable(&self, text: DomNodeId) -> bool {
        let Some(label) = self
            .ancestors(text)
            .find(|node| self.tag_name(*node) == Some("label"))
        else {
            return false;
        };
        self.descendants(label).into_iter().any(|control| {
            matches!(
                self.native_control(control),
                Some(FormControlRole::Checkbox | FormControlRole::Radio)
            ) && self
                .labels
                .get(&control)
                .is_some_and(|labels| labels.contains(&label))
        })
    }

    /// Whether an `option` is selected.
    pub fn is_chosen(&self, option: DomNodeId) -> bool {
        self.handle(option)
            .is_some_and(|option| self.engine.option_selectedness(option) == Ok(true))
    }

    /// The text of a node that has no box, such as an SVG `title`.
    fn raw_text(&self, node: DomNodeId) -> String {
        let mut text = String::new();
        for node in self.descendants(node) {
            text.push_str(self.document.node(node).text.as_deref().unwrap_or(""));
        }
        collapse(&text)
    }
}

fn join(pieces: impl Iterator<Item = String>) -> String {
    let pieces: Vec<_> = pieces.filter(|piece| !piece.is_empty()).collect();
    collapse(&pieces.join(" "))
}
