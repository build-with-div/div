//! Dismissing a non-modal layer (the popover, the hover card) by a press
//! outside it or Escape, as Radix's `DismissableLayer` is documented to
//! behave. Written for Div from that documented behaviour and the WAI-ARIA
//! Authoring Practices Guide; it is not a port.
//!
//! The layers use `popover="manual"` rather than the platform's light
//! dismiss so that every way of closing goes through their state, and the
//! styled content animates out first ([`super::presence`]).
//!
//! - A `pointerdown` outside the content and its trigger dismisses it. A
//!   part shown inside the content's subtree (a select's list, a menu or a
//!   tooltip, which [`super::popup::mount_above`] mounts in the top-layer
//!   element they open from) counts as inside. While such a list or menu is
//!   modal, a press outside it closes it alone.
//! - Escape dismisses only the topmost open layer, and only if nothing
//!   inside handled it first (a select or menu calls `preventDefault` when
//!   its Escape closes it). Handling it calls `preventDefault`, so the
//!   platform's close request does not follow, and a dialog around the
//!   layer leaves Escape to it ([`has_open_layer_within`]).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use div::prelude::{current_document, Element, WeakElement};
use div::ListenerHandle;

use super::keys::Key;
use super::popup::has_modal_popup_within;

thread_local! {
    /// The open layers' ids and contents, the topmost last.
    static OPEN: RefCell<Vec<(u64, WeakElement)>> = const { RefCell::new(Vec::new()) };
    static NEXT: Cell<u64> = const { Cell::new(0) };
}

/// An open layer's listeners; dropping it stops them and takes the layer off
/// the stack.
pub(crate) struct Layer {
    id: u64,
    listeners: Vec<ListenerHandle>,
}

impl Layer {
    /// Dismiss `content` (shown with its `trigger`) by calling `dismiss` on a
    /// press outside both or on Escape while it is the topmost layer. Needs
    /// a current document.
    pub(crate) fn open(
        content: &Element,
        trigger: Option<WeakElement>,
        dismiss: impl Fn() + 'static,
    ) -> Self {
        let id = NEXT.with(|next| {
            let id = next.get();
            next.set(id + 1);
            id
        });
        OPEN.with(|open| open.borrow_mut().push((id, content.downgrade())));
        let dismiss = Rc::new(dismiss);
        let document = current_document();
        let (inside, on_press) = (content.downgrade(), dismiss.clone());
        let pressed = document
            .on("pointerdown", move |event| {
                let Some(content) = inside.upgrade() else {
                    return;
                };
                let Some(target) = event.target() else {
                    return;
                };
                let within = |element: &Element| element.contains(&target).unwrap_or(false);
                let on_trigger = trigger
                    .as_ref()
                    .and_then(WeakElement::upgrade)
                    .is_some_and(|trigger| within(&trigger));
                if !within(&content) && !on_trigger && !has_modal_popup_within(&content) {
                    on_press();
                }
            })
            .expect("listen for presses");
        let keyed = document
            .on("keydown", move |event| {
                if Key::of(event) != Some(Key::Escape) || event.default_prevented() {
                    return;
                }
                let topmost =
                    OPEN.with(|open| open.borrow().last().map(|(top, _)| *top) == Some(id));
                if topmost {
                    event.prevent_default();
                    dismiss();
                }
            })
            .expect("listen for Escape");
        Self {
            id,
            listeners: vec![pressed, keyed],
        }
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        for listener in self.listeners.drain(..) {
            let _ = listener.remove();
        }
        let id = self.id;
        OPEN.with(|open| open.borrow_mut().retain(|(open, _)| *open != id));
    }
}

/// Whether an open layer sits inside `root`: Escape is then that layer's
/// (the topmost's), and a dialog around it leaves Escape to it.
pub(crate) fn has_open_layer_within(root: &Element) -> bool {
    OPEN.with(|open| {
        open.borrow().iter().any(|(_, content)| {
            content
                .upgrade()
                .is_some_and(|content| root.contains(&content).unwrap_or(false))
        })
    })
}
