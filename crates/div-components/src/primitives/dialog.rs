//! Dialog: the modal dialog behind shadcn/ui's `Dialog`, written for Div from
//! the WAI-ARIA Authoring Practices Guide's "Dialog (Modal)" pattern and the
//! HTML Standard's `<dialog>` element (section 4.11.4, "The dialog element").
//! Unlike the other primitives it is not a port; the ledger lists no Radix
//! source for it. Its behavior is to be compared black-box with Radix's Dialog running in pinned
//! Chromium by the trace harness; that comparison is pending, because
//! bundling Radix's Dialog into the harness needs an npm install that has not
//! been approved yet.
//!
//! The content is a native `<dialog>` opened with `showModal()`, so the
//! platform provides what the APG pattern asks for:
//!
//! - the dialog's implicit `dialog` role and modal state, and the top layer;
//! - everything outside the dialog is inert, so it takes no focus or input;
//! - opening focuses the dialog's first focusable element (or an `autofocus`
//!   one), and Tab and Shift+Tab wrap inside it, as the APG's focus trap
//!   does; Div's modal dialog does both, which the tests check;
//! - closing returns focus to the element focused before it opened (the
//!   trigger, as the APG asks).
//!
//! On top of that the primitive adds:
//!
//! - the open state, held by the primitive or by the caller, as the other
//!   primitives' state is ([`Controllable`]), and kept in step with the
//!   `<dialog>`: the state opens and closes it, and a close that the state
//!   did not ask for is reported as a request;
//! - Escape asks the state to close (the APG's Escape). The primitive takes
//!   the key before the platform does, because the platform's `cancel` for
//!   Escape cannot be cancelled without a recent user activation (HTML's
//!   close watchers), and a controlled dialog must stay open until its
//!   caller closes it. A script's `requestClose()` still fires `cancel`,
//!   which the primitive turns into the same request;
//! - the trigger's `aria-haspopup`, `aria-expanded` and `aria-controls`, and
//!   the content's `aria-labelledby` and `aria-describedby`, pointing at the
//!   title and description parts;
//! - a press on the dialog's backdrop (outside the content's box) closes it.
//!
//! Div has no `::backdrop` yet (RFC 0015, PR 4), so the overlay that shadcn
//! draws behind the dialog is not drawn, and a press outside the dialog
//! reaches no element in Div; both wait for that PR. A non-modal dialog,
//! scroll locking and `closedby` are out of scope.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use div::prelude::{create_effect, current_document, Element, Signal, WeakElement};

use super::controllable::{Controllable, OnChange};
use super::id::unique_id;
use super::keys::Key;
use super::popup::close_popups_within;
use super::roving_focus::{is_target, listen, set_attribute};

mod parts;

pub use parts::{
    Dialog, DialogClose, DialogCloseProps, DialogContent, DialogContentProps, DialogDescription,
    DialogDescriptionProps, DialogProps, DialogTitle, DialogTitleProps, DialogTrigger,
    DialogTriggerProps,
};

/// How a [`DialogState`] starts.
#[derive(Clone, Default)]
pub struct DialogOptions {
    /// Whether the dialog is open, held by the caller (controlled), or
    /// `None`.
    pub open: Option<Signal<bool>>,
    /// Whether the dialog starts open when uncontrolled.
    pub default_open: bool,
    /// Called with the new state when the user opens or closes the dialog.
    pub on_open_change: Option<OnChange<bool>>,
}

struct Dialog {
    open: Controllable<bool>,
    content_id: String,
    title_id: String,
    description_id: String,
    has_title: Cell<bool>,
    has_description: Cell<bool>,
    content: RefCell<Option<WeakElement>>,
}

/// The state of one dialog, shared by its parts. Clones share it.
#[derive(Clone)]
pub struct DialogState {
    dialog: Rc<Dialog>,
}

impl DialogState {
    /// A new dialog in the current document.
    #[track_caller]
    pub fn new(options: DialogOptions) -> Self {
        let open = match options.open {
            Some(signal) => Controllable::controlled(signal, options.on_open_change),
            None => Controllable::uncontrolled(options.default_open, options.on_open_change),
        };
        Self {
            dialog: Rc::new(Dialog {
                open,
                content_id: unique_id("dialog-content"),
                title_id: unique_id("dialog-title"),
                description_id: unique_id("dialog-description"),
                has_title: Cell::new(false),
                has_description: Cell::new(false),
                content: RefCell::new(None),
            }),
        }
    }

    /// Whether the dialog is open. Inside an effect, the effect reruns when
    /// it changes.
    pub fn is_open(&self) -> bool {
        self.dialog.open.get()
    }

    /// Ask for the dialog to open or close, as the user does. A controlled
    /// dialog reports the request and leaves the change to the caller.
    pub fn set_open(&self, open: bool) {
        self.dialog.open.set(open);
    }

    /// The trigger: a `button` that opens the dialog, with
    /// `aria-haspopup="dialog"`, `aria-expanded` and `aria-controls`.
    pub fn trigger(&self) -> Element {
        let trigger = create("button");
        set_attribute(&trigger, "type", "button");
        set_attribute(&trigger, "aria-haspopup", "dialog");
        set_attribute(&trigger, "aria-controls", &self.dialog.content_id);
        let state = self.clone();
        let weak = trigger.downgrade();
        create_effect(move || {
            let open = state.is_open();
            if let Some(trigger) = weak.upgrade() {
                set_attribute(
                    &trigger,
                    "aria-expanded",
                    if open { "true" } else { "false" },
                );
                set_attribute(&trigger, "data-state", state_name(open));
            }
        });
        let state = self.clone();
        listen(&trigger, "click", move |_| state.set_open(!state.is_open()));
        trigger
    }

    /// The content: a `<dialog>` that is shown as a modal dialog while the
    /// state is open and closed while it is not. Build one per state.
    pub fn content(&self) -> Element {
        self.build_content(true)
    }

    /// The content of an alert dialog (the APG's "Alert and Message
    /// Dialogs" pattern): [`DialogState::content`] with the `alertdialog`
    /// role, which a press on the backdrop does not close, so the user
    /// answers it with one of its buttons or Escape.
    pub fn alert_content(&self) -> Element {
        let content = self.build_content(false);
        set_attribute(&content, "role", "alertdialog");
        content
    }

    fn build_content(&self, backdrop_closes: bool) -> Element {
        let content = create("dialog");
        set_attribute(&content, "id", &self.dialog.content_id);
        if self.dialog.has_title.get() {
            set_attribute(&content, "aria-labelledby", &self.dialog.title_id);
        }
        if self.dialog.has_description.get() {
            set_attribute(&content, "aria-describedby", &self.dialog.description_id);
        }
        *self.dialog.content.borrow_mut() = Some(content.downgrade());

        let state = self.clone();
        create_effect(move || {
            let open = state.is_open();
            state.sync(open);
        });

        // Escape: the APG's close key, handled here rather than through the
        // platform's `cancel`. In HTML's "Close requests and close watchers",
        // the `cancel` a close request fires is cancelable only while the
        // window has a history-action activation (a press, or a key other
        // than Escape, not yet used by a cancelled `cancel`). Without one,
        // `cancel` cannot be cancelled and the dialog closes, so a
        // controlled dialog opened without a press could not stay open
        // until its caller closes it. A keydown that is cancelled never
        // becomes a close request, so cancelling it leaves the decision to
        // the state.
        // An open popover or hover card inside takes Escape first, as the
        // topmost layer ([`super::dismiss`]).
        let state = self.clone();
        let weak = content.downgrade();
        listen(&content, "keydown", move |event| {
            if Key::of(event) != Some(Key::Escape) || event.default_prevented() {
                return;
            }
            let layered = weak
                .upgrade()
                .is_some_and(|content| super::dismiss::has_open_layer_within(&content));
            if !layered {
                event.prevent_default();
                state.set_open(false);
            }
        });
        // A script's `requestClose()`: the state decides, so a controlled
        // dialog stays open until its caller closes it. A `cancel` that
        // cannot be cancelled is followed by `close`, which reports it.
        let state = self.clone();
        listen(&content, "cancel", move |event| {
            if event.cancelable() {
                event.prevent_default();
                state.set_open(false);
            }
        });
        // Closed without the state asking, by `close()`, a form with
        // `method="dialog"` or a `cancel` that could not be cancelled:
        // report the request, and open the dialog again if the caller keeps
        // the state open.
        //
        // HTML fires `close` from a queued task, so it can arrive after the
        // dialog was shown again (closed, then reopened before the task
        // ran). A `<dialog>` that is showing again was not closed: that
        // event is stale and asks nothing.
        let state = self.clone();
        let weak = content.downgrade();
        listen(&content, "close", move |_| {
            let reopened = weak.upgrade().is_some_and(|content| is_showing(&content));
            if state.is_open() && !reopened {
                state.set_open(false);
                if state.is_still_open() {
                    state.sync(true);
                }
            }
        });
        // A press on the backdrop targets the dialog itself, at a point
        // outside its box.
        let state = self.clone();
        let weak = content.downgrade();
        listen(&content, "pointerdown", move |event| {
            let Some(content) = weak.upgrade() else {
                return;
            };
            if !is_target(event, &content) {
                return;
            }
            let outside = match content.bounding_rect() {
                Ok(Some(rect)) => {
                    event.mouse_x < rect.x
                        || event.mouse_y < rect.y
                        || event.mouse_x >= rect.x + rect.width
                        || event.mouse_y >= rect.y + rect.height
                }
                _ => true,
            };
            if outside && backdrop_closes {
                state.set_open(false);
            }
        });
        content
    }

    /// The title: an `h2` the content is labelled by.
    pub fn title(&self) -> Element {
        let title = create("h2");
        set_attribute(&title, "id", &self.dialog.title_id);
        self.dialog.has_title.set(true);
        if let Some(content) = self.content_element() {
            set_attribute(&content, "aria-labelledby", &self.dialog.title_id);
        }
        title
    }

    /// The description: a `p` the content is described by.
    pub fn description(&self) -> Element {
        let description = create("p");
        set_attribute(&description, "id", &self.dialog.description_id);
        self.dialog.has_description.set(true);
        if let Some(content) = self.content_element() {
            set_attribute(&content, "aria-describedby", &self.dialog.description_id);
        }
        description
    }

    /// A `button` that closes the dialog.
    pub fn close_button(&self) -> Element {
        let button = create("button");
        set_attribute(&button, "type", "button");
        let state = self.clone();
        listen(&button, "click", move |_| state.set_open(false));
        button
    }

    /// Run `then` each time the content has closed, which a styled content
    /// does after its exit animation. For a content that is built already.
    pub(crate) fn on_closed(&self, then: impl Fn() + 'static) {
        let Some(content) = self.content_element() else {
            return;
        };
        let weak = content.downgrade();
        listen(&content, "close", move |_| {
            // As above, the event may come after the dialog opened again.
            if weak.upgrade().is_some_and(|content| !is_showing(&content)) {
                then();
            }
        });
    }

    fn content_element(&self) -> Option<Element> {
        self.dialog
            .content
            .borrow()
            .as_ref()
            .and_then(WeakElement::upgrade)
    }

    /// Whether the state is open and its component is still there. For code
    /// that runs after a caller's callback, or in a later frame.
    fn is_still_open(&self) -> bool {
        self.dialog.open.try_get() == Some(true)
    }

    /// Bring the `<dialog>` to the state's value. A content that is not in
    /// the document yet opens in the next frame that finds it there.
    fn sync(&self, open: bool) {
        let Some(content) = self.content_element() else {
            return;
        };
        set_attribute(&content, "data-state", state_name(open));
        let showing = is_showing(&content);
        if open && !showing {
            if content.is_connected().unwrap_or(false) {
                content
                    .show_modal()
                    .unwrap_or_else(|error| panic!("show the dialog: {error}"));
            } else {
                let state = self.clone();
                current_document().request_animation_frame(move |_| {
                    if state.is_still_open() {
                        state.sync(true);
                    }
                });
            }
        } else if !open && showing {
            close_popups_within(&content);
            // A styled content may animate out (its `data-state` is
            // `closed` now): it stays in the top layer until that ends.
            let state = self.clone();
            let weak = content.downgrade();
            super::presence::after_exit(&content, move || {
                let Some(content) = weak.upgrade() else {
                    return;
                };
                if state.dialog.open.try_get() != Some(true) && is_showing(&content) {
                    content
                        .close(None)
                        .unwrap_or_else(|error| panic!("close the dialog: {error}"));
                }
            });
        }
    }
}

/// Whether the `<dialog>` is showing: its `open` attribute.
fn is_showing(dialog: &Element) -> bool {
    dialog.get_attribute("open").ok().flatten().is_some()
}

fn create(tag: &str) -> Element {
    Element::create(&current_document(), tag).expect("create an element")
}

fn state_name(open: bool) -> &'static str {
    if open {
        "open"
    } else {
        "closed"
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use div::prelude::{create_signal, with_document, Document, Element};
    use div::{Event, Key as InputKey, KeyEventType, Modifiers, MouseButton, MouseEventType};

    use super::*;

    struct Page {
        document: Document,
        time_ms: f64,
    }

    impl Page {
        fn new() -> Self {
            Page {
                document: Document::new(800, 600).unwrap(),
                time_ms: 0.0,
            }
        }

        fn run<R>(&self, f: impl FnOnce() -> R) -> R {
            with_document(&self.document, f)
        }

        fn add(&self, parent: &Element, tag: &str, id: &str) -> Element {
            let element = self.run(|| create(tag));
            if !id.is_empty() {
                element.set_attribute("id", id).unwrap();
            }
            parent.append_child(&element).unwrap();
            element
        }

        fn frame(&mut self) {
            self.time_ms += 1000.0 / 60.0;
            self.document.begin_frame(self.time_ms).unwrap();
        }

        fn click(&self, element: &Element) {
            let rect = element.bounding_rect().unwrap().expect("a box");
            let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
            for kind in [MouseEventType::Down, MouseEventType::Up] {
                self.document
                    .dispatch_mouse_event(kind, x, y, MouseButton::Main, Modifiers::NONE)
                    .unwrap();
            }
        }

        fn key(&self, key: InputKey, modifiers: Modifiers) {
            for kind in [KeyEventType::Down, KeyEventType::Up] {
                self.document
                    .dispatch_key(kind, key, modifiers, false)
                    .unwrap();
            }
        }

        fn focused(&self) -> String {
            self.document
                .focused_element()
                .unwrap()
                .and_then(|element| element.get_attribute("id").unwrap())
                .unwrap_or_else(|| "none".to_owned())
        }
    }

    struct Parts {
        state: DialogState,
        trigger: Element,
        content: Element,
        title: Element,
        description: Element,
        close: Element,
    }

    /// A trigger and a dialog laid out as shadcn's dialog example: a header
    /// with the title and description, a block of two inputs and a footer
    /// with a close button.
    fn build(page: &Page, options: DialogOptions) -> Parts {
        let body = page.document.body();
        let state = page.run(|| DialogState::new(options));
        let trigger = page.run(|| state.trigger());
        trigger.set_attribute("id", "trigger").unwrap();
        trigger.set_text("Open").unwrap();
        body.append_child(&trigger).unwrap();
        let content = page.run(|| state.content());
        let header = page.add(&content, "div", "");
        let title = page.run(|| state.title());
        title.set_text("Edit profile").unwrap();
        header.append_child(&title).unwrap();
        let description = page.run(|| state.description());
        description
            .set_text("Make changes to your profile.")
            .unwrap();
        header.append_child(&description).unwrap();
        let fields = page.add(&content, "div", "");
        page.add(&fields, "input", "name");
        page.add(&fields, "input", "username");
        let footer = page.add(&content, "div", "");
        let close = page.run(|| state.close_button());
        close.set_attribute("id", "close").unwrap();
        close.set_text("Close").unwrap();
        footer.append_child(&close).unwrap();
        body.append_child(&content).unwrap();
        Parts {
            state,
            trigger,
            content,
            title,
            description,
            close,
        }
    }

    fn attr(element: &Element, name: &str) -> Option<String> {
        element.get_attribute(name).unwrap()
    }

    #[test]
    fn the_trigger_opens_a_modal_dialog_and_focuses_its_first_control() {
        let mut page = Page::new();
        let parts = build(&page, DialogOptions::default());
        page.frame();
        assert!(!is_showing(&parts.content));
        assert_eq!(
            attr(&parts.trigger, "aria-expanded").as_deref(),
            Some("false")
        );
        assert_eq!(
            attr(&parts.content, "data-state").as_deref(),
            Some("closed")
        );
        page.run(|| page.click(&parts.trigger));
        assert!(parts.state.is_open());
        assert!(is_showing(&parts.content));
        assert_eq!(
            attr(&parts.trigger, "aria-expanded").as_deref(),
            Some("true")
        );
        assert_eq!(attr(&parts.trigger, "data-state").as_deref(), Some("open"));
        assert_eq!(attr(&parts.content, "data-state").as_deref(), Some("open"));
        assert_eq!(page.focused(), "name");
    }

    #[test]
    fn the_parts_are_wired_for_assistive_technology() {
        let page = Page::new();
        let parts = build(&page, DialogOptions::default());
        assert_eq!(
            attr(&parts.trigger, "aria-haspopup").as_deref(),
            Some("dialog")
        );
        assert_eq!(
            attr(&parts.trigger, "aria-controls"),
            attr(&parts.content, "id")
        );
        assert_eq!(
            attr(&parts.content, "aria-labelledby"),
            attr(&parts.title, "id")
        );
        assert_eq!(
            attr(&parts.content, "aria-describedby"),
            attr(&parts.description, "id")
        );
        assert_eq!(parts.title.local_name().unwrap().as_deref(), Some("h2"));
        assert_eq!(
            parts.description.local_name().unwrap().as_deref(),
            Some("p")
        );
    }

    #[test]
    fn a_content_without_title_or_description_names_no_relation() {
        let page = Page::new();
        let state = page.run(|| DialogState::new(DialogOptions::default()));
        let content = page.run(|| state.content());
        assert_eq!(attr(&content, "aria-labelledby"), None);
        assert_eq!(attr(&content, "aria-describedby"), None);
    }

    #[test]
    fn escape_closes_and_returns_focus_to_the_trigger() {
        let mut page = Page::new();
        let parts = build(&page, DialogOptions::default());
        page.run(|| page.click(&parts.trigger));
        page.run(|| page.key(InputKey::Escape, Modifiers::NONE));
        assert!(!parts.state.is_open());
        page.frame();
        assert!(!is_showing(&parts.content));
        assert_eq!(
            attr(&parts.trigger, "aria-expanded").as_deref(),
            Some("false")
        );
        assert_eq!(page.focused(), "trigger");
    }

    #[test]
    fn a_close_event_that_arrives_after_reopening_leaves_the_dialog_open() {
        let mut page = Page::new();
        let parts = build(&page, DialogOptions::default());
        page.run(|| page.click(&parts.trigger));
        // Closed and opened again before the frame that fires `close`.
        page.run(|| page.click(&parts.close));
        page.run(|| parts.state.set_open(true));
        assert!(is_showing(&parts.content));
        page.frame();
        assert!(parts.state.is_open());
        assert!(is_showing(&parts.content));
    }

    #[test]
    fn the_close_button_closes() {
        let mut page = Page::new();
        let parts = build(&page, DialogOptions::default());
        page.run(|| page.click(&parts.trigger));
        page.run(|| page.click(&parts.close));
        assert!(!parts.state.is_open());
        page.frame();
        assert!(!is_showing(&parts.content));
        assert_eq!(page.focused(), "trigger");
    }

    #[test]
    fn tab_wraps_inside_the_dialog() {
        let page = Page::new();
        let parts = build(&page, DialogOptions::default());
        page.run(|| page.click(&parts.trigger));
        assert_eq!(page.focused(), "name");
        for expected in ["username", "close", "name"] {
            page.run(|| page.key(InputKey::Tab, Modifiers::NONE));
            assert_eq!(page.focused(), expected);
        }
        page.run(|| page.key(InputKey::Tab, Modifiers::SHIFT));
        assert_eq!(page.focused(), "close");
    }

    fn controlled(page: &Page, open: bool) -> (Parts, Signal<bool>, Rc<RefCell<Vec<bool>>>) {
        let requests = Rc::new(RefCell::new(Vec::new()));
        let sink = requests.clone();
        let signal = page.run(|| create_signal(open));
        let options = DialogOptions {
            open: Some(signal),
            on_open_change: Some(Rc::new(move |value| sink.borrow_mut().push(value))),
            ..DialogOptions::default()
        };
        (build(page, options), signal, requests)
    }

    #[test]
    fn a_dialog_that_goes_away_before_it_opens_stays_closed() {
        let mut page = Page::new();
        let parts = RefCell::new(None);
        // Opened before it is in the document, so it waits for a frame.
        let scope =
            page.run(|| div::create_scope(|| *parts.borrow_mut() = Some(controlled(&page, true))));
        div::dispose_scope(scope);
        page.frame();
        let (parts, ..) = parts.take().unwrap();
        assert!(!is_showing(&parts.content));
    }

    #[test]
    fn a_controlled_dialog_reports_escape_and_waits_for_its_caller() {
        let mut page = Page::new();
        let (parts, open, requests) = controlled(&page, true);
        page.frame();
        assert!(
            is_showing(&parts.content),
            "opens once it is in the document"
        );
        page.run(|| page.key(InputKey::Escape, Modifiers::NONE));
        page.frame();
        assert_eq!(*requests.borrow(), [false]);
        assert!(is_showing(&parts.content), "the caller kept it open");
        page.run(|| open.set(false));
        page.frame();
        assert!(!is_showing(&parts.content));
        assert_eq!(*requests.borrow(), [false]);
    }

    #[test]
    fn a_controlled_dialog_reports_request_close_and_waits_for_its_caller() {
        let mut page = Page::new();
        let (parts, _, requests) = controlled(&page, true);
        page.frame();
        page.run(|| parts.content.request_close(None).unwrap());
        page.frame();
        assert_eq!(*requests.borrow(), [false]);
        assert!(is_showing(&parts.content));
    }

    #[test]
    fn a_close_the_state_did_not_ask_for_is_reported() {
        let mut page = Page::new();
        let (parts, _, requests) = controlled(&page, true);
        page.frame();
        page.run(|| parts.content.close(None).unwrap());
        page.frame();
        assert_eq!(*requests.borrow(), [false]);
        assert!(
            is_showing(&parts.content),
            "opened again: the caller kept it open"
        );

        let mut page = Page::new();
        let parts = build(&page, DialogOptions::default());
        page.run(|| page.click(&parts.trigger));
        page.run(|| parts.content.close(None).unwrap());
        page.frame();
        assert!(!parts.state.is_open());
        assert_eq!(
            attr(&parts.trigger, "aria-expanded").as_deref(),
            Some("false")
        );
    }

    /// A press on the backdrop. Div draws no `::backdrop` yet, so a real
    /// press outside the dialog reaches no element; the event is dispatched
    /// as Chromium delivers it, to the dialog at a point outside its box.
    #[test]
    fn a_press_on_the_backdrop_closes_and_one_inside_does_not() {
        let page = Page::new();
        let parts = build(&page, DialogOptions::default());
        page.run(|| page.click(&parts.trigger));
        let rect = parts.content.bounding_rect().unwrap().expect("a box");
        let press = |x: f32, y: f32| {
            let mut event = Event::new("pointerdown", true, true);
            event.mouse_x = x;
            event.mouse_y = y;
            page.run(|| {
                page.document
                    .dispatch_event(&parts.content, &event)
                    .unwrap()
            });
        };
        press(rect.x + 1.0, rect.y + 1.0);
        assert!(parts.state.is_open(), "a press on the dialog's padding");
        press(rect.x - 1.0, rect.y - 1.0);
        assert!(!parts.state.is_open(), "a press on the backdrop");
    }

    #[test]
    fn an_uncontrolled_default_open_dialog_opens_once_in_the_document() {
        let mut page = Page::new();
        let options = DialogOptions {
            default_open: true,
            ..DialogOptions::default()
        };
        let parts = build(&page, options);
        page.frame();
        assert!(is_showing(&parts.content));
        assert_eq!(
            attr(&parts.trigger, "aria-expanded").as_deref(),
            Some("true")
        );
    }
}
