//! Text is drawn in the color it has now, although a new color needs no new
//! layout: after a style change, while the pointer is over it, and in every
//! frame of a transition. Descendants inherit an animated value (CSS
//! Transitions 1, "Transitions", and CSS Cascade 5, "Inherited Values").
#![cfg(feature = "testing")]

use div::prelude::*;
use div::stylesheet;
use div::testing::TestApp;

stylesheet!(sheet {
    :root { --ink: rgb(0, 0, 0) }
    .dark { --ink: rgb(255, 255, 255) }
    .page { color: rgb(0, 0, 0) }
    .dark .page { color: rgb(255, 255, 255) }
    .variable { color: var(--ink) }
    .hovered { color: rgb(0, 0, 0) }
    .hovered:hover { color: rgb(255, 255, 255) }
    .rooted { color: inherit }
    :root { color: rgb(0, 0, 0) }
    :root.dark { color: rgb(255, 255, 255) }
    .fade { transition: color 160ms linear }
    .sized { font-size: 20px }
    .dark .sized { font-size: 40px }
    .grow { transition: font-size 160ms linear }
});

/// A box with `classes` whose text stands `depth` elements below it.
fn mount(classes: &'static str, depth: usize) -> TestApp {
    TestApp::new(LogicalSize::new(240.0, 80.0)).mount(move || {
        current_document().adopt_stylesheet(&sheet::SHEET).unwrap();
        let text = (0..depth).fold(view! { "MMMM" }, |inner, _| view! { <span>{inner}</span> });
        let size = if classes.contains("sized") {
            ""
        } else {
            "font-size: 40px"
        };
        view! {
            <div id="box" class={classes} style={format!("width: 240px; background: gray; {size}")}>
                {text}
            </div>
        }
    })
}

/// Change the state the classes look at: the pointer, or the page's class.
fn change(app: &mut TestApp, classes: &str) {
    if classes.contains("hovered") {
        let at = app.center_of(&app.by_id("box"));
        app.pointer_move(at, div::Modifiers::NONE);
    } else {
        let root = app.document().document_element();
        root.add_class("dark").unwrap();
    }
}

#[test]
fn text_follows_the_transition_it_inherits_from() {
    for (still, animated) in [
        ("page", "page fade"),
        ("variable", "variable fade"),
        ("hovered", "hovered fade"),
        ("sized", "sized grow"),
    ] {
        for depth in [0, 2] {
            let mut expected = mount(still, depth);
            let mut app = mount(animated, depth);
            let start = app.render_png();
            assert_eq!(start, expected.render_png(), "{animated} {depth}");
            change(&mut expected, still);
            expected.advance_frames(1, 16.0);
            let end = expected.render_png();
            assert_ne!(start, end, "{still} {depth}");

            change(&mut app, animated);
            app.advance_frames(5, 16.0);
            let half = app.render_png();
            assert!(half != start && half != end, "{animated} {depth}: halfway");
            app.advance_frames(10, 16.0);
            assert_eq!(app.render_png(), end, "{animated} {depth}: at the end");
        }
    }
}

/// The same for a transition of the root element.
#[test]
fn text_follows_a_transition_of_the_root() {
    let mut expected = mount("rooted", 1);
    change(&mut expected, "rooted");
    expected.advance_frames(1, 16.0);
    let mut app = mount("rooted", 1);
    app.document()
        .document_element()
        .set_style("transition", "color 160ms linear")
        .unwrap();
    app.advance_frames(1, 16.0);
    let start = app.render_png();
    change(&mut app, "rooted");
    app.advance_frames(5, 16.0);
    let half = app.render_png();
    assert!(half != start && half != expected.render_png());
    app.advance_frames(10, 16.0);
    assert_eq!(app.render_png(), expected.render_png());
}

/// A color alone, with no transition and nothing else changed.
#[test]
fn text_is_drawn_again_when_only_its_color_changes() {
    for depth in [0, 2] {
        let mut expected = mount("page", depth);
        change(&mut expected, "page");
        expected.advance_frames(1, 16.0);
        let white = expected.render_png();

        let mut app = mount("hovered", depth);
        let black = app.render_png();
        change(&mut app, "hovered");
        app.advance_frames(1, 16.0);
        assert_eq!(app.render_png(), white, "hovered {depth}");

        let mut app = mount("page", depth);
        assert_eq!(app.render_png(), black);
        app.by_id("box").set_style("color", "white").unwrap();
        app.advance_frames(1, 16.0);
        assert_eq!(app.render_png(), white, "set {depth}");
    }
}
