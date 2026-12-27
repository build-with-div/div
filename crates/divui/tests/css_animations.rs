//! CSS transitions and animations through the public API: every way to write
//! them, when an app is asked for frames, and when an effect starts.
//! Values are linear interpolations (CSS Values 4, section 3) at fixed times.

use div::prelude::*;
use div::typed_style::stylesheet::{CascadeOrigin, StyleSheet};
use div::typed_style::KeyframesRule;
use div::{stylesheet, Modifiers, MouseButton, MouseEventType};

fn page() -> (Document, Element) {
    let document = Document::new(200, 200).unwrap();
    let element = Element::create(&document, "div").unwrap();
    document.body().append_child(&element).unwrap();
    (document, element)
}

fn width(element: &Element) -> f32 {
    element.computed_style().unwrap().width.value()
}

stylesheet!(hover {
    .button {
        width: 100px;
        height: 100px;
        background-color: rgb(0, 0, 0);
        transition: background-color 100ms linear;
    }
    .button:hover { background-color: rgb(200, 100, 0) }
});

#[test]
fn a_hover_transition_asks_for_frames_only_while_it_runs() {
    let (document, element) = page();
    document.adopt_stylesheet(&hover::SHEET).unwrap();
    element.set_class("button").unwrap();
    document.begin_frame(0.0).unwrap();
    assert!(!document.is_animating().unwrap());
    let background = || {
        let color: Color = element.computed_style().unwrap().background_color;
        [color.r, color.g, color.b].map(|channel| (channel * 255.0).round())
    };
    // The app was idle for ten seconds: the transition starts with the frame
    // that shows the hover, not at the last frame's time.
    document
        .dispatch_mouse_event(
            MouseEventType::Move,
            50.0,
            50.0,
            MouseButton::Main,
            Modifiers::NONE,
        )
        .unwrap();
    document.begin_frame(10_000.0).unwrap();
    assert!(document.is_animating().unwrap());
    assert_eq!(background(), [0.0, 0.0, 0.0]);
    document.begin_frame(10_050.0).unwrap();
    assert_eq!(background(), [100.0, 50.0, 0.0]);
    document.begin_frame(10_100.0).unwrap();
    assert_eq!(background(), [200.0, 100.0, 0.0]);
    assert!(!document.is_animating().unwrap());
}

#[test]
fn reading_a_style_between_frames_starts_a_transition_at_the_next_frame() {
    let (document, element) = page();
    element
        .set_attribute("style", "width: 0px; transition: width 100ms linear")
        .unwrap();
    document.begin_frame(0.0).unwrap();
    element
        .set_attribute("style", "width: 100px; transition: width 100ms linear")
        .unwrap();
    assert_eq!(width(&element), 0.0);
    document.begin_frame(5_000.0).unwrap();
    assert_eq!(width(&element), 0.0);
    document.begin_frame(5_050.0).unwrap();
    assert_eq!(width(&element), 50.0);
}

#[test]
fn a_run_time_sheet_holds_keyframes() {
    let (document, element) = page();
    let mut sheet = StyleSheet::new(CascadeOrigin::Author);
    sheet.push_keyframes(
        KeyframesRule::new("grow")
            .with_keyframe([0.0], style! { width: 10px })
            .with_keyframe([1.0], style! { width: 20px }),
    );
    let id = document.adopt_stylesheet(&sheet).unwrap();
    element
        .apply_style(&style! { width: 5px; animation: grow 1s linear infinite })
        .unwrap();
    document.begin_frame(0.0).unwrap();
    document.begin_frame(1_500.0).unwrap();
    assert_eq!(width(&element), 15.0);
    assert!(document.is_animating().unwrap());
    // Without its rule the animation has no keyframes and ends.
    document.remove_stylesheet(id).unwrap();
    document.begin_frame(1_600.0).unwrap();
    assert_eq!(width(&element), 5.0);
    document.begin_frame(1_610.0).unwrap();
    assert!(!document.is_animating().unwrap());
}

stylesheet!(spin {
    @keyframes spin { to { transform: rotate(360deg) } }
    @media (min-width: 1000px) {
        @keyframes wide { from { width: 50px } to { width: 60px } }
    }
});

#[test]
fn a_view_animates_and_pauses() {
    let document = Document::new(200, 200).unwrap();
    document.adopt_stylesheet(&spin::SHEET).unwrap();
    with_document(&document, || {
        let view = view! {
            <div style:width="7px" style:animation="spin 1s linear infinite, wide 1s"></div>
        };
        mount_view(&document.body(), view);
    });
    let element = document.body().first_child().unwrap().unwrap();
    document.begin_frame(0.0).unwrap();
    document.begin_frame(250.0).unwrap();
    let angle = |element: &Element| {
        let matrix = element
            .computed_style()
            .unwrap()
            .transform_for_reference_box(0.0, 0.0)
            .0;
        matrix[1].atan2(matrix[0]).to_degrees().round()
    };
    assert_eq!(angle(&element), 90.0);
    // The `@media` rule does not match, so `wide` names no keyframes.
    assert_eq!(width(&element), 7.0);
    element
        .apply_style(&style! { animation-play-state: paused })
        .unwrap();
    document.begin_frame(250.0).unwrap();
    assert!(!document.is_animating().unwrap());
    document.begin_frame(700.0).unwrap();
    assert_eq!(angle(&element), 90.0);
    element
        .apply_style(&style! { animation-play-state: running })
        .unwrap();
    document.begin_frame(1_000.0).unwrap();
    document.begin_frame(1_250.0).unwrap();
    assert_eq!(angle(&element), 180.0);
}

#[test]
fn custom_property_names_and_unknown_names_keep_their_place() {
    let (document, element) = page();
    let css = "width: 0px; height: 0px; transition-property: --x, nonsense, width; \
               transition-duration: 9s, 9s, 100ms; transition-timing-function: linear";
    element.set_attribute("style", css).unwrap();
    document.begin_frame(0.0).unwrap();
    element
        .set_attribute(
            "style",
            &css.replace("width: 0px; height: 0px", "width: 10px; height: 10px"),
        )
        .unwrap();
    document.begin_frame(0.0).unwrap();
    document.begin_frame(50.0).unwrap();
    let style = element.computed_style().unwrap();
    assert_eq!((style.width.value(), style.height.value()), (5.0, 10.0));
}
