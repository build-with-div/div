//! CSS Position 4, Top Layer: a backdrop is a separate generated box.
//! CSS Animations 1 §2, CSS Easing 1 §2.1, and CSS Transitions 1 §3
//! specify the start, linear samples, cancellation, and before-change style.

use div::prelude::*;
use div::stylesheet;
use std::{cell::RefCell, rc::Rc};

stylesheet!(motion {
    @keyframes fade { from { opacity: 0 } to { opacity: 1 } }
    @keyframes dim { from { opacity: 1 } to { opacity: 0 } }
    dialog { animation: dim 400ms linear both }
    dialog::backdrop { animation: fade 200ms linear both }
    @media (prefers-reduced-motion: reduce) {
        dialog::backdrop { animation: none }
    }
});

fn page() -> (Document, Element) {
    let document = Document::new(200, 200).unwrap();
    let dialog = Element::create(&document, "dialog").unwrap();
    document.body().append_child(&dialog).unwrap();
    (document, dialog)
}

fn opacity(dialog: &Element) -> f32 {
    dialog.backdrop_style().unwrap().unwrap().opacity
}

#[test]
fn backdrop_and_dialog_have_independent_effects_and_reopening_restarts_the_fade() {
    let (document, dialog) = page();
    document.set_color_scheme(div::ColorScheme::Light).unwrap();
    document.adopt_stylesheet(&motion::SHEET).unwrap();
    let cancellations = Rc::new(RefCell::new(Vec::new()));
    let log = cancellations.clone();
    dialog
        .on("animationcancel", move |event| {
            let info = event.animation_info().unwrap();
            log.borrow_mut()
                .push((info.pseudo_element, info.animation_name.clone()));
        })
        .unwrap();
    document.begin_frame(0.0).unwrap();
    assert!(!document.is_animating().unwrap());
    dialog.show_modal().unwrap();
    assert_eq!(opacity(&dialog), 0.0);
    document.begin_frame(400.0).unwrap();
    assert_eq!(opacity(&dialog), 0.0);
    assert_eq!(dialog.computed_style().unwrap().opacity, 1.0);
    document.begin_frame(500.0).unwrap();
    assert_eq!(opacity(&dialog), 0.5);
    assert_eq!(dialog.computed_style().unwrap().opacity, 0.75);
    dialog.close(None).unwrap();
    // Reopen without a frame between the close and open.
    dialog.show_modal().unwrap();
    assert_eq!(opacity(&dialog), 0.0);
    document.begin_frame(800.0).unwrap();
    assert_eq!(*cancellations.borrow(), [("::backdrop", "fade".to_owned())]);
    assert_eq!(opacity(&dialog), 0.0);
    document.begin_frame(900.0).unwrap();
    assert_eq!(opacity(&dialog), 0.5);
    document.begin_frame(1000.0).unwrap();
    assert_eq!(opacity(&dialog), 1.0);
    dialog.close(None).unwrap();
    assert!(dialog.backdrop_style().unwrap().is_none());
    assert!(!document.is_animating().unwrap());
}

#[test]
fn reduced_motion_disables_only_the_backdrop_effect_selected_by_the_media_rule() {
    let (document, dialog) = page();
    document.set_prefers_reduced_motion(true).unwrap();
    document.adopt_stylesheet(&motion::SHEET).unwrap();
    dialog.show_modal().unwrap();
    document.begin_frame(0.0).unwrap();
    assert_eq!(opacity(&dialog), 1.0);
    document.begin_frame(100.0).unwrap();
    assert_eq!(opacity(&dialog), 1.0);
    assert_eq!(dialog.computed_style().unwrap().opacity, 0.75);
}

stylesheet!(transition {
    dialog::backdrop { opacity: 1; transition: opacity 200ms linear }
    dialog.dim::backdrop { opacity: 0 }
    dialog.force::backdrop { opacity: 1 !important }
});

#[test]
fn backdrop_transitions_use_the_previous_backdrop_style_not_the_dialog_style() {
    let (document, dialog) = page();
    document.adopt_stylesheet(&transition::SHEET).unwrap();
    dialog.show_modal().unwrap();
    document.begin_frame(0.0).unwrap();
    assert_eq!(opacity(&dialog), 1.0);
    assert!(!document.is_animating().unwrap());
    dialog.add_class("dim").unwrap();
    assert_eq!(opacity(&dialog), 1.0);
    document.begin_frame(100.0).unwrap();
    document.begin_frame(200.0).unwrap();
    assert_eq!(opacity(&dialog), 0.5);
    assert_eq!(dialog.computed_style().unwrap().opacity, 1.0);
    document.begin_frame(300.0).unwrap();
    assert_eq!(opacity(&dialog), 0.0);
    assert!(!document.is_animating().unwrap());
    dialog.add_class("force").unwrap();
    assert_eq!(opacity(&dialog), 0.0);
    document.begin_frame(400.0).unwrap();
    document.begin_frame(500.0).unwrap();
    assert_eq!(opacity(&dialog), 0.5);
    document.begin_frame(600.0).unwrap();
    assert_eq!(opacity(&dialog), 1.0);
}
