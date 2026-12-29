//! Compares Div's accessibility tree with the one Chromium 147 computed for
//! the same page, field by field.
//!
//! A page is `[tag, {attribute: value}, child, ...]`, and a text a string.
//! `tools/qualification/capture_accessibility_tree_oracle.py` builds the same
//! pages and records Chromium's trees. Div's tree is AccessKit's, so a role is
//! compared by the name Chromium has for it; [`role_name`] is that table.

use div::prelude::*;
use div::{
    AccessibilityLive as Live, AccessibilityNode as Node, AccessibilityNodeId as NodeId,
    AccessibilityPlatformAction as Action, AccessibilityRole as Role, Namespace, StylePreset,
};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};

/// Build a page's body and focus the element it names.
pub fn build(case: &Value) -> Document {
    let document = Document::with_viewport_metrics(
        ViewportMetrics::from_logical_size(800.0, 600.0, 1.0).unwrap(),
    )
    .unwrap();
    fill(&document, case);
    document
}

/// Build a page's body in `document` and focus the element it names.
pub fn fill(document: &Document, case: &Value) {
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    let body = document.body();
    for child in case["body"].as_array().unwrap() {
        append(document, &body, child, false);
    }
    if let Some(id) = case["focus"].as_str() {
        document
            .element_by_id(id)
            .unwrap()
            .unwrap()
            .focus()
            .unwrap();
    }
}

fn append(document: &Document, parent: &Element, node: &Value, in_svg: bool) {
    if let Some(text) = node.as_str() {
        parent.append_text_node(text).unwrap();
        return;
    }
    let parts = node.as_array().unwrap();
    let tag = parts[0].as_str().unwrap();
    let svg = in_svg || tag == "svg";
    let element = if svg {
        Element::create_ns(document, Namespace::Svg, tag).unwrap()
    } else {
        Element::create(document, tag).unwrap()
    };
    for (name, value) in parts[1].as_object().unwrap() {
        element
            .set_attribute(name, value.as_str().unwrap())
            .unwrap();
    }
    for child in &parts[2..] {
        append(document, &element, child, svg);
    }
    parent.append_child(&element).unwrap();
}

/// Chromium's name for a role, as its DevTools protocol reports it.
fn role_name(role: Role) -> &'static str {
    match role {
        Role::Label | Role::TextRun => "StaticText",
        Role::GenericContainer => "generic",
        Role::Abbr => "Abbr",
        Role::Alert => "alert",
        Role::AlertDialog => "alertdialog",
        Role::Application => "application",
        Role::Article => "article",
        Role::Banner => "banner",
        Role::Blockquote => "blockquote",
        Role::Button => "button",
        Role::Canvas => "Canvas",
        Role::Caption => "caption",
        Role::Cell => "cell",
        Role::CheckBox => "checkbox",
        Role::Code => "code",
        Role::ColorWell => "ColorWell",
        Role::ColumnHeader => "columnheader",
        Role::ComboBox | Role::EditableComboBox => "combobox",
        Role::Comment => "comment",
        Role::Complementary => "complementary",
        Role::ContentDeletion => "deletion",
        Role::ContentInfo => "contentinfo",
        Role::ContentInsertion => "insertion",
        Role::DateInput => "Date",
        Role::DateTimeInput => "DateTime",
        Role::Definition => "definition",
        Role::DescriptionList => "DescriptionList",
        Role::Details => "group",
        Role::Dialog => "dialog",
        Role::DisclosureTriangle => "DisclosureTriangle",
        Role::Document => "document",
        Role::Emphasis => "emphasis",
        Role::Feed => "feed",
        Role::Figure => "figure",
        Role::FigureCaption => "Figcaption",
        Role::Form => "form",
        Role::Grid => "grid",
        Role::GridCell => "gridcell",
        Role::Group => "group",
        Role::Heading => "heading",
        Role::Image => "image",
        Role::LayoutTable => "LayoutTable",
        Role::LayoutTableCell => "LayoutTableCell",
        Role::LayoutTableRow => "LayoutTableRow",
        Role::Legend => "Legend",
        Role::LineBreak => "LineBreak",
        Role::Link => "link",
        Role::List => "list",
        Role::ListBox => "listbox",
        Role::ListBoxOption | Role::MenuListOption => "option",
        Role::ListItem => "listitem",
        Role::ListMarker => "ListMarker",
        Role::Log => "log",
        Role::Main => "main",
        Role::Mark => "mark",
        Role::Marquee => "marquee",
        Role::Math => "math",
        Role::Menu => "menu",
        Role::MenuBar => "menubar",
        Role::MenuItem => "menuitem",
        Role::MenuItemCheckBox => "menuitemcheckbox",
        Role::MenuItemRadio => "menuitemradio",
        Role::Meter => "meter",
        Role::Navigation => "navigation",
        Role::Note => "note",
        Role::Paragraph => "paragraph",
        Role::ProgressIndicator => "progressbar",
        Role::RadioButton => "radio",
        Role::RadioGroup => "radiogroup",
        Role::Region => "region",
        Role::Row => "row",
        Role::RowGroup => "rowgroup",
        Role::RowHeader => "rowheader",
        Role::ScrollBar => "scrollbar",
        Role::Search => "search",
        Role::SearchInput => "searchbox",
        Role::SectionFooter => "sectionfooter",
        Role::SectionHeader => "sectionheader",
        Role::Slider => "slider",
        Role::SpinButton => "spinbutton",
        Role::Splitter => "separator",
        Role::Status => "status",
        Role::Strong => "strong",
        Role::Suggestion => "suggestion",
        Role::SvgRoot => "SvgRoot",
        Role::Switch => "switch",
        Role::Tab => "tab",
        Role::Table => "table",
        Role::TabList => "tablist",
        Role::TabPanel => "tabpanel",
        Role::Term => "term",
        Role::EmailInput
        | Role::MultilineTextInput
        | Role::PasswordInput
        | Role::PhoneNumberInput
        | Role::TextInput
        | Role::UrlInput => "textbox",
        Role::Time => "time",
        Role::Timer => "timer",
        Role::Toolbar => "toolbar",
        Role::Tooltip => "tooltip",
        Role::Tree => "tree",
        Role::TreeGrid => "treegrid",
        Role::TreeItem => "treeitem",
        _ => "?",
    }
}

fn text(value: Option<&str>) -> Value {
    json!(value.unwrap_or(""))
}

/// A node as the capture records one, with only the fields both trees have.
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    pub role: String,
    pub id: String,
    pub fields: BTreeMap<&'static str, Value>,
    pub children: Vec<Seen>,
}

pub struct Tree {
    nodes: HashMap<NodeId, Node>,
    root: NodeId,
    focus: NodeId,
}

impl Tree {
    pub fn read(document: &Document) -> Self {
        let update = document.accessibility_update().unwrap();
        Self {
            root: update.tree.as_ref().unwrap().root,
            focus: update.focus,
            nodes: update.nodes.into_iter().collect(),
        }
    }

    /// The nodes a screen reader can reach, from the top.
    pub fn seen(&self) -> Vec<Seen> {
        self.children(&self.nodes[&self.root])
    }

    /// Every node of the tree by the `id` attribute of its element.
    pub fn by_html_id(&self, id: &str) -> Option<&Node> {
        self.nodes.values().find(|node| node.html_id() == Some(id))
    }

    fn children(&self, node: &Node) -> Vec<Seen> {
        node.children()
            .iter()
            .flat_map(|child| self.reduce(*child))
            .collect()
    }

    fn ids(&self, targets: &[NodeId]) -> Value {
        targets
            .iter()
            .map(|target| self.nodes[target].html_id().unwrap_or("?"))
            .collect::<Vec<_>>()
            .into()
    }

    /// The node, or what is in it where Chromium's tree leaves it out.
    fn reduce(&self, id: NodeId) -> Vec<Seen> {
        let node = &self.nodes[&id];
        if node.is_hidden() {
            return Vec::new();
        }
        let role = role_name(node.role());
        // An empty text field keeps a run for the caret to be in. Chromium's
        // line breaks are nodes; Div's text says where a line ends.
        if role == "LineBreak" || role == "StaticText" && node.value() == Some("") {
            return Vec::new();
        }
        let mut fields = BTreeMap::new();
        let is_text = role == "StaticText";
        // A run keeps the line break that ends its line.
        let name = if is_text {
            node.value().map(|text| text.trim_end_matches('\n'))
        } else {
            node.label()
        };
        fields.insert("name", text(name));
        fields.insert("description", text(node.description()));
        if !is_text {
            self.states(id, node, &mut fields);
        }
        let mut children = self.children(node);
        if node.role() == Role::Label && !children.is_empty() {
            // The recording leaves out what Chromium has here, a box for the
            // text of each line. Together they are the text.
            let lines: String = node
                .children()
                .iter()
                .filter_map(|line| self.nodes[line].value())
                .collect();
            let whole = node.value().unwrap_or_default();
            assert_eq!(lines.trim_end_matches('\n'), whole.trim_end_matches('\n'));
            children.retain(|child| child.role != "StaticText");
        }
        let says_nothing = role == "generic"
            && fields
                .iter()
                .all(|(name, value)| *name == "level" || is_default(value));
        if says_nothing {
            return children;
        }
        vec![Seen {
            role: role.to_owned(),
            id: node.html_id().unwrap_or("").to_owned(),
            fields,
            children,
        }]
    }

    fn states(&self, id: NodeId, node: &Node, fields: &mut BTreeMap<&'static str, Value>) {
        let ranged = matches!(
            node.role(),
            Role::Slider
                | Role::ScrollBar
                | Role::SpinButton
                | Role::ProgressIndicator
                | Role::Meter
                | Role::Splitter
        );
        fields.insert(
            "value",
            if ranged {
                node.numeric_value().map_or(json!(""), number)
            } else {
                text(node.value())
            },
        );
        if ranged && node.numeric_value().is_some() {
            fields.insert("valuemin", number(node.min_numeric_value().unwrap_or(0.0)));
            fields.insert("valuemax", number(node.max_numeric_value().unwrap_or(0.0)));
        }
        if ranged && node.role() != Role::SpinButton {
            fields.insert("valuetext", text(node.value()));
        }
        fields.insert("focusable", json!(node.supports_action(Action::Focus)));
        fields.insert("focused", json!(self.focus == id));
        fields.insert("disabled", json!(node.is_disabled()));
        fields.insert("expanded", json!(node.is_expanded()));
        fields.insert("selected", json!(node.is_selected()));
        fields.insert("multiselectable", json!(node.is_multiselectable()));
        fields.insert("required", json!(node.is_required()));
        fields.insert("readonly", json!(node.is_read_only()));
        fields.insert("modal", json!(node.is_modal()));
        fields.insert("busy", json!(node.is_busy()));
        fields.insert("multiline", json!(node.role() == Role::MultilineTextInput));
        fields.insert("level", json!(node.level().map(|level| level + 1)));
        fields.insert("toggled", word(node.toggled()));
        fields.insert("orientation", word(node.orientation()));
        fields.insert("hasPopup", word(node.has_popup()));
        fields.insert("invalid", json!(node.invalid().is_some()));
        let live = match node.live() {
            None | Some(Live::Off) => Value::Null,
            Some(Live::Polite) => json!("polite"),
            Some(Live::Assertive) => json!("assertive"),
        };
        fields.insert("atomic", json!(!live.is_null() && node.is_live_atomic()));
        fields.insert("live", live);
        fields.insert("roledescription", text(node.role_description()));
        fields.insert("keyshortcuts", text(node.keyboard_shortcut()));
        fields.insert("autocomplete", word(node.auto_complete()));
        fields.insert("controls", self.ids(node.controls()));
        fields.insert("details", self.ids(node.details()));
        fields.insert("flowto", self.ids(node.flow_to()));
        fields.insert("owns", self.ids(node.owns()));
        fields.insert("labelledby", self.ids(node.labelled_by()));
        fields.insert("describedby", self.ids(node.described_by()));
        let one = |target: Option<NodeId>| self.ids(&target.into_iter().collect::<Vec<_>>());
        fields.insert("activedescendant", one(node.active_descendant()));
        fields.insert("errormessage", one(node.error_message()));
    }
}

/// An AccessKit keyword in the lower case that ARIA writes it in.
fn word(value: Option<impl std::fmt::Debug>) -> Value {
    value.map_or(Value::Null, |value| {
        json!(format!("{value:?}").to_lowercase())
    })
}

fn number(value: f64) -> Value {
    json!((value * 1e6).round() / 1e6)
}

/// A state that is absent, off or empty; the two trees write it differently.
fn is_default(value: &Value) -> bool {
    match value {
        Value::Null | Value::Bool(false) => true,
        Value::String(text) => text.is_empty() || text == "false",
        Value::Array(list) => list.is_empty(),
        _ => false,
    }
}

/// Chromium's record as Div's are written.
pub fn recorded(nodes: &Value) -> Vec<Seen> {
    nodes
        .as_array()
        .map(|nodes| nodes.iter().flat_map(recorded_node).collect())
        .unwrap_or_default()
}

fn recorded_node(record: &Value) -> Vec<Seen> {
    let role = record["role"].as_str().unwrap();
    let empty = Map::new();
    let properties = record["properties"].as_object().unwrap_or(&empty);
    let mut fields = BTreeMap::new();
    fields.insert("name", record["name"].clone());
    fields.insert("description", record["description"].clone());
    let property = |name: &str| properties.get(name).cloned().unwrap_or(Value::Null);
    let word_is = |name: &str, word: &str| property(name).as_str() == Some(word);
    if role != "StaticText" {
        let ranged = properties.contains_key("valuemax");
        let value = &record["value"];
        fields.insert(
            "value",
            if ranged {
                value
                    .as_f64()
                    .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
                    .map_or(json!(""), number)
            } else {
                value.clone()
            },
        );
        for name in ["valuemin", "valuemax"] {
            // Without a value the limits say nothing.
            if let Some(limit) = property(name).as_f64().filter(|_| !value.is_null()) {
                fields.insert(name, number(limit));
            }
        }
        if ranged && role != "spinbutton" {
            fields.insert("valuetext", property("valuetext"));
        }
        for name in [
            "focusable",
            "focused",
            "disabled",
            "expanded",
            "selected",
            "multiselectable",
            "required",
            "readonly",
            "modal",
            "multiline",
            "level",
            "orientation",
            "hasPopup",
            "atomic",
            "live",
            "roledescription",
            "keyshortcuts",
            "autocomplete",
            "controls",
            "details",
            "flowto",
            "owns",
            "labelledby",
            "describedby",
            "activedescendant",
            "errormessage",
        ] {
            fields.insert(name, property(name));
        }
        fields.insert("busy", json!(properties.contains_key("busy")));
        fields.insert(
            "invalid",
            json!(properties.contains_key("invalid") && !word_is("invalid", "false")),
        );
        let toggled = ["checked", "pressed"]
            .iter()
            .map(|name| property(name))
            .find(|value| !value.is_null());
        fields.insert("toggled", toggled.unwrap_or(Value::Null));
    }
    let children = recorded(&record["children"]);
    // What AccessKit has no role for is a generic container in Div, and
    // Chromium's boxes inside a control say nothing in either tree.
    let role = match role {
        "LabelText" | "subscript" | "superscript" | "LineBreak" | "MenuListPopup" => "generic",
        role => role,
    };
    if role == "generic" && (record["role"] == "LineBreak" || fields.values().all(is_default)) {
        return children;
    }
    vec![Seen {
        role: role.to_owned(),
        id: record["id"].as_str().unwrap_or("").to_owned(),
        fields,
        children,
    }]
}

/// Each difference between two trees, as `path: field: Chromium ..., Div ...`.
pub fn differences(chromium: &[Seen], div: &[Seen]) -> Vec<String> {
    let mut found = Vec::new();
    compare("", chromium, div, &mut found);
    found
}

fn title(node: &Seen) -> String {
    if node.id.is_empty() {
        node.role.clone()
    } else {
        format!("{}#{}", node.role, node.id)
    }
}

fn compare(path: &str, chromium: &[Seen], div: &[Seen], found: &mut Vec<String>) {
    let names = |nodes: &[Seen]| -> Vec<String> {
        nodes
            .iter()
            .map(|node| format!("{} {}", title(node), node.fields["name"]))
            .collect()
    };
    let same = chromium.len() == div.len()
        && chromium
            .iter()
            .zip(div)
            .all(|(left, right)| left.role == right.role && left.id == right.id);
    if !same {
        found.push(format!(
            "{path}/: children: Chromium {:?}, Div {:?}",
            names(chromium),
            names(div)
        ));
        return;
    }
    for (left, right) in chromium.iter().zip(div) {
        let path = format!("{path}/{}", title(left));
        for name in left.fields.keys().chain(right.fields.keys()) {
            let missing = Value::Null;
            let expected = left.fields.get(name).unwrap_or(&missing);
            let actual = right.fields.get(name).unwrap_or(&missing);
            if expected != actual && !(is_default(expected) && is_default(actual)) {
                let line = format!("{path}: {name}: Chromium {expected}, Div {actual}");
                if found.last() != Some(&line) && !found.contains(&line) {
                    found.push(line);
                }
            }
        }
        compare(&path, &left.children, &right.children, found);
    }
}
