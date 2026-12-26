//! The `popover` attribute against pinned Chromium 147, from
//! `tests/fidelity/fixtures/popover-v1/chromium-windows.json`, which
//! `tools/qualification/capture_popover_oracle.py` records.
//!
//! The capture's page is built here element by element, and each scenario's
//! script steps are written out in Rust next to its name. The event log
//! (`beforetoggle` and `toggle` with their states, cancelability and
//! source; pointer, mouse, key and `focusin` events), the showing popovers
//! and the focused element must equal the capture's.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::{Document, Element, Error, Event, KeyEventType, Modifiers, MouseButton, MouseEventType};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/popover-v1/chromium-windows.json");

const POPOVERS: &[&str] = &["a", "a-child", "b", "d", "m", "h", "styled", "dlg"];

struct Page {
    document: Document,
    by_id: BTreeMap<&'static str, Element>,
    log: Rc<RefCell<Vec<Value>>>,
    time_ms: f64,
}

fn name_of(element: Option<Element>) -> Value {
    match element {
        None => Value::Null,
        Some(element) => match element.get_attribute("id").unwrap() {
            Some(id) => json!(id),
            None => json!("BODY"),
        },
    }
}

fn record(event: &Event) -> Value {
    let mut entry = vec![json!(event.event_type), name_of(event.target())];
    if event.event_type == "beforetoggle" || event.event_type == "toggle" {
        entry.push(json!(event.old_state));
        entry.push(json!(event.new_state));
        entry.push(json!(event.cancelable()));
        entry.push(name_of(event.source()));
    }
    Value::Array(entry)
}

const BUTTON: &str = "display: block; width: 120px; height: 30px; margin: 0; padding: 0";

impl Page {
    fn new() -> Self {
        let document = Document::new(800, 600).unwrap();
        let body = document.body();
        body.set_attribute("style", "margin: 0; font: 16px/20px sans-serif")
            .unwrap();
        let mut page = Page {
            document,
            by_id: BTreeMap::new(),
            log: Rc::default(),
            time_ms: 0.0,
        };
        let body = page.document.body();
        page.add(
            &body,
            "div",
            "outside",
            &[(
                "style",
                "position: absolute; left: 600px; top: 500px; width: 100px; height: 50px",
            )],
        );
        page.add(
            &body,
            "input",
            "plain-input",
            &[(
                "style",
                "position: absolute; left: 600px; top: 400px; width: 100px",
            )],
        );
        page.add(
            &body,
            "button",
            "opener",
            &[("popovertarget", "a"), ("style", BUTTON)],
        );
        page.add(
            &body,
            "button",
            "hider",
            &[
                ("popovertarget", "a"),
                ("popovertargetaction", "hide"),
                ("style", BUTTON),
            ],
        );
        page.add(
            &body,
            "button",
            "shower",
            &[
                ("popovertarget", "a"),
                ("popovertargetaction", "show"),
                ("style", BUTTON),
            ],
        );
        let form = Element::create(&page.document, "form").unwrap();
        body.append_child(&form).unwrap();
        page.add(
            &form,
            "button",
            "submitter",
            &[("popovertarget", "a"), ("style", BUTTON)],
        );
        let a = page.add(
            &body,
            "div",
            "a",
            &[
                ("popover", ""),
                (
                    "style",
                    "left: 400px; top: 0; margin: 0; width: 200px; height: 100px",
                ),
            ],
        );
        page.add(&a, "input", "a-input", &[("autofocus", "")]);
        page.add(
            &a,
            "div",
            "a-child",
            &[
                ("popover", ""),
                (
                    "style",
                    "left: 250px; top: 0; margin: 0; width: 100px; height: 50px",
                ),
            ],
        );
        page.add(
            &a,
            "button",
            "d-opener",
            &[("popovertarget", "d"), ("style", BUTTON)],
        );
        for (id, value, style) in [
            ("b", "", "left: 0; top: 200px"),
            ("d", "", "left: 300px; top: 200px"),
            ("m", "manual", "left: 0; top: 300px"),
            ("h", "hint", "left: 300px; top: 300px"),
        ] {
            let style = format!("{style}; margin: 0; width: 100px; height: 50px");
            page.add(&body, "div", id, &[("popover", value), ("style", &style)]);
        }
        let u = page.add(&body, "div", "u", &[]);
        let styled = page.add(&u, "span", "styled", &[("popover", "")]);
        styled.set_text("styled text").unwrap();
        page.add(&body, "dialog", "dlg", &[("popover", "")]);
        for id in POPOVERS {
            for kind in ["beforetoggle", "toggle"] {
                let log = page.log.clone();
                page.by_id[id]
                    .on(kind, move |event| log.borrow_mut().push(record(event)))
                    .unwrap();
            }
        }
        for kind in [
            "pointerdown",
            "pointerup",
            "mousedown",
            "mouseup",
            "click",
            "keydown",
            "keyup",
        ] {
            let log = page.log.clone();
            body.on(kind, move |event| log.borrow_mut().push(record(event)))
                .unwrap();
        }
        let log = page.log.clone();
        body.on("focusin", move |event| {
            log.borrow_mut()
                .push(json!(["focusin", name_of(event.target())]))
        })
        .unwrap();
        page.settle();
        page.log.borrow_mut().clear();
        page
    }

    fn add(
        &mut self,
        parent: &Element,
        tag: &str,
        id: &'static str,
        attributes: &[(&str, &str)],
    ) -> Element {
        let element = Element::create(&self.document, tag).unwrap();
        parent.append_child(&element).unwrap();
        element.set_attribute("id", id).unwrap();
        for (name, value) in attributes {
            element.set_attribute(name, value).unwrap();
        }
        self.by_id.insert(id, element.clone());
        element
    }

    fn el(&self, id: &str) -> &Element {
        &self.by_id[id]
    }

    fn push(&self, entry: Value) {
        self.log.borrow_mut().push(entry);
    }

    fn settle(&mut self) {
        self.time_ms += 16.0;
        self.document.begin_frame(self.time_ms).unwrap();
        self.document.update_all().unwrap();
    }

    fn click_at(&mut self, x: f32, y: f32) {
        for kind in [MouseEventType::Down, MouseEventType::Up] {
            self.document
                .dispatch_mouse_event(kind, x, y, MouseButton::Main, Modifiers::NONE)
                .unwrap();
        }
    }

    fn click(&mut self, id: &str) {
        self.document.update_all().unwrap();
        let rect = self.el(id).bounding_rect().unwrap().unwrap();
        self.click_at(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    }

    fn escape(&mut self) {
        for kind in [KeyEventType::Down, KeyEventType::Up] {
            self.document
                .dispatch_key(kind, div::Key::Escape, Modifiers::NONE, false)
                .unwrap();
        }
    }

    fn open_state(&self) -> Value {
        let open: Vec<&str> = POPOVERS
            .iter()
            .copied()
            .filter(|id| self.el(id).is_popover_open().unwrap())
            .collect();
        json!(open)
    }

    fn focused(&self) -> Value {
        match self.document.focused_element().unwrap() {
            None => json!("BODY"),
            focused => name_of(focused),
        }
    }
}

fn error_name(result: Result<(), Error>) -> &'static str {
    match result {
        Ok(()) => "ok",
        Err(Error::InvalidArgument(_)) => "NotSupportedError",
        Err(Error::InvalidState(_)) => "InvalidStateError",
        Err(error) => panic!("unexpected error {error:?}"),
    }
}

/// Run the scenario `name`'s steps, as the capture's script does.
fn run(name: &str, page: &mut Page) {
    match name {
        "show_hide_events" => {
            page.el("a").show_popover(None).unwrap();
            page.settle();
            page.el("a").hide_popover().unwrap();
            page.settle();
        }
        "cancel_show" => {
            let a = page.el("a").clone();
            let used = Rc::new(RefCell::new(false));
            a.on("beforetoggle", move |event| {
                if !used.replace(true) {
                    event.prevent_default();
                }
            })
            .unwrap();
            a.show_popover(None).unwrap();
            page.settle();
        }
        "coalesced_toggle" => {
            page.el("a").show_popover(None).unwrap();
            page.el("a").hide_popover().unwrap();
            page.settle();
        }
        "toggle_api" => {
            let a = page.el("a").clone();
            for force in [None, Some(true), Some(false), Some(false)] {
                let showing = a.toggle_popover(force, None).unwrap();
                page.push(json!(["ret", showing]));
            }
            page.settle();
        }
        "source_option" => {
            let opener = page.el("opener").clone();
            page.el("a").show_popover(Some(&opener)).unwrap();
            page.settle();
        }
        "auto_closes_sibling" => {
            page.el("a").show_popover(None).unwrap();
            page.el("b").show_popover(None).unwrap();
            page.settle();
        }
        "nested_stays" | "escape_topmost" | "light_dismiss_nested" => {
            page.el("a").show_popover(None).unwrap();
            page.el("a-child").show_popover(None).unwrap();
            page.settle();
            match name {
                "escape_topmost" => {
                    page.escape();
                    page.settle();
                    page.escape();
                    page.settle();
                }
                "light_dismiss_nested" => {
                    page.click_at(420.0, 10.0);
                    page.settle();
                }
                _ => {}
            }
        }
        "invoker_nesting" => {
            page.el("a").show_popover(None).unwrap();
            page.settle();
            page.click("d-opener");
            page.settle();
        }
        "light_dismiss_outside" | "light_dismiss_onto_focusable" | "light_dismiss_inside" => {
            page.el("a").show_popover(None).unwrap();
            page.settle();
            match name {
                "light_dismiss_outside" => page.click("outside"),
                "light_dismiss_onto_focusable" => page.click("plain-input"),
                _ => page.click_at(420.0, 10.0),
            }
            page.settle();
        }
        "light_dismiss_cancelled_pointerdown" => {
            page.el("a").show_popover(None).unwrap();
            let body = page.document.body();
            let used = Rc::new(RefCell::new(false));
            body.on("pointerdown", move |event| {
                if !used.replace(true) {
                    event.prevent_default();
                }
            })
            .unwrap();
            page.settle();
            page.click("outside");
            page.settle();
        }
        "manual_survives" => {
            page.el("m").show_popover(None).unwrap();
            page.el("a").show_popover(None).unwrap();
            page.settle();
            page.click("outside");
            page.settle();
            page.escape();
            page.settle();
        }
        "button_toggles_and_focus_returns" => {
            page.click("opener");
            page.settle();
            page.escape();
            page.settle();
        }
        "button_toggle_again" => {
            page.click("opener");
            page.settle();
            page.click("opener");
            page.settle();
        }
        "button_actions" => {
            for id in ["hider", "shower", "shower", "hider"] {
                page.click(id);
                page.settle();
            }
        }
        "submit_button_ignored" => {
            page.click("submitter");
            page.settle();
        }
        "hint_keeps_auto" | "hint_escape" => {
            page.el("a").show_popover(None).unwrap();
            page.el("h").show_popover(None).unwrap();
            page.settle();
            if name == "hint_keeps_auto" {
                page.el("b").show_popover(None).unwrap();
            } else {
                page.escape();
            }
            page.settle();
        }
        "errors" => {
            let detached = || {
                let popover = Element::create(&page.document, "div").unwrap();
                popover.set_attribute("popover", "auto").unwrap();
                popover
            };
            let calls: [(&str, &dyn Fn() -> Result<(), Error>); 6] = [
                ("plain", &|| page.el("u").show_popover(None)),
                ("plain-hide", &|| page.el("u").hide_popover()),
                ("detached", &|| detached().show_popover(None)),
                ("detached-hide", &|| detached().hide_popover()),
                ("twice", &|| {
                    page.el("a").show_popover(None)?;
                    page.el("a").show_popover(None)
                }),
                ("hidden-hide", &|| page.el("b").hide_popover()),
            ];
            // Each result is logged before the next call, as the capture's
            // script does.
            for (name, call) in calls {
                let result = call();
                page.push(json!([name, error_name(result)]));
            }
            page.settle();
        }
        "attribute_change" => {
            let a = page.el("a").clone();
            a.show_popover(None).unwrap();
            page.settle();
            a.set_attribute("popover", "manual").unwrap();
            page.settle();
            a.set_attribute("popover", "auto").unwrap();
            a.show_popover(None).unwrap();
            page.settle();
            a.set_attribute("popover", "").unwrap();
            page.settle();
            a.remove_attribute("popover").unwrap();
            page.settle();
            a.set_attribute("popover", "").unwrap();
        }
        "removal" => {
            let b = page.el("b").clone();
            b.show_popover(None).unwrap();
            page.settle();
            b.detach().unwrap();
            page.settle();
            page.document.body().append_child(&b).unwrap();
        }
        "show_in_beforetoggle_hides_other" => {
            let b = page.el("b").clone();
            let used = Rc::new(RefCell::new(false));
            page.el("a")
                .on("beforetoggle", move |event| {
                    if event.new_state == "open" && !used.replace(true) {
                        b.show_popover(None).unwrap();
                    }
                })
                .unwrap();
            page.el("a").show_popover(None).unwrap();
            page.settle();
        }
        other => panic!("no Rust steps for scenario {other}"),
    }
}

#[test]
fn popover_scenarios_match_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let mut failures = Vec::new();
    for scenario in oracle["scenarios"].as_array().unwrap() {
        let name = scenario[0].as_str().unwrap();
        let expected = &scenario[2];
        let mut page = Page::new();
        run(name, &mut page);
        let actual = json!({
            "log": *page.log.borrow(),
            "open": page.open_state(),
            "focused": page.focused(),
        });
        for key in ["log", "open", "focused"] {
            if actual[key] != expected[key] {
                failures.push(format!(
                    "{name} {key}:\n  div    {}\n  chrome {}",
                    actual[key], expected[key]
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn popover_user_agent_styles_match_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let styles = &oracle["styles"];
    let page = Page::new();
    let styled = page.el("styled");
    use div::typed_style::{Display, Position};
    assert_eq!(styles["hidden"], "none");
    assert_eq!(styled.computed_style().unwrap().display, Display::None);
    styled.show_popover(None).unwrap();
    page.document.update_all().unwrap();
    let shown = styled.computed_style().unwrap();
    assert_eq!(styles["shown"]["display"], "block");
    assert_eq!(shown.display, Display::Block);
    assert_eq!(styles["shown"]["position"], "fixed");
    assert_eq!(shown.position, Position::Fixed);
    // A shrink-to-fit box centred in the viewport by `inset: 0` and
    // `margin: auto`: the capture's rectangle, to the text's width.
    let rect = styled.bounding_rect().unwrap().unwrap();
    let chrome = styles["rect"].as_array().unwrap();
    assert_eq!(f64::from(rect.y), chrome[1].as_f64().unwrap());
    assert_eq!(f64::from(rect.height), chrome[3].as_f64().unwrap());
    assert!(
        (f64::from(rect.x * 2.0 + rect.width) - 800.0).abs() < 0.01,
        "{rect:?}"
    );
    styled.hide_popover().unwrap();
    let dialog = page.el("dlg");
    dialog.show_popover(None).unwrap();
    page.document.update_all().unwrap();
    let style = dialog.computed_style().unwrap();
    assert_eq!(styles["dialog"], json!(["block", "fixed"]));
    assert_eq!(
        (style.display, style.position),
        (Display::Block, Position::Fixed)
    );
}
