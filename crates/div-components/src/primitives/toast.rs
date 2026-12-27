//! Toasts: brief, non-modal messages in a fixed region of the window,
//! written for Div from the WAI-ARIA "status" and "alert" live-region roles
//! (WAI-ARIA 1.2, sections 5.3.3 and the `aria-live` property).
//!
//! A [`ToasterState`] owns one region, a `section` labelled
//! "Notifications". [`ToasterState::push`] puts a toast at the top of it:
//!
//! - each toast is its own live region: `role="status"` with
//!   `aria-live="polite"`, or for errors `role="alert"` with
//!   `aria-live="assertive"`, both `aria-atomic="true"`, and the same role
//!   and politeness in Div's accessibility tree;
//! - newest first, in document order and on screen;
//! - it dismisses itself after its duration (4 seconds by default) on the
//!   document's frame clock; the clock pauses while the pointer is over the
//!   toast, so a reader can stop it (WCAG 2.2 SC 2.2.1), and resumes with
//!   the time that was left;
//! - [`ToastHandle::dismiss`] or [`ToasterState::dismiss`] remove it
//!   sooner.
//!
//! The layout, stacking and timing are this crate's own: shadcn's Toaster
//! themes the `sonner` package, whose behavior is not reproduced (no
//! swiping, no collapsed stack, no visible-toast limit, no keyboard
//! shortcut to focus the region, no pause while the window is hidden).

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use div::prelude::{current_document, dispose_scope, on_cleanup, Element, WeakElement};
use div::scope::{__create_scope_in, __current_scope};
use div::{AccessibilityLive, AccessibilityRole, ScopeId};

use super::roving_focus::{listen, set_attribute};
use super::timer::{after, FrameTimer};

/// How long a toast stays by default, in milliseconds.
pub const DEFAULT_DURATION_MS: f64 = 4000.0;

/// The kind of a toast. Sonner distinguishes them by icon; here they
/// differ in `data-type` and, for errors, in politeness.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ToastVariant {
    /// A plain message.
    #[default]
    Default,
    /// Something succeeded.
    Success,
    /// Information.
    Info,
    /// A warning.
    Warning,
    /// An error, announced assertively.
    Error,
}

impl ToastVariant {
    /// The `data-type` value.
    pub fn name(self) -> &'static str {
        match self {
            ToastVariant::Default => "default",
            ToastVariant::Success => "success",
            ToastVariant::Info => "info",
            ToastVariant::Warning => "warning",
            ToastVariant::Error => "error",
        }
    }
}

/// A toast's id, unique within its toaster.
pub type ToastId = u64;

struct Entry {
    id: ToastId,
    element: Element,
    /// The region it is in, by its number.
    region: u64,
    /// Owns what the content's components and texts created.
    scope: Cell<Option<ScopeId>>,
    duration_ms: f64,
    /// When the running clock started, in document time, and the time left
    /// at that moment.
    started_ms: Cell<f64>,
    remaining_ms: Cell<f64>,
    timer: RefCell<Option<FrameTimer>>,
}

#[derive(Default)]
struct Toaster {
    /// The last region built, until its component goes away.
    region: RefCell<Option<WeakElement>>,
    /// The scope that region was built in, which owns its toasts' scopes.
    scope: Cell<Option<ScopeId>>,
    /// How many regions were built: the number of the last one.
    regions: Cell<u64>,
    toasts: RefCell<Vec<Rc<Entry>>>,
    next_id: Cell<ToastId>,
}

/// One toaster's region and toasts. Clones share them.
#[derive(Clone, Default)]
pub struct ToasterState {
    toaster: Rc<Toaster>,
}

/// One toast, for dismissing it.
#[derive(Clone)]
pub struct ToastHandle {
    toaster: Weak<Toaster>,
    id: ToastId,
}

impl ToastHandle {
    /// The toast's id.
    pub fn id(&self) -> ToastId {
        self.id
    }

    /// Remove the toast, if it is still shown.
    pub fn dismiss(&self) {
        if let Some(toaster) = self.toaster.upgrade() {
            ToasterState { toaster }.dismiss(self.id);
        }
    }
}

impl ToasterState {
    /// A toaster with no region yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// The region: a `section` with `aria-label="Notifications"` that
    /// holds the toasts. Build one per state and put it in the document.
    /// Its toasts go when the component that built it does.
    pub fn region(&self) -> Element {
        let region = create("section");
        set_attribute(&region, "aria-label", "Notifications");
        set_attribute(&region, "tabindex", "-1");
        *self.toaster.region.borrow_mut() = Some(region.downgrade());
        self.toaster.scope.set(__current_scope());
        let number = self.toaster.regions.get() + 1;
        self.toaster.regions.set(number);
        let toaster = Rc::downgrade(&self.toaster);
        on_cleanup(move || {
            if let Some(toaster) = toaster.upgrade() {
                ToasterState { toaster }.end_region(number);
            }
        });
        region
    }

    /// The component that built the region `number` goes away, and its toasts
    /// with it. A page built anew may have its region already.
    fn end_region(&self, number: u64) {
        if self.toaster.regions.get() == number {
            self.toaster.region.borrow_mut().take();
            self.toaster.scope.set(None);
        }
        let ended: Vec<_> = {
            let mut toasts = self.toaster.toasts.borrow_mut();
            let all = std::mem::take(&mut *toasts);
            let (ended, kept) = all.into_iter().partition(|entry| entry.region == number);
            *toasts = kept;
            ended
        };
        for entry in ended {
            end(&entry);
        }
    }

    /// Whether the state has a region, in the document or about to be.
    pub fn has_region(&self) -> bool {
        self.region_element().is_some()
    }

    /// Put a toast at the top of the region: `content(handle)` builds what
    /// it shows, which goes inside the toast's live-region element. The
    /// toast dismisses itself after `duration_ms` (not at all when
    /// infinite).
    ///
    /// What `content` creates belongs to the toast and goes with it.
    ///
    /// Once the region is gone, nothing is shown: the handle is of a toast
    /// that has been dismissed.
    ///
    /// # Panics
    ///
    /// If the state never had a region.
    pub fn push(
        &self,
        variant: ToastVariant,
        duration_ms: f64,
        content: impl FnOnce(&ToastHandle) -> Element,
    ) -> ToastHandle {
        assert!(
            self.toaster.regions.get() > 0,
            "push a toast after the Toaster's region is built"
        );
        let id = self.toaster.next_id.get() + 1;
        self.toaster.next_id.set(id);
        let handle = ToastHandle {
            toaster: Rc::downgrade(&self.toaster),
            id,
        };
        let Some(region) = self.region_element() else {
            return handle;
        };
        let mut shown = None;
        let scope = __create_scope_in(self.toaster.scope.get(), || {
            shown = Some(self.show(&region, &handle, variant, duration_ms, content));
        });
        if let Some(entry) = shown {
            entry.scope.set(Some(scope));
        }
        handle
    }

    /// Build a toast in the current scope and put it in the region.
    fn show(
        &self,
        region: &Element,
        handle: &ToastHandle,
        variant: ToastVariant,
        duration_ms: f64,
        content: impl FnOnce(&ToastHandle) -> Element,
    ) -> Rc<Entry> {
        let id = handle.id;
        let toast = create("div");
        let (role, live, platform_role, platform_live) = if variant == ToastVariant::Error {
            (
                "alert",
                "assertive",
                AccessibilityRole::Alert,
                AccessibilityLive::Assertive,
            )
        } else {
            (
                "status",
                "polite",
                AccessibilityRole::Status,
                AccessibilityLive::Polite,
            )
        };
        set_attribute(&toast, "role", role);
        set_attribute(&toast, "aria-live", live);
        set_attribute(&toast, "aria-atomic", "true");
        set_attribute(&toast, "data-type", variant.name());
        set_attribute(&toast, "data-toast-id", &id.to_string());
        toast
            .set_accessibility_role(platform_role)
            .unwrap_or_else(|error| panic!("set the toast's role: {error}"));
        toast
            .set_accessibility_live(platform_live)
            .unwrap_or_else(|error| panic!("set the toast's politeness: {error}"));
        let body = content(handle);
        toast
            .append_child(&body)
            .unwrap_or_else(|error| panic!("fill the toast: {error}"));

        match region.first_child().ok().flatten() {
            Some(first) => region.insert_before(&toast, &first),
            None => region.append_child(&toast),
        }
        .unwrap_or_else(|error| panic!("show the toast: {error}"));

        let entry = Rc::new(Entry {
            id,
            element: toast.clone(),
            region: self.toaster.regions.get(),
            scope: Cell::new(None),
            duration_ms,
            started_ms: Cell::new(0.0),
            remaining_ms: Cell::new(duration_ms),
            timer: RefCell::new(None),
        });
        self.toaster.toasts.borrow_mut().insert(0, entry.clone());
        self.start_clock(&entry);

        let state = Rc::downgrade(&self.toaster);
        let weak = Rc::downgrade(&entry);
        listen(&toast, "pointerenter", move |_| {
            if let (Some(_), Some(entry)) = (state.upgrade(), weak.upgrade()) {
                pause_clock(&entry);
            }
        });
        let state = Rc::downgrade(&self.toaster);
        let weak = Rc::downgrade(&entry);
        listen(&toast, "pointerleave", move |_| {
            if let (Some(toaster), Some(entry)) = (state.upgrade(), weak.upgrade()) {
                ToasterState { toaster }.start_clock(&entry);
            }
        });
        entry
    }

    /// Remove the toast `id`, if it is still shown.
    pub fn dismiss(&self, id: ToastId) {
        let entry = {
            let mut toasts = self.toaster.toasts.borrow_mut();
            let Some(index) = toasts.iter().position(|entry| entry.id == id) else {
                return;
            };
            toasts.remove(index)
        };
        // A toast's own button may be dismissing it from inside its click;
        // Div's dispatch allows removing the target. The element leaves
        // first: a button with the focus gets its last events while what its
        // listeners read still works.
        let removed = entry.element.clone().remove();
        end(&entry);
        removed.unwrap_or_else(|error| panic!("remove the toast: {error}"));
    }

    /// The ids of the toasts shown, newest first.
    pub fn toasts(&self) -> Vec<ToastId> {
        self.toaster
            .toasts
            .borrow()
            .iter()
            .map(|entry| entry.id)
            .collect()
    }

    /// The element of the toast `id`, while it is shown.
    pub fn toast_element(&self, id: ToastId) -> Option<Element> {
        self.toaster
            .toasts
            .borrow()
            .iter()
            .find(|entry| entry.id == id)
            .map(|entry| entry.element.clone())
    }

    fn region_element(&self) -> Option<Element> {
        self.toaster
            .region
            .borrow()
            .as_ref()
            .and_then(WeakElement::upgrade)
    }

    /// Run the entry's clock with the time it has left.
    fn start_clock(&self, entry: &Rc<Entry>) {
        if !entry.duration_ms.is_finite() || entry.timer.borrow().is_some() {
            return;
        }
        entry
            .started_ms
            .set(current_document().get_time().unwrap_or(0.0));
        let toaster = Rc::downgrade(&self.toaster);
        let id = entry.id;
        let timer = after(entry.remaining_ms.get(), move || {
            if let Some(toaster) = toaster.upgrade() {
                ToasterState { toaster }.dismiss(id);
            }
        });
        *entry.timer.borrow_mut() = Some(timer);
    }
}

/// Stop the clock of a toast that goes away and free what its content created.
fn end(entry: &Entry) {
    if let Some(timer) = entry.timer.borrow_mut().take() {
        timer.cancel();
    }
    if let Some(scope) = entry.scope.take() {
        dispose_scope(scope);
    }
}

/// Stop the entry's clock, keeping the time it has left.
fn pause_clock(entry: &Entry) {
    let Some(timer) = entry.timer.borrow_mut().take() else {
        return;
    };
    timer.cancel();
    let now = current_document().get_time().unwrap_or(0.0);
    let elapsed = (now - entry.started_ms.get()).max(0.0);
    entry
        .remaining_ms
        .set((entry.remaining_ms.get() - elapsed).max(0.0));
}

fn create(tag: &str) -> Element {
    Element::create(&current_document(), tag).expect("create an element")
}
