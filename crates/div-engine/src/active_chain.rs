//! `:active`: whether an element is being activated, or is a flat-tree
//! ancestor of one, or is the labeled control of a label that matches.
//!
//! Selectors 4, §9.2 defines `:active` and its spread to flat-tree
//! ancestors; HTML, §4.16.3 ("Pseudo-classes", `:active`) says which elements
//! are being activated and adds the labeled control of a matching `label`
//! (HTML, "The `label` element", its labeled control). What pinned Chromium
//! 147 does where the standards leave room is recorded in
//! `tests/fidelity/fixtures/active-matrix-v1/chromium-linux.json`,
//! `active-chain-v1`, `active-chain-removal-v1` and
//! `app-services-v1/window-focus-linux.json`.

use crate::{EngineError, NodeHandle};
use std::collections::HashSet;

/// Whether `element` matches `:active`.
///
/// - The control a held key presses (`key_pressed`) matches, and its
///   ancestors do not: HTML's formal activation state, as Chromium shows it
///   (`active-matrix-v1`, `key/kbutton/Space` and `key/kcheck/Space` match
///   the control alone).
/// - For each pointer that is down, the element its press made active and
///   every ancestor up to the root match (Selectors 4, §9.2: the element
///   being actively pointed at and its flat-tree ancestors;
///   `active-matrix-v1` and `active-chain-v1`). A disabled control
///   matches as any other (`mouse/disabled`, `mouse/fsbutton`).
/// - The labeled control of a `label` in such a chain matches (HTML,
///   §4.16.3; `active-matrix-v1`, `mouse/labeltext`, `mouse/labelcheck`
///   and `mouse/wrapspan`), as does the labeled control of a key-pressed
///   label.
/// - `released`, the button that had the focus when the window lost it,
///   is not made active by a pointer that still holds it; its ancestors
///   still are, and a held key can still press it
///   (`app-services-v1/window-focus-linux.json`, `button_held`).
///
/// The callbacks run only when needed: `path_to_root` once for each distinct
/// pressed element, and not at all when no pointer can make `element` active.
/// Their errors are returned unchanged.
pub(crate) fn is_in_active_chain(
    element: NodeHandle,
    key_pressed: Option<NodeHandle>,
    released: Option<NodeHandle>,
    pressed: impl IntoIterator<Item = NodeHandle>,
    path_to_root: impl FnMut(NodeHandle) -> Result<Vec<NodeHandle>, EngineError>,
    labeled_by_any: impl FnMut(&[NodeHandle]) -> Result<bool, EngineError>,
) -> Result<bool, EngineError> {
    let mut path_to_root = path_to_root;
    let mut labeled_by_any = labeled_by_any;
    if let Some(key) = key_pressed {
        if key == element || labeled_by_any(&[key])? {
            return Ok(true);
        }
    }
    if released == Some(element) {
        return Ok(false);
    }
    // Usually zero or one pointer is down; several pointers may share a
    // pressed element, whose chain is walked once. The set keeps the check
    // constant time per pointer.
    let mut walked: HashSet<NodeHandle> = HashSet::new();
    for start in pressed {
        if !walked.insert(start) {
            continue;
        }
        let chain = path_to_root(start)?;
        if chain.contains(&element) || labeled_by_any(&chain)? {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::cell::Cell;
    use std::path::Path;

    /// The oracle JSON at `relative`, under the repository's fidelity
    /// fixtures.
    fn oracle(relative: &str) -> Value {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fidelity/fixtures")
            .join(relative);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        serde_json::from_str(&text).unwrap()
    }

    /// A page's element tree, as ids with parents, in tree order, and its
    /// labels with their labeled controls. The callbacks count their calls.
    struct Tree {
        ids: Vec<&'static str>,
        parents: Vec<Option<usize>>,
        labels: Vec<(usize, usize)>,
        walks: Cell<usize>,
        label_checks: Cell<usize>,
    }

    impl Tree {
        /// `nodes` lists each element with its parent's id, parents first.
        fn new(nodes: &[(&'static str, Option<&str>)], labels: &[(&str, &str)]) -> Self {
            let ids: Vec<&'static str> = nodes.iter().map(|(id, _)| *id).collect();
            let index = |id: &str| ids.iter().position(|known| *known == id).unwrap();
            let parents = nodes.iter().map(|(_, parent)| parent.map(index)).collect();
            let labels = labels
                .iter()
                .map(|&(label, control)| (index(label), index(control)))
                .collect();
            Self {
                ids,
                parents,
                labels,
                walks: Cell::new(0),
                label_checks: Cell::new(0),
            }
        }

        fn handle(&self, id: &str) -> NodeHandle {
            let index = self.ids.iter().position(|known| *known == id).unwrap();
            NodeHandle {
                document: 0,
                index: index as u32,
                generation: 0,
            }
        }

        fn path(&self, node: NodeHandle) -> Vec<NodeHandle> {
            let mut path = vec![node];
            let mut current = node.index as usize;
            while let Some(parent) = self.parents[current] {
                path.push(NodeHandle {
                    document: 0,
                    index: parent as u32,
                    generation: 0,
                });
                current = parent;
            }
            path
        }

        /// Whether `element` matches with the given state, through the
        /// callbacks the engine passes.
        fn is_active(
            &self,
            element: NodeHandle,
            key: Option<NodeHandle>,
            released: Option<NodeHandle>,
            pressed: &[NodeHandle],
        ) -> bool {
            is_in_active_chain(
                element,
                key,
                released,
                pressed.iter().copied(),
                |node| {
                    self.walks.set(self.walks.get() + 1);
                    Ok(self.path(node))
                },
                |nodes| {
                    self.label_checks.set(self.label_checks.get() + 1);
                    Ok(self.labels.iter().any(|&(label, control)| {
                        control == element.index as usize
                            && nodes.iter().any(|node| node.index as usize == label)
                    }))
                },
            )
            .unwrap()
        }

        /// The ids of the connected elements that match, in tree order.
        fn active(
            &self,
            key: Option<NodeHandle>,
            released: Option<NodeHandle>,
            pressed: &[NodeHandle],
        ) -> Vec<&'static str> {
            (0..self.ids.len())
                .filter(|&index| self.is_connected(index))
                .map(|index| self.ids[index])
                .filter(|id| self.is_active(self.handle(id), key, released, pressed))
                .collect()
        }

        fn is_connected(&self, mut index: usize) -> bool {
            while let Some(parent) = self.parents[index] {
                index = parent;
            }
            index == 0
        }

        /// Take `id` out of the tree, and hand a press inside it to its
        /// former parent, as the engine does on removal.
        fn remove(&mut self, id: &str, pressed: &mut Option<NodeHandle>) {
            let index = self.handle(id).index as usize;
            let parent = self.parents[index];
            if let Some(node) = *pressed {
                if self
                    .path(node)
                    .iter()
                    .any(|step| step.index as usize == index)
                {
                    *pressed = parent.map(|parent| NodeHandle {
                        document: 0,
                        index: parent as u32,
                        generation: 0,
                    });
                }
            }
            self.parents[index] = None;
        }
    }

    fn strings(value: &Value) -> Vec<&str> {
        value
            .as_array()
            .unwrap()
            .iter()
            .map(|id| id.as_str().unwrap())
            .collect()
    }

    /// The page of `active-matrix-v1`, from its `page` markup: `html` and
    /// `body` by tag name, the other elements by id.
    fn matrix_tree() -> Tree {
        Tree::new(
            &[
                ("html", None),
                ("body", Some("html")),
                ("outer", Some("body")),
                ("middle", Some("outer")),
                ("inner", Some("middle")),
                ("links", Some("body")),
                ("link", Some("links")),
                ("link2", Some("links")),
                ("linkspan", Some("link2")),
                ("labels", Some("body")),
                ("labeltext", Some("labels")),
                ("text", Some("labels")),
                ("labelcheck", Some("labels")),
                ("check", Some("labels")),
                ("wrap", Some("labels")),
                ("wrapped", Some("wrap")),
                ("wrapspan", Some("wrap")),
                ("buttons", Some("body")),
                ("enabled", Some("buttons")),
                ("enabledspan", Some("enabled")),
                ("disabled", Some("buttons")),
                ("disabledspan", Some("disabled")),
                ("fieldset", Some("buttons")),
                ("fsbutton", Some("fieldset")),
                ("keys", Some("body")),
                ("kbutton", Some("keys")),
                ("klink", Some("keys")),
                ("kcheck", Some("keys")),
                ("kdiv", Some("keys")),
                ("ktext", Some("keys")),
            ],
            // `label for="text"`, `label for="check"`, and the `label` that
            // wraps its checkbox, whose labeled control is that checkbox.
            &[
                ("labeltext", "text"),
                ("labelcheck", "check"),
                ("wrap", "wrapped"),
            ],
        )
    }

    /// The element a press of `active-matrix-v1` makes active: the element
    /// under the press point. The centre of `#middle` lies in `#inner` (its
    /// 10px padding around a 20px block), and the centre of each button lies
    /// on the `span` of its label text; a press on `#link`'s text presses the
    /// link; `press-at (380, 290)` lands on `html`, since `body` holds only
    /// absolutely positioned boxes and is 0px tall.
    fn matrix_press(step: &[Value]) -> &str {
        match (step[0].as_str().unwrap(), step[1].as_str()) {
            ("press-at", _) => "html",
            (_, Some("middle")) => "inner",
            (_, Some("enabled")) => "enabledspan",
            (_, Some("disabled")) => "disabledspan",
            (_, Some(id)) => id,
            (_, None) => panic!("no press target in {step:?}"),
        }
    }

    /// Every scenario of `active-matrix-v1`. The mapping to the inputs:
    ///
    /// - `press`/`press-at`: the pressed element (see [`matrix_press`]) is
    ///   the one pointer's entry; `release`/`release-at` empties it.
    /// - `focus`: script focus, which changes nothing here.
    /// - `keydown Space` on the focused button or checkbox makes it the
    ///   key-pressed control, as the engine's caller does; Space on a link,
    ///   a `tabindex` div or a text input, and Enter on anything, press
    ///   nothing. `keyup` ends the press.
    #[test]
    fn active_matrix_follows_chromium() {
        let oracle = oracle("active-matrix-v1/chromium-linux.json");
        let cases = oracle["cases"].as_array().unwrap();
        assert_eq!(cases.len(), 25);
        let tree = matrix_tree();
        let mut failures = Vec::new();
        for case in cases {
            let name = case["name"].as_str().unwrap();
            let steps = case["steps"].as_array().unwrap();
            let records = case["active"].as_array().unwrap();
            assert_eq!(records.len(), steps.len() + 1, "{name}");
            let mut pressed: Vec<NodeHandle> = Vec::new();
            let mut key = None;
            let mut focused = None;
            for (index, record) in records.iter().enumerate() {
                if index > 0 {
                    let step = steps[index - 1].as_array().unwrap();
                    match step[0].as_str().unwrap() {
                        "press" | "press-at" => pressed = vec![tree.handle(matrix_press(step))],
                        "release" | "release-at" => pressed.clear(),
                        "focus" => focused = step[1].as_str(),
                        "keydown" => {
                            key = focused
                                .filter(|id| {
                                    step[1] == "Space" && matches!(*id, "kbutton" | "kcheck")
                                })
                                .map(|id| tree.handle(id));
                        }
                        "keyup" => key = None,
                        other => panic!("{name}: unknown step `{other}`"),
                    }
                }
                let actual = tree.active(key, None, &pressed);
                let expected = strings(record);
                if actual != expected {
                    failures.push(format!(
                        "{name}: step {index}: expected {expected:?}, got {actual:?}"
                    ));
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// The page of `active-chain-v1` and `active-chain-removal-v1`.
    fn chain_tree() -> Tree {
        Tree::new(
            &[
                ("html", None),
                ("body", Some("html")),
                ("outer", Some("body")),
                ("middle", Some("outer")),
                ("inner", Some("middle")),
                ("sibling", Some("outer")),
                ("controls", Some("body")),
                ("enabled", Some("controls")),
                ("disabled", Some("controls")),
            ],
            &[],
        )
    }

    /// The deepest connected element of the chain page at (x, y), from the
    /// page's absolute boxes; later siblings paint over earlier ones.
    fn chain_hit(tree: &Tree, x: f64, y: f64) -> NodeHandle {
        // id, and its border box in page coordinates.
        const BOXES: [(&str, [f64; 4]); 7] = [
            ("outer", [0.0, 0.0, 200.0, 100.0]),
            ("middle", [10.0, 10.0, 100.0, 80.0]),
            ("inner", [20.0, 20.0, 40.0, 40.0]),
            ("sibling", [130.0, 10.0, 40.0, 40.0]),
            ("controls", [0.0, 100.0, 200.0, 100.0]),
            ("enabled", [10.0, 110.0, 60.0, 30.0]),
            ("disabled", [100.0, 110.0, 60.0, 30.0]),
        ];
        let mut hit = "html";
        for (id, [left, top, width, height]) in BOXES {
            let index = tree.handle(id).index as usize;
            let inside = x >= left && x < left + width && y >= top && y < top + height;
            if inside && tree.is_connected(index) {
                hit = id;
            }
        }
        tree.handle(hit)
    }

    /// `active-chain-v1`: one page, a press on nested blocks held while the
    /// pointer moves away, then presses on an enabled and a disabled button.
    /// A press makes the hit element the pointer's entry; a move keeps it.
    #[test]
    fn active_chain_follows_chromium() {
        let oracle = oracle("active-chain-v1/chromium-windows.json");
        let tree = chain_tree();
        let mut pressed = Vec::new();
        let mut failures = Vec::new();
        for step in oracle["steps"].as_array().unwrap() {
            for event in step["events"].as_array().unwrap() {
                let (x, y) = (event[1].as_f64().unwrap(), event[2].as_f64().unwrap());
                match event[0].as_str().unwrap() {
                    "press" => pressed = vec![chain_hit(&tree, x, y)],
                    "release" => pressed.clear(),
                    _ => {}
                }
            }
            let actual = tree.active(None, None, &pressed);
            let expected = strings(&step["active"]);
            if actual != expected {
                failures.push(format!(
                    "{}: expected {expected:?}, got {actual:?}",
                    step["step"]
                ));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
        assert_eq!(oracle["steps"].as_array().unwrap().len(), 7);
    }

    /// `active-chain-removal-v1`: removing, moving or hiding the pressed
    /// element or an ancestor while the button is held. The engine hands a
    /// removed press to the removed subtree's former parent (moving an
    /// element is a removal and an insertion); hiding changes nothing. The
    /// detached element is checked too, against `detached_active`.
    #[test]
    fn active_chain_removal_follows_chromium() {
        let oracle = oracle("active-chain-removal-v1/chromium-windows.json");
        let scenarios = oracle["scenarios"].as_array().unwrap();
        assert_eq!(scenarios.len(), 8);
        let mut failures = Vec::new();
        for scenario in scenarios {
            let name = scenario["scenario"].as_str().unwrap();
            let mut tree = chain_tree();
            let mut pressed: Option<NodeHandle> = None;
            let mut detached: Option<&str> = None;
            for step in scenario["steps"].as_array().unwrap() {
                let action = step["step"].as_array().unwrap();
                let at = |index: usize| action[index].as_f64().unwrap();
                match action[0].as_str().unwrap() {
                    "press" => pressed = Some(chain_hit(&tree, at(1), at(2))),
                    "release" => pressed = None,
                    "move" => {}
                    "script" => {
                        let script = action[1].as_str().unwrap();
                        // `detached = document.getElementById('<id>')` names
                        // the element taken out, moved or hidden.
                        let named = ["inner", "middle", "enabled"].into_iter().find(|id| {
                            script.contains(&format!("detached = document.getElementById('{id}')"))
                        });
                        let inserted = script.contains(".append(detached)");
                        if let Some(id) = named {
                            detached = Some(id);
                            if inserted || script.contains("detached.remove()") {
                                tree.remove(id, &mut pressed);
                            }
                        }
                        if inserted {
                            let moved = tree.handle(detached.unwrap()).index as usize;
                            let sibling = tree.handle("sibling").index as usize;
                            tree.parents[moved] = Some(sibling);
                        }
                    }
                    other => panic!("{name}: unknown step `{other}`"),
                }
                let pressed: Vec<NodeHandle> = pressed.into_iter().collect();
                let actual = tree.active(None, None, &pressed);
                let expected = strings(&step["active"]);
                if actual != expected {
                    failures.push(format!(
                        "{name}: {action:?}: expected {expected:?}, got {actual:?}"
                    ));
                }
                if let (Some(id), Some(expected)) = (detached, step["detached_active"].as_bool()) {
                    let actual = tree.is_active(tree.handle(id), None, None, &pressed);
                    if actual != expected {
                        failures.push(format!(
                            "{name}: {action:?}: detached `{id}` expected {expected}, got {actual}"
                        ));
                    }
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// `app-services-v1/window-focus-linux.json`, `button_held` and
    /// `space_held`, on its page `html > body > #box > (#field, #push)`.
    /// The mouse presses `#push`, which takes the focus; when the window
    /// loses the focus `#push` becomes `released` and a held key stops
    /// pressing (`window_focus.rs`); the next press or a release ends it.
    #[test]
    fn a_released_button_leaves_the_chain_but_its_ancestors_stay() {
        let oracle = oracle("app-services-v1/window-focus-linux.json");
        let tree = Tree::new(
            &[
                ("html", None),
                ("body", Some("html")),
                ("box", Some("body")),
                ("field", Some("box")),
                ("push", Some("box")),
            ],
            &[],
        );
        let push = tree.handle("push");
        for scenario in ["button_held", "space_held"] {
            let captured = &oracle["scenarios"][scenario];
            let steps = captured["steps"].as_array().unwrap();
            let records = captured["records"].as_array().unwrap();
            assert_eq!(records.len(), steps.len() + 1, "{scenario}");
            let (mut pressed, mut key, mut released) = (Vec::new(), None, None);
            for (index, record) in records.iter().enumerate() {
                if index > 0 {
                    let step = steps[index - 1].as_array().unwrap();
                    match (
                        step[0].as_str().unwrap(),
                        step.get(1).and_then(Value::as_str),
                    ) {
                        ("mouse", Some("down")) => {
                            pressed = vec![push];
                            released = None;
                        }
                        ("mouse", Some("up")) => pressed.clear(),
                        ("key", Some("keyDown")) => key = Some(push),
                        ("key", Some("keyUp")) => key = None,
                        ("window_blur", _) => {
                            key = None;
                            released = Some(push);
                        }
                        _ => {}
                    }
                }
                let actual = tree.active(key, released, &pressed);
                assert_eq!(actual, strings(&record["active"]), "{scenario}: {index}");
            }
        }
    }

    #[test]
    fn a_held_key_presses_a_released_button() {
        let tree = chain_tree();
        let enabled = tree.handle("enabled");
        assert!(tree.is_active(enabled, Some(enabled), Some(enabled), &[enabled]));
        assert!(!tree.is_active(enabled, None, Some(enabled), &[enabled]));
        assert!(tree.is_active(tree.handle("controls"), None, Some(enabled), &[enabled]));
        assert!(!tree.is_active(tree.handle("controls"), Some(enabled), None, &[]));
    }

    #[test]
    fn every_pointer_contributes_its_chain() {
        let tree = chain_tree();
        let pressed = [tree.handle("inner"), tree.handle("enabled")];
        assert_eq!(
            tree.active(None, None, &pressed),
            ["html", "body", "outer", "middle", "inner", "controls", "enabled"]
        );
    }

    #[test]
    fn the_tree_is_walked_only_when_needed() {
        let tree = chain_tree();
        let inner = tree.handle("inner");
        assert!(!tree.is_active(tree.handle("sibling"), None, None, &[]));
        assert_eq!(tree.walks.get(), 0, "no pointer is down");

        assert!(tree.is_active(inner, Some(inner), None, &[inner]));
        assert_eq!(tree.walks.get(), 0, "the held key answers first");

        assert!(!tree.is_active(inner, None, Some(inner), &[inner]));
        assert_eq!(tree.walks.get(), 0, "a released element is not walked for");

        assert!(tree.is_active(tree.handle("outer"), None, None, &[inner, inner, inner]));
        assert_eq!(tree.walks.get(), 1, "one walk per distinct pressed element");
        assert_eq!(tree.label_checks.get(), 0, "the chain answered first");

        assert!(!tree.is_active(tree.handle("sibling"), None, None, &[inner, inner]));
        assert_eq!(tree.walks.get(), 2);
        assert_eq!(tree.label_checks.get(), 1);
    }

    #[test]
    fn callback_errors_are_returned_unchanged() {
        let tree = chain_tree();
        let inner = tree.handle("inner");
        let walk = is_in_active_chain(
            tree.handle("sibling"),
            None,
            None,
            [inner],
            |_| Err(EngineError::StaleHandle),
            |_| Ok(false),
        );
        assert_eq!(walk, Err(EngineError::StaleHandle));
        let label = is_in_active_chain(
            tree.handle("sibling"),
            None,
            None,
            [inner],
            |node| Ok(tree.path(node)),
            |_| Err(EngineError::WrongDocument),
        );
        assert_eq!(label, Err(EngineError::WrongDocument));
        let key = is_in_active_chain(
            tree.handle("sibling"),
            Some(inner),
            None,
            std::iter::empty(),
            |node| Ok(tree.path(node)),
            |_| Err(EngineError::Cycle),
        );
        assert_eq!(key, Err(EngineError::Cycle));
    }
}
