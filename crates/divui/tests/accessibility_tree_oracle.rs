//! What a screen reader is told about small pages, against pinned Chromium
//! 147: roles, names, descriptions, values, states and relations.
//!
//! `support/accessibility_tree.rs` compares the trees. What still differs is
//! listed by name, and a listed difference that goes away fails too.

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
        "focusable_generics",
        "Chromium [\"generic#tab",
        "`contenteditable` makes nothing editable or focusable in Div",
    ),
    (
        "inert_references",
        "describedby: Chromium [\"far\"], Div null",
        "Chromium keeps a relation to a node that is not in the tree, which an adapter can't follow",
    ),
    (
        "inert_references",
        "name: Chromium \"Save \"",
        "Chromium keeps the space before a part that is left out",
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
