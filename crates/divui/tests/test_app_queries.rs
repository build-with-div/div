//! `TestApp::by_role` and `by_label` find in a page what Chromium 147 tells a
//! screen reader about it: the pages and trees of `accessibility-tree-v1`.

#![cfg(feature = "testing")]

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

#[allow(dead_code)] // This test builds the pages; another compares trees.
#[path = "support/accessibility_tree.rs"]
mod accessibility_tree;

use div::prelude::*;
use div::testing::TestApp;
use div::StylePreset;
use serde_json::Value;
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};

const CASES: &str =
    include_str!("../../../tests/fidelity/fixtures/accessibility-tree-v1/pages-cases.json");
const ORACLE: &str = include_str!(
    "../../../tests/fidelity/fixtures/accessibility-tree-v1/pages-chromium-linux-x11.json"
);

/// Chromium's words for nodes that are text or a part of an element, which no
/// query names. `generic` differs in which `div` counts, as
/// `accessibility_tree_oracle.rs` explains.
const NOT_QUERIED: &[&str] = &[
    "generic",
    "LabelText",
    "LineBreak",
    "ListMarker",
    "MenuListPopup",
    "StaticText",
    "subscript",
    "superscript",
];

/// Page and role where the trees themselves differ: the gaps `KNOWN` in
/// `accessibility_tree_oracle.rs` names.
const GAPS: &[(&str, &str)] = &[("details_more", "DisclosureTriangle")];

/// A role, the `id` attribute and the name of a node Chromium has.
struct Recorded<'a> {
    role: &'a str,
    id: Option<&'a str>,
    name: String,
}

fn collapsed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn flatten<'a>(nodes: &'a Value, found: &mut Vec<Recorded<'a>>) {
    for node in nodes.as_array().into_iter().flatten() {
        found.push(Recorded {
            role: node["role"].as_str().unwrap(),
            id: node["id"].as_str(),
            name: collapsed(node["name"].as_str().unwrap_or_default()),
        });
        flatten(&node["children"], found);
    }
}

fn page(cases: &Value, name: &str) -> TestApp {
    let app = TestApp::new(LogicalSize::new(800.0, 600.0));
    accessibility_tree::fill(app.document(), &cases["cases"][name]);
    app
}

fn id(element: &Element) -> Option<String> {
    element.get_attribute("id").unwrap()
}

#[test]
fn roles_and_names_find_the_elements_chromium_reports() {
    let cases: Value = serde_json::from_str(CASES).unwrap();
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    let mut failures = Vec::new();
    let mut gaps = Vec::new();
    let (mut roles, mut names) = (0, 0);
    for (page_name, tree) in oracle["trees"].as_object().unwrap() {
        let app = page(&cases, page_name);
        let mut recorded = Vec::new();
        flatten(tree, &mut recorded);
        let mut by_role: BTreeMap<&str, Vec<&Recorded>> = BTreeMap::new();
        for node in &recorded {
            if !NOT_QUERIED.contains(&node.role) {
                by_role.entry(node.role).or_default().push(node);
            }
        }
        for (role, expected) in by_role {
            roles += 1;
            let found: Vec<_> = app.all_by_role(role).iter().map(id).collect();
            let wanted: Vec<_> = expected
                .iter()
                .map(|node| node.id.map(str::to_owned))
                .collect();
            if found != wanted {
                match GAPS.iter().find(|gap| **gap == (page_name, role)) {
                    Some(gap) => gaps.push(*gap),
                    None => failures.push(format!(
                        "{page_name} {role}: Chromium {wanted:?}, Div {found:?}"
                    )),
                }
                continue;
            }
            for node in &expected {
                let same = |other: &&&Recorded| other.name == node.name;
                if node.name.is_empty() || expected.iter().filter(same).count() > 1 {
                    continue;
                }
                names += 1;
                let found = app.find_role(role, &node.name).map(|found| id(&found));
                if found != Some(node.id.map(str::to_owned)) {
                    failures.push(format!(
                        "{page_name} {role} `{}`: Chromium {:?}, Div {found:?}",
                        node.name, node.id
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(gaps, GAPS, "a gap closed");
    // So that a broken fixture can't pass by being empty.
    assert!(roles > 200 && names > 300, "{roles} roles, {names} names");
}

#[test]
fn labels_find_the_elements_chromium_names_by_them() {
    let cases: Value = serde_json::from_str(CASES).unwrap();
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    // Elements named by something other than a label.
    let unlabelled = ["missing", "empty-ref"];
    let mut checked = 0;
    for page_name in ["name_label", "name_labelledby"] {
        let app = page(&cases, page_name);
        let mut recorded = Vec::new();
        flatten(&oracle["trees"][page_name], &mut recorded);
        for node in &recorded {
            let same = |other: &&Recorded| other.id.is_some() && other.name == node.name;
            let Some(id_) = node.id.filter(|_| !node.name.is_empty()) else {
                continue;
            };
            if recorded.iter().filter(same).count() > 1 {
                continue;
            }
            checked += 1;
            let found = app.find_label(&node.name).and_then(|found| id(&found));
            let wanted = (!unlabelled.contains(&id_)).then(|| id_.to_owned());
            assert_eq!(found, wanted, "{page_name} `{}`", node.name);
        }
    }
    assert!(checked >= 12, "{checked} labels");
}

fn message(run: impl FnOnce()) -> String {
    let panic = catch_unwind(AssertUnwindSafe(run)).expect_err("the query panics");
    match panic.downcast::<String>() {
        Ok(text) => *text,
        Err(panic) => (*panic.downcast::<&str>().unwrap()).to_owned(),
    }
}

fn form() -> TestApp {
    let sent = create_signal(String::new());
    let app = TestApp::new(LogicalSize::new(400.0, 300.0));
    // The preset has the rule for the `hidden` attribute.
    app.style_preset(StylePreset::BROWSER).mount(move || {
        view! {
            <form on:submit={move |event| {
                event.prevent_default();
                sent.set("Thanks!".to_owned());
            }}>
                <label for="email">"Email "<b>"address"</b></label>
                <input id="email" />
                <button type="button" aria-label="Clear">"x"</button>
                <button id="send">"Sign up"</button>
                <button type="button" hidden="">"Secret"</button>
                <button type="button">"Twice"</button>
                <button type="button">"Twice"</button>
                <p role="status">{sent.get()}</p>
            </form>
        }
    })
}

#[test]
fn a_form_is_filled_in_by_its_labels() {
    let mut app = form();
    app.click(&app.by_label("Email address"));
    app.type_text("me");
    assert_eq!(
        app.by_id("email").control_value().unwrap().as_deref(),
        Some("me")
    );
    app.click(&app.by_role("button", "Sign up"));
    assert_eq!(app.by_role("status", "").text_content().unwrap(), "Thanks!");
    // White space in a query counts as in the page.
    assert_eq!(
        app.find_role("button", "  Sign\n up ")
            .map(|found| id(&found)),
        Some(Some("send".to_owned()))
    );
    assert_eq!(app.by_label("Clear").text_content().unwrap(), "x");
    // A button's own text is its name, and no label.
    assert!(app.find_label("Sign up").is_none());
    // Neither a part of a name nor another role matches.
    assert!(app.find_role("button", "Sign").is_none());
    assert!(app.find_role("link", "Sign up").is_none());
    // `find_text` sees a hidden button; a person does not.
    assert!(app.find_text("Secret").is_some());
    assert!(app.find_role("button", "Secret").is_none());
}

#[test]
fn a_failed_query_says_what_the_page_has() {
    let app = form();
    let text = message(|| drop(app.by_role("button", "Sing up")));
    assert!(
        text.starts_with("no element has the role `button` and the name `Sing up`; the page has"),
        "{text}"
    );
    assert!(
        text.contains("\n  textbox `Email address`") && text.contains("\n  button `Sign up`"),
        "{text}"
    );
    assert!(!text.contains("Secret"), "{text}");
    let text = message(|| drop(app.by_role("button", "Twice")));
    assert!(
        text.starts_with("2 elements have the role `button`"),
        "{text}"
    );
    // Also for the query that may find nothing: which one is not clear.
    let text = message(|| drop(app.find_role("button", "Twice")));
    assert!(text.starts_with("2 elements have"), "{text}");
    assert_eq!(app.all_by_role("button").len(), 5 - 1);
    let text = message(|| drop(app.by_label("Phone")));
    assert!(
        text.starts_with("no element has the label `Phone`"),
        "{text}"
    );
    let text = message(|| drop(app.by_role("buton", "Sign up")));
    assert!(
        text.starts_with("`buton` is not a role; the roles are Abbr, alert,"),
        "{text}"
    );
}

#[test]
fn elements_that_come_later_are_waited_for() {
    let shown = create_signal(false);
    let mut app = TestApp::new(LogicalSize::new(200.0, 100.0)).mount(move || {
        let button = || view! { <button id="close" aria-label="Close">"x"</button> };
        view! { <div>{Show(move || shown.get(), || "", button)}</div> }
    });
    assert!(app.find_role("button", "Close").is_none());
    div::task::spawn_local(async move {
        div::task::time::sleep(std::time::Duration::from_millis(30)).await;
        shown.set(true);
    })
    .detach();
    assert_eq!(id(&app.find_by_role("button", "Close")).unwrap(), "close");
    assert_eq!(id(&app.find_by_label("Close")).unwrap(), "close");
    let text = message(|| drop(app.find_by_role("button", "Open")));
    assert!(
        text.starts_with("after 1s, no element has the role"),
        "{text}"
    );
}

#[test]
fn a_modal_dialog_hides_the_page_behind_it() {
    let app = TestApp::new(LogicalSize::new(400.0, 300.0)).mount(|| {
        view! {
            <div>
                <button>"Behind"</button>
                <dialog id="ask" aria-label="Delete the file?"><button>"Delete"</button></dialog>
            </div>
        }
    });
    assert!(app.find_role("button", "Behind").is_some());
    assert!(app.find_role("button", "Delete").is_none());
    app.by_id("ask").show_modal().unwrap();
    assert!(app.find_role("button", "Behind").is_none());
    assert!(app.find_role("button", "Delete").is_some());
    let dialog = app.by_role("dialog", "Delete the file?");
    assert_eq!(id(&dialog).unwrap(), "ask");
}
