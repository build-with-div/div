//! What a screen reader is told about small pages, against pinned Chromium
//! 147: roles, names, descriptions, values, states and relations.
//!
//! `support/accessibility_tree.rs` compares the trees. What still differs is
//! listed by name, and a listed difference that goes away fails too.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

#[path = "support/accessibility_tree.rs"]
mod accessibility_tree;

use accessibility_tree::{build, differences, recorded, Tree};
use serde_json::Value;

const CASES: &str =
    include_str!("../../../tests/fidelity/fixtures/accessibility-tree-v1/pages-cases.json");
const ORACLE: &str = include_str!(
    "../../../tests/fidelity/fixtures/accessibility-tree-v1/pages-chromium-linux-x11.json"
);

/// Page, a part of the difference, and why it is there.
const KNOWN: &[(&str, &str, &str)] = &[
    (
        "details_more",
        "Chromium [\"group#d",
        "a summary around a block has its triangle as a child in Chromium; Div has no summary for \
         a `details` without one; and Chromium describes a `summary` outside `details`",
    ),
    (
        "inert_references",
        "describedby: Chromium [\"far\"], Div []",
        "Chromium keeps a relation to a node that is not in the tree, which an adapter can't follow",
    ),
    (
        "inputs_more",
        "checkbox#required: required",
        "the DevTools protocol never lists `required` for a checkbox",
    ),
    (
        "invalid_values",
        "live: Chromium \"loud\"",
        "AccessKit has no live setting for an unknown word; Div says polite",
    ),
];

#[test]
fn the_tree_of_each_page_matches_chromium() {
    let cases: Value = serde_json::from_str(CASES).unwrap();
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    let trees = oracle["trees"].as_object().unwrap();
    assert_eq!(trees.len(), cases["cases"].as_object().unwrap().len());
    let only = std::env::var("DIV_A11Y_PAGE").ok();
    let mut failures = Vec::new();
    let mut used = vec![false; KNOWN.len()];
    for (name, tree) in trees {
        if only.as_ref().is_some_and(|only| only != name) {
            continue;
        }
        let document = build(&cases["cases"][name]);
        for line in differences(&recorded(tree), &Tree::read(&document).seen()) {
            let known = KNOWN
                .iter()
                .position(|(page, part, _)| page == name && line.contains(part));
            match known {
                Some(index) => used[index] = true,
                None => failures.push(format!("{name}{line}")),
            }
        }
    }
    if only.is_none() {
        for (index, used) in used.iter().enumerate() {
            if !used {
                failures.push(format!("{:?} no longer differs", KNOWN[index]));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} differences:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn editing_host_values_keep_rendered_line_breaks() {
    // Pinned Chromium 147 CDP probe using capture_accessibility_tree_oracle.py:
    // fixtures record plain host text, but not block boundaries or <br>.
    let document = build(&serde_json::json!({"body": [
        ["div", {"id":"blocks", "contenteditable":""},
            ["div", {}, "One"], ["div", {}, "Two", ["br", {}], "Three"], ["div", {}, "Four"]],
        ["div", {"id":"paragraphs", "contenteditable":""}, ["p", {}, "One"], ["p", {}, "Two"]],
        ["div", {"id":"trailing", "contenteditable":""}, "One", ["br", {}], ["br", {}]],
        ["div", {"id":"empty-block", "contenteditable":""},
            "One", ["div", {}, ["br", {}]], ["div", {}, "Two"]],
        ["div", {"id":"empty", "contenteditable":""}],
        ["div", {"id":"lines", "contenteditable":"", "style":"text-transform:uppercase"},
            "one", ["br", {}], ["br", {}], ["span", {"aria-label":"label"}, "two"],
            ["br", {"style":"display:none"}], ["br", {"style":"visibility:hidden"}], "three"],
        ["div", {"id":"table", "contenteditable":""}, "A", ["table", {},
            ["tr", {}, ["td", {}, "B"], ["td", {}, "C"]], ["tr", {}, ["td", {}, "D"]]], "E"],
    ]}));
    let tree = Tree::read(&document);
    for (id, expected) in [
        ("blocks", Some("One\nTwo\nThree\nFour")),
        ("paragraphs", Some("One\n\nTwo")),
        ("trailing", Some("One\n\n")),
        ("empty-block", Some("One\n\n\nTwo")),
        ("empty", None),
        ("lines", Some("ONE\n\nTWOTHREE")),
        ("table", Some("A\nB\tC\nD\nE")),
    ] {
        assert_eq!(tree.by_html_id(id).unwrap().value(), expected, "{id}");
    }
}

#[test]
fn typing_updates_an_editing_hosts_accessibility_value() {
    // The focusable_generics fixture records the initial value. In the
    // pinned Chromium CDP probe, insertText("X") after focus yields "XEdit".
    let document = build(&serde_json::json!({"focus":"typed", "body": [
        ["div", {"id":"typed", "contenteditable":""}, "Edit"]
    ]}));
    let initial = Tree::read(&document);
    assert_eq!(initial.by_html_id("typed").unwrap().value(), Some("Edit"));
    document.dispatch_text_input("X").unwrap();
    let update = document.accessibility_update().unwrap();
    let host = update
        .nodes
        .iter()
        .find(|(_, node)| node.html_id() == Some("typed"))
        .expect("the edited host must be in the incremental update");
    assert_eq!(host.1.value(), Some("XEdit"));
}

#[test]
fn a_password_inside_an_editing_host_stays_masked() {
    // The `inputs` fixture records the masked native value; the CDP probe
    // confirms that a nested password contributes no text to the host value.
    let document = build(&serde_json::json!({"body": [
        ["div", {"id":"host", "contenteditable":""}, "x",
            ["input", {"id":"password", "type":"password", "value":"secret"}], "y"]
    ]}));
    let tree = Tree::read(&document);
    assert_eq!(tree.by_html_id("host").unwrap().value(), Some("xy"));
    assert_eq!(
        tree.by_html_id("password").unwrap().value(),
        Some("\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}")
    );
}
