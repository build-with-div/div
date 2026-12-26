//! Toast: shadcn/ui's `sonner.tsx` Toaster and `toast()`, built on the
//! [`ToasterState`] primitive.
//!
//! shadcn's Toaster only themes the `sonner` package: `--normal-bg:
//! var(--popover)`, `--normal-text: var(--popover-foreground)`,
//! `--normal-border: var(--border)`, `--border-radius: var(--radius)`. The
//! toasts here use those tokens with shadcn's `shadow-lg` and `text-sm`;
//! everything else is this crate's own layout, not Sonner's:
//!
//! - the region is fixed 16px from the window's bottom right corner (or
//!   another [`ToasterPosition`]), 360px wide, toasts 8px apart, newest at
//!   the top;
//! - a toast is a row with 16px padding: the title (`font-medium`) over
//!   the description (`text-muted-foreground`), then the action (a default
//!   extra-small [`Button`]) and, when asked for, a ghost close button.
//!
//! Success, info, warning and error toasts lead with shadcn's icons
//! (CircleCheck, Info, TriangleAlert, OctagonX); the close button is a
//! ghost button with an X icon. Gaps: Sonner draws its close button as a
//! circle on the toast's corner; Loader2 waits for loading toasts; Sonner's
//! own styles, animations, swipe to dismiss and
//! collapsed stack are not reproduced; promise and loading toasts are not
//! built.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use div::prelude::*;

use crate::css::{black_shadow, set, set_border, set_border_color, set_box_shadow, styled};
use crate::icons::{icon_element, Icon, LucideIcon, LucideIconProps};
use crate::primitives::toast::{ToastHandle, ToastVariant, ToasterState, DEFAULT_DURATION_MS};
use crate::theme::{look, Look};
use crate::{Button, ButtonProps, ButtonSize, ButtonVariant};

/// The corner or edge of the window a [`Toaster`] sits at.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ToasterPosition {
    /// Top left.
    TopLeft,
    /// Top center.
    TopCenter,
    /// Top right.
    TopRight,
    /// Bottom left.
    BottomLeft,
    /// Bottom center.
    BottomCenter,
    /// Bottom right, the default.
    #[default]
    BottomRight,
}

impl ToasterPosition {
    /// The `data-position` value.
    pub fn name(self) -> &'static str {
        match self {
            ToasterPosition::TopLeft => "top-left",
            ToasterPosition::TopCenter => "top-center",
            ToasterPosition::TopRight => "top-right",
            ToasterPosition::BottomLeft => "bottom-left",
            ToasterPosition::BottomCenter => "bottom-center",
            ToasterPosition::BottomRight => "bottom-right",
        }
    }
}

/// A button on a toast that runs `on_click` and dismisses the toast.
#[derive(Clone)]
pub struct ToastAction {
    /// The button's text.
    pub label: String,
    /// Run when the button is pressed, before the toast is dismissed.
    pub on_click: Rc<dyn Fn()>,
}

/// What a toast shows and how long it stays.
#[derive(Clone)]
pub struct ToastOptions {
    /// The message.
    pub title: String,
    /// A second line under the title.
    pub description: Option<String>,
    /// A button that acts on the toast's subject.
    pub action: Option<ToastAction>,
    /// The kind of message.
    pub variant: ToastVariant,
    /// Milliseconds before the toast dismisses itself; infinite keeps it.
    pub duration_ms: f64,
    /// Whether the toast has a close button.
    pub close_button: bool,
}

impl ToastOptions {
    /// A default toast with `title` that stays 4 seconds.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            description: None,
            action: None,
            variant: ToastVariant::Default,
            duration_ms: DEFAULT_DURATION_MS,
            close_button: false,
        }
    }

    /// With a description.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// With an action button.
    pub fn action(mut self, label: impl Into<String>, on_click: impl Fn() + 'static) -> Self {
        self.action = Some(ToastAction {
            label: label.into(),
            on_click: Rc::new(on_click),
        });
        self
    }

    /// Of `variant`.
    pub fn variant(mut self, variant: ToastVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Staying `duration_ms` milliseconds (infinite: until dismissed).
    pub fn duration_ms(mut self, duration_ms: f64) -> Self {
        self.duration_ms = duration_ms;
        self
    }

    /// With a close button.
    pub fn close_button(mut self) -> Self {
        self.close_button = true;
        self
    }
}

impl From<&str> for ToastOptions {
    fn from(title: &str) -> Self {
        ToastOptions::new(title)
    }
}

impl From<String> for ToastOptions {
    fn from(title: String) -> Self {
        ToastOptions::new(title)
    }
}

struct Shared {
    state: ToasterState,
    look: Cell<Look>,
    built: Cell<bool>,
    /// The root element of the document its region is in.
    root: RefCell<Option<WeakElement>>,
}

/// One toaster, for raising toasts on it. Give it to a [`Toaster`] to show
/// its region; clones share it.
#[derive(Clone)]
pub struct Toasts {
    shared: Rc<Shared>,
}

impl Default for Toasts {
    fn default() -> Self {
        Self::new()
    }
}

thread_local! {
    /// The toasters [`toast`] chooses from, in the order their [`Toaster`]s
    /// were built.
    static TOASTERS: RefCell<Vec<Weak<Shared>>> = const { RefCell::new(Vec::new()) };
}

impl Toasts {
    /// A toaster that is not shown yet.
    pub fn new() -> Self {
        Self {
            shared: Rc::new(Shared {
                state: ToasterState::new(),
                look: Cell::new(Look::PAGE),
                built: Cell::new(false),
                root: RefCell::new(None),
            }),
        }
    }

    /// The behavior underneath, for its toast list and elements.
    pub fn state(&self) -> &ToasterState {
        &self.shared.state
    }

    /// Raise a toast, newest at the top. Once its [`Toaster`] has gone away,
    /// this shows nothing and returns the handle of a dismissed toast.
    ///
    /// # Panics
    ///
    /// If no [`Toaster`] has shown this toaster yet.
    pub fn toast(&self, options: impl Into<ToastOptions>) -> ToastHandle {
        assert!(
            self.shared.built.get(),
            "raise toasts after a Toaster shows them"
        );
        let options = options.into();
        let look = self.shared.look.get();
        self.shared
            .state
            .push(options.variant, options.duration_ms, |handle| {
                look.enter(|| toast_body(look, &options, handle))
            })
    }
}

/// Raise a toast on the last [`Toaster`] built in the current document that is
/// still there, as shadcn's `toast("Event has been created.")`. `None` when
/// there is none.
pub fn toast(options: impl Into<ToastOptions>) -> Option<ToastHandle> {
    let root = current_document().document_element();
    let toasters: Vec<_> = TOASTERS.with(|all| {
        let mut all = all.borrow_mut();
        all.retain(|shared| shared.strong_count() > 0);
        all.iter().filter_map(Weak::upgrade).collect()
    });
    let shared = toasters.into_iter().rev().find(|shared| {
        let its_root = shared.root.borrow().as_ref().and_then(WeakElement::upgrade);
        shared.state.has_region()
            && its_root.is_some_and(|its_root| its_root.is_same_node(&root).unwrap_or(false))
    })?;
    Some(Toasts { shared }.toast(options))
}

/// The toaster's region, fixed at `position` (bottom right when omitted).
/// Toasts raised on `toasts` (a new toaster when omitted) or with
/// [`toast`] appear in it. Build one per app.
#[allow(non_snake_case)]
#[component]
pub fn Toaster(
    #[prop(optional, into)] toasts: Option<Toasts>,
    #[prop(optional, into)] position: Option<ToasterPosition>,
) -> ViewNode {
    let toasts = toasts.unwrap_or_default();
    let position = position.unwrap_or_default();
    toasts.shared.look.set(look());
    toasts.shared.built.set(true);
    let root = current_document().document_element().downgrade();
    *toasts.shared.root.borrow_mut() = Some(root);
    TOASTERS.with(|all| {
        let mut all = all.borrow_mut();
        let this = Rc::downgrade(&toasts.shared);
        all.retain(|shared| shared.strong_count() > 0 && !shared.ptr_eq(&this));
        all.push(this);
    });

    let region = toasts.shared.state.region();
    styled(
        &region,
        "sonner",
        &[
            ("position", "fixed"),
            ("z-index", "100"),
            ("width", "360px"),
            ("max-width", "calc(100vw - 32px)"),
            ("display", "flex"),
            ("gap", "8px"),
        ],
    );
    region
        .set_attribute("data-position", position.name())
        .expect("set data-position");
    let (vertical, horizontal) = match position {
        ToasterPosition::TopLeft => ("top", "left"),
        ToasterPosition::TopCenter => ("top", "center"),
        ToasterPosition::TopRight => ("top", "right"),
        ToasterPosition::BottomLeft => ("bottom", "left"),
        ToasterPosition::BottomCenter => ("bottom", "center"),
        ToasterPosition::BottomRight => ("bottom", "right"),
    };
    // Newest first in the document; at the top of the region either way.
    set(&region, &[("flex-direction", "column"), (vertical, "16px")]);
    match horizontal {
        // Both insets with auto margins center the fixed-width region.
        "center" => set(
            &region,
            &[
                ("left", "0px"),
                ("right", "0px"),
                ("margin-left", "auto"),
                ("margin-right", "auto"),
            ],
        ),
        side => set(&region, &[(side, "16px")]),
    }
    // The view's scope keeps the toaster alive, so [`toast`] reaches a
    // Toaster built without a `toasts` prop until the view goes.
    let keep = toasts.clone();
    on_cleanup(move || drop(keep));
    ViewNode::Element(region)
}

/// The inside of one toast.
fn toast_body(theme: Look, options: &ToastOptions, handle: &ToastHandle) -> Element {
    let body = Element::create(&current_document(), "div").expect("create the toast");
    styled(
        &body,
        "toast",
        &[
            ("display", "flex"),
            ("align-items", "center"),
            ("gap", "12px"),
            ("width", "100%"),
            ("padding", "16px"),
            ("border-radius", &theme.radius(1.0)),
            ("background-color", theme.popover.css()),
            ("color", theme.popover_foreground.css()),
            // `text-sm`
            ("font-size", "14px"),
            ("line-height", "calc(1.25 / 0.875)"),
        ],
    );
    set_border(&body, "1");
    set_border_color(&body, theme.border);
    // `shadow-lg`
    set_box_shadow(
        &body,
        vec![
            black_shadow(0.0, 10.0, 15.0, -3.0, 0.1),
            black_shadow(0.0, 4.0, 6.0, -4.0, 0.1),
        ],
    );

    // shadcn's `icons` prop: `CircleCheckIcon`, `InfoIcon`,
    // `TriangleAlertIcon` and `OctagonXIcon`, each `size-4`.
    let icon = match options.variant {
        ToastVariant::Default => None,
        ToastVariant::Success => Some(Icon::CircleCheck),
        ToastVariant::Info => Some(Icon::Info),
        ToastVariant::Warning => Some(Icon::TriangleAlert),
        ToastVariant::Error => Some(Icon::OctagonX),
    };
    if let Some(icon) = icon {
        let svg = icon_element(icon, 16.0);
        svg.set_attribute("data-icon", icon.name())
            .expect("set data-icon");
        body.append_child(&svg).expect("append the icon");
    }

    let text = Element::create(&current_document(), "div").expect("create the text");
    styled(
        &text,
        "toast-content",
        &[
            ("display", "flex"),
            ("flex-direction", "column"),
            ("gap", "2px"),
            ("flex-grow", "1"),
            ("min-width", "0px"),
        ],
    );
    let title = Element::create(&current_document(), "div").expect("create the title");
    styled(&title, "toast-title", &[("font-weight", "500")]);
    title.set_text(&options.title).expect("set the title");
    text.append_child(&title).expect("append the title");
    if let Some(description) = &options.description {
        let line = Element::create(&current_document(), "div").expect("create the description");
        styled(&line, "toast-description", &[]);
        set(&line, &[("color", theme.muted_foreground.css())]);
        line.set_text(description).expect("set the description");
        text.append_child(&line).expect("append the description");
    }
    body.append_child(&text).expect("append the text");

    if let Some(action) = &options.action {
        let label = action.label.clone();
        let button = view! {
            <Button variant={ButtonVariant::Default} size={ButtonSize::Xs} disabled={false}>
                {label}
            </Button>
        };
        let ViewNode::Element(button) = button else {
            panic!("a Button is an element");
        };
        button
            .set_attribute("data-button", "action")
            .expect("set data-button");
        let on_click = action.on_click.clone();
        let handle = handle.clone();
        button
            .on("click", move |_| {
                on_click();
                handle.dismiss();
            })
            .expect("listen for the action");
        body.append_child(&button).expect("append the action");
    }
    if options.close_button {
        let button = view! {
            <Button variant={ButtonVariant::Ghost} size={ButtonSize::Xs} disabled={false}>
                <LucideIcon icon={Icon::X} />
            </Button>
        };
        let ViewNode::Element(button) = button else {
            panic!("a Button is an element");
        };
        button
            .set_attribute("data-button", "close")
            .expect("set data-button");
        button
            .set_attribute("aria-label", "Close toast")
            .expect("set aria-label");
        let handle = handle.clone();
        button
            .on("click", move |_| handle.dismiss())
            .expect("listen for close");
        body.append_child(&button).expect("append the close button");
    }
    body
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use div::prelude::{with_document, Document, Element};
    use div::{Modifiers, MouseButton, MouseEventType};

    use super::*;
    use crate::Theme;

    struct Page {
        document: Document,
        time_ms: f64,
        toasts: Toasts,
        region: Element,
    }

    impl Page {
        fn new(position: ToasterPosition, theme: Theme) -> Self {
            let document = Document::new(800, 600).unwrap();
            let toasts = Toasts::new();
            let region = with_document(&document, || {
                crate::with_theme(theme, || {
                    let toasts = toasts.clone();
                    let view = view! { <Toaster toasts={toasts} position={position} /> };
                    let ViewNode::Element(region) = view else {
                        panic!("the region is an element");
                    };
                    region
                })
            });
            document.body().append_child(&region).unwrap();
            let mut page = Page {
                document,
                time_ms: 0.0,
                toasts,
                region,
            };
            page.frame();
            page
        }

        fn run<R>(&self, f: impl FnOnce() -> R) -> R {
            with_document(&self.document, f)
        }

        fn toast(&self, options: impl Into<ToastOptions>) -> ToastHandle {
            self.run(|| self.toasts.toast(options))
        }

        fn frame(&mut self) {
            self.time_ms += 1000.0 / 60.0;
            self.document.begin_frame(self.time_ms).unwrap();
        }

        /// Run frames until the clock reaches `time_ms`.
        fn frames_until(&mut self, time_ms: f64) {
            while self.time_ms + 1000.0 / 60.0 <= time_ms {
                self.frame();
            }
        }

        fn mouse(&self, kind: MouseEventType, (x, y): (f32, f32)) {
            self.run(|| {
                self.document
                    .dispatch_mouse_event(kind, x, y, MouseButton::Main, Modifiers::NONE)
                    .unwrap()
            });
        }

        fn click(&self, element: &Element) {
            let point = center(element);
            for kind in [
                MouseEventType::Move,
                MouseEventType::Down,
                MouseEventType::Up,
            ] {
                self.mouse(kind, point);
            }
        }

        fn shown(&self, handle: &ToastHandle) -> Option<Element> {
            self.toasts
                .state()
                .toast_element(handle.id())
                .filter(|element| element.is_connected().unwrap())
        }
    }

    fn rect(element: &Element) -> div::Rect {
        element.bounding_rect().unwrap().expect("a box")
    }

    fn center(element: &Element) -> (f32, f32) {
        let rect = rect(element);
        (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
    }

    fn attr(element: &Element, name: &str) -> Option<String> {
        element.get_attribute(name).unwrap()
    }

    fn slot(element: &Element, slot: &str) -> Option<Element> {
        if attr(element, "data-slot").as_deref() == Some(slot) {
            return Some(element.clone());
        }
        let mut child = element.first_child().unwrap();
        while let Some(node) = child {
            if let Some(found) = super::tests::slot(&node, slot) {
                return Some(found);
            }
            child = node.next_sibling().unwrap();
        }
        None
    }

    fn button(element: &Element, kind: &str) -> Option<Element> {
        if attr(element, "data-button").as_deref() == Some(kind) {
            return Some(element.clone());
        }
        let mut child = element.first_child().unwrap();
        while let Some(node) = child {
            if let Some(found) = button(&node, kind) {
                return Some(found);
            }
            child = node.next_sibling().unwrap();
        }
        None
    }

    #[test]
    fn a_toast_appears_in_the_bottom_right_corner_with_its_text() {
        let page = Page::new(ToasterPosition::BottomRight, Theme::LIGHT);
        assert_eq!(
            attr(&page.region, "aria-label").as_deref(),
            Some("Notifications")
        );
        assert_eq!(
            page.region.local_name().unwrap().as_deref(),
            Some("section")
        );
        let handle = page.toast(
            ToastOptions::new("Event has been created.")
                .description("Sunday, December 03, 2023 at 9:00 AM"),
        );
        let toast = page.shown(&handle).expect("the toast is shown");
        assert_eq!(attr(&toast, "role").as_deref(), Some("status"));
        assert_eq!(attr(&toast, "aria-live").as_deref(), Some("polite"));
        assert_eq!(attr(&toast, "aria-atomic").as_deref(), Some("true"));
        assert_eq!(attr(&toast, "data-type").as_deref(), Some("default"));
        let title = slot(&toast, "toast-title").expect("a title");
        assert_eq!(title.text_content().unwrap(), "Event has been created.");
        let description = slot(&toast, "toast-description").expect("a description");
        assert_eq!(
            description.text_content().unwrap(),
            "Sunday, December 03, 2023 at 9:00 AM"
        );

        let region = rect(&page.region);
        assert_eq!(region.x + region.width, 800.0 - 16.0);
        assert_eq!(region.y + region.height, 600.0 - 16.0);
        assert_eq!(region.width, 360.0);
        let body = slot(&toast, "toast").expect("the toast body");
        let theme = Theme::LIGHT;
        let style = body.computed_style().unwrap();
        assert_eq!(*style.background_color(), theme.popover.color());
        assert_eq!(*style.color(), theme.popover_foreground.color());
        // With `DIV_TOAST_PNG` set, the test also writes the page there, with
        // a second toast that has an action and a close button.
        if let Ok(path) = std::env::var("DIV_TOAST_PNG") {
            page.run(|| crate::register_fonts(&page.document)).unwrap();
            set(&page.document.body(), &[("font-family", "Geist")]);
            page.toast(
                ToastOptions::new("Event has been created.")
                    .action("Undo", || {})
                    .close_button(),
            );
            page.document.render_to_png(path).unwrap();
        }
    }

    #[test]
    fn errors_are_assertive_and_variants_are_typed() {
        let page = Page::new(ToasterPosition::BottomRight, Theme::DARK);
        for variant in [
            ToastVariant::Default,
            ToastVariant::Success,
            ToastVariant::Info,
            ToastVariant::Warning,
            ToastVariant::Error,
        ] {
            let handle = page.toast(ToastOptions::new(variant.name()).variant(variant));
            let toast = page.shown(&handle).expect("shown");
            assert_eq!(attr(&toast, "data-type").as_deref(), Some(variant.name()));
            let (role, live) = if variant == ToastVariant::Error {
                ("alert", "assertive")
            } else {
                ("status", "polite")
            };
            assert_eq!(attr(&toast, "role").as_deref(), Some(role));
            assert_eq!(attr(&toast, "aria-live").as_deref(), Some(live));
        }
    }

    #[test]
    fn a_toast_dismisses_itself_after_four_seconds() {
        let mut page = Page::new(ToasterPosition::BottomRight, Theme::LIGHT);
        let start = page.time_ms;
        let handle = page.toast("Event has been created.");
        page.frames_until(start + DEFAULT_DURATION_MS - 20.0);
        assert!(page.shown(&handle).is_some(), "still shown before 4 s");
        page.frames_until(start + DEFAULT_DURATION_MS + 20.0);
        assert!(page.shown(&handle).is_none(), "gone after 4 s");
        assert!(page.toasts.state().toasts().is_empty());

        let kept = page.toast(ToastOptions::new("Kept").duration_ms(f64::INFINITY));
        let later = page.time_ms + 20_000.0;
        page.frames_until(later);
        assert!(page.shown(&kept).is_some());
    }

    #[test]
    fn hovering_pauses_the_clock() {
        let mut page = Page::new(ToasterPosition::BottomRight, Theme::LIGHT);
        let start = page.time_ms;
        let handle = page.toast("Paused");
        page.frames_until(start + 1000.0);
        let toast = page.shown(&handle).expect("shown");
        page.mouse(MouseEventType::Move, center(&toast));
        page.frames_until(start + 10_000.0);
        assert!(
            page.shown(&handle).is_some(),
            "the clock stops while hovered"
        );
        page.mouse(MouseEventType::Move, (5.0, 5.0));
        let left = page.time_ms;
        page.frames_until(left + 2900.0);
        assert!(page.shown(&handle).is_some(), "about 3 s were left");
        page.frames_until(left + 3100.0);
        assert!(page.shown(&handle).is_none());
    }

    #[test]
    fn toasts_stack_newest_on_top() {
        let page = Page::new(ToasterPosition::BottomRight, Theme::LIGHT);
        let first = page.toast("First");
        let second = page.toast("Second");
        assert_eq!(page.toasts.state().toasts(), vec![second.id(), first.id()]);
        let top = page.region.first_child().unwrap().expect("a toast");
        assert_eq!(attr(&top, "data-toast-id"), Some(second.id().to_string()));
        let older = rect(&page.shown(&first).unwrap());
        let newer = rect(&page.shown(&second).unwrap());
        assert!(
            newer.y + newer.height <= older.y,
            "{newer:?} above {older:?}"
        );
        assert_eq!(older.y + older.height, 600.0 - 16.0);

        second.dismiss();
        assert_eq!(page.toasts.state().toasts(), vec![first.id()]);
    }

    #[test]
    fn the_action_runs_and_dismisses_and_close_dismisses() {
        let page = Page::new(ToasterPosition::BottomRight, Theme::LIGHT);
        let undone = Rc::new(Cell::new(0));
        let count = undone.clone();
        let handle = page.toast(
            ToastOptions::new("Event has been created.")
                .action("Undo", move || count.set(count.get() + 1)),
        );
        let toast = page.shown(&handle).unwrap();
        let action = button(&toast, "action").expect("an action");
        assert_eq!(action.text_content().unwrap(), "Undo");
        page.click(&action);
        assert_eq!(undone.get(), 1);
        assert!(page.shown(&handle).is_none());

        let handle = page.toast(ToastOptions::new("Closable").close_button());
        let toast = page.shown(&handle).unwrap();
        let close = button(&toast, "close").expect("a close button");
        assert_eq!(attr(&close, "aria-label").as_deref(), Some("Close toast"));
        page.click(&close);
        assert!(page.shown(&handle).is_none());
    }

    #[test]
    fn toast_uses_the_last_toaster_and_every_position_builds() {
        for position in [
            ToasterPosition::TopLeft,
            ToasterPosition::TopCenter,
            ToasterPosition::TopRight,
            ToasterPosition::BottomLeft,
            ToasterPosition::BottomCenter,
            ToasterPosition::BottomRight,
        ] {
            let page = Page::new(position, Theme::LIGHT);
            let handle = page
                .run(|| toast("Event has been created."))
                .expect("a toaster");
            let shown = page.shown(&handle).expect("on the last toaster");
            let region = rect(&page.region);
            let toast = rect(&shown);
            assert!(toast.y >= region.y);
            let (vertical, horizontal) = position.name().split_once('-').unwrap();
            match vertical {
                "top" => assert_eq!(region.y, 16.0),
                _ => assert_eq!(region.y + region.height, 600.0 - 16.0),
            }
            match horizontal {
                "left" => assert_eq!(region.x, 16.0),
                "right" => assert_eq!(region.x + region.width, 800.0 - 16.0),
                _ => assert_eq!(region.x + region.width / 2.0, 400.0),
            }
        }
    }

    /// A page with a `Toaster` that `shown` mounts and unmounts.
    fn leaving(toasts: &Toasts) -> (HeadlessApp, Signal<bool>) {
        let slot: Rc<Cell<Option<Signal<bool>>>> = Rc::default();
        let (out, toasts) = (slot.clone(), toasts.clone());
        let viewport = ViewportMetrics::from_logical_size(800.0, 600.0, 1.0).unwrap();
        let mut app = HeadlessApp::new(viewport).unwrap();
        app.mount(move || {
            let shown = create_signal(true);
            out.set(Some(shown));
            let page = move || {
                let toasts = toasts.clone();
                view! { <main><Toaster toasts={toasts} /></main> }
            };
            view! { <div>{Show(move || shown.get(), || ViewNode::Empty, page)}</div> }
        })
        .unwrap();
        (app, slot.get().unwrap())
    }

    #[test]
    fn a_toast_after_its_toaster_has_gone_shows_nothing() {
        let toasts = Toasts::new();
        let (app, shown) = leaving(&toasts);
        with_document(app.document(), || {
            let before = toasts.toast("Working");
            assert!(toasts.state().toast_element(before.id()).is_some());
            shown.set(false);
            assert!(
                toasts.state().toasts().is_empty(),
                "its toasts went with it"
            );
            let late = toasts.toast(ToastOptions::new("Saved").action("Undo", || ()));
            assert!(toasts.state().toast_element(late.id()).is_none());
            late.dismiss();
            before.dismiss();
            assert!(toast("Saved").is_none());
            // The page comes back, and so do the toasts.
            shown.set(true);
            let again = toasts.toast("Again");
            assert!(toasts.state().toast_element(again.id()).is_some());
            assert!(toast("Here too").is_some());
            assert_eq!(toasts.state().toasts().len(), 2);
        });
        // The clocks of the toasts that went do not run out later.
        app.advance_frames(400, 16.0).unwrap();
        assert!(toasts.state().toasts().is_empty());
    }

    #[test]
    fn toast_stays_in_its_document() {
        let first = Page::new(ToasterPosition::TopLeft, Theme::LIGHT);
        let second = Page::new(ToasterPosition::TopLeft, Theme::LIGHT);
        let handle = first.run(|| toast("In the first")).expect("a toaster");
        assert!(first.shown(&handle).is_some());
        assert!(second.toasts.state().toasts().is_empty());
        drop(second);
        assert!(first.run(|| toast("Still there")).is_some());
        let empty = Document::new(80, 40).unwrap();
        assert!(with_document(&empty, || toast("No toaster")).is_none());
    }

    #[test]
    fn toasts_free_what_their_buttons_created() {
        let page = Page::new(ToasterPosition::TopLeft, Theme::LIGHT);
        let raise = || {
            let options = ToastOptions::new("Saved").action("Undo", || ());
            page.toast(options.close_button())
        };
        raise().dismiss();
        let before = div::runtime::live_counts();
        for _ in 0..20 {
            let handle = raise();
            let toast = page.shown(&handle).expect("shown");
            page.run(|| button(&toast, "action").unwrap().click().unwrap());
            assert!(page.shown(&handle).is_none());
        }
        assert_eq!(div::runtime::live_counts(), before);
        let (one, two) = (raise(), raise());
        assert!(page.shown(&one).is_some() && page.shown(&two).is_some());
        assert!(div::runtime::live_counts().2 > before.2);
    }

    /// An effect that raises a toast and runs again does not end the toast.
    #[test]
    fn a_toast_belongs_to_its_toaster_and_not_to_the_effect_that_raised_it() {
        let page = Page::new(ToasterPosition::TopLeft, Theme::LIGHT);
        page.run(|| {
            let count = create_signal(0);
            let toasts = page.toasts.clone();
            create_effect(move || {
                if count.get() == 0 {
                    toasts.toast(ToastOptions::new("Saved").action("Undo", || ()));
                }
            });
            count.set(1);
        });
        let id = page.toasts.state().toasts()[0];
        let toast = page.toasts.state().toast_element(id).unwrap();
        assert_eq!(
            button(&toast, "action").unwrap().text_content().unwrap(),
            "Undo"
        );
    }
}
