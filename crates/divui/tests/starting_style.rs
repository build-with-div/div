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
