//! The open and close animations of shadcn/ui's popups, from tw-animate-css.
//!
//! tw-animate-css (v1.4.0, MIT, vendored in
//! `tests/fidelity/components/reference/tw-animate-css/`) defines
//! `animate-in` as `animation: enter 150ms ease` and `animate-out` as
//! `animation: exit 150ms ease` over two keyframes:
//!
//! ```css
//! @keyframes enter { from { opacity: var(--tw-enter-opacity, 1);
//!   transform: translate3d(var(--tw-enter-translate-x, 0), var(--tw-enter-translate-y, 0), 0)
//!     scale3d(var(--tw-enter-scale, 1), …) rotate(var(--tw-enter-rotate, 0)); … } }
//! @keyframes exit { to { … the same with --tw-exit-* … } }
//! ```
//!
//! and the utilities `fade-in-0`, `zoom-in-95`, `slide-in-from-top-2` and
//! so on set those variables. Tailwind's `duration-200` sets the duration
//! through `--tw-duration`, and `ease-in-out` the easing through
//! `--tw-ease`. Each combination shadcn uses is one keyframes rule here,
//! with the variables put in. The keyframes leave out the `filter:
//! blur(0)` the originals also animate, which draws nothing.
//!
//! The classes apply by the part's `data-state` (`open` or `closed`) and,
//! for popups placed beside an anchor, its `data-side`. The headless
//! primitives keep a closing part until its animation ends
//! ([`crate::primitives::presence`]).
//!
//! The closing animations have `forwards`, which the originals leave out: a
//! part keeps its last frame until it is gone. The original's overlay is an
//! element of its own that goes when its own 150 ms end; here it is the
//! dialog's `::backdrop`, which stays as long as the dialog (200 ms) or the
//! sheet (300 ms) and would come back in full for the frames in between.

use div::prelude::*;

use crate::states::adopt_once;

div::stylesheet!(sheet {
    @keyframes div-in-fade { from { opacity: 0 } }
    @keyframes div-out-fade { to { opacity: 0 } }

    @keyframes div-in-zoom {
        from { opacity: 0; transform: translate3d(0, 0, 0) scale3d(0.95, 0.95, 0.95) rotate(0) }
    }
    @keyframes div-in-zoom-top {
        from { opacity: 0; transform: translate3d(0, 8px, 0) scale3d(0.95, 0.95, 0.95) rotate(0) }
    }
    @keyframes div-in-zoom-bottom {
        from { opacity: 0; transform: translate3d(0, -8px, 0) scale3d(0.95, 0.95, 0.95) rotate(0) }
    }
    @keyframes div-in-zoom-left {
        from { opacity: 0; transform: translate3d(8px, 0, 0) scale3d(0.95, 0.95, 0.95) rotate(0) }
    }
    @keyframes div-in-zoom-right {
        from { opacity: 0; transform: translate3d(-8px, 0, 0) scale3d(0.95, 0.95, 0.95) rotate(0) }
    }
    @keyframes div-out-zoom {
        to { opacity: 0; transform: translate3d(0, 0, 0) scale3d(0.95, 0.95, 0.95) rotate(0) }
    }

    @keyframes div-in-slide-top { from { transform: translate3d(0, -100%, 0) scale3d(1, 1, 1) rotate(0) } }
    @keyframes div-in-slide-bottom { from { transform: translate3d(0, 100%, 0) scale3d(1, 1, 1) rotate(0) } }
    @keyframes div-in-slide-left { from { transform: translate3d(-100%, 0, 0) scale3d(1, 1, 1) rotate(0) } }
    @keyframes div-in-slide-right { from { transform: translate3d(100%, 0, 0) scale3d(1, 1, 1) rotate(0) } }
    @keyframes div-out-slide-top { to { transform: translate3d(0, -100%, 0) scale3d(1, 1, 1) rotate(0) } }
    @keyframes div-out-slide-bottom { to { transform: translate3d(0, 100%, 0) scale3d(1, 1, 1) rotate(0) } }
    @keyframes div-out-slide-left { to { transform: translate3d(-100%, 0, 0) scale3d(1, 1, 1) rotate(0) } }
    @keyframes div-out-slide-right { to { transform: translate3d(100%, 0, 0) scale3d(1, 1, 1) rotate(0) } }

    .div-motion-popup[data-state="open"] { animation: div-in-zoom 150ms ease }
    .div-motion-popup[data-state="open"][data-side="top"] { animation-name: div-in-zoom-top }
    .div-motion-popup[data-state="open"][data-side="bottom"] { animation-name: div-in-zoom-bottom }
    .div-motion-popup[data-state="open"][data-side="left"] { animation-name: div-in-zoom-left }
    .div-motion-popup[data-state="open"][data-side="right"] { animation-name: div-in-zoom-right }
    .div-motion-popup[data-state="closed"] { animation: div-out-zoom 150ms ease forwards }

    .div-motion-popup-in[data-state="open"] { animation: div-in-zoom 150ms ease }
    .div-motion-popup-in[data-state="open"][data-side="top"] { animation-name: div-in-zoom-top }
    .div-motion-popup-in[data-state="open"][data-side="bottom"] { animation-name: div-in-zoom-bottom }
    .div-motion-popup-in[data-state="open"][data-side="left"] { animation-name: div-in-zoom-left }
    .div-motion-popup-in[data-state="open"][data-side="right"] { animation-name: div-in-zoom-right }

    .div-motion-tooltip { animation: div-in-zoom 150ms ease }
    .div-motion-tooltip[data-side="top"] { animation-name: div-in-zoom-top }
    .div-motion-tooltip[data-side="bottom"] { animation-name: div-in-zoom-bottom }
    .div-motion-tooltip[data-side="left"] { animation-name: div-in-zoom-left }
    .div-motion-tooltip[data-side="right"] { animation-name: div-in-zoom-right }
    .div-motion-tooltip[data-state="closed"] { animation: div-out-zoom 150ms ease forwards }

    .div-motion-dialog[data-state="open"] { animation: div-in-zoom 200ms ease }
    .div-motion-dialog[data-state="closed"] { animation: div-out-zoom 200ms ease forwards }

    .div-motion-overlay[data-state="open"]::backdrop { animation: div-in-fade 150ms ease }
    .div-motion-overlay[data-state="closed"]::backdrop { animation: div-out-fade 150ms ease forwards }

    .div-motion-sheet[data-state="open"] { animation: div-in-slide-right 500ms cubic-bezier(0.4, 0, 0.2, 1) }
    .div-motion-sheet[data-state="open"][data-side="top"] { animation-name: div-in-slide-top }
    .div-motion-sheet[data-state="open"][data-side="bottom"] { animation-name: div-in-slide-bottom }
    .div-motion-sheet[data-state="open"][data-side="left"] { animation-name: div-in-slide-left }
    .div-motion-sheet[data-state="closed"] { animation: div-out-slide-right 300ms cubic-bezier(0.4, 0, 0.2, 1) forwards }
    .div-motion-sheet[data-state="closed"][data-side="top"] { animation-name: div-out-slide-top }
    .div-motion-sheet[data-state="closed"][data-side="bottom"] { animation-name: div-out-slide-bottom }
    .div-motion-sheet[data-state="closed"][data-side="left"] { animation-name: div-out-slide-left }
});

/// Which of shadcn's open and close animations a part takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Motion {
    /// A popup beside its anchor: `data-[state=open]:animate-in fade-in-0
    /// zoom-in-95`, `data-[side=bottom]:slide-in-from-top-2` (and the other
    /// sides), `data-[state=closed]:animate-out fade-out-0 zoom-out-95`.
    Popup,
    /// The popup's opening only: the menubar's content, whose closed state
    /// has `fade-out-0 zoom-out-95` without `animate-out`, so it closes at
    /// once.
    PopupIn,
    /// The tooltip's content: the popup's, but `animate-in fade-in-0
    /// zoom-in-95` in any open state (Radix's `delayed-open` and
    /// `instant-open`).
    Tooltip,
    /// The dialog's content: the popup's fade and zoom without a slide,
    /// `duration-200`.
    Dialog,
    /// A dialog's `::backdrop`, shadcn's overlay: `fade-in-0` and
    /// `fade-out-0`.
    Overlay,
    /// The sheet's content: `slide-in-from-right` (by its `data-side`),
    /// `ease-in-out`, `duration-500` open and `duration-300` closed.
    Sheet,
}

impl Motion {
    fn class(self) -> &'static str {
        match self {
            Self::Popup => sheet::classes::div_motion_popup.as_ref(),
            Self::PopupIn => sheet::classes::div_motion_popup_in.as_ref(),
            Self::Tooltip => sheet::classes::div_motion_tooltip.as_ref(),
            Self::Dialog => sheet::classes::div_motion_dialog.as_ref(),
            Self::Overlay => sheet::classes::div_motion_overlay.as_ref(),
            Self::Sheet => sheet::classes::div_motion_sheet.as_ref(),
        }
    }
}

/// Give `element` the animations of `motion`.
pub(crate) fn animate(element: &Element, motion: Motion) {
    adopt_once("div-motion", &sheet::SHEET);
    element
        .add_class(motion.class())
        .expect("add the motion class");
}

#[cfg(test)]
mod tests {
    use div::prelude::*;

    use super::*;

    fn names(element: &Element) -> Vec<Option<String>> {
        element
            .computed_style()
            .unwrap()
            .animation_name
            .values()
            .into_iter()
            .map(|name| name.0)
            .collect()
    }

    #[test]
    fn the_state_and_the_side_pick_the_keyframes() {
        let document = Document::new(200, 200).unwrap();
        let element = with_document(&document, || {
            let element = Element::create(&document, "div").unwrap();
            document.body().append_child(&element).unwrap();
            animate(&element, Motion::Popup);
            element
        });
        let name = |state: &str, side: Option<&str>| {
            element.set_attribute("data-state", state).unwrap();
            match side {
                Some(side) => element.set_attribute("data-side", side).unwrap(),
                None => {
                    element.remove_attribute("data-side").unwrap();
                }
            }
            document.update_all().unwrap();
            names(&element)
        };
        assert_eq!(name("open", None), [Some("div-in-zoom".into())]);
        assert_eq!(
            name("open", Some("bottom")),
            [Some("div-in-zoom-bottom".into())]
        );
        assert_eq!(
            name("closed", Some("bottom")),
            [Some("div-out-zoom".into())]
        );
    }
}
