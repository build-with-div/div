//! Byte comparisons across builds for the existing accessibility page fixtures.
//! Set DIV_REST_BASE to a new directory for the first run. Repeat with
//! DIV_REST_COMPARE pointing to it in the second build. Without either
//! variable, compare two independent documents sharing the preset.

#[allow(dead_code)] // This comparison uses only the fixture builder.
#[path = "support/accessibility_tree.rs"]
mod accessibility_tree;
#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::Element;
use std::fmt::Write;

fn describe(element: &Element, output: &mut String) {
    writeln!(
        output,
        "{:?} {:?}",
        element.client_rects().unwrap(),
        element.computed_style().unwrap()
    )
    .unwrap();
    let mut next = element.first_child().unwrap();
    while let Some(child) = next {
        describe(&child, output);
        next = child.next_sibling().unwrap();
    }
}

#[test]
fn identical_pages() {
    let base = std::env::var_os("DIV_REST_BASE");
    let compare = std::env::var_os("DIV_REST_COMPARE");
    assert!(
        base.is_none() || compare.is_none(),
        "choose only one directory"
    );
    if let Some(dir) = &base {
        std::fs::create_dir(dir).unwrap();
    }
    let cases: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fidelity/fixtures/accessibility-tree-v1/pages-cases.json"
    ))
    .unwrap();
    let cases = cases["cases"].as_object().unwrap();
    for (name, case) in cases {
        let doc = accessibility_tree::build(case);
        let frame = doc.render_to_bitmap().unwrap();
        let mut description = String::new();
        describe(&doc.document_element(), &mut description);
        let Some(dir) = base.as_ref().or(compare.as_ref()) else {
            let second = accessibility_tree::build(case);
            let again = second.render_to_bitmap().unwrap();
            let mut other = String::new();
            describe(&second.document_element(), &mut other);
            assert!(frame == again, "picture of {name}");
            assert!(description == other, "style or layout of {name}");
            continue;
        };
        for (ext, bytes) in [("rgba", frame.pixels()), ("txt", description.as_bytes())] {
            let path = std::path::Path::new(dir).join(format!("{name}.{ext}"));
            if base.is_some() {
                std::fs::write(&path, bytes).unwrap();
            } else {
                let original = std::fs::read(&path).unwrap();
                assert_eq!(bytes.len(), original.len(), "{name}.{ext}");
                assert_eq!(
                    bytes.iter().zip(original).position(|(&a, b)| a != b),
                    None,
                    "{name}.{ext}"
                );
            }
        }
    }
    println!("{} pages", cases.len());
}
