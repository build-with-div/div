//! Finding elements by what a person is told about them: the role and the
//! name that the document's accessibility tree gives a screen reader.

use super::{TestApp, DEFAULT_WAIT_TIMEOUT};
use crate::element::Element;
use crate::{AccessibilityNode as Node, AccessibilityNodeId as NodeId, AccessibilityRole as Role};
use std::collections::HashMap;
use std::fmt::Write as _;

/// An element in the accessibility tree.
struct Seen {
    element: Element,
    /// `None` for a role no query can name.
    role: Option<&'static str>,
    name: String,
    /// Whether the name comes from a label, not from the element's contents.
    labelled: bool,
}

/// What a query looks for.
#[derive(Clone, Copy)]
enum Query<'a> {
    Role(&'static str, &'a str),
    Label(&'a str),
}

impl Query<'_> {
    fn matches(self, seen: &Seen) -> bool {
        match self {
            Self::Role(role, name) => seen.role == Some(role) && seen.name == collapsed(name),
            Self::Label(label) => seen.labelled && seen.name == collapsed(label),
        }
    }
}

impl std::fmt::Display for Query<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Role(role, name) => write!(formatter, "the role `{role}` and the name `{name}`"),
            Self::Label(label) => write!(formatter, "the label `{label}`"),
        }
    }
}

/// Elements by role and by label.
///
/// These read the accessibility tree, so they find what a screen reader
/// finds: an element that is hidden, `inert` or behind a modal dialog is not
/// there. A name is the whole accessible name; runs of white space count as
/// one space.
///
/// A role is written as in the `role` attribute: `button`, `link`,
/// `textbox`, `checkbox`, `combobox`, `dialog`. Elements that have no ARIA
/// role go by the name Chrome's DevTools show, such as `DisclosureTriangle`
/// for a `summary`. Another word panics.
impl TestApp {
    /// The element with the role `role` and the accessible name `name`.
    /// Panics if there is none, or more than one.
    pub fn by_role(&self, role: &str, name: &str) -> Element {
        self.one(Query::Role(known_role(role), name))
            .unwrap_or_else(|problem| panic!("{problem}"))
    }

    /// Like [`by_role`](Self::by_role), but `None` when nothing matches.
    pub fn find_role(&self, role: &str, name: &str) -> Option<Element> {
        self.at_most_one(Query::Role(known_role(role), name))
    }

    /// Wait for one element with this role and name, as
    /// [`wait_for`](Self::wait_for) does, and return it. Panics after
    /// [`DEFAULT_WAIT_TIMEOUT`].
    pub fn find_by_role(&mut self, role: &str, name: &str) -> Element {
        self.wait_for_one(Query::Role(known_role(role), name))
    }

    /// Every element with the role `role`, whatever its name, in the order a
    /// screen reader meets them.
    pub fn all_by_role(&self, role: &str) -> Vec<Element> {
        let role = known_role(role);
        self.seen()
            .into_iter()
            .filter(|seen| seen.role == Some(role))
            .map(|seen| seen.element)
            .collect()
    }

    /// The element labelled `text`: by a `<label>`, by `aria-labelledby` or
    /// by `aria-label`. A `<fieldset>` is labelled by its `<legend>` and a
    /// `<table>` by its `<caption>`. Panics if there is none, or more than
    /// one.
    pub fn by_label(&self, text: &str) -> Element {
        self.one(Query::Label(text))
            .unwrap_or_else(|problem| panic!("{problem}"))
    }

    /// Like [`by_label`](Self::by_label), but `None` when nothing matches.
    pub fn find_label(&self, text: &str) -> Option<Element> {
        self.at_most_one(Query::Label(text))
    }

    /// Wait for one element labelled `text`, as [`wait_for`](Self::wait_for)
    /// does, and return it. Panics after [`DEFAULT_WAIT_TIMEOUT`].
    pub fn find_by_label(&mut self, text: &str) -> Element {
        self.wait_for_one(Query::Label(text))
    }

    fn matching(&self, query: Query) -> (Vec<Element>, Vec<Seen>) {
        let seen = self.seen();
        let found = seen
            .iter()
            .filter(|seen| query.matches(seen))
            .map(|seen| seen.element.clone())
            .collect();
        (found, seen)
    }

    /// The one match, or why there is not one.
    fn one(&self, query: Query) -> Result<Element, String> {
        let (mut found, seen) = self.matching(query);
        match found.len() {
            1 => Ok(found.remove(0)),
            0 => Err(format!("no element has {query}; {}", listing(&seen))),
            count => Err(format!(
                "{count} elements have {query}; use all_by_role or by_id to choose one"
            )),
        }
    }

    fn at_most_one(&self, query: Query) -> Option<Element> {
        if self.matching(query).0.is_empty() {
            return None;
        }
        Some(
            self.one(query)
                .unwrap_or_else(|problem| panic!("{problem}")),
        )
    }

    fn wait_for_one(&mut self, query: Query) -> Element {
        let mut found = Err(String::new());
        self.poll_until(DEFAULT_WAIT_TIMEOUT, |app| {
            found = app.one(query);
            found.is_ok()
        });
        found.unwrap_or_else(|problem| panic!("after {DEFAULT_WAIT_TIMEOUT:?}, {problem}"))
    }

    /// The elements of the accessibility tree, in its order.
    fn seen(&self) -> Vec<Seen> {
        let document = self.document();
        let nodes: HashMap<NodeId, Node> = document
            .accessibility_snapshot()
            .expect("the document answers")
            .into_iter()
            .collect();
        let mut elements = HashMap::new();
        index(&document.body(), &mut elements);
        let is_child: std::collections::HashSet<NodeId> = nodes
            .values()
            .flat_map(|node| node.children().iter().copied())
            .collect();
        let mut open: Vec<NodeId> = nodes
            .keys()
            .copied()
            .filter(|id| !is_child.contains(id))
            .collect();
        let mut seen = Vec::new();
        while let Some(id) = open.pop() {
            let Some(node) = nodes.get(&id).filter(|node| !node.is_hidden()) else {
                continue;
            };
            open.extend(node.children().iter().rev());
            if let Some(element) = elements.remove(&id) {
                let label = |name: &str| {
                    element
                        .get_attribute(name)
                        .expect("the document answers")
                        .is_some_and(|label| !label.trim().is_empty())
                };
                let named = element
                    .accessibility_label()
                    .expect("the document answers")
                    .is_some();
                seen.push(Seen {
                    role: role_name(node.role()),
                    name: collapsed(node.label().unwrap_or_default()),
                    labelled: named || !node.labelled_by().is_empty() || label("aria-label"),
                    element,
                });
            }
        }
        seen
    }
}

/// Every element under `element`, and itself, by its node in the tree.
fn index(element: &Element, elements: &mut HashMap<NodeId, Element>) {
    if let Ok(id) = element.accessibility_node_id() {
        elements.insert(id, element.clone());
    }
    let mut child = element.first_child().ok().flatten();
    while let Some(current) = child {
        index(&current, elements);
        child = current.next_sibling().ok().flatten();
    }
}

fn collapsed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The named elements of a page, for the message of a query that found none.
fn listing(seen: &[Seen]) -> String {
    const SHOWN: usize = 40;
    let named: Vec<_> = seen
        .iter()
        .filter_map(|seen| Some((seen.role?, &seen.name)))
        .filter(|(_, name)| !name.is_empty())
        .collect();
    if named.is_empty() {
        return "no element of the page has a name".to_owned();
    }
    let mut text = String::from("the page has");
    for (role, name) in named.iter().take(SHOWN) {
        let _ = write!(text, "\n  {role} `{name}`");
    }
    if named.len() > SHOWN {
        let _ = write!(text, "\n  and {} more", named.len() - SHOWN);
    }
    text
}

/// The name of `role` in [`ROLES`].
fn known_role(role: &str) -> &'static str {
    // ARIA has two words for a picture.
    let wanted = if role.eq_ignore_ascii_case("img") {
        "image"
    } else {
        role
    };
    ROLES
        .iter()
        .map(|(name, _)| *name)
        .find(|name| name.eq_ignore_ascii_case(wanted))
        .unwrap_or_else(|| {
            let names: Vec<_> = ROLES.iter().map(|(name, _)| *name).collect();
            panic!("`{role}` is not a role; the roles are {}", names.join(", "))
        })
}

fn role_name(role: Role) -> Option<&'static str> {
    ROLES
        .iter()
        .find(|(_, roles)| roles.contains(&role))
        .map(|(name, _)| *name)
}

/// The roles by the names Chrome's DevTools show: ARIA's, and Chrome's own
/// for elements ARIA has no role for.
const ROLES: &[(&str, &[Role])] = &[
    ("Abbr", &[Role::Abbr]),
    ("alert", &[Role::Alert]),
    ("alertdialog", &[Role::AlertDialog]),
    ("application", &[Role::Application]),
    ("article", &[Role::Article]),
    ("banner", &[Role::Banner]),
    ("blockquote", &[Role::Blockquote]),
    ("button", &[Role::Button]),
    ("Canvas", &[Role::Canvas]),
    ("caption", &[Role::Caption]),
    ("cell", &[Role::Cell]),
    ("checkbox", &[Role::CheckBox]),
    ("code", &[Role::Code]),
    ("ColorWell", &[Role::ColorWell]),
    ("columnheader", &[Role::ColumnHeader]),
    ("combobox", &[Role::ComboBox, Role::EditableComboBox]),
    ("comment", &[Role::Comment]),
    ("complementary", &[Role::Complementary]),
    ("contentinfo", &[Role::ContentInfo]),
    ("Date", &[Role::DateInput]),
    ("DateTime", &[Role::DateTimeInput]),
    ("definition", &[Role::Definition]),
    ("deletion", &[Role::ContentDeletion]),
    ("DescriptionList", &[Role::DescriptionList]),
    ("dialog", &[Role::Dialog]),
    ("DisclosureTriangle", &[Role::DisclosureTriangle]),
    ("document", &[Role::Document]),
    ("emphasis", &[Role::Emphasis]),
    ("feed", &[Role::Feed]),
    ("Figcaption", &[Role::FigureCaption]),
    ("figure", &[Role::Figure]),
    ("form", &[Role::Form]),
    ("generic", &[Role::GenericContainer]),
    ("grid", &[Role::Grid]),
    ("gridcell", &[Role::GridCell]),
    ("group", &[Role::Group, Role::Details]),
    ("heading", &[Role::Heading]),
    ("image", &[Role::Image]),
    ("insertion", &[Role::ContentInsertion]),
    ("LayoutTable", &[Role::LayoutTable]),
    ("LayoutTableCell", &[Role::LayoutTableCell]),
    ("LayoutTableRow", &[Role::LayoutTableRow]),
    ("Legend", &[Role::Legend]),
    ("link", &[Role::Link]),
    ("list", &[Role::List]),
    ("listbox", &[Role::ListBox]),
    ("listitem", &[Role::ListItem]),
    ("log", &[Role::Log]),
    ("main", &[Role::Main]),
    ("mark", &[Role::Mark]),
    ("marquee", &[Role::Marquee]),
    ("math", &[Role::Math]),
    ("menu", &[Role::Menu]),
    ("menubar", &[Role::MenuBar]),
    ("menuitem", &[Role::MenuItem]),
    ("menuitemcheckbox", &[Role::MenuItemCheckBox]),
    ("menuitemradio", &[Role::MenuItemRadio]),
    ("meter", &[Role::Meter]),
    ("navigation", &[Role::Navigation]),
    ("note", &[Role::Note]),
    ("option", &[Role::ListBoxOption, Role::MenuListOption]),
    ("paragraph", &[Role::Paragraph]),
    ("progressbar", &[Role::ProgressIndicator]),
    ("radio", &[Role::RadioButton]),
    ("radiogroup", &[Role::RadioGroup]),
    ("region", &[Role::Region]),
    ("row", &[Role::Row]),
    ("rowgroup", &[Role::RowGroup]),
    ("rowheader", &[Role::RowHeader]),
    ("scrollbar", &[Role::ScrollBar]),
    ("search", &[Role::Search]),
    ("searchbox", &[Role::SearchInput]),
    ("sectionfooter", &[Role::SectionFooter]),
    ("sectionheader", &[Role::SectionHeader]),
    ("separator", &[Role::Splitter]),
    ("slider", &[Role::Slider]),
    ("spinbutton", &[Role::SpinButton]),
    ("status", &[Role::Status]),
    ("strong", &[Role::Strong]),
    ("suggestion", &[Role::Suggestion]),
    ("SvgRoot", &[Role::SvgRoot]),
    ("switch", &[Role::Switch]),
    ("tab", &[Role::Tab]),
    ("table", &[Role::Table]),
    ("tablist", &[Role::TabList]),
    ("tabpanel", &[Role::TabPanel]),
    ("term", &[Role::Term]),
    (
        "textbox",
        &[
            Role::TextInput,
            Role::MultilineTextInput,
            Role::EmailInput,
            Role::PasswordInput,
            Role::PhoneNumberInput,
            Role::UrlInput,
        ],
    ),
    ("time", &[Role::Time]),
    ("timer", &[Role::Timer]),
    ("toolbar", &[Role::Toolbar]),
    ("tooltip", &[Role::Tooltip]),
    ("tree", &[Role::Tree]),
    ("treegrid", &[Role::TreeGrid]),
    ("treeitem", &[Role::TreeItem]),
];
