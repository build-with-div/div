//! Rust translations of the `<dialog>` WPT tests that RFC 0015's PR 5 row
//! names, run through `divui`'s public API.
//!
//! Upstream: web-platform-tests as vendored in Chromium at `09d377d9`,
//! 3-Clause BSD License (ledger ids L0184 to L0202 in
//! `licensing/ledger.toml`). Fifteen tests in
//! `html/semantics/interactive-elements/the-dialog-element/` are
//! translated in whole or in part, with parts of the helpers
//! `common/top-layer.js` (`blessTopLayer`),
//! `close-watcher/resources/helpers.js` (`sendEscKey`, `sendCloseRequest`)
//! and `html/interaction/focus/the-autofocus-attribute/resources/utils.js`
//! (`waitUntilStableAutofocusState`). The gate's sixteenth file,
//! `dialog-focusing-steps-inert.html`, has rows in [`LEDGER`] but none of
//! its subtests is translated.
//!
//! Chromium's results are measured, not assumed: on 10 December 2026 the
//! components lane ran the 16 files once in the pinned Chrome 147
//! (`147.0.7727.50`), headless, in a loopback-only network namespace, with
//! WPT's `testharness.js` and the lane's own test driver and reporter
//! (RFC 0015's amendment of that date has the kit and its hashes). Each
//! row records that result as [`Chromium`].
//!
//! [`LEDGER`] has one row per upstream subtest. A row is translated, with
//! the test below that runs it, or not translated, with the reason. A
//! translated subtest keeps every assertion except the ones its row names,
//! which have no `divui` surface; nothing is replaced by a near
//! equivalent. Where Chromium fails an assertion and Div gives Chromium's
//! result, the test asserts that result there instead
//! ([`Row::FailsAsChromium`]).
//!
//! How the pages map onto `divui`:
//!
//! - Pages use `StylePreset::BROWSER`, the browser's default style that WPT
//!   assumes, including the body's 8px margin.
//! - Each subtest builds its page from the upstream markup. Subtests that
//!   share one upstream page and depend on each other's state run on one
//!   page, in the upstream order.
//! - `divui`'s root is the page's `body`: it creates no `html` element and
//!   has no node above the root. A listener on `document` is a listener on
//!   the root, except where a page tells `document` and `body` apart; that
//!   page builds its own `body` element under the root.
//! - `test_driver.click` and test-driver pointer actions are a press and
//!   release of the main button at the element's centre; `send_keys` is a
//!   key press to the focused element, as WebDriver sends it to the
//!   active element of a page whose target cannot take focus.
//! - A queued event or timer runs in the next rendered frame
//!   (`Document::begin_frame`, 1000/60 ms apart). Every wait gives up after
//!   10 s of frames, WPT's default timeout.
//! - Script values passed to `returnValue` and `close()` are converted as
//!   WebIDL converts them to `DOMString` (`null` to `"null"`, `7` to
//!   `"7"`); `close(undefined)` is `close(None)`.

use div::typed_style::Display;
use div::{
    Document, Element, EngineError, Error, Key, KeyEventType, Modifiers, MouseButton,
    MouseEventType, StylePreset,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// WPT's default viewport.
const VIEWPORT: (i32, i32) = (800, 600);
const FRAME_MS: f64 = 1000.0 / 60.0;
/// 10 s of frames.
const MAX_FRAMES: u32 = 600;

/// What became of one upstream subtest.
#[derive(Clone, Copy, Debug)]
enum Row {
    /// Run by the named test with every assertion.
    Translated(&'static str),
    /// Run by the named test; the named assertions have no `divui` surface.
    Partial(&'static str, &'static str),
    /// Run by the named test, which reaches a point where Div's result
    /// differs from Chromium's, for the reason given. The test checks that
    /// it still differs there and stops, as the upstream subtest stops at
    /// its first failed assertion.
    Fails(&'static str, &'static str),
    /// Run by the named test up to the assertion Chromium fails (the row's
    /// [`Chromium::Fails`]). Div gives Chromium's result there, so the test
    /// asserts that result in place of the upstream one and stops.
    FailsAsChromium(&'static str),
    /// Not run, for the reason given.
    NotTranslated(&'static str),
}

/// Chromium 147's result for one upstream subtest, from the black-box run
/// described in the module docs.
#[derive(Clone, Copy, Debug)]
enum Chromium {
    /// Passed, with no input from the run's own test driver.
    Passes,
    /// Failed, at the point given. Div's target is Chrome's default
    /// behaviour, not the test's expectation, so where Div passes such a
    /// row it differs from Chromium and the row is a [`Row::Fails`]; where
    /// Div fails it as Chromium does, the row is a [`Row::FailsAsChromium`].
    Fails(&'static str),
    /// Passed, but with input from the run's own test driver (a click,
    /// `bless`, Escape or pointer actions, in the subtest or its setup), so
    /// the pass is not counted as Chromium's on its own.
    DriverDependent,
}

const CHROMIUM_D10_NOT_ON_TOP: &str = "after `d10`'s `open` attribute is removed and \
     `d10.showModal()` runs again, `elementFromPoint` still finds `d11`, where the test expects \
     `d10`; Div finds `d11` too, because the dialog keeps its place in the top layer";
const CHROMIUM_INERT_SHOW_FOCUS: &str = "`show()` on an `inert` dialog moves focus to `body`, \
     where the test expects focus to stay on `#outer-input`";

const DIALOG_SHORT_BOX: &str = "`blessTopLayer` clicks an empty `<button>` added to the dialog \
     after its `<p>`. Div gives an open `<dialog>` whose block child is followed by inline \
     content a box too short to hold that content (the dialog is 89px tall here; the button \
     starts 9px below it), so the click lands outside the dialog, on inert content, and the \
     page gets no user activation. Owner: engine (the open dialog's block size)";

/// The test `test` reached the point its [`Row::Fails`] row records.
fn recorded_failure(test: &str) {
    assert!(
        LEDGER
            .iter()
            .any(|(_, _, row, _)| matches!(row, Row::Fails(name, _) if *name == test)),
        "{test} differs from Chromium without a recorded failure"
    );
}

/// The end of a test that has a failure path: it passed.
fn passed(test: &str) {
    assert!(
        !LEDGER.iter().any(|(_, _, row, _)| matches!(
            row,
            Row::Fails(name, _) | Row::FailsAsChromium(name) if *name == test
        )),
        "{test} passes now; update its ledger row"
    );
}

/// The point where Chromium fails the upstream assertion, in the test of a
/// [`Row::FailsAsChromium`] row: Div's result there must be Chromium's.
fn fails_as_chromium(test: &str, div: &str, chromium: &str) {
    assert!(
        LEDGER
            .iter()
            .any(|(_, _, row, _)| matches!(row, Row::FailsAsChromium(name) if *name == test)),
        "{test} has no FailsAsChromium row"
    );
    assert_eq!(
        div, chromium,
        "{test}: Div no longer gives Chromium's result here; update its ledger row"
    );
}

const INERT_ATTRIBUTE: &str = "the `inert` attribute: divui and the engine make content inert \
     only under a modal dialog";
const SHADOW_DOM: &str = "shadow DOM (`attachShadow`, `ShadowRoot.activeElement`): divui has none";
const NO_HTML_ELEMENT: &str = "`document.documentElement`: divui's root is the page's body; it \
     creates no `html` element";

/// One row per upstream subtest: `(file, subtest name, Div, Chromium)`.
const LEDGER: &[(&str, &str, Row, Chromium)] = &[
    (
        "dialog-showModal.html",
        "dialog element: showModal()",
        Row::Translated("show_modal_opens_and_focuses"),
        Chromium::Passes,
    ),
    (
        "dialog-showModal.html",
        "showModal() on a <dialog> that already has an open attribute throws an InvalidStateError exception",
        Row::Translated("show_modal_on_open_dialog_throws"),
        Chromium::Passes,
    ),
    (
        "dialog-showModal.html",
        "showModal() on a <dialog> after initial showModal() and removing the open attribute",
        Row::Translated("show_modal_after_removing_open"),
        Chromium::Passes,
    ),
    (
        "dialog-showModal.html",
        "showModal() on a <dialog> not in a Document throws an InvalidStateError exception",
        Row::Translated("show_modal_disconnected_throws"),
        Chromium::Passes,
    ),
    (
        "dialog-showModal.html",
        "when opening multiple dialogs, only the newest one is non-inert",
        Row::Translated("show_modal_several_dialogs"),
        Chromium::Passes,
    ),
    (
        "dialog-showModal.html",
        "opening dialog without focusable children",
        Row::Translated("show_modal_focuses_dialog_without_focusable_children"),
        Chromium::Passes,
    ),
    (
        "dialog-showModal.html",
        "opening dialog with multiple focusable children",
        Row::Translated("show_modal_focuses_first_focusable_child"),
        Chromium::Passes,
    ),
    (
        "dialog-showModal.html",
        "opening dialog with multiple focusable children, one having the autofocus attribute",
        Row::Translated("show_modal_focuses_autofocus_child"),
        Chromium::Passes,
    ),
    (
        "dialog-showModal.html",
        "when opening multiple dialogs, the most recently opened is rendered on top",
        Row::FailsAsChromium("show_modal_most_recent_is_on_top"),
        Chromium::Fails(CHROMIUM_D10_NOT_ON_TOP),
    ),
    (
        "dialog-showModal.html",
        "When the document is not attached to any pages, showModal() should throw.",
        Row::Partial(
            "show_modal_removed_dialog_throws",
            "the second half, which moves the dialog into a document from \
             `document.implementation.createHTMLDocument()`: divui has one document per page",
        ),
        Chromium::Passes,
    ),
    (
        "dialog-close.html",
        "close() on a <dialog> that doesn't have an open attribute aborts the steps",
        Row::Translated("close_on_closed_dialog_does_nothing"),
        Chromium::Passes,
    ),
    (
        "dialog-close.html",
        "close() removes the open attribute and set the returnValue to the first argument",
        Row::Translated("close_sets_return_value"),
        Chromium::Passes,
    ),
    (
        "dialog-close.html",
        "close() without argument removes the open attribute and there's no returnValue",
        Row::Translated("close_without_argument_keeps_return_value"),
        Chromium::Passes,
    ),
    (
        "dialog-close.html",
        "close() fires a close event",
        Row::Partial(
            "close_fires_a_queued_close_event",
            "`isTrusted`: divui's events have no such field",
        ),
        Chromium::Passes,
    ),
    (
        "dialog-close.html",
        "close() should set the returnValue IDL attribute but not the JS property",
        Row::NotTranslated(
            "it redefines `returnValue` with `Object.defineProperty`; divui has no JavaScript \
             object model",
        ),
        Chromium::Passes,
    ),
    (
        "dialog-close-event.html",
        "Test that dialog receives a close event upon closing.",
        Row::Translated("close_event_is_queued_and_does_not_bubble"),
        Chromium::Passes,
    ),
    (
        "dialog-cancel-events.html",
        "Test cancel event is fired when the dialog is closed by user close requests",
        Row::Fails(
            "escape_fires_cancel_then_close",
            DIALOG_SHORT_BOX,
        ),
        Chromium::DriverDependent,
    ),
    (
        "dialog-cancel-preventDefault.html",
        "Test cancel event with preventDefault on cancel event for dialog element",
        Row::Fails("cancel_prevent_default_keeps_dialog_open", DIALOG_SHORT_BOX),
        Chromium::DriverDependent,
    ),
    (
        "dialog-canceling.html",
        "Modal dialogs should close when the escape key is pressed.",
        Row::Translated("escape_closes_the_topmost_modal_dialog"),
        Chromium::DriverDependent,
    ),
    (
        "dialog-return-value.html",
        "Tests dialog.returnValue is settable and returns the last value set.",
        Row::Translated("return_value_is_the_last_value_set"),
        Chromium::Passes,
    ),
    (
        "dialog-focusing-steps-disconnected.html",
        "dialog.show(): focusing steps should not change focus on disconnected <dialog>",
        Row::Translated("show_on_disconnected_dialog_keeps_focus"),
        Chromium::Passes,
    ),
    (
        "dialog-focusing-steps-disconnected.html",
        "dialog.showModal() should throw on disconnected <dialog>",
        Row::Translated("show_modal_on_created_dialog_throws"),
        Chromium::Passes,
    ),
    (
        "dialog-focusing-steps-inert.html",
        "dialog.show(): focusing steps should not change focus when dialog is inert",
        Row::NotTranslated(INERT_ATTRIBUTE),
        Chromium::Fails(CHROMIUM_INERT_SHOW_FOCUS),
    ),
    (
        "dialog-focusing-steps-inert.html",
        "dialog.showModal(): focusing steps should apply focus fixup rule when dialog is inert",
        Row::NotTranslated(INERT_ATTRIBUTE),
        Chromium::Passes,
    ),
    (
        "dialog-focusing-steps-prevent-autofocus.html",
        "After showing a dialog, non-dialog autofocus processing won't work.",
        Row::Translated("autofocus_after_dialog_is_skipped"),
        Chromium::Passes,
    ),
    (
        "focus-after-close.html",
        "Focus should be moved to the previously focused element (Simple dialog usage)",
        Row::Translated("close_restores_focus"),
        Chromium::Passes,
    ),
    (
        "focus-after-close.html",
        "Focus should be moved to the previously focused element (Complex dialog usage)",
        Row::Translated("close_restores_focus_after_clicks_in_the_dialog"),
        Chromium::DriverDependent,
    ),
    (
        "focus-after-close.html",
        "Focus should be moved to the previously focused element even if it has moved in between show/close",
        Row::Translated("close_restores_focus_to_a_moved_element"),
        Chromium::Passes,
    ),
    (
        "focus-after-close.html",
        "Focus should be moved to the previously focused element even if it has moved to shadow DOM root in between show/close",
        Row::NotTranslated(SHADOW_DOM),
        Chromium::Passes,
    ),
    (
        "focus-after-close.html",
        "Focus should be moved to the body if the previously focused element is removed",
        Row::Translated("removing_the_restored_element_blurs_it"),
        Chromium::Passes,
    ),
    (
        "focus-after-close.html",
        "Focus should be moved to the shadow DOM host if the previouly focused element is a shadow DOM node",
        Row::NotTranslated(SHADOW_DOM),
        Chromium::Passes,
    ),
    (
        "focus-after-close.html",
        "Focus should not scroll if the previously focused element is outside the viewport",
        Row::NotTranslated(
            "the viewport's scroll position (`window.scrollTo`, `documentElement.scrollTop`, the \
             document's `scroll` event): divui's root has no viewport scroller",
        ),
        Chromium::Passes,
    ),
    (
        "modal-dialog-ancestor-is-inert.html",
        "Test that ancestors of modal dialog are inert.",
        Row::Fails(
            "ancestors_of_a_modal_dialog_are_inert",
            "a click on the modal dialog's inert ancestor reaches no listener in Div; Chromium \
             delivers it to `document`",
        ),
        Chromium::DriverDependent,
    ),
    (
        "remove-dialog-should-unblock-document.html",
        "Test that removing dialog unblocks the document.",
        Row::Translated("removing_the_dialog_unblocks_the_document"),
        Chromium::DriverDependent,
    ),
    (
        "closed-dialog-does-not-block-mouse-events.html",
        "Ensure that closed dialogs do not block mouse events. To test manually, click the red box. The test succeeds if the red box turns green.",
        Row::Translated("closed_dialog_does_not_block_clicks"),
        Chromium::DriverDependent,
    ),
    (
        "non-modal-dialog-does-not-block-mouse-events.html",
        "Ensure that non-modal dialogs do not block mouse events.",
        Row::Translated("non_modal_dialog_does_not_block_clicks"),
        Chromium::DriverDependent,
    ),
    (
        "inert-node-is-unfocusable.html",
        "#html is not  focusable",
        Row::NotTranslated(NO_HTML_ELEMENT),
        Chromium::DriverDependent,
    ),
    (
        "inert-node-is-unfocusable.html",
        "#body is not  focusable",
        Row::Translated("inert_nodes_are_unfocusable"),
        Chromium::DriverDependent,
    ),
    (
        "inert-node-is-unfocusable.html",
        "#top-dialog is  focusable",
        Row::Translated("inert_nodes_are_unfocusable"),
        Chromium::DriverDependent,
    ),
    (
        "inert-node-is-unfocusable.html",
        "#top-dialog-button is  focusable",
        Row::Translated("inert_nodes_are_unfocusable"),
        Chromium::DriverDependent,
    ),
    (
        "inert-node-is-unfocusable.html",
        "#bottom-dialog is not  focusable",
        Row::Translated("inert_nodes_are_unfocusable"),
        Chromium::DriverDependent,
    ),
    (
        "inert-node-is-unfocusable.html",
        "#bottom-dialog-button is not  focusable",
        Row::Translated("inert_nodes_are_unfocusable"),
        Chromium::DriverDependent,
    ),
    (
        "inert-node-is-unfocusable.html",
        "#container is not  focusable",
        Row::Translated("inert_nodes_are_unfocusable"),
        Chromium::DriverDependent,
    ),
    (
        "inert-node-is-unfocusable.html",
        "#text is not  focusable",
        Row::Translated("inert_nodes_are_unfocusable"),
        Chromium::DriverDependent,
    ),
    (
        "inert-node-is-unfocusable.html",
        "#datetime is not  focusable",
        Row::Translated("inert_nodes_are_unfocusable"),
        Chromium::DriverDependent,
    ),
    (
        "inert-node-is-unfocusable.html",
        "#color is not  focusable",
        Row::Translated("inert_nodes_are_unfocusable"),
        Chromium::DriverDependent,
    ),
    (
        "inert-node-is-unfocusable.html",
        "#select is not  focusable",
        Row::Translated("inert_nodes_are_unfocusable"),
        Chromium::DriverDependent,
    ),
    (
        "inert-node-is-unfocusable.html",
        "#optgroup is not  focusable",
        Row::Translated("inert_nodes_are_unfocusable"),
        Chromium::DriverDependent,
    ),
    (
        "inert-node-is-unfocusable.html",
        "#option is not  focusable",
        Row::Translated("inert_nodes_are_unfocusable"),
        Chromium::DriverDependent,
    ),
    (
        "inert-node-is-unfocusable.html",
        "#contenteditable-div is not  focusable",
        Row::Translated("inert_nodes_are_unfocusable"),
        Chromium::DriverDependent,
    ),
    (
        "inert-node-is-unfocusable.html",
        "#tabindex-span is not  focusable",
        Row::Translated("inert_nodes_are_unfocusable"),
        Chromium::DriverDependent,
    ),
];

/// The files RFC 0015's PR 5 row names.
const GATE_FILES: &[&str] = &[
    "dialog-showModal.html",
    "dialog-close.html",
    "dialog-close-event.html",
    "dialog-cancel-events.html",
    "dialog-cancel-preventDefault.html",
    "dialog-canceling.html",
    "dialog-return-value.html",
    "dialog-focusing-steps-disconnected.html",
    "dialog-focusing-steps-inert.html",
    "dialog-focusing-steps-prevent-autofocus.html",
    "focus-after-close.html",
    "modal-dialog-ancestor-is-inert.html",
    "remove-dialog-should-unblock-document.html",
    "closed-dialog-does-not-block-mouse-events.html",
    "non-modal-dialog-does-not-block-mouse-events.html",
    "inert-node-is-unfocusable.html",
];

#[test]
fn the_ledger_covers_every_gate_file() {
    for file in GATE_FILES {
        assert!(
            LEDGER.iter().any(|(row_file, _, _, _)| row_file == file),
            "{file} has no row"
        );
    }
    for (file, name, row, chromium) in LEDGER {
        assert!(GATE_FILES.contains(file), "{file} is not a gate file");
        let (test, reason) = match *row {
            Row::Translated(test) => (Some(test), None),
            Row::FailsAsChromium(test) => {
                assert!(
                    matches!(chromium, Chromium::Fails(_)),
                    "{file}: {name} fails as Chromium does, but Chromium passes it"
                );
                (Some(test), None)
            }
            Row::Partial(test, reason) | Row::Fails(test, reason) => (Some(test), Some(reason)),
            Row::NotTranslated(reason) => (None, Some(reason)),
        };
        if let Some(test) = test {
            assert!(
                !test.is_empty() && test.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'),
                "{file}: {name} names a test function, not {test:?}"
            );
        }
        if let Some(reason) = reason {
            assert!(!reason.is_empty(), "{file}: {name} needs a reason");
        }
        if let Chromium::Fails(reason) = chromium {
            assert!(
                !reason.is_empty(),
                "{file}: {name} needs Chromium's failure"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// The page and its harness.

struct Page {
    document: Document,
    body: Element,
    time_ms: f64,
}

impl Page {
    fn new() -> Self {
        let document = Document::new(VIEWPORT.0, VIEWPORT.1).unwrap();
        // WPT assumes a browser's default style.
        document.set_style_preset(StylePreset::BROWSER).unwrap();
        let body = document.body();
        Page {
            document,
            body,
            time_ms: 0.0,
        }
    }

    /// A new element with `id` (when not empty), appended to `parent`.
    fn add(&self, parent: &Element, tag: &str, id: &str) -> Element {
        let element = self.create(tag, id);
        parent.append_child(&element).unwrap();
        element
    }

    fn create(&self, tag: &str, id: &str) -> Element {
        let element = Element::create(&self.document, tag).unwrap();
        if !id.is_empty() {
            element.set_attribute("id", id).unwrap();
        }
        element
    }

    /// `<dialog id><p>foobar</p><button id>OK</button></dialog>`.
    fn dialog_with_button(&self, id: &str, button_id: &str) -> Element {
        let dialog = self.add(&self.body, "dialog", id);
        self.add(&dialog, "p", "").set_text("foobar").unwrap();
        self.add(&dialog, "button", button_id)
            .set_text("OK")
            .unwrap();
        dialog
    }

    /// One rendered frame: queued events and timers run.
    fn frame(&mut self) {
        self.time_ms += FRAME_MS;
        self.document.begin_frame(self.time_ms).unwrap();
    }

    /// Frames until `done` holds, at most [`MAX_FRAMES`].
    fn frames_until(&mut self, done: impl Fn() -> bool) -> bool {
        for _ in 0..MAX_FRAMES {
            if done() {
                return true;
            }
            self.frame();
        }
        done()
    }

    fn click_at(&self, x: f32, y: f32) {
        for kind in [MouseEventType::Down, MouseEventType::Up] {
            self.document
                .dispatch_mouse_event(kind, x, y, MouseButton::Main, Modifiers::NONE)
                .unwrap();
        }
    }

    /// `test_driver.click(element)`: a click at the centre of its box.
    fn click(&self, element: &Element) {
        let rect = element
            .bounding_rect()
            .unwrap()
            .expect("the clicked element has a box");
        self.click_at(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    }

    /// `test_driver.bless()`: a click on a button added to the body.
    /// Returns whether the click reached the button.
    fn bless(&self) -> bool {
        self.bless_in(&self.body)
    }

    /// `blessTopLayer(element)`: a click on a button added to the element
    /// at the top of the top layer, then removed. Returns whether the click
    /// reached the button; upstream, a click that never arrives times the
    /// test out.
    fn bless_in(&self, parent: &Element) -> bool {
        let button = self.add(parent, "button", "");
        let clicked = flag_on(&button, "click");
        if let Some(rect) = button.bounding_rect().unwrap() {
            self.click_at(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        }
        button.detach().unwrap();
        clicked.get()
    }

    /// `sendEscKey()` and `sendCloseRequest()`.
    fn escape(&self) {
        for kind in [KeyEventType::Down, KeyEventType::Up] {
            self.document
                .dispatch_key(kind, Key::Escape, Modifiers::NONE, false)
                .unwrap();
        }
    }

    /// `document.activeElement`'s id; `body` when nothing has focus.
    fn active(&self) -> String {
        match self.document.focused_element().unwrap() {
            Some(element) => id_of(&element),
            None => "body".to_owned(),
        }
    }
}

fn id_of(element: &Element) -> String {
    element.get_attribute("id").unwrap().unwrap_or_default()
}

fn is_open(dialog: &Element) -> bool {
    dialog.get_attribute("open").unwrap().is_some()
}

fn assert_invalid_state(result: Result<(), Error>, what: &str) {
    match result {
        Err(Error::InvalidState(_)) => {}
        other => panic!("{what}: expected InvalidStateError, got {other:?}"),
    }
}

/// `element.focus()`: an element that cannot take focus ignores the call.
fn focus(element: &Element) {
    match element.focus() {
        Ok(()) | Err(Error::Engine(EngineError::NotFocusable)) => {}
        Err(error) => panic!("focus #{}: {error}", id_of(element)),
    }
}

/// A flag set by a listener for `event_type` on `element`.
fn flag_on(element: &Element, event_type: &str) -> Rc<Cell<bool>> {
    let flag = Rc::new(Cell::new(false));
    let seen = flag.clone();
    element.on(event_type, move |_| seen.set(true)).unwrap();
    flag
}

/// Failures recorded inside listeners, checked once the test returns to
/// its own code.
#[derive(Clone, Default)]
struct Failures(Rc<RefCell<Vec<String>>>);

impl Failures {
    fn check(&self, ok: bool, message: impl Into<String>) {
        if !ok {
            self.0.borrow_mut().push(message.into());
        }
    }

    fn assert_none(&self) {
        let failures = self.0.borrow();
        assert!(failures.is_empty(), "{failures:#?}");
    }
}

// ---------------------------------------------------------------------------
// dialog-showModal.html

/// The upstream page: `#log`, `#b0`, then `d1` to `d11`.
fn show_modal_page() -> Page {
    let page = Page::new();
    page.add(&page.body, "div", "log");
    page.add(&page.body, "button", "b0").set_text("OK").unwrap();
    page.dialog_with_button("d1", "b1");
    page.dialog_with_button("d2", "")
        .set_attribute("open", "")
        .unwrap();
    page.dialog_with_button("d3", "b3");
    page.dialog_with_button("d4", "b4");
    page.dialog_with_button("d5", "b5");
    page.add(&page.body, "dialog", "d6");
    for (dialog, first, second, autofocus, button) in [
        ("d7", "i71", "i72", false, "b7"),
        ("d8", "i81", "i82", true, "b8"),
    ] {
        let dialog = page.add(&page.body, "dialog", dialog);
        for id in [first, second] {
            let input = page.add(&dialog, "input", id);
            input.set_attribute("value", "foobar").unwrap();
            if autofocus && id == second {
                input.set_attribute("autofocus", "").unwrap();
            }
        }
        page.add(&dialog, "button", button).set_text("OK").unwrap();
    }
    for id in ["d9", "d10", "d11"] {
        page.add(&page.body, "dialog", id);
    }
    page
}

fn by_id(page: &Page, id: &str) -> Element {
    fn find(element: &Element, id: &str) -> Option<Element> {
        if element.get_attribute("id").unwrap().as_deref() == Some(id) {
            return Some(element.clone());
        }
        let mut child = element.first_child().unwrap();
        while let Some(node) = child {
            if let Some(found) = find(&node, id) {
                return Some(found);
            }
            child = node.next_sibling().unwrap();
        }
        None
    }
    find(&page.body, id).unwrap_or_else(|| panic!("#{id} is on the page"))
}

#[test]
fn show_modal_opens_and_focuses() {
    let page = show_modal_page();
    let d1 = by_id(&page, "d1");
    assert!(!is_open(&d1));
    assert_eq!(d1.get_attribute("open").unwrap(), None);
    assert_eq!(d1.computed_style().unwrap().display, Display::None);
    d1.show_modal().unwrap();
    assert!(is_open(&d1));
    assert_eq!(d1.get_attribute("open").unwrap().as_deref(), Some(""));
    assert_eq!(d1.computed_style().unwrap().display, Display::Block);
    assert_eq!(page.active(), "b1");
}

#[test]
fn show_modal_on_open_dialog_throws() {
    let page = show_modal_page();
    let d2 = by_id(&page, "d2");
    assert_invalid_state(d2.show_modal(), "d2.showModal()");
}

#[test]
fn show_modal_after_removing_open() {
    let page = show_modal_page();
    let d9 = by_id(&page, "d9");
    d9.show_modal().unwrap();
    assert!(is_open(&d9));
    d9.remove_attribute("open").unwrap();
    assert!(!is_open(&d9));
    d9.show_modal().unwrap();
    assert!(is_open(&d9));
}

#[test]
fn show_modal_disconnected_throws() {
    let page = show_modal_page();
    let dialog = page.create("dialog", "");
    assert_invalid_state(dialog.show_modal(), "showModal() on a created dialog");
}

#[test]
fn show_modal_several_dialogs() {
    let page = show_modal_page();
    let dialogs = ["d3", "d4", "d5"].map(|id| by_id(&page, id));
    for dialog in &dialogs {
        assert!(!is_open(dialog));
    }
    for dialog in &dialogs {
        dialog.show_modal().unwrap();
    }
    for dialog in &dialogs {
        assert!(is_open(dialog));
    }
}

#[test]
fn show_modal_focuses_dialog_without_focusable_children() {
    let page = show_modal_page();
    let d6 = by_id(&page, "d6");
    assert!(!is_open(&d6));
    d6.show_modal().unwrap();
    assert!(is_open(&d6));
    assert_eq!(page.active(), "d6");
}

#[test]
fn show_modal_focuses_first_focusable_child() {
    let page = show_modal_page();
    let d7 = by_id(&page, "d7");
    assert!(!is_open(&d7));
    d7.show_modal().unwrap();
    assert!(is_open(&d7));
    assert_eq!(page.active(), "i71");
}

#[test]
fn show_modal_focuses_autofocus_child() {
    let page = show_modal_page();
    let d8 = by_id(&page, "d8");
    assert!(!is_open(&d8));
    d8.show_modal().unwrap();
    assert!(is_open(&d8));
    assert_eq!(page.active(), "i82");
}

#[test]
fn show_modal_most_recent_is_on_top() {
    let page = show_modal_page();
    let d10 = by_id(&page, "d10");
    let d11 = by_id(&page, "d11");
    assert!(!is_open(&d10));
    assert!(!is_open(&d11));
    d10.show_modal().unwrap();
    d11.show_modal().unwrap();
    let rect10 = d10.bounding_rect().unwrap().unwrap();
    let rect11 = d11.bounding_rect().unwrap().unwrap();
    assert_eq!(rect10.x, rect11.x);
    assert_eq!(rect10.y, rect11.y);
    assert_eq!(rect10.width, rect11.width);
    assert_eq!(rect10.height, rect11.height);
    let x = rect10.x + rect10.width / 2.0;
    let y = rect10.y + rect10.height / 2.0;
    let top = || {
        page.document
            .hit_test(x, y)
            .unwrap()
            .map_or_else(String::new, |element| id_of(&element))
    };
    assert_eq!(top(), "d11");
    d10.remove_attribute("open").unwrap();
    assert_eq!(top(), "d11");
    d10.show_modal().unwrap();
    // The upstream test expects `d10` here. Chrome 147 still finds `d11`
    // (the row's Chromium result), and so does Div.
    fails_as_chromium("show_modal_most_recent_is_on_top", &top(), "d11");
}

#[test]
fn show_modal_removed_dialog_throws() {
    let page = show_modal_page();
    let d11 = by_id(&page, "d11");
    assert!(!is_open(&d11));
    d11.detach().unwrap();
    assert_invalid_state(d11.show_modal(), "showModal() on a removed dialog");
}

// ---------------------------------------------------------------------------
// dialog-close.html

/// The upstream page: `#log`, then `d1` (closed) and `d2` to `d5` (open).
fn close_page() -> Page {
    let page = Page::new();
    page.add(&page.body, "div", "log");
    for id in ["d1", "d2", "d3", "d4", "d5"] {
        let dialog = page.dialog_with_button(id, "");
        if id != "d1" {
            dialog.set_attribute("open", "").unwrap();
        }
    }
    page
}

#[test]
fn close_on_closed_dialog_does_nothing() {
    let page = close_page();
    let d1 = by_id(&page, "d1");
    d1.close(Some("closedialog")).unwrap();
    assert_eq!(d1.return_value().unwrap(), "");
}

#[test]
fn close_sets_return_value() {
    let page = close_page();
    let d2 = by_id(&page, "d2");
    assert!(is_open(&d2));
    assert_eq!(d2.return_value().unwrap(), "");
    d2.close(Some("closedialog")).unwrap();
    assert_eq!(d2.get_attribute("open").unwrap(), None);
    assert_eq!(d2.return_value().unwrap(), "closedialog");
}

#[test]
fn close_without_argument_keeps_return_value() {
    let page = close_page();
    let d3 = by_id(&page, "d3");
    assert!(is_open(&d3));
    assert_eq!(d3.return_value().unwrap(), "");
    d3.set_return_value("foobar").unwrap();
    d3.close(None).unwrap();
    assert_eq!(d3.get_attribute("open").unwrap(), None);
    assert_eq!(d3.return_value().unwrap(), "foobar");
}

#[test]
fn close_fires_a_queued_close_event() {
    let mut page = close_page();
    let d4 = by_id(&page, "d4");
    let was_queued = Rc::new(Cell::new(false));
    let done = Rc::new(Cell::new(false));
    let failures = Failures::default();
    {
        let (was_queued, done, failures) = (was_queued.clone(), done.clone(), failures.clone());
        d4.on("close", move |event| {
            failures.check(was_queued.get(), "close event should be queued");
            failures.check(!event.bubbles(), "close event doesn't bubble");
            failures.check(!event.cancelable(), "close event is not cancelable");
            done.set(true);
        })
        .unwrap();
    }
    d4.close(None).unwrap();
    was_queued.set(true);
    assert!(page.frames_until(|| done.get()), "close never fired");
    failures.assert_none();
}

// ---------------------------------------------------------------------------
// dialog-close-event.html

#[test]
fn close_event_is_queued_and_does_not_bubble() {
    let mut page = Page::new();
    let dialog = page.add(&page.body, "dialog", "dialog");
    let failures = Failures::default();
    // The `document` listener.
    {
        let failures = failures.clone();
        page.body
            .on("close", move |_| {
                failures.check(false, "The 'close' event unexpectedly bubbled.")
            })
            .unwrap();
    }
    let closed_count = Rc::new(Cell::new(0));
    {
        let (closed_count, failures, this) =
            (closed_count.clone(), failures.clone(), dialog.clone());
        dialog
            .on("close", move |event| {
                closed_count.set(closed_count.get() + 1);
                let current = event.current_target().map(|target| id_of(&target));
                failures.check(current.as_deref() == Some("dialog"), "this is the dialog");
                failures.check(!is_open(&this), "the dialog is closed");
                failures.check(!event.cancelable(), "close is not cancelable");
                event.prevent_default();
                if closed_count.get() == 1 {
                    if let Err(error) = this.show() {
                        failures.check(false, format!("dialog.show() in close: {error}"));
                    }
                    if let Err(error) = this.close(None) {
                        failures.check(false, format!("dialog.close() in close: {error}"));
                    }
                    failures.check(
                        closed_count.get() == 1,
                        "dialog's close event handler shouldn't be called synchronously.",
                    );
                }
            })
            .unwrap();
    }
    dialog.show().unwrap();
    dialog.close(None).unwrap();
    assert!(!is_open(&dialog), "preventDefault() didn't cancel closing");
    assert_eq!(
        closed_count.get(),
        0,
        "close is not dispatched synchronously"
    );
    let count = closed_count.clone();
    assert!(
        page.frames_until(|| count.get() == 2),
        "the second close never fired"
    );
    failures.assert_none();
}

// ---------------------------------------------------------------------------
// dialog-cancel-events.html

#[test]
fn escape_fires_cancel_then_close() {
    let mut page = Page::new();
    let dialog = page.add(&page.body, "dialog", "");
    page.add(&dialog, "p", "").set_text("Hello World").unwrap();
    let events = Rc::new(RefCell::new(Vec::<&'static str>::new()));
    let done = Rc::new(Cell::new(false));
    let failures = Failures::default();
    {
        let (events, failures) = (events.clone(), failures.clone());
        dialog
            .on("cancel", move |event| {
                failures.check(event.cancelable(), "cancel event should be cancelable");
                failures.check(events.borrow().is_empty(), "cancel listener runs first");
                events.borrow_mut().push("addEventListener cancel");
            })
            .unwrap();
    }
    // `dialog.oncancel = ...`. divui has no event handler attributes: the
    // handler is a listener added where the page sets it, and the page's
    // `dialog.oncancel === null` and `dialog.onclose === null` checks are
    // not translated.
    {
        let (events, failures) = (events.clone(), failures.clone());
        dialog
            .on("cancel", move |_| {
                failures.check(
                    *events.borrow() == ["addEventListener cancel"],
                    "oncancel runs after the cancel listener",
                );
                events.borrow_mut().push("oncancel");
            })
            .unwrap();
    }
    {
        let (events, failures) = (events.clone(), failures.clone());
        dialog
            .on("close", move |_| {
                failures.check(
                    *events.borrow() == ["addEventListener cancel", "oncancel"],
                    "close follows both cancel handlers",
                );
                events.borrow_mut().push("addEventListener close");
            })
            .unwrap();
    }
    // `dialog.onclose = ...`
    {
        let (events, failures, done) = (events.clone(), failures.clone(), done.clone());
        dialog
            .on("close", move |_| {
                failures.check(
                    *events.borrow()
                        == [
                            "addEventListener cancel",
                            "oncancel",
                            "addEventListener close",
                        ],
                    "onclose runs last",
                );
                done.set(true);
            })
            .unwrap();
    }
    dialog.show_modal().unwrap();
    if !page.bless_in(&dialog) {
        return recorded_failure("escape_fires_cancel_then_close");
    }
    page.escape();
    let finished = done.clone();
    assert!(page.frames_until(|| finished.get()), "onclose never ran");
    failures.assert_none();
    passed("escape_fires_cancel_then_close");
}

// ---------------------------------------------------------------------------
// dialog-cancel-preventDefault.html

#[test]
fn cancel_prevent_default_keeps_dialog_open() {
    let mut page = Page::new();
    page.add(&page.body, "p", "")
        .set_text("Test cancel event with preventDefault on cancel event for dialog element")
        .unwrap();
    let dialog = page.add(&page.body, "dialog", "");
    page.add(&dialog, "p", "").set_text("Hello World").unwrap();
    let cancel_fired = Rc::new(Cell::new(false));
    {
        let cancel_fired = cancel_fired.clone();
        dialog
            .on("cancel", move |event| {
                cancel_fired.set(true);
                event.prevent_default();
            })
            .unwrap();
    }
    let close_fired = flag_on(&dialog, "close");
    dialog.show_modal().unwrap();
    if !page.bless_in(&dialog) {
        return recorded_failure("cancel_prevent_default_keeps_dialog_open");
    }
    page.escape();
    // `step_timeout(verify, 0)` from the cancel listener runs in the next
    // frame; `done()` ends the test there.
    page.frame();
    assert!(cancel_fired.get(), "cancel is fired");
    assert!(!close_fired.get(), "close event should not be fired");
    passed("cancel_prevent_default_keeps_dialog_open");
}

// ---------------------------------------------------------------------------
// dialog-canceling.html

/// `handleCancel`: blocks one cancel, then removes itself.
fn block_one_cancel(dialog: &Element) {
    let handle = Rc::new(RefCell::new(None));
    let own = handle.clone();
    let this = dialog.clone();
    let listener = dialog
        .on("cancel", move |event| {
            this.set_attribute(
                "style",
                &format!("{}; background: green", this_style(&this)),
            )
            .unwrap();
            // `this.querySelector('span')`: the dialog's first element.
            let span = this.first_child().unwrap().expect("the dialog's span");
            span.set_text("I blocked the cancel! Try again to close me.")
                .unwrap();
            event.prevent_default();
            if let Some(handle) = own.borrow_mut().take() {
                let handle: div::ListenerHandle = handle;
                handle.remove().unwrap();
            }
        })
        .unwrap();
    *handle.borrow_mut() = Some(listener);
}

fn this_style(element: &Element) -> String {
    element.get_attribute("style").unwrap().unwrap_or_default()
}

#[test]
fn escape_closes_the_topmost_modal_dialog() {
    let mut page = Page::new();
    let bottom = page.add(&page.body, "dialog", "bottom");
    bottom
        .set_attribute(
            "style",
            "top: 100px; left: 100px; height: 300px; width: 300px; margin: 0; background: cyan",
        )
        .unwrap();
    page.add(&bottom, "span", "");
    for (text, id) in [
        (
            "You can't Escape when this textbox has focus: ",
            "swallow-input",
        ),
        (
            "You can Escape even if this textbox has focus: ",
            "normal-input",
        ),
    ] {
        let row = page.add(&bottom, "div", "");
        row.append_text_node(text).unwrap();
        page.add(&row, "input", id)
            .set_attribute("type", "text")
            .unwrap();
    }
    let top = page.add(&page.body, "dialog", "top");
    top.set_attribute(
        "style",
        "top: 150px; left: 150px; height: 200px; width: 200px; margin: 0; background: yellow",
    )
    .unwrap();
    page.add(&top, "span", "");

    block_one_cancel(&bottom);
    block_one_cancel(&top);
    let normal_input = by_id(&page, "normal-input");
    let swallow_input = by_id(&page, "swallow-input");
    swallow_input
        .on("keydown", |event| event.prevent_default())
        .unwrap();

    if !page.bless() {
        return recorded_failure("escape_closes_the_topmost_modal_dialog");
    }
    bottom.show_modal().unwrap();
    assert!(page.bless_in(&bottom), "blessTopLayer(bottomDialog)");
    top.show_modal().unwrap();

    assert!(page.bless_in(&top), "blessTopLayer(topDialog)");
    page.escape();
    page.frame();
    assert!(
        is_open(&top),
        "Top dialog event listener should prevent closing."
    );
    assert!(
        is_open(&bottom),
        "Top dialog event listener should prevent closing."
    );

    assert!(page.bless_in(&top), "blessTopLayer(topDialog)");
    page.escape();
    page.frame();
    assert!(!is_open(&top), "Top dialog should close.");
    assert!(is_open(&bottom), "Top dialog should close.");

    focus(&swallow_input);
    for _ in 0..3 {
        page.escape();
        page.frame();
    }
    assert!(!is_open(&top), "Input should swallow Escape mechanism.");
    assert!(is_open(&bottom), "Input should swallow Escape mechanism.");

    focus(&normal_input);
    page.escape();
    page.frame();
    assert!(
        !is_open(&top),
        "Bottom dialog event listener should prevent closing."
    );
    assert!(
        is_open(&bottom),
        "Bottom dialog event listener should prevent closing."
    );

    page.escape();
    page.frame();
    assert!(!is_open(&top), "Bottom dialog should close.");
    assert!(!is_open(&bottom), "Bottom dialog should close.");

    page.escape();
    page.frame();
    assert!(!is_open(&top), "Pressing Escape now should do nothing.");
    assert!(!is_open(&bottom), "Pressing Escape now should do nothing.");

    bottom.detach().unwrap();
    top.detach().unwrap();
    passed("escape_closes_the_topmost_modal_dialog");
}

// ---------------------------------------------------------------------------
// dialog-return-value.html

#[test]
fn return_value_is_the_last_value_set() {
    let page = Page::new();
    let dialog = page.add(&page.body, "dialog", "");
    assert_eq!(dialog.return_value().unwrap(), "");

    dialog.set_return_value("Setting value directly").unwrap();
    assert_eq!(dialog.return_value().unwrap(), "Setting value directly");
    // `dialog.returnValue = null`
    dialog.set_return_value("null").unwrap();
    assert_eq!(dialog.return_value().unwrap(), "null");
    dialog.set_return_value("").unwrap();
    assert_eq!(dialog.return_value().unwrap(), "");
    // `dialog.returnValue = 7`
    dialog.set_return_value("7").unwrap();
    assert_eq!(dialog.return_value().unwrap(), "7");

    dialog.show().unwrap();
    dialog.close(Some("Return value set from close()")).unwrap();
    assert_eq!(
        dialog.return_value().unwrap(),
        "Return value set from close()"
    );

    dialog.show().unwrap();
    dialog.close(Some("")).unwrap();
    assert_eq!(dialog.return_value().unwrap(), "");

    // `dialog.close(null)`
    dialog.show().unwrap();
    dialog.close(Some("null")).unwrap();
    assert_eq!(dialog.return_value().unwrap(), "null");

    let kept = "Should not change because no argument to close()";
    dialog.set_return_value(kept).unwrap();
    dialog.show().unwrap();
    dialog.close(None).unwrap();
    assert_eq!(dialog.return_value().unwrap(), kept);

    // `dialog.close(undefined)`
    let kept = "Should not change because of undefined argument to close()";
    dialog.set_return_value(kept).unwrap();
    dialog.show().unwrap();
    dialog.close(None).unwrap();
    assert_eq!(dialog.return_value().unwrap(), kept);

    let kept = "Should not change because of no-op close()";
    dialog.set_return_value(kept).unwrap();
    dialog.close(Some("blah")).unwrap();
    assert_eq!(dialog.return_value().unwrap(), kept);
}

// ---------------------------------------------------------------------------
// dialog-focusing-steps-disconnected.html

#[test]
fn show_on_disconnected_dialog_keeps_focus() {
    let page = Page::new();
    let outer_input = page.add(&page.body, "input", "outer");
    outer_input.focus().unwrap();
    assert_eq!(
        page.active(),
        "outer",
        "Focus should be on element we just focused"
    );

    let dialog = page.create("dialog", "");
    assert!(!is_open(&dialog), "Dialog should initially be closed");
    assert_eq!(dialog.get_attribute("open").unwrap(), None);
    let inner_input = page.create("input", "inner");
    inner_input.set_attribute("autofocus", "").unwrap();
    dialog.append_child(&inner_input).unwrap();

    dialog.show().unwrap();
    assert!(is_open(&dialog), "Disconnected dialog can still be open");
    assert_eq!(
        page.active(),
        "outer",
        "Focusing steps should not change focus"
    );
    dialog.close(None).unwrap();
}

#[test]
fn show_modal_on_created_dialog_throws() {
    let page = Page::new();
    page.add(&page.body, "input", "");
    let dialog = page.create("dialog", "");
    assert_invalid_state(dialog.show_modal(), "showModal() on a created dialog");
}

// ---------------------------------------------------------------------------
// dialog-focusing-steps-prevent-autofocus.html

#[test]
fn autofocus_after_dialog_is_skipped() {
    let mut page = Page::new();
    let dialog = page.add(&page.body, "dialog", "");
    dialog.show().unwrap();
    dialog.close(None).unwrap();
    let input = page.create("input", "input");
    input.set_attribute("autofocus", "").unwrap();
    page.body.insert_before(&input, &dialog).unwrap();
    // `waitUntilStableAutofocusState()`: one animation frame.
    page.frame();
    assert_ne!(
        page.active(),
        "input",
        "Non-dialog autofocus processing should be skipped."
    );
}

// ---------------------------------------------------------------------------
// focus-after-close.html

/// The upstream page: an `input`, then the dialog with three buttons.
fn focus_after_close_page() -> (Page, Element, Element) {
    let page = Page::new();
    let input = page.add(&page.body, "input", "input");
    let dialog = page.add(&page.body, "dialog", "dialog");
    for n in 1..=3 {
        page.add(&dialog, "button", &format!("button{n}"))
            .set_text(&format!("This is a button{n}"))
            .unwrap();
    }
    (page, input, dialog)
}

fn open(dialog: &Element, modal: bool) {
    if modal {
        dialog.show_modal().unwrap();
    } else {
        dialog.show().unwrap();
    }
}

#[test]
fn close_restores_focus() {
    let (page, input, dialog) = focus_after_close_page();
    for modal in [true, false] {
        input.focus().unwrap();
        open(&dialog, modal);
        dialog.close(None).unwrap();
        assert_eq!(page.active(), "input", "modal: {modal}");
    }
}

#[test]
fn close_restores_focus_after_clicks_in_the_dialog() {
    let (page, input, dialog) = focus_after_close_page();
    for modal in [true, false] {
        input.focus().unwrap();
        open(&dialog, modal);
        for n in 1..=3 {
            page.click(&by_id(&page, &format!("button{n}")));
        }
        dialog.close(None).unwrap();
        assert_eq!(page.active(), "input", "modal: {modal}");
    }
}

#[test]
fn close_restores_focus_to_a_moved_element() {
    let (page, input, dialog) = focus_after_close_page();
    for modal in [true, false] {
        input.focus().unwrap();
        let next = input.next_sibling().unwrap().map(|next| id_of(&next));
        assert_eq!(
            next.as_deref(),
            Some("dialog"),
            "Element is in correct position"
        );
        open(&dialog, modal);
        page.body.append_child(&input).unwrap();
        let next = input.next_sibling().unwrap().map(|next| id_of(&next));
        assert_ne!(next.as_deref(), Some("dialog"), "Element should have moved");
        dialog.close(None).unwrap();
        assert_eq!(
            page.active(),
            "input",
            "Focus should be restored to previously focused input (modal: {modal})"
        );
        page.body.insert_before(&input, &dialog).unwrap();
    }
}

#[test]
fn removing_the_restored_element_blurs_it() {
    let (page, input, dialog) = focus_after_close_page();
    for modal in [true, false] {
        input.focus().unwrap();
        open(&dialog, modal);
        dialog.close(None).unwrap();
        input.detach().unwrap();
        assert_eq!(page.active(), "body", "modal: {modal}");
        page.body.insert_before(&input, &dialog).unwrap();
    }
}

// ---------------------------------------------------------------------------
// modal-dialog-ancestor-is-inert.html

#[test]
fn ancestors_of_a_modal_dialog_are_inert() {
    let page = Page::new();
    // The upstream page's `body` is an element inside the document's `body`,
    // which has the user agent's 8px margin, so the element has none; the
    // upstream document's listener is on the document's `body`.
    let body = page.add(&page.body, "div", "body");
    let div = page.add(&body, "div", "ancestor");
    div.set_attribute(
        "style",
        "position: absolute; height: 50px; width: 50px; top: 200px; left: 100px; \
         border: 1px solid",
    )
    .unwrap();
    let dialog = page.add(&div, "dialog", "dialog");
    // `dialog::backdrop { display: none }`: divui draws no backdrop yet
    // (RFC 0015 PR 4).
    dialog
        .set_attribute(
            "style",
            "height: 50px; width: 50px; top: 200px; left: 200px; margin: 0",
        )
        .unwrap();
    dialog.show_modal().unwrap();

    let failures = Failures::default();
    let handled = Rc::new(RefCell::new([false; 4]));
    let listen = |element: &Element, index: usize, name: &'static str, check_target: bool| {
        let (handled, failures) = (handled.clone(), failures.clone());
        element
            .on("click", move |event| {
                handled.borrow_mut()[index] = true;
                if check_target {
                    let target = event.target().map(|target| id_of(&target));
                    failures.check(
                        target.as_deref() == Some("dialog"),
                        format!("{name} was targeted for a click event"),
                    );
                }
            })
            .unwrap();
    };
    listen(&page.body, 0, "document", false);
    listen(&body, 1, "body", true);
    listen(&div, 2, "div", true);
    listen(&dialog, 3, "dialog", true);

    page.click(&div);
    if *handled.borrow() == [false; 4] {
        return recorded_failure("ancestors_of_a_modal_dialog_are_inert");
    }
    assert_eq!(
        *handled.borrow(),
        [true, false, false, false],
        "Clicking on ancestor: document, body, div, dialog"
    );
    handled.borrow_mut()[0] = false;

    page.click(&dialog);
    assert_eq!(
        *handled.borrow(),
        [true, true, true, true],
        "Clicking on dialog: document, body, div, dialog"
    );
    failures.assert_none();
    passed("ancestors_of_a_modal_dialog_are_inert");
}

// ---------------------------------------------------------------------------
// remove-dialog-should-unblock-document.html

#[test]
fn removing_the_dialog_unblocks_the_document() {
    let page = Page::new();
    let dialog = page.add(&page.body, "dialog", "");
    dialog.append_text_node("This is a dialog").unwrap();
    let input = page.add(&page.body, "input", "");
    // `promise_setup`: `test_driver.click(document.documentElement)`, a
    // click at the centre of the viewport.
    page.click_at(VIEWPORT.0 as f32 / 2.0, VIEWPORT.1 as f32 / 2.0);

    dialog.show_modal().unwrap();
    let focused = flag_on(&input, "focus");
    focus(&input);
    assert!(!focused.get(), "the input is inert under the modal dialog");

    dialog.detach().unwrap();
    focus(&input);
    assert!(focused.get(), "removing the dialog unblocks the input");
}

// ---------------------------------------------------------------------------
// closed-dialog-does-not-block-mouse-events.html and
// non-modal-dialog-does-not-block-mouse-events.html

fn red_box(page: &Page) -> Element {
    let div = page.add(&page.body, "div", "div");
    div.set_attribute("style", "height: 100px; width: 100px; background: red")
        .unwrap();
    div
}

#[test]
fn closed_dialog_does_not_block_clicks() {
    let page = Page::new();
    let div = red_box(&page);
    let dialog = page.add(&page.body, "dialog", "dialog");
    page.add(&page.body, "dialog", "");
    dialog.show_modal().unwrap();
    dialog.close(None).unwrap();
    let fired = flag_on(&div, "click");
    page.click(&div);
    assert!(fired.get(), "div should have gotten a click event.");
}

#[test]
fn non_modal_dialog_does_not_block_clicks() {
    let page = Page::new();
    page.add(&page.body, "p", "")
        .set_text(
            "To test manually, click the red box. The test succeeds if the red box turns green.",
        )
        .unwrap();
    let div = red_box(&page);
    let dialog = page.add(&page.body, "dialog", "dialog");
    dialog.show().unwrap();
    let fired = flag_on(&div, "click");
    page.click(&div);
    assert!(fired.get());
}

// ---------------------------------------------------------------------------
// inert-node-is-unfocusable.html

#[test]
fn inert_nodes_are_unfocusable() {
    let page = Page::new();
    page.body.set_attribute("id", "body").unwrap();
    page.body.set_attribute("tabindex", "1").unwrap();
    let top = page.add(&page.body, "dialog", "top-dialog");
    top.set_attribute("tabindex", "1").unwrap();
    top.set_attribute("style", "outline: none; width: 100px; top: 30px")
        .unwrap();
    page.add(&top, "button", "top-dialog-button")
        .set_text("I get focus")
        .unwrap();
    let bottom = page.add(&page.body, "dialog", "bottom-dialog");
    bottom.set_attribute("tabindex", "-1").unwrap();
    bottom
        .set_attribute("style", "outline: none; width: 100px; bottom: 30px")
        .unwrap();
    page.add(&bottom, "button", "bottom-dialog-button")
        .set_text("I don't get focus.")
        .unwrap();
    let container = page.add(&page.body, "div", "container");
    for (id, kind) in [
        ("text", "text"),
        ("datetime", "datetime"),
        ("color", "color"),
    ] {
        page.add(&container, "input", id)
            .set_attribute("type", kind)
            .unwrap();
    }
    let select = page.add(&container, "select", "select");
    let optgroup = page.add(&select, "optgroup", "optgroup");
    page.add(&optgroup, "option", "option")
        .set_text("Option")
        .unwrap();
    let editable = page.add(&container, "div", "contenteditable-div");
    editable.set_attribute("contenteditable", "").unwrap();
    editable.set_text("I'm editable").unwrap();
    let span = page.add(&container, "span", "tabindex-span");
    span.set_attribute("tabindex", "0").unwrap();
    span.set_text("I'm tabindexed.").unwrap();
    // The span's `</div>` closes `#container`, so the plugin and the link
    // follow it in the body and no subtest names them.
    let embed = page.add(&page.body, "embed", "embed");
    embed
        .set_attribute("type", "application/x-blink-test-plugin")
        .unwrap();
    embed.set_attribute("width", "100").unwrap();
    embed.set_attribute("height", "100").unwrap();
    let anchor = page.add(&page.body, "a", "anchor");
    anchor.set_attribute("href", "").unwrap();
    anchor.set_text("Link").unwrap();

    // `promise_setup`.
    page.click_at(VIEWPORT.0 as f32 / 2.0, VIEWPORT.1 as f32 / 2.0);
    bottom.show_modal().unwrap();
    top.show_modal().unwrap();

    let mut failures = Vec::new();
    for (id, expect_focus) in [
        ("body", false),
        ("top-dialog", true),
        ("top-dialog-button", true),
        ("bottom-dialog", false),
        ("bottom-dialog-button", false),
        ("container", false),
        ("text", false),
        ("datetime", false),
        ("color", false),
        ("select", false),
        ("optgroup", false),
        ("option", false),
        ("contenteditable-div", false),
        ("tabindex-span", false),
    ] {
        let element = by_id(&page, id);
        let focused = flag_on(&element, "focus");
        focus(&element);
        if focused.get() != expect_focus {
            failures.push(format!(
                "#{id} is {}focusable",
                if expect_focus { "" } else { "not " }
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
