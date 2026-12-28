//! `:focus-visible`: whether the focused element indicates its focus.
//!
//! Selectors 4, §9.4 leaves the decision to user-agent heuristics and lists
//! non-normative suggestions; HTML's `focus()` method (User interaction,
//! "Focus management APIs") lets the `focusVisible` member of `FocusOptions`
//! settle it. This module keeps the one piece of document state the
//! heuristics need, [`FocusModality`]: how the focus last arrived and whether
//! a key went down since. The facts about the focused element come from the
//! caller each time.
//!
//! The rules are the ones pinned Chromium 147 shows in
//! `tests/fidelity/fixtures/focus-visible-matrix-v1/chromium-linux.json`
//! (every focus source by control kind), `focus-options-v1` (the
//! `focusVisible` option) and `state-pseudo-classes-v1` (script focus after a
//! text field was focused by the pointer).

use crate::FocusOrigin;

/// How the focus last arrived, as far as `:focus-visible` cares.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Arrival {
    /// No focus change yet in this document.
    #[default]
    None,
    /// A mouse or touch press.
    Pointer,
    /// Sequential navigation or another key-driven move.
    Keyboard,
    /// Assistive technology moved the focus.
    Accessibility,
    /// Script moved the focus. `shown` is what the heuristics answered for
    /// an element without text input just before that move.
    Script { shown: bool },
}

/// The document's focus modality: how the focus last arrived and whether a
/// key went down since. `Default` is a new document's state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct FocusModality {
    /// How the latest change of the focused element came about.
    arrival: Arrival,
    /// A key went down after that change.
    key_down_since: bool,
}

impl FocusModality {
    /// Record that the focused element changed to another element, and how.
    ///
    /// A script move keeps what the heuristics answered before it
    /// (Selectors 4, §9.4: script focus follows the previous focus). Chromium
    /// follows how that previous focus arrived, not whether the previous
    /// element showed its focus: a button that script focuses after a click
    /// in a textarea does not match (`state-pseudo-classes-v1`, "script focus
    /// after text pointer focus").
    pub(crate) fn note_focus_change(&mut self, origin: FocusOrigin) {
        self.arrival = match origin {
            FocusOrigin::Pointer => Arrival::Pointer,
            FocusOrigin::Keyboard => Arrival::Keyboard,
            FocusOrigin::Accessibility => Arrival::Accessibility,
            FocusOrigin::Script => Arrival::Script {
                shown: self.heuristics_show(),
            },
        };
        self.key_down_since = false;
    }

    /// Record a key press (UI Events, `keydown`). From now on the focused
    /// element shows its focus (Selectors 4, §9.4: keyboard interaction
    /// indicates focus; `focus-visible-matrix-v1`, `click-then-Shift` and
    /// `click-then-a`). Returns whether that changed any answer of
    /// [`Self::matches_focus_visible`].
    pub(crate) fn note_key_down(&mut self) -> bool {
        let before = self.heuristics_show();
        self.key_down_since = true;
        before != self.heuristics_show()
    }

    /// Whether the focused element matches `:focus-visible`.
    ///
    /// - `focus_option`, the `focusVisible` member that the `focus()` call
    ///   which focused the element passed, decides when present (HTML,
    ///   `focus(options)` steps; `focus-options-v1`, the `hidden` and `shown`
    ///   options, also after a key press).
    /// - An element that takes text input always shows its focus (Selectors
    ///   4, §9.4: an element that supports keyboard input indicates focus;
    ///   `focus-visible-matrix-v1`, every text field and the date input after
    ///   a click).
    /// - A `select` or an editing host shows it even after a pointer press
    ///   (`focus-visible-matrix-v1`, `select` and `contenteditable`;
    ///   `editing-host-focus-v1` and `click-focus-v1`).
    /// - Any other element follows how the focus arrived.
    pub(crate) fn matches_focus_visible(
        &self,
        focus_option: Option<bool>,
        takes_text_input: bool,
        visible_after_pointer: bool,
    ) -> bool {
        if let Some(shown) = focus_option {
            return shown;
        }
        takes_text_input || visible_after_pointer || self.heuristics_show()
    }

    /// What the heuristics answer for an element without text input that no
    /// `focusVisible` option covers.
    ///
    /// - A key press since the last focus change shows it (Selectors 4, §9.4).
    /// - Focus by a pointer press does not (Selectors 4, §9.4;
    ///   `focus-visible-matrix-v1`, `click` on a button, link, `tabindex` div
    ///   and checkbox).
    /// - Focus by the keyboard shows it, and so does focus by assistive
    ///   technology, a non-pointing device (Selectors 4, §9.4).
    /// - Focus by script answers as the heuristics did before it (Selectors
    ///   4, §9.4; `focus-visible-matrix-v1`, `moved-from-keyboard` and
    ///   `moved-from-mouse`).
    /// - Before any focus change, a script focus shows it
    ///   (`focus-visible-matrix-v1`, `script` and `script-after-click`, where
    ///   a click on a place that cannot take focus moved nothing).
    fn heuristics_show(&self) -> bool {
        self.key_down_since
            || match self.arrival {
                Arrival::None | Arrival::Keyboard | Arrival::Accessibility => true,
                Arrival::Pointer => false,
                Arrival::Script { shown } => shown,
            }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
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

    /// The facts the engine passes for an element: whether it takes text
    /// input, and whether it shows its focus after a pointer press.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    struct Facts {
        text: bool,
        after_pointer: bool,
    }

    const PLAIN: Facts = Facts {
        text: false,
        after_pointer: false,
    };
    const TEXT: Facts = Facts {
        text: true,
        after_pointer: false,
    };
    const AFTER_POINTER: Facts = Facts {
        text: false,
        after_pointer: true,
    };

    /// The engine's side of one document: the focused element, its facts
    /// and the `focusVisible` option of the call that focused it.
    #[derive(Default)]
    struct Page {
        modality: FocusModality,
        focused: Option<(String, Facts, Option<bool>)>,
    }

    impl Page {
        /// Focus `id` from `origin`, as `Engine::focus_with_origin` does: the
        /// modality hears of a change to another element only.
        fn focus(&mut self, id: &str, facts: Facts, origin: FocusOrigin, option: Option<bool>) {
            if self.focused.as_ref().is_some_and(|(old, ..)| old == id) {
                return;
            }
            self.focused = Some((id.to_owned(), facts, option));
            self.modality.note_focus_change(origin);
        }

        /// Whether `id` has the focus and matches `:focus-visible`.
        fn visible(&self, id: &str) -> bool {
            self.focused
                .as_ref()
                .is_some_and(|(focused, facts, option)| {
                    focused == id
                        && self.modality.matches_focus_visible(
                            *option,
                            facts.text,
                            facts.after_pointer,
                        )
                })
        }

        fn focused_id(&self) -> Option<&str> {
            self.focused.as_ref().map(|(id, ..)| id.as_str())
        }
    }

    #[test]
    fn a_new_document_shows_script_focus_on_any_element() {
        let modality = FocusModality::default();
        assert!(modality.matches_focus_visible(None, false, false));
        assert!(modality.matches_focus_visible(None, true, false));
        assert!(modality.matches_focus_visible(None, false, true));
    }

    #[test]
    fn pointer_focus_hides_the_ring_on_plain_elements_only() {
        let mut modality = FocusModality::default();
        modality.note_focus_change(FocusOrigin::Pointer);
        assert!(!modality.matches_focus_visible(None, false, false));
        assert!(modality.matches_focus_visible(None, true, false));
        assert!(modality.matches_focus_visible(None, false, true));
    }

    #[test]
    fn keyboard_and_assistive_focus_show_the_ring() {
        for origin in [FocusOrigin::Keyboard, FocusOrigin::Accessibility] {
            let mut modality = FocusModality::default();
            modality.note_focus_change(FocusOrigin::Pointer);
            modality.note_focus_change(origin);
            assert!(
                modality.matches_focus_visible(None, false, false),
                "{origin:?}"
            );
        }
    }

    #[test]
    fn script_focus_follows_the_previous_arrival_through_a_chain() {
        let mut modality = FocusModality::default();
        modality.note_focus_change(FocusOrigin::Pointer);
        modality.note_focus_change(FocusOrigin::Script);
        modality.note_focus_change(FocusOrigin::Script);
        assert!(!modality.matches_focus_visible(None, false, false));

        modality.note_focus_change(FocusOrigin::Keyboard);
        modality.note_focus_change(FocusOrigin::Script);
        modality.note_focus_change(FocusOrigin::Script);
        assert!(modality.matches_focus_visible(None, false, false));

        // A key after a pointer focus carries over a script move, and the
        // move after that.
        modality.note_focus_change(FocusOrigin::Pointer);
        assert!(modality.note_key_down());
        modality.note_focus_change(FocusOrigin::Script);
        modality.note_focus_change(FocusOrigin::Script);
        assert!(modality.matches_focus_visible(None, false, false));
    }

    #[test]
    fn a_key_press_reports_a_change_only_when_the_answer_changes() {
        let mut modality = FocusModality::default();
        assert!(!modality.note_key_down(), "a new document already shows it");
        modality.note_focus_change(FocusOrigin::Pointer);
        assert!(modality.note_key_down());
        assert!(!modality.note_key_down(), "a second key changes nothing");
        assert!(modality.matches_focus_visible(None, false, false));
        modality.note_focus_change(FocusOrigin::Keyboard);
        assert!(!modality.note_key_down());
        modality.note_focus_change(FocusOrigin::Pointer);
        assert!(!modality.matches_focus_visible(None, false, false));
        assert!(modality.note_key_down());
    }

    #[test]
    fn the_focus_visible_option_decides_when_given() {
        let mut modality = FocusModality::default();
        modality.note_focus_change(FocusOrigin::Pointer);
        assert!(modality.matches_focus_visible(Some(true), false, false));
        assert!(!modality.matches_focus_visible(Some(false), true, true));
        modality.note_key_down();
        assert!(!modality.matches_focus_visible(Some(false), false, false));
    }

    /// The facts of a target kind of `focus-visible-matrix-v1`: the text
    /// fields, the date input and the textarea take text input; the `select`
    /// and the contenteditable `div` show focus after a pointer press; the
    /// button, link, `tabindex` div and checkbox are plain. The helper is a
    /// `button`.
    fn matrix_facts(target: &str, id: &str) -> Facts {
        if id == "helper" {
            return PLAIN;
        }
        match target {
            "input-text" | "input-email" | "input-number" | "input-password" | "input-search"
            | "input-date" | "textarea" => TEXT,
            "select" | "contenteditable" => AFTER_POINTER,
            "button" | "link" | "tabindex-div" | "checkbox" => PLAIN,
            other => panic!("no facts for target kind `{other}`"),
        }
    }

    /// The lone modifier keys that Chromium ignores (`click-then-Control`,
    /// `-Alt` and `-Meta`): the capture sends them with their own modifier
    /// bit set, and a key held with Control, Alt or Meta does not show the
    /// focus. `note_key_down` takes no key, and its caller notes every key
    /// press, so these cases cannot follow the oracle through this interface;
    /// the report names the gap. Plain targets only: the others show their
    /// focus anyway.
    const MODIFIER_GAP: [&str; 12] = [
        "button/click-then-Control",
        "button/click-then-Alt",
        "button/click-then-Meta",
        "link/click-then-Control",
        "link/click-then-Alt",
        "link/click-then-Meta",
        "tabindex-div/click-then-Control",
        "tabindex-div/click-then-Alt",
        "tabindex-div/click-then-Meta",
        "checkbox/click-then-Control",
        "checkbox/click-then-Alt",
        "checkbox/click-then-Meta",
    ];

    /// Every case of `focus-visible-matrix-v1`, replayed as the engine calls
    /// this module. Each step maps to the inputs of the interface:
    ///
    /// - `["key", name]`: the key goes down, so `note_key_down`; when the
    ///   recorded active element then differs (Tab), a focus change from the
    ///   keyboard. The capture's Tab from the date input stays in its fields,
    ///   which the record shows as no change.
    /// - `["click", id]`: a focus change from the pointer when the recorded
    ///   active element changed; a click on the pad, which cannot take focus,
    ///   changes nothing.
    /// - `["focus"]`: `target.focus()` without options, a script focus change
    ///   when the target was not focused, with no `focusVisible`.
    ///
    /// After each step both recorded answers are compared: the target's and
    /// the active element's `:focus-visible` (the page has the focus).
    #[test]
    fn focus_visible_matrix_follows_chromium() {
        let oracle = oracle("focus-visible-matrix-v1/chromium-linux.json");
        let cases = oracle["cases"].as_array().unwrap();
        assert_eq!(cases.len(), 156);
        let mut failures = Vec::new();
        let mut gap = Vec::new();
        for case in cases {
            let name = case["name"].as_str().unwrap();
            let target = case["target"].as_str().unwrap();
            let steps = case["steps"].as_array().unwrap();
            let states = case["states"].as_array().unwrap();
            assert_eq!(states.len(), steps.len() + 1, "{name}");
            let mut page = Page::default();
            let mut differs = false;
            for (index, state) in states.iter().enumerate() {
                let recorded = state[0].as_str();
                if index > 0 {
                    let step = steps[index - 1].as_array().unwrap();
                    let origin = match step[0].as_str().unwrap() {
                        "key" => {
                            page.modality.note_key_down();
                            FocusOrigin::Keyboard
                        }
                        "click" => FocusOrigin::Pointer,
                        "focus" => FocusOrigin::Script,
                        other => panic!("{name}: unknown step `{other}`"),
                    };
                    if let Some(id) = recorded {
                        page.focus(id, matrix_facts(target, id), origin, None);
                    }
                }
                assert_eq!(page.focused_id(), recorded, "{name}: step {index}");
                let actual = (
                    page.visible("target"),
                    recorded.is_some_and(|id| page.visible(id)),
                );
                let expected = (state[1].as_bool().unwrap(), state[2].as_bool().unwrap());
                if actual != expected {
                    differs = true;
                    if !MODIFIER_GAP.contains(&name) {
                        failures.push(format!(
                            "{name}: step {index}: expected {expected:?}, got {actual:?}"
                        ));
                    }
                }
            }
            if differs {
                gap.push(name);
            } else if MODIFIER_GAP.contains(&name) {
                failures.push(format!("{name}: listed as a gap but follows Chromium"));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
        assert_eq!(gap.len(), MODIFIER_GAP.len(), "{gap:?}");
    }

    /// `focus-options-v1`: `focus()` with and without `focusVisible`, after a
    /// click, after a key, from a `pointerdown` listener, and keys after a
    /// pointer focus. Every element is a `tabindex` div (plain facts). The
    /// mapping:
    ///
    /// - `["click", 260, 95]` presses `#other`, `["click", 260, 15]` and
    ///   `["down", 260, 15]` press `#button` (the page's geometry): a pointer
    ///   focus change when the pressed element was not focused. `up` and
    ///   `watch` change nothing.
    /// - `["focus", id, option]`: a script focus change with the option's
    ///   `focusVisible` member, when `id` was not focused.
    /// - `on-pointerdown…`: the listener focuses its element from script
    ///   during the next `down`, before the press would focus it.
    /// - `["key"]`, `["control"]`, `["letter"]`, `["down"]` alone: a key
    ///   press, sent without modifier bits.
    #[test]
    fn focus_options_follow_chromium() {
        let oracle = oracle("focus-options-v1/chromium-linux.json");
        let options = oracle["options"].as_object().unwrap();
        let option = |name: &str| options[name]["focusVisible"].as_bool();
        let scenarios = oracle["scenarios"].as_object().unwrap();
        assert!(scenarios.len() >= 50, "{} scenarios", scenarios.len());
        let mut failures = Vec::new();
        for (name, scenario) in scenarios {
            let steps = scenario["steps"].as_array().unwrap();
            let states = scenario["states"].as_array().unwrap();
            assert_eq!(states.len(), steps.len(), "{name}");
            let watched = steps
                .iter()
                .find_map(|step| step.get(1).and_then(Value::as_str))
                .unwrap();
            let mut page = Page::default();
            let mut listener: Option<(String, Option<bool>)> = None;
            for (step, state) in steps.iter().zip(states) {
                let step = step.as_array().unwrap();
                let at = |index: usize| step.get(index).and_then(Value::as_f64);
                let pressed = match (at(1), at(2)) {
                    (Some(_), Some(y)) if y > 50.0 => "other",
                    (Some(_), Some(_)) => "button",
                    _ => "",
                };
                match step[0].as_str().unwrap() {
                    "focus" => {
                        let id = step[1].as_str().unwrap();
                        let given = option(step[2].as_str().unwrap());
                        page.focus(id, PLAIN, FocusOrigin::Script, given);
                    }
                    "on-pointerdown" | "on-pointerdown-prevented" => {
                        let given = option(step[2].as_str().unwrap());
                        listener = Some((step[1].as_str().unwrap().to_owned(), given));
                    }
                    "click" | "down" if step.len() == 3 => {
                        if let Some((id, given)) = listener.as_ref().filter(|(id, _)| id == pressed)
                        {
                            page.focus(id, PLAIN, FocusOrigin::Script, *given);
                        }
                        page.focus(pressed, PLAIN, FocusOrigin::Pointer, None);
                    }
                    "up" | "watch" => {}
                    "key" | "control" | "letter" | "down" => {
                        page.modality.note_key_down();
                    }
                    other => panic!("{name}: unknown step `{other}`"),
                }
                let expected = (state[0].as_bool().unwrap(), state[1].as_bool().unwrap());
                let actual = (page.focused_id() == Some(watched), page.visible(watched));
                if actual != expected {
                    failures.push(format!(
                        "{name}: {step:?}: expected {expected:?}, got {actual:?}"
                    ));
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// `state-pseudo-classes-v1` (Windows): one page driven through presses,
    /// Tab, Shift and script focus; the `:focus` record names the focused
    /// element after each step. A step's press, Tab or `focus` that ends on
    /// another focused element is a change from the pointer, the keyboard or
    /// script; every `key` action is a key press first. The text input, the
    /// read-only text input and the textarea take text input; the rest are
    /// plain.
    #[test]
    fn state_pseudo_class_steps_follow_chromium() {
        let oracle = oracle("state-pseudo-classes-v1/chromium-windows.json");
        let text_fields: Vec<&str> = oracle["boxes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|spec| matches!(spec[1].as_str(), Some("input" | "textarea")))
            .filter(|spec| spec[7]["type"].as_str() != Some("checkbox"))
            .map(|spec| spec[0].as_str().unwrap())
            .collect();
        assert_eq!(text_fields, ["text", "readonly", "textarea"]);
        let steps = oracle["steps"].as_array().unwrap();
        assert!(steps.len() >= 20, "{} steps", steps.len());
        let mut page = Page::default();
        let mut failures = Vec::new();
        for step in steps {
            let focused = step["matches"][":focus"].as_array().unwrap();
            let recorded = focused.first().and_then(Value::as_str);
            for action in step["actions"].as_array().unwrap() {
                let origin = match action[0].as_str().unwrap() {
                    "key" => {
                        page.modality.note_key_down();
                        (action[1] == "Tab").then_some(FocusOrigin::Keyboard)
                    }
                    "press" => Some(FocusOrigin::Pointer),
                    "focus" => Some(FocusOrigin::Script),
                    _ => None,
                };
                if let (Some(origin), Some(id)) = (origin, recorded) {
                    let facts = if text_fields.contains(&id) {
                        TEXT
                    } else {
                        PLAIN
                    };
                    page.focus(id, facts, origin, None);
                }
            }
            let expected: Vec<&str> = step["matches"][":focus-visible"]
                .as_array()
                .unwrap()
                .iter()
                .map(|id| id.as_str().unwrap())
                .collect();
            let actual: Vec<&str> = page
                .focused_id()
                .filter(|id| page.visible(id))
                .into_iter()
                .collect();
            if actual != expected {
                failures.push(format!(
                    "{}: expected {expected:?}, got {actual:?}",
                    step["step"]
                ));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// `editing-host-focus-v1`, `click`: each element is clicked on a fresh
    /// page, and the record names what took the focus and whether it shows
    /// it. What took focus is an editing host, except the `tabindex` divs
    /// `before` and `after` (plain) and the text `input` (text input).
    #[test]
    fn clicks_on_editing_hosts_follow_chromium() {
        let oracle = oracle("editing-host-focus-v1/chromium-linux.json");
        let clicks = oracle["click"].as_object().unwrap();
        let mut compared = 0;
        for (name, click) in clicks {
            let Some(record) = click[2].as_array() else {
                continue;
            };
            let id = record[0].as_str().unwrap();
            let facts = match id {
                "before" | "after" => PLAIN,
                "input" => TEXT,
                _ => AFTER_POINTER,
            };
            let mut page = Page::default();
            page.focus(id, facts, FocusOrigin::Pointer, None);
            assert_eq!(page.visible(id), record[1].as_bool().unwrap(), "{name}");
            compared += 1;
        }
        assert!(compared >= 20, "{compared} clicks");
    }
}
