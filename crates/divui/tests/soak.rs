//! What a program that runs for weeks does again and again: pages come and
//! go, text changes, dialogs open and close, pictures load and are dropped,
//! windows open and close. No table or queue may grow with the number of
//! rounds.
//!
//! [`soak`] reads every size after each round. The first rounds fill what has
//! a limit; after them no size may pass the largest one seen in them.

#![cfg(feature = "testing")]

use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;

use div::prelude::*;
use div::testing::{live_documents, retained_sizes};
use div::typed_style::{AnimationOptions, Keyframes};
use div::{stylesheet, Image, StyleProperty};
use div_style::IterationCount;

fn app() -> HeadlessApp {
    HeadlessApp::new(ViewportMetrics::from_physical_size(200, 120, 1.0).unwrap()).unwrap()
}

/// A picture no other number has.
fn picture(number: usize) -> Image {
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="red"/><!--{number}--></svg>"#
    );
    Image::from_bytes(svg.into_bytes()).unwrap()
}

/// Run `round` for `warm + rounds` rounds, each with a frame, and compare the
/// sizes of the later ones with the largest of the first `warm`. Those named
/// in `limited` have a limit in bytes that a test does not reach.
fn soak(
    app: &HeadlessApp,
    (warm, rounds): (usize, usize),
    limited: &[&str],
    mut round: impl FnMut(usize),
) {
    let document = app.document().clone();
    let mut largest = BTreeMap::new();
    for number in 0..warm + rounds {
        round(number);
        document.begin_frame(number as f64 * 16.0).unwrap();
        document.dispatch_pending_events().unwrap();
        for (name, size) in retained_sizes(&document).unwrap() {
            if number < warm {
                let known = largest.entry(name).or_insert(size);
                *known = size.max(*known);
            } else if !limited.contains(&name) {
                assert!(
                    size <= largest[name],
                    "{name}: {size} in round {number}, at most {} before round {warm}",
                    largest[name]
                );
            }
        }
    }
}

#[test]
fn text_that_changes_forever_keeps_nothing() {
    let mut app = app();
    let shown = Rc::new(Cell::new(None));
    let give = Rc::clone(&shown);
    app.mount(move || {
        let count = create_signal(0_usize);
        give.set(Some(count));
        view! { <p>"Round "{count.get()}" of many"</p> }
    })
    .unwrap();
    let count = shown.take().unwrap();
    soak(&app, (50, 5_000), &[], |number| count.set(number));
    assert!(app
        .document()
        .body()
        .text_content()
        .unwrap()
        .contains("5049"));
}

#[test]
fn what_a_global_signal_shows_goes_with_its_page() {
    let mut app = app();
    let open = create_signal(false);
    app.mount(move || {
        view! {
            <Show when={move || open.get()}>
                <button on:click={|_| ()} title="A button">"Close"</button>
                <input type="text" value="text" />
                <input type="radio" name="group" />
                <select><option>"One"</option><option>"Two"</option></select>
                <canvas width="8" height="8" />
            </Show>
        }
    })
    .unwrap();
    soak(&app, (20, 4_000), &[], |number| open.set(number % 2 == 0));
}

#[test]
fn dialogs_and_popovers_leave_nothing() {
    let app = app();
    let document = app.document().clone();
    let opener = Element::create(&document, "button").unwrap();
    document.body().append_child(&opener).unwrap();
    soak(&app, (30, 3_000), &[], |number| {
        opener.focus().unwrap();
        let dialog = Element::create(&document, "dialog").unwrap();
        let popover = Element::create(&document, "div").unwrap();
        popover.set_attribute("popover", "auto").unwrap();
        let inside = Element::create(&document, "button").unwrap();
        inside.set_text("Close").unwrap();
        inside.on("click", |_| ()).unwrap();
        dialog.append_child(&inside).unwrap();
        dialog.append_child(&popover).unwrap();
        document.body().append_child(&dialog).unwrap();
        dialog.show_modal().unwrap();
        popover.show_popover(None).unwrap();
        document.update_all().unwrap();
        // Closed first, or taken out of the page while open.
        if number % 2 == 0 {
            popover.hide_popover().unwrap();
            dialog.close(None).unwrap();
        }
        document.body().remove_child(&dialog).unwrap();
    });
}

#[test]
fn pictures_go_with_the_last_element_that_shows_them() {
    let app = app();
    let document = app.document().clone();
    let shown = Element::create(&document, "img").unwrap();
    let block = Element::create(&document, "div").unwrap();
    document.body().append_child(&shown).unwrap();
    document.body().append_child(&block).unwrap();
    // A document keeps up to twice the URLs it needs, and at least 32.
    soak(
        &app,
        (200, 2_000),
        &["parsed vector pictures", "decoded pictures"],
        |number| {
            let (one, other) = (picture(2 * number), picture(2 * number + 1));
            shown.set_image(&one).unwrap();
            let style = format!(
                "height: 8px; background-image: url({}); mask-image: url(missing-{number}.png)",
                other.url()
            );
            block.set_attribute("style", &style).unwrap();
            document.update_all().unwrap();
        },
    );
    let sizes: BTreeMap<_, _> = retained_sizes(&document).unwrap().into_iter().collect();
    assert!(sizes["image resources"] <= 34, "{sizes:?}");
    assert!(sizes["URLs of images"] <= 34, "{sizes:?}");
}

/// A picture that an element still has stays when others are let go, also in
/// an element out of the page.
#[test]
fn a_background_in_use_stays_when_others_go() {
    let app = app();
    let document = app.document().clone();
    let element = |image: &Image| {
        let element = Element::create(&document, "div").unwrap();
        let style = format!("width: 8px; height: 8px; background: url({})", image.url());
        element.set_attribute("style", &style).unwrap();
        element
    };
    let kept = picture(usize::MAX);
    let on_page = element(&kept);
    document.body().append_child(&on_page).unwrap();
    let away_picture = picture(usize::MAX - 1);
    let away = element(&away_picture);
    document.body().append_child(&away).unwrap();
    document.update_all().unwrap();
    away.detach().unwrap();
    let before = app.render_at(0.0).unwrap();
    for number in 0..300 {
        let other = picture(number);
        let passing = element(&other);
        document.body().append_child(&passing).unwrap();
        document.update_all().unwrap();
        document.body().remove_child(&passing).unwrap();
    }
    assert!(app.render_at(16.0).unwrap().pixels() == before.pixels());
    document.body().remove_child(&on_page).unwrap();
    document.body().append_child(&away).unwrap();
    assert!(app.render_at(32.0).unwrap().pixels() == before.pixels());
}

#[test]
fn a_closed_window_takes_its_document_with_it() {
    let before = live_documents();
    let held = Rc::new(());
    for _ in 0..300 {
        let mut app = app();
        let document = app.document().clone();
        // Each of these holds the document that holds it.
        let (own, token) = (document.clone(), held.clone());
        document
            .on("keydown", move |_| {
                let _ = (&own, &token);
            })
            .unwrap();
        let (own, token) = (document.clone(), held.clone());
        document.on_error(move |_| {
            let _ = (&own, &token);
        });
        let (own, token) = (document.clone(), held.clone());
        document.request_animation_frame(move |_| {
            let _ = (&own, &token);
        });
        let (own, token) = (document.clone(), held.clone());
        document
            .match_media("(min-width: 100px)")
            .unwrap()
            .on_change(move |_| {
                let _ = (&own, &token);
            })
            .unwrap();
        let token = held.clone();
        app.mount(move || {
            let button = Element::create(&current_document(), "button").unwrap();
            let own = button.clone();
            button
                .on("click", move |_| {
                    let _ = (&own, &token);
                })
                .unwrap();
            button
        })
        .unwrap();
        app.document().update_all().unwrap();
    }
    assert_eq!(live_documents(), before);
    assert_eq!(Rc::strong_count(&held), 1);
}

#[test]
fn animation_events_nobody_takes_are_limited() {
    let app = app();
    let document = app.document().clone();
    let element = Element::create(&document, "div").unwrap();
    document.body().append_child(&element).unwrap();
    element
        .animate(
            StyleProperty::Opacity,
            Keyframes::from_values(0.2_f32, 0.8_f32),
            AnimationOptions {
                duration_ms: 1.0,
                iterations: IterationCount::Infinite,
                ..Default::default()
            },
        )
        .unwrap();
    for frame in 0..6_000 {
        document.advance_time(f64::from(frame) * 16.0).unwrap();
    }
    let kept = document.drain_animation_events().unwrap().len();
    assert!((1..=4096).contains(&kept), "{kept}");
}

stylesheet!(states {
    [data-state="on"] { color: red }
});

/// A minimized window draws no frames, and its page still changes.
#[test]
fn changes_without_a_frame_are_limited() {
    let app = app();
    let document = app.document().clone();
    document.adopt_stylesheet(&states::SHEET).unwrap();
    let element = Element::create(&document, "div").unwrap();
    document.body().append_child(&element).unwrap();
    document.update_all().unwrap();
    for number in 0..20_000 {
        let state = if number % 2 == 0 { "on" } else { "off" };
        element.set_attribute("data-state", state).unwrap();
    }
    let sizes: BTreeMap<_, _> = retained_sizes(&document).unwrap().into_iter().collect();
    assert!(sizes["pending restyles"] < 200, "{sizes:?}");
    element.set_attribute("data-state", "on").unwrap();
    document.update_all().unwrap();
    let color = element.computed_style().unwrap().color;
    assert_eq!((color.r, color.g, color.b), (1.0, 0.0, 0.0));
}
