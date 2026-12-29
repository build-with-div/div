//! Trusted presses recorded twice with --pointer-gaps at each scale.
use super::*;
use div::{Node, SelectionPoint, SelectionType};

#[path = "mac_middle.rs"]
mod mac_middle;

// The native monospace fonts put the end of the same drag at different
// offsets. Replay each platform with the font it was captured with.
#[cfg(windows)]
const RECORD: &str =
    include_str!("../../../../tests/fidelity/fixtures/scroll-bar-v1/pointer-gaps-windows.json");
#[cfg(not(windows))]
const RECORD: &str =
    include_str!("../../../../tests/fidelity/fixtures/scroll-bar-v1/pointer-gaps-linux.json");

fn point(point: Option<SelectionPoint>) -> Value {
    let Some(SelectionPoint { node, offset }) = point else {
        return Value::Null;
    };
    let name = |element: &Element| {
        element.get_attribute("id").unwrap().unwrap_or_else(|| {
            Node::from(element.clone())
                .node_name()
                .unwrap()
                .to_lowercase()
        })
    };
    match node {
        Node::Element(element) => json!([name(&element), offset]),
        Node::Text(text) => {
            let parent = text.parent().unwrap().unwrap();
            let node = Node::from(text.clone());
            let index = Node::from(parent.clone())
                .child_nodes()
                .unwrap()
                .iter()
                .position(|child| child.is_same_node(&node).unwrap())
                .unwrap();
            json!([
                format!("{}/{index}", name(&parent)),
                text.data().unwrap()[..offset].encode_utf16().count()
            ])
        }
    }
}

#[test]
fn selection_drags() {
    replay(RECORD, false);
}

#[test]
fn middle_button() {
    // Middle-button track jumping is specific to X11. Replay the
    // non-X11 mouse sequence separately from the native-font drags.
    if cfg!(target_os = "macos") {
        replay(mac_middle::WINDOWS, true);
    } else {
        replay(RECORD, true);
    }
}

fn replay(data: &str, middle: bool) {
    let oracle: Value = serde_json::from_str(data).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    let mut failures = Vec::new();
    for scale in ["1", "1.5"] {
        let scenarios = oracle["scales"][scale]["scenarios"].as_object().unwrap();
        let cases: Vec<_> = scenarios
            .iter()
            .filter(|(name, _)| name.starts_with("middle-") == middle)
            .collect();
        assert_eq!(cases.len(), if middle { 5 } else { 10 });
        for (name, scenario) in cases {
            let mut page = Page::new(
                &oracle,
                scenario["page"].as_str().unwrap(),
                "",
                scale.parse().unwrap(),
            );
            // The capture builds the page from a script that is itself the
            // first body child. DOM selection offsets include that node.
            // Div has no script element. A hidden span occupies its slot.
            let script = Element::create(&page.document, "span").unwrap();
            script.set_attribute("style", "display:none").unwrap();
            page.document
                .body()
                .insert_before(&script, page.find("box"))
                .unwrap();
            let expected_steps = if middle && cfg!(target_os = "macos") {
                mac_middle::expectations(&oracle, scale, name)
            } else {
                &scenario["steps"]
            };
            for (index, step) in scenario["steps"].as_array().unwrap().iter().enumerate() {
                page.step(&step["input"]);
                let log = page.log.take();
                let events: Vec<_> = log
                    .iter()
                    .filter(|(ty, _)| ty != "scroll")
                    .map(|(_, text)| text)
                    .collect();
                let scrolled: BTreeSet<_> = log
                    .iter()
                    .filter_map(|(_, text)| text.strip_prefix("scroll "))
                    .collect();
                let sel = page.document.selection();
                let kind = match sel.selection_type().unwrap() {
                    SelectionType::None => "None",
                    SelectionType::Caret => "Caret",
                    SelectionType::Range => "Range",
                };
                let actual = json!({
                    "events": events,
                    "scrolled": scrolled,
                    "focus": page.focused(),
                    "hover": page.last(|e| e.is_hovered().unwrap()),
                    "active": page.last(|e| e.is_active().unwrap()),
                    "selected": sel.text().unwrap(),
                    "selection": {
                        "type": kind,
                        "anchor": point(sel.anchor().unwrap()),
                        "focus": point(sel.focus().unwrap())
                    },
                });
                let mut expected = expected_steps[index].clone();
                // Like text_selection_oracle, compare the element receiving
                // selectstart. Div dispatches events on elements only.
                for event in expected["events"].as_array_mut().unwrap() {
                    if let Some(target) = event.as_str().unwrap().strip_prefix("selectstart ") {
                        *event =
                            json!(format!("selectstart {}", target.split('/').next().unwrap()));
                    }
                }
                let at = format!("{name} {scale} {}", step["input"]);
                let offsets = page.offsets();
                for target in ["box", "page"] {
                    for axis in 0..2 {
                        let want = number(&expected["offsets"][target][axis]);
                        let got = number(&offsets[target][axis]);
                        if want != got {
                            failures.push(format!("{at} {target}[{axis}] {want} vs {got}"));
                        }
                    }
                }
                for (key, value) in actual.as_object().unwrap() {
                    if expected[key] != *value {
                        failures.push(format!("{at} {key} {} vs {value}", expected[key]));
                    }
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{}\n{}",
        oracle["platform"],
        failures.join("\n")
    );
}
