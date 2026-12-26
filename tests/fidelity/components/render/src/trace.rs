//! Behavior traces: an input script of `tests/fidelity/components/traces.json` run on a
//! trace fixture, with the state of every element with a data-slot after each step.

use div::prelude::*;
use div_components::primitives::Key;
use div_components::Theme;

use crate::fixtures::{popup_trace_fixtures, trace_fixtures};
use crate::mount_page;

pub(crate) type Json = serde_json::Value;

/// Run the trace `trace_id` of the traces file at `path`.
pub(crate) fn trace(path: &str, trace_id: &str) -> Result<Json, Box<dyn std::error::Error>> {
    let traces: Json = serde_json::from_str(&std::fs::read_to_string(path)?)?;
    let strings = |key: &str| -> Vec<String> {
        traces[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|value| value.as_str().map(str::to_owned))
            .collect()
    };
    let (attributes, references) = (strings("attributes"), strings("id_references"));
    let script = traces["traces"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|script| script["id"] == trace_id)
        .ok_or_else(|| format!("no trace {trace_id} in {path}"))?;
    let fixture_id = script["fixture"]
        .as_str()
        .ok_or("the trace has no fixture")?;
    let fixture = trace_fixtures()
        .chain(popup_trace_fixtures())
        .find_map(|(id, fixture)| (*id == fixture_id).then_some(*fixture))
        .ok_or_else(|| format!("no trace fixture {fixture_id}"))?;
    // `scope: "body"` records every slotted element in the body, popups
    // included; by default, those under the fixture root.
    let whole_body = traces["scope"] == "body";
    // `settle_ms`: frames run after each step, past the animations. Without
    // it the primitives spawn no tasks, so updating the document settles it.
    let settle_ms = traces["settle_ms"].as_f64().unwrap_or(0.0);
    let app = mount_page(fixture_id, fixture, true, Theme::LIGHT, 800.0, 600.0, 1.0)?;
    let mut clock = Clock {
        time: 0.0,
        settle_ms,
    };
    clock.settle(app.document())?;
    let mut snapshots = vec![snapshot(
        app.document(),
        whole_body,
        &attributes,
        &references,
    )?];
    for step in script["steps"].as_array().into_iter().flatten() {
        perform(app.document(), whole_body, step)?;
        clock.settle(app.document())?;
        snapshots.push(snapshot(
            app.document(),
            whole_body,
            &attributes,
            &references,
        )?);
    }
    Ok(serde_json::json!({
        "trace": trace_id,
        "fixture": fixture_id,
        "snapshots": snapshots,
    }))
}

/// The page's frame clock while a trace runs.
struct Clock {
    time: f64,
    settle_ms: f64,
}

impl Clock {
    fn settle(&mut self, document: &Document) -> Result<(), Box<dyn std::error::Error>> {
        document.update_all()?;
        let end = self.time + self.settle_ms;
        while self.time < end {
            self.time += 16.0;
            document.begin_frame(self.time)?;
        }
        document.update_all()?;
        Ok(())
    }
}

/// The elements with a `data-slot` under the fixture root (with
/// `whole_body`, in the whole body), in tree order, each named `slot#k`
/// for the k-th with that slot.
pub(crate) fn slotted(
    document: &Document,
    whole_body: bool,
) -> Result<Vec<(String, Element)>, Box<dyn std::error::Error>> {
    let root = if whole_body {
        document.body()
    } else {
        document
            .body()
            .first_child()?
            .ok_or("the fixture root is missing")?
    };
    let mut counts = std::collections::HashMap::<String, usize>::new();
    let mut named = Vec::new();
    let mut stack = vec![root];
    while let Some(element) = stack.pop() {
        if let Some(slot) = element.get_attribute("data-slot")? {
            let count = counts.entry(slot.clone()).or_default();
            named.push((format!("{slot}#{count}"), element.clone()));
            *count += 1;
        }
        let mut children = Vec::new();
        let mut child = element.first_child()?;
        while let Some(next) = child {
            child = next.next_sibling()?;
            children.push(next);
        }
        stack.extend(children.into_iter().rev());
    }
    Ok(named)
}

/// The state of the slotted elements and the focused element. The values
/// of `references` attributes are ids, recorded as the elements' names.
pub(crate) fn snapshot(
    document: &Document,
    whole_body: bool,
    attributes: &[String],
    references: &[String],
) -> Result<Json, Box<dyn std::error::Error>> {
    let named = slotted(document, whole_body)?;
    let mut ids = std::collections::HashMap::new();
    for (name, element) in &named {
        if let Some(id) = element.get_attribute("id")? {
            ids.insert(id, name.clone());
        }
    }
    let mut elements = Vec::new();
    for (name, element) in &named {
        let mut recorded = serde_json::Map::new();
        for attribute in attributes {
            if let Some(value) = element.get_attribute(attribute)? {
                let value = if references.contains(attribute) {
                    value
                        .split_whitespace()
                        .map(|id| ids.get(id).map_or("?", String::as_str))
                        .collect::<Vec<_>>()
                        .join(" ")
                } else {
                    value
                };
                recorded.insert(attribute.clone(), Json::String(value));
            }
        }
        let mut children = 0;
        let mut child = element.first_child()?;
        while let Some(next) = child {
            children += 1;
            child = next.next_sibling()?;
        }
        elements.push(serde_json::json!({
            "name": name,
            "attributes": recorded,
            "children": children,
        }));
    }
    let focused = match document.focused_element()? {
        None => "body".to_owned(),
        Some(focused) if focused.is_same_node(&document.body())? => "body".to_owned(),
        Some(focused) => {
            let mut found = "unnamed".to_owned();
            for (name, element) in &named {
                if element.is_same_node(&focused)? {
                    found = name.clone();
                }
            }
            found
        }
    };
    Ok(serde_json::json!({ "focused": focused, "elements": elements }))
}

/// One step of a trace: `{"press": key, "shift": bool}` presses and
/// releases a key named as `KeyboardEvent.key`; `{"click": name}` clicks
/// the centre of a slotted element, `{"hover": name}` only moves the
/// pointer there, `{"down": name}` also presses the main button and holds
/// it; `{"focus": name}` focuses the element as a script would.
pub(crate) fn perform(
    document: &Document,
    whole_body: bool,
    step: &Json,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(name) = step["press"].as_str() {
        let key = Key::from_text(name).ok_or_else(|| format!("unknown key {name:?}"))?;
        let modifiers = if step["shift"].as_bool() == Some(true) {
            Modifiers::SHIFT
        } else {
            Modifiers::NONE
        };
        let (code, text) = (key.code(), key.text());
        document.dispatch_key_input(KeyEventType::Down, code, text, text, modifiers)?;
        document.dispatch_key_input(KeyEventType::Up, code, text, None, modifiers)?;
        return Ok(());
    }
    let find = |name: &str| -> Result<Element, Box<dyn std::error::Error>> {
        document.update_all()?;
        slotted(document, whole_body)?
            .into_iter()
            .find_map(|(slotted, element)| (slotted == name).then_some(element))
            .ok_or_else(|| format!("no element {name}").into())
    };
    if let Some(name) = step["focus"].as_str() {
        find(name)?.focus()?;
        return Ok(());
    }
    let pointer: [(&str, &[MouseEventType]); 3] = [
        ("hover", &[MouseEventType::Move]),
        ("down", &[MouseEventType::Move, MouseEventType::Down]),
        (
            "click",
            &[
                MouseEventType::Move,
                MouseEventType::Down,
                MouseEventType::Up,
            ],
        ),
    ];
    for (action, kinds) in pointer {
        let Some(name) = step[action].as_str() else {
            continue;
        };
        let rect = find(name)?
            .bounding_rect()?
            .ok_or("the element has no box")?;
        let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        for kind in kinds {
            document.dispatch_mouse_event(*kind, x, y, MouseButton::Main, Modifiers::NONE)?;
        }
        return Ok(());
    }
    Err(format!("unknown step {step}").into())
}
