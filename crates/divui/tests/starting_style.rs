//! `@starting-style`, and `overlay` in a transition: an element fades in when
//! it is first drawn, and a popover fades out in the top layer. Values are
//! linear interpolations at fixed times (CSS Transitions 2, section 2.3; CSS
//! Positioned Layout 4, section 3.2).

use div::prelude::*;
use div::stylesheet;

fn page() -> (Document, Element) {
    let document = Document::new(200, 200).unwrap();
    let body = document.body();
    body.set_attribute("style", "margin: 0px").unwrap();
    let element = Element::create(&document, "div").unwrap();
    body.append_child(&element).unwrap();
    (document, element)
}

fn opacity(element: &Element) -> f32 {
    element.computed_style().unwrap().opacity
}

stylesheet!(card {
    .card {
        opacity: 1;
        transition: opacity 100ms linear;
        @starting-style { opacity: 0 }
    }
    .hidden { display: none }
    .plain { opacity: 1; transition: opacity 100ms linear }
});

#[test]
fn an_element_fades_in_each_time_it_is_first_drawn() {
    let (document, element) = page();
    document.adopt_stylesheet(&card::SHEET).unwrap();
    element.set_class("card").unwrap();
    document.begin_frame(1000.0).unwrap();
    assert_eq!(opacity(&element), 0.0);
    document.begin_frame(1025.0).unwrap();
    assert_eq!(opacity(&element), 0.25);
    document.begin_frame(1100.0).unwrap();
    assert_eq!(opacity(&element), 1.0);
    assert!(!document.is_animating().unwrap());
    element.set_class("card hidden").unwrap();
    document.begin_frame(1200.0).unwrap();
    element.set_class("card").unwrap();
    document.begin_frame(1300.0).unwrap();
    assert_eq!(opacity(&element), 0.0);
    document.begin_frame(1350.0).unwrap();
    assert_eq!(opacity(&element), 0.5);
}

#[test]
fn the_rule_says_nothing_without_a_first_style() {
    let (document, element) = page();
    document.adopt_stylesheet(&card::SHEET).unwrap();
    element.set_class("plain").unwrap();
    document.begin_frame(0.0).unwrap();
    assert_eq!(opacity(&element), 1.0);
    assert!(!document.is_animating().unwrap());
    element.set_class("card").unwrap();
    document.begin_frame(10.0).unwrap();
    assert_eq!(opacity(&element), 1.0);
}

stylesheet!(fading {
    #popover {
        margin: 0px; padding: 0px; border: none;
        width: 100px; height: 100px;
        background-color: rgb(0, 255, 0);
        opacity: 0;
        transition: opacity 100ms linear, display 100ms allow-discrete, overlay 100ms allow-discrete;
        &:popover-open {
            opacity: 1;
            @starting-style { opacity: 0 }
        }
    }
    #cover {
        position: absolute; left: 0px; top: 0px; width: 200px; height: 200px;
        z-index: 1000; background-color: rgb(255, 0, 0);
    }
});

/// The green channel at a point under both the popover and the cover.
fn green(document: &Document) -> u8 {
    let bitmap = document.render_to_bitmap().unwrap();
    bitmap.pixels()[50 * bitmap.stride() + 50 * 4 + 1]
}

#[test]
fn a_popover_stays_above_the_page_until_its_transition_ends() {
    let (document, popover) = page();
    popover.set_attribute("id", "popover").unwrap();
    popover.set_attribute("popover", "").unwrap();
    let cover = Element::create(&document, "div").unwrap();
    cover.set_attribute("id", "cover").unwrap();
    document.body().append_child(&cover).unwrap();
    document.adopt_stylesheet(&fading::SHEET).unwrap();
    document.begin_frame(0.0).unwrap();
    assert_eq!(green(&document), 0);
    popover.show_popover(None).unwrap();
    document.begin_frame(1000.0).unwrap();
    assert_eq!(opacity(&popover), 0.0);
    document.begin_frame(1050.0).unwrap();
    assert_eq!(opacity(&popover), 0.5);
    assert!((126..=129).contains(&green(&document)));
    document.begin_frame(1100.0).unwrap();
    assert_eq!(green(&document), 255);
    popover.hide_popover().unwrap();
    document.begin_frame(2000.0).unwrap();
    document.begin_frame(2050.0).unwrap();
    assert_eq!(opacity(&popover), 0.5);
    // Without `overlay` the red cover would be on top.
    assert!((126..=129).contains(&green(&document)));
    document.begin_frame(2100.0).unwrap();
    document.begin_frame(2110.0).unwrap();
    assert_eq!(green(&document), 0);
    assert!(!document.is_animating().unwrap());
}

stylesheet!(marked {
    #t::before {
        content: "";
        display: block;
        width: 50px;
        height: 50px;
        background-color: rgb(0, 0, 0);
        opacity: 1;
        transition: opacity 100ms linear;
        @starting-style { opacity: 0 }
    }
});

#[test]
fn a_generated_box_fades_in() {
    let (document, element) = page();
    document.adopt_stylesheet(&marked::SHEET).unwrap();
    element.set_attribute("id", "t").unwrap();
    let alpha = || {
        let bitmap = document.render_to_bitmap().unwrap();
        255 - bitmap.pixels()[25 * bitmap.stride() + 25 * 4]
    };
    document.begin_frame(0.0).unwrap();
    assert_eq!(alpha(), 0);
    document.begin_frame(50.0).unwrap();
    assert!((126..=129).contains(&alpha()));
    document.begin_frame(100.0).unwrap();
    assert_eq!(alpha(), 255);
}

stylesheet!(closing {
    #t { width: 100px; height: 100px; transition: display 100ms allow-discrete }
    #t.off { display: none }
});

/// Chromium 147.0.7727.50 finds the body under an element that is drawn only
/// because its `display` changes with a transition.
#[test]
fn the_pointer_goes_through_an_element_that_leaves() {
    let (document, element) = page();
    document.adopt_stylesheet(&closing::SHEET).unwrap();
    element.set_attribute("id", "t").unwrap();
    let hit = || {
        let hit = document.hit_test(50.0, 50.0).unwrap();
        hit.and_then(|hit| hit.get_attribute("id").unwrap())
            .is_some()
    };
    document.begin_frame(0.0).unwrap();
    assert!(hit());
    element.set_class("off").unwrap();
    document.begin_frame(10.0).unwrap();
    document.begin_frame(50.0).unwrap();
    assert!(element
        .bounding_rect()
        .unwrap()
        .is_some_and(|rect| rect.width == 100.0));
    assert!(!hit());
    element.set_class("").unwrap();
    document.begin_frame(60.0).unwrap();
    assert!(hit());
    element.set_class("off").unwrap();
    document.begin_frame(1000.0).unwrap();
    document.begin_frame(1200.0).unwrap();
    document.begin_frame(1210.0).unwrap();
    assert!(!hit());
}

stylesheet!(leaving {
    dialog, [popover] {
        opacity: 0;
        transition: opacity 200ms, display 200ms allow-discrete, overlay 200ms allow-discrete;
    }
    dialog:open, [popover]:popover-open {
        opacity: 1;
        @starting-style { opacity: 0 }
    }
    #panel { transition: display 200ms allow-discrete }
    #panel.off { display: none }
});

/// The page with two buttons: one outside, and one inside a new `tag`.
fn with_buttons(tag: &str) -> (Document, [Element; 3]) {
    let document = Document::new(200, 200).unwrap();
    document.adopt_stylesheet(&leaving::SHEET).unwrap();
    let body = document.body();
    let outside = Element::create(&document, "button").unwrap();
    let container = Element::create(&document, tag).unwrap();
    let inside = Element::create(&document, "button").unwrap();
    container.set_attribute("id", "panel").unwrap();
    body.append_child(&outside).unwrap();
    body.append_child(&container).unwrap();
    container.append_child(&inside).unwrap();
    (document, [outside, container, inside])
}

#[test]
fn a_dialog_opened_again_while_it_fades_takes_the_focus() {
    let (document, [outside, dialog, inside]) = with_buttons("dialog");
    document.begin_frame(0.0).unwrap();
    outside.focus().unwrap();
    dialog.show_modal().unwrap();
    assert!(inside.has_focus().unwrap());
    document.begin_frame(10.0).unwrap();
    document.begin_frame(500.0).unwrap();
    dialog.close(None).unwrap();
    assert!(outside.has_focus().unwrap());
    dialog.show_modal().unwrap();
    assert!(inside.has_focus().unwrap(), "in the same turn");
    dialog.close(None).unwrap();
    document.begin_frame(510.0).unwrap();
    document.begin_frame(600.0).unwrap();
    dialog.show_modal().unwrap();
    assert!(inside.has_focus().unwrap(), "half-way");
    dialog.close(None).unwrap();
    document.begin_frame(1510.0).unwrap();
    document.begin_frame(1600.0).unwrap();
    dialog.show().unwrap();
    assert!(inside.has_focus().unwrap(), "without being modal");
}

/// Chromium 147.0.7727.50 leaves the focus where it is when an element that
/// is on its way out asks for it.
#[test]
fn an_element_that_leaves_takes_no_focus_until_it_comes_back() {
    let (document, [_, panel, inside]) = with_buttons("div");
    document.begin_frame(0.0).unwrap();
    panel.set_class("off").unwrap();
    document.begin_frame(10.0).unwrap();
    document.begin_frame(50.0).unwrap();
    let _ = inside.focus();
    assert!(!inside.has_focus().unwrap());
    panel.set_class("").unwrap();
    inside.focus().unwrap();
    assert!(inside.has_focus().unwrap());
}

/// Whatever happens to a popover while it fades out, nothing goes on moving.
#[test]
fn an_interrupted_exit_ends() {
    let steps: [(&str, fn(&Document, &Element)); 4] = [
        ("removed", |document, popover| {
            popover.detach().unwrap();
            document.begin_frame(80.0).unwrap();
            document.body().append_child(popover).unwrap();
        }),
        ("no popover", |document, popover| {
            popover.remove_attribute("popover").unwrap();
            document.begin_frame(80.0).unwrap();
            popover.set_attribute("popover", "manual").unwrap();
        }),
        ("hidden parent", |document, popover| {
            let body = popover.parent().unwrap().unwrap();
            body.set_attribute("style", "display: none").unwrap();
            document.begin_frame(80.0).unwrap();
            body.set_attribute("style", "").unwrap();
        }),
        ("toggled", |_, popover| {
            popover.show_popover(None).unwrap();
            popover.hide_popover().unwrap();
        }),
    ];
    for (name, step) in steps {
        let (document, [_, popover, _]) = with_buttons("div");
        popover.set_attribute("popover", "manual").unwrap();
        document.begin_frame(0.0).unwrap();
        popover.show_popover(None).unwrap();
        document.begin_frame(10.0).unwrap();
        document.begin_frame(60.0).unwrap();
        popover.hide_popover().unwrap();
        document.begin_frame(70.0).unwrap();
        assert!(document.is_animating().unwrap(), "{name}");
        step(&document, &popover);
        for time in [90.0, 500.0, 510.0] {
            document.begin_frame(time).unwrap();
        }
        assert!(!document.is_animating().unwrap(), "{name}");
    }
}

stylesheet!(modal {
    dialog {
        opacity: 0;
        transition: opacity 100ms linear, display 100ms allow-discrete, overlay 100ms allow-discrete;
        &::backdrop {
            background-color: rgb(0 0 0 / 0%);
            transition: background-color 100ms linear, display 100ms allow-discrete,
                overlay 100ms allow-discrete;
        }
        &:open { opacity: 1 }
        &:open::backdrop { background-color: rgb(0 0 0 / 100%) }
    }
    @starting-style {
        dialog:open { opacity: 0 }
        dialog:open::backdrop { background-color: rgb(0 0 0 / 0%) }
    }
});

/// The page with a dialog, and how much of a white corner its black backdrop
/// covers, from 0 to 255.
fn with_modal() -> (Document, Element, impl Fn(f64) -> u8) {
    let document = Document::new(200, 200).unwrap();
    document.adopt_stylesheet(&modal::SHEET).unwrap();
    let dialog = Element::create(&document, "dialog").unwrap();
    document.body().append_child(&dialog).unwrap();
    let frames = document.clone();
    let covered = move |time| {
        frames.begin_frame(time).unwrap();
        let bitmap = frames.render_to_bitmap().unwrap();
        255 - bitmap.pixels()[5 * bitmap.stride() + 5 * 4]
    };
    (document, dialog, covered)
}

#[test]
fn a_dialog_and_its_backdrop_fade_in_and_out() {
    let (document, dialog, covered) = with_modal();
    assert_eq!(covered(0.0), 0);
    dialog.show_modal().unwrap();
    assert_eq!(covered(1000.0), 0);
    assert!((126..=129).contains(&covered(1050.0)));
    assert_eq!(covered(1100.0), 255);
    dialog.close(None).unwrap();
    assert_eq!(covered(2000.0), 255);
    assert!((126..=129).contains(&covered(2050.0)));
    assert_eq!(opacity(&dialog), 0.5);
    covered(2100.0);
    assert_eq!(covered(2110.0), 0);
    assert!(!document.is_animating().unwrap());
}

#[test]
fn a_backdrop_goes_on_fading_when_a_popover_opens() {
    let (document, dialog, covered) = with_modal();
    let other = Element::create(&document, "div").unwrap();
    other.set_attribute("popover", "manual").unwrap();
    document.body().append_child(&other).unwrap();
    covered(0.0);
    dialog.show_modal().unwrap();
    covered(1000.0);
    covered(1100.0);
    dialog.close(None).unwrap();
    covered(2000.0);
    assert!((126..=129).contains(&covered(2050.0)));
    other.show_popover(None).unwrap();
    covered(2050.0);
    assert!((62..=66).contains(&covered(2075.0)));
}
