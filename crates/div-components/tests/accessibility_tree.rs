//! What a screen reader is told about each component, against Chromium 147.
//!
//! A test mounts the gallery's own section, opens what the case opens, and
//! writes down the elements it finds. `components-cases.json` holds them, and
//! the capture tool built the same elements in pinned Chromium and recorded
//! its tree. So the elements are Div's and the expected tree is Chromium's.
//!
//! After a component changes its elements, write the cases again with
//! `DIV_WRITE_A11Y_CASES=1` and capture them:
//! `capture_accessibility_tree_oracle.py --set components`.

#[path = "../../divui/tests/support/recorded_fonts.rs"]
mod recorded_fonts;

use div::prelude::*;
use div_components::primitives::{
    CheckboxOptions, CheckboxState, CheckedState, SwitchOptions, SwitchState, TabsOptions,
    TabsState,
};
use div_components::*;
use serde_json::{json, Map, Value};

#[path = "../../divui/tests/support/accessibility_tree.rs"]
mod accessibility_tree;

use accessibility_tree::{differences, recorded, Seen, Tree};
use std::collections::HashMap;

#[path = "../../../examples/rust/components-gallery/src/accordion.rs"]
mod accordion;
#[path = "../../../examples/rust/components-gallery/src/alert.rs"]
mod alert;
#[path = "../../../examples/rust/components-gallery/src/alert_dialog.rs"]
mod alert_dialog;
#[path = "../../../examples/rust/components-gallery/src/aspect_ratio.rs"]
mod aspect_ratio;
#[path = "../../../examples/rust/components-gallery/src/avatar.rs"]
mod avatar;
#[path = "../../../examples/rust/components-gallery/src/breadcrumb.rs"]
mod breadcrumb;
#[path = "../../../examples/rust/components-gallery/src/card.rs"]
mod card;
#[path = "../../../examples/rust/components-gallery/src/collapsible.rs"]
mod collapsible;
#[path = "../../../examples/rust/components-gallery/src/dialog.rs"]
mod dialog;
#[path = "../../../examples/rust/components-gallery/src/dropdown_menu.rs"]
mod dropdown_menu;
#[path = "../../../examples/rust/components-gallery/src/form.rs"]
mod form;
#[path = "../../../examples/rust/components-gallery/src/kbd.rs"]
mod kbd;
#[path = "../../../examples/rust/components-gallery/src/navigation_menu.rs"]
mod navigation_menu;
#[path = "../../../examples/rust/components-gallery/src/pagination.rs"]
mod pagination;
#[path = "../../../examples/rust/components-gallery/src/progress.rs"]
mod progress;
#[path = "../../../examples/rust/components-gallery/src/radio_group.rs"]
mod radio_group;
#[path = "../../../examples/rust/components-gallery/src/resizable.rs"]
mod resizable;
#[path = "../../../examples/rust/components-gallery/src/scroll_area.rs"]
mod scroll_area;
#[path = "../../../examples/rust/components-gallery/src/select.rs"]
mod select;
#[path = "../../../examples/rust/components-gallery/src/sheet.rs"]
mod sheet;
#[path = "../../../examples/rust/components-gallery/src/sidebar.rs"]
mod sidebar;
#[path = "../../../examples/rust/components-gallery/src/skeleton.rs"]
mod skeleton;
#[path = "../../../examples/rust/components-gallery/src/slider.rs"]
mod slider;
#[path = "../../../examples/rust/components-gallery/src/spinner.rs"]
mod spinner;
#[path = "../../../examples/rust/components-gallery/src/table.rs"]
mod table;
#[path = "../../../examples/rust/components-gallery/src/textarea.rs"]
mod textarea;
#[path = "../../../examples/rust/components-gallery/src/toast.rs"]
mod toast;
#[path = "../../../examples/rust/components-gallery/src/toggle.rs"]
mod toggle;
#[path = "../../../examples/rust/components-gallery/src/toggle_group.rs"]
mod toggle_group;
#[path = "../../../examples/rust/components-gallery/src/tooltip.rs"]
mod tooltip;

const CASES: &str =
    include_str!("../../../tests/fidelity/fixtures/accessibility-tree-v1/components-cases.json");
const ORACLE: &str = include_str!(
    "../../../tests/fidelity/fixtures/accessibility-tree-v1/components-chromium-linux-x11.json"
);

/// Case, a part of the difference, and why it is there.
const KNOWN: &[(&str, &str, &str)] = &[(
    "form",
    "required: Chromium null, Div true",
    "the DevTools protocol never lists `required` for a checkbox",
)];

/// The gallery's layout helpers, which its sections call.
pub(crate) fn row(children: Vec<ViewNode>) -> ViewNode {
    view! { <div style:display="flex">{children}</div> }
}

pub(crate) fn field(label: &'static str, input: ViewNode) -> ViewNode {
    view! {
        <div style:display="flex" style:flex-direction="column">
            <Label>{label}</Label>
            {input}
        </div>
    }
}

pub(crate) fn wide_field(label: &'static str, input: ViewNode) -> ViewNode {
    field(label, input)
}

/// The gallery shows both themes beside each other; a case has one.
pub(crate) fn both_themes() -> impl Fn() -> bool {
    || false
}

/// The components that have no gallery section of their own.
fn controls() -> ViewNode {
    view! {
        <div>
            <Button variant={ButtonVariant::Default} size={ButtonSize::Default} disabled={false}>
                "Save"
            </Button>
            <Button variant={ButtonVariant::Outline} size={ButtonSize::Default} disabled={true}>
                "Off"
            </Button>
            <Badge variant={BadgeVariant::Secondary}>"New"</Badge>
            <Separator orientation={Orientation::Vertical} />
            <Input input_type={"email"} placeholder={Some("Email")} default_value={None}
                disabled={false} invalid={true} />
        </div>
    }
}

fn checkables() -> ViewNode {
    let checkbox = |checked, disabled| {
        CheckboxState::new(CheckboxOptions {
            default_checked: CheckedState::from(checked),
            disabled,
            ..CheckboxOptions::default()
        })
    };
    let switch = |checked| {
        SwitchState::new(SwitchOptions {
            default_checked: checked,
            ..SwitchOptions::default()
        })
    };
    view! {
        <div>
            <Checkbox state={checkbox(true, false)} invalid={false} />
            <Checkbox state={checkbox(false, true)} invalid={true} />
            <Switch state={switch(true)} size={SwitchSize::Default} />
            <Switch state={switch(false)} size={SwitchSize::Sm} />
        </div>
    }
}

fn tabs() -> ViewNode {
    let state = TabsState::new(TabsOptions {
        default_value: Some("account".into()),
        ..TabsOptions::default()
    });
    view! {
        <Tabs state={state}>
            <TabsList>
                <TabsTrigger value={"account"} disabled={false}>"Account"</TabsTrigger>
                <TabsTrigger value={"password"} disabled={false}>"Password"</TabsTrigger>
                <TabsTrigger value={"billing"} disabled={true}>"Billing"</TabsTrigger>
            </TabsList>
            <TabsContent value={"account"}><p>"Your account"</p></TabsContent>
            <TabsContent value={"password"}><p>"Your password"</p></TabsContent>
            <TabsContent value={"billing"}><p>"Your bills"</p></TabsContent>
        </Tabs>
    }
}

type Case = (&'static str, fn() -> ViewNode, &'static [&'static str]);

/// Each case: its name, what it mounts, and the texts of the elements it
/// clicks (or focuses), in order.
const LIST: &[Case] = &[
    ("accordion", accordion::section, &[]),
    ("alert", alert::section, &[]),
    ("alert_dialog", alert_dialog::section, &[]),
    ("alert_dialog_open", alert_dialog::section, &["Show Dialog"]),
    ("aspect_ratio", aspect_ratio::section, &[]),
    ("avatar", avatar::section, &[]),
    ("breadcrumb", breadcrumb::section, &[]),
    ("card", card::section, &[]),
    ("checkables", checkables, &[]),
    ("collapsible", collapsible::section, &[]),
    (
        "collapsible_open",
        collapsible::section,
        &["Release details"],
    ),
    ("controls", controls, &[]),
    ("dialog", dialog::section, &[]),
    ("dialog_open", dialog::section, &["Edit profile"]),
    ("dropdown_menu", dropdown_menu::section, &[]),
    ("dropdown_menu_open", dropdown_menu::section, &["Open"]),
    ("form", form::section, &[]),
    ("kbd", kbd::section, &[]),
    ("navigation_menu", navigation_menu::section, &[]),
    (
        "navigation_menu_open",
        navigation_menu::section,
        &["Products"],
    ),
    ("pagination", pagination::section, &[]),
    ("progress", progress::section, &[]),
    ("radio_group", radio_group::section, &[]),
    ("resizable", resizable::section, &[]),
    ("scroll_area", scroll_area::section, &[]),
    ("select", select::section, &[]),
    ("select_open", select::section, &["Theme"]),
    ("sheet", sheet::section, &[]),
    ("sheet_open", sheet::section, &["Open right"]),
    ("sidebar", sidebar::section, &[]),
    ("skeleton", skeleton::section, &[]),
    ("slider", slider::section, &[]),
    ("spinner", spinner::section, &[]),
    ("table", table::section, &[]),
    ("tabs", tabs, &[]),
    ("textarea", textarea::section, &[]),
    ("toast", toast::section, &[]),
    (
        "toast_shown",
        toast::section,
        &["Default", "Error", "With action", "With close"],
    ),
    ("toggle", toggle::section, &[]),
    ("toggle_group", toggle_group::section, &[]),
    ("tooltip", tooltip::section, &[]),
    ("tooltip_open", tooltip::section, &["focus Right"]),
];

fn mount((_, section, clicks): &Case) -> Document {
    let document = Document::new(1200, 900).unwrap();
    document.set_style_preset(PRESET).unwrap();
    with_document(&document, || mount_view(&document.body(), section()));
    document.update_all().unwrap();
    for step in *clicks {
        let (label, action) = match step.strip_prefix("focus ") {
            Some(label) => (label, div::AccessibilityAction::Focus),
            None => (*step, div::AccessibilityAction::Click),
        };
        by_text(&document.body(), label)
            .unwrap_or_else(|| panic!("no element says {label}"))
            .perform_accessibility_action(action)
            .unwrap();
        document.update_all().unwrap();
    }
    document
}

fn elements(parent: &Element) -> Vec<Element> {
    let mut found = Vec::new();
    let mut child = parent.first_child().unwrap();
    while let Some(element) = child {
        child = element.next_sibling().unwrap();
        found.push(element);
    }
    found
}

/// The innermost element whose whole text is `text`.
fn by_text(parent: &Element, text: &str) -> Option<Element> {
    elements(parent).into_iter().find_map(|child| {
        by_text(&child, text)
            .or_else(|| (child.text_content().unwrap().trim() == text).then_some(child))
    })
}

/// Attributes that the accessibility tree does not depend on.
fn is_noise(name: &str) -> bool {
    matches!(name, "class" | "style") || name.starts_with("data-")
}

/// The numbers in the components' own IDs, `div-menu-content-36`, count up for
/// the whole process. Here they count from one in each case.
#[derive(Default)]
struct Numbers(HashMap<String, usize>);

impl Numbers {
    fn renumber(&mut self, words: &str) -> String {
        let word = |word: &str| {
            if !word.starts_with("div-") {
                return word.to_owned();
            }
            word.split('-')
                .map(|part| {
                    if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
                        return part.to_owned();
                    }
                    let next = self.0.len() + 1;
                    self.0.entry(part.to_owned()).or_insert(next).to_string()
                })
                .collect::<Vec<_>>()
                .join("-")
        };
        words.split(' ').map(word).collect::<Vec<_>>().join(" ")
    }

    fn renumber_tree(&mut self, nodes: &mut [Seen]) {
        for node in nodes {
            node.id = self.renumber(&node.id);
            for value in node.fields.values_mut() {
                for id in value.as_array_mut().into_iter().flatten() {
                    *id = json!(self.renumber(id.as_str().unwrap()));
                }
            }
            self.renumber_tree(&mut node.children);
        }
    }
}

/// An element and all in it, as the capture tool builds one. Its style is
/// written out, because the page there has none of the preset's rules.
fn describe(document: &Document, node: &Node, numbers: &mut Numbers) -> Value {
    if let Some(text) = node.as_text() {
        return json!(text.data().unwrap());
    }
    let element = node.as_element().unwrap();
    let mut attributes = Map::new();
    for (name, value) in element.attributes().unwrap() {
        if !is_noise(&name) {
            attributes.insert(name, json!(numbers.renumber(&value)));
        }
    }
    let style = element.computed_style().unwrap();
    let mut css = format!(
        "display: {}; visibility: {}; position: {}; white-space-collapse: {}; text-transform: {}",
        kebab(style.display),
        kebab(style.visibility),
        kebab(style.position),
        kebab(style.white_space_collapse),
        kebab(style.text_transform),
    );
    if style.list_style_type == div::typed_style::ListStyleType::None {
        css.push_str("; list-style: none");
    }
    attributes.insert("style".to_owned(), json!(css));
    let tag = element.local_name().unwrap().unwrap();
    if tag == "dialog" && attributes.contains_key("open") {
        // The gallery shows every dialog with `showModal()`.
        attributes.remove("open");
        attributes.insert("data-show-modal".to_owned(), json!(""));
    }
    let focused = document
        .focused_element()
        .unwrap()
        .is_some_and(|focused| focused.is_same_node(&element).unwrap());
    if focused {
        attributes.insert("data-focused".to_owned(), json!(""));
    }
    let mut described = vec![json!(tag), Value::Object(attributes)];
    // What a text area shows is its value, and it has no other content.
    if tag == "textarea" {
        described.push(json!(element.control_value().unwrap().unwrap_or_default()));
    } else {
        described.extend(
            element
                .child_nodes()
                .unwrap()
                .iter()
                .map(|child| describe(document, child, numbers)),
        );
    }
    json!(described)
}

/// `InlineBlock` as `inline-block`.
fn kebab(value: impl std::fmt::Debug) -> String {
    let mut out = String::new();
    for character in format!("{value:?}").chars() {
        if character.is_ascii_uppercase() && !out.is_empty() {
            out.push('-');
        }
        out.push(character.to_ascii_lowercase());
    }
    out
}

#[test]
fn the_tree_of_each_component_matches_chromium() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fidelity/fixtures/accessibility-tree-v1/components-cases.json"
    );
    let write = std::env::var_os("DIV_WRITE_A11Y_CASES").is_some();
    let cases: Value = serde_json::from_str(CASES).unwrap();
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let mut written = Map::new();
    let mut failures = Vec::new();
    let mut used = vec![false; KNOWN.len()];
    for case in LIST {
        let document = mount(case);
        let mut numbers = Numbers::default();
        let body: Vec<_> = document
            .body()
            .child_nodes()
            .unwrap()
            .iter()
            .map(|child| describe(&document, child, &mut numbers))
            .collect();
        let name = case.0;
        let described = json!({ "body": body });
        if write {
            written.insert(name.to_owned(), described);
            continue;
        }
        if cases["cases"][name] != described {
            failures.push(format!("{name}: its elements changed; capture it again"));
            continue;
        }
        let mut seen = Tree::read(&document).seen();
        numbers.renumber_tree(&mut seen);
        for line in differences(&recorded(&oracle["trees"][name]), &seen) {
            let known = KNOWN
                .iter()
                .position(|(page, part, _)| *page == name && line.contains(part));
            match known {
                Some(index) => used[index] = true,
                None => failures.push(format!("{name}{line}")),
            }
        }
    }
    if write {
        let text = written
            .iter()
            .map(|(name, case)| format!(" {}: {case}", json!(name)))
            .collect::<Vec<_>>()
            .join(",\n");
        std::fs::write(path, format!("{{\"cases\": {{\n{text}\n}}}}\n")).unwrap();
        return;
    }
    for (index, used) in used.iter().enumerate() {
        if !used {
            failures.push(format!("{:?} no longer differs", KNOWN[index]));
        }
    }
    assert!(
        failures.is_empty(),
        "{} differences:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

fn by_role(parent: &Element, role: &str) -> Vec<Element> {
    let mut found = Vec::new();
    for child in elements(parent) {
        if child.get_attribute("role").unwrap().as_deref() == Some(role) {
            found.push(child.clone());
        }
        found.extend(by_role(&child, role));
    }
    found
}

fn section(name: &str) -> Document {
    mount(LIST.iter().find(|case| case.0 == name).unwrap())
}

/// WAI-ARIA 1.2: `aria-expanded`, `aria-selected`, `aria-checked` and
/// `aria-valuenow` say what a screen reader's action did.
#[test]
fn a_screen_reader_can_work_the_components() {
    let attribute = |element: &Element, name: &str| element.get_attribute(name).unwrap();

    // A menu opens on `pointerdown`, and a screen reader only says "expand".
    let document = section("dropdown_menu");
    let trigger = by_text(&document.body(), "Open").expect("the menu's trigger");
    trigger
        .perform_accessibility_action(div::AccessibilityAction::Expand)
        .unwrap();
    document.update_all().unwrap();
    assert_eq!(
        attribute(&trigger, "aria-expanded").as_deref(),
        Some("true")
    );
    let menu = by_role(&document.body(), "menu").remove(0);
    let items = by_role(&menu, "menuitem");
    let tree = Tree::read(&document);
    let seen = tree.by_html_id(&attribute(&menu, "id").unwrap()).unwrap();
    assert!(seen.size_of_set().unwrap() >= items.len());

    // Expanding what is open does nothing.
    trigger
        .perform_accessibility_action(div::AccessibilityAction::Expand)
        .unwrap();
    assert_eq!(
        attribute(&trigger, "aria-expanded").as_deref(),
        Some("true")
    );

    let document = section("accordion");
    let trigger = elements_with(&document.body(), "aria-expanded").remove(0);
    let before = attribute(&trigger, "aria-expanded").unwrap() == "true";
    trigger
        .perform_accessibility_action(if before {
            div::AccessibilityAction::Collapse
        } else {
            div::AccessibilityAction::Expand
        })
        .unwrap();
    assert_eq!(
        attribute(&trigger, "aria-expanded").unwrap() == "true",
        !before
    );

    // The arrow keys of the slider pattern (ARIA Authoring Practices).
    let document = section("slider");
    let thumb = by_role(&document.body(), "slider").remove(0);
    let value = || {
        attribute(&thumb, "aria-valuenow")
            .unwrap()
            .parse::<f64>()
            .unwrap()
    };
    let start = value();
    thumb
        .perform_accessibility_action(div::AccessibilityAction::Decrement)
        .unwrap();
    assert!(value() < start, "{} is not below {start}", value());
    thumb
        .perform_accessibility_action(div::AccessibilityAction::Increment)
        .unwrap();
    assert_eq!(value(), start);

    let document = section("radio_group");
    let radio = by_role(&document.body(), "radio")
        .into_iter()
        .find(|radio| attribute(radio, "aria-checked").as_deref() == Some("false"))
        .unwrap();
    radio
        .perform_accessibility_action(div::AccessibilityAction::Click)
        .unwrap();
    assert_eq!(attribute(&radio, "aria-checked").as_deref(), Some("true"));

    let document = section("tabs");
    let tabs = by_role(&document.body(), "tab");
    tabs[1]
        .perform_accessibility_action(div::AccessibilityAction::Click)
        .unwrap();
    assert_eq!(
        attribute(&tabs[1], "aria-selected").as_deref(),
        Some("true")
    );
    assert_eq!(
        attribute(&tabs[0], "aria-selected").as_deref(),
        Some("false")
    );
}

fn elements_with(parent: &Element, name: &str) -> Vec<Element> {
    let mut found = Vec::new();
    for child in elements(parent) {
        if child.get_attribute(name).unwrap().is_some() {
            found.push(child.clone());
        }
        found.extend(elements_with(&child, name));
    }
    found
}
