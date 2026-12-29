//! What a program that runs for weeks does again and again: pages come and
//! go, text changes, dialogs open and close, pictures load and are dropped,
//! windows open and close. No table or queue may grow with the number of
//! rounds.
//!
//! [`Sizes`] reads every size after each round. The first rounds fill what has
//! a limit; after them no size may pass the largest one seen in them.

#![cfg(feature = "testing")]

use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;

use div::prelude::*;
use div::testing::{live_documents, retained_sizes};
use div::video::{HtmlVideoElement, VideoFrame, VideoSource};
use div::{stylesheet, Image, IntersectionObserver};

fn app() -> HeadlessApp {
    HeadlessApp::new(ViewportMetrics::from_physical_size(200, 120, 1.0).unwrap()).unwrap()
}

/// A picture no other number has, and no other test: a picture that another
/// document in the program shows is in use.
fn picture(number: usize) -> Image {
    let test = std::thread::current().name().unwrap().to_owned();
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="red"/><!--{test} {number}--></svg>"#
    );
    Image::from_bytes(svg.into_bytes()).unwrap()
}

/// The largest sizes of the first rounds.
struct Sizes {
    warm: usize,
    largest: BTreeMap<&'static str, usize>,
}

impl Sizes {
    fn new(warm: usize) -> Self {
        Self {
            warm,
            largest: BTreeMap::new(),
        }
    }

    /// Compare the sizes after a round with the largest of the first `warm`.
    /// Those named in `limited` have a limit in bytes that no test here
    /// reaches.
    fn check(&mut self, document: &Document, number: usize, limited: &[&str]) {
        for (name, size) in retained_sizes(document).unwrap() {
            if number < self.warm {
                let known = self.largest.entry(name).or_insert(size);
                *known = size.max(*known);
            } else if !limited.contains(&name) {
                assert!(
                    size <= self.largest[name],
                    "{name}: {size} in round {number}, at most {} before round {}",
                    self.largest[name],
                    self.warm
                );
            }
        }
    }
}

/// Run `round` for `warm + rounds` rounds, each with a frame, and check the
/// sizes after each.
fn soak(
    app: &HeadlessApp,
    (warm, rounds): (usize, usize),
    limited: &[&str],
    mut round: impl FnMut(usize),
) {
    let document = app.document().clone();
    let mut sizes = Sizes::new(warm);
    for number in 0..warm + rounds {
        round(number);
        document.begin_frame(number as f64 * 16.0).unwrap();
        document.dispatch_pending_events().unwrap();
        sizes.check(&document, number, limited);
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
        Show(
            move || open.get(),
            || ViewNode::Empty,
            || {
                view! {
                    <div style="height: 20px; overflow: auto">
                        <button on:click={|_| ()} title="A button">"Close"</button>
                        <input type="text" value="text" />
                        <input type="radio" name="group" />
                        <select><option>"One"</option><option>"Two"</option></select>
                        <details open=""><summary>"More"</summary>"Text"</details>
                        <canvas width="8" height="8" />
                        <ul><li>"An item"</li></ul>
                    </div>
                }
            },
        )
    })
    .unwrap();
    let document = app.document().clone();
    soak(&app, (20, 3_000), &[], |number| {
        open.set(number % 2 == 0);
        document.update_all().unwrap();
        if let Some(scroller) = document.body().first_child().unwrap() {
            scroller.scroll_to(0.0, 10.0).unwrap();
        }
    });
}

#[test]
fn rows_of_a_list_go_with_their_keys() {
    let mut app = app();
    let first = create_signal(0_usize);
    app.mount(move || {
        For(
            move || (first.get()..first.get() + 8).rev().collect(),
            |number| *number,
            |number| {
                let clicks = create_signal(number);
                view! { <p on:click={move |_| clicks.update(|count| *count += 1)}>{clicks.get()}</p> }
            },
        )
    })
    .unwrap();
    // Rows come, go and change their place.
    soak(&app, (50, 3_000), &[], |number| {
        first.set(number * 3 + number % 2)
    });
    let text = app.document().body().text_content().unwrap();
    assert_eq!(text, "91559154915391529151915091499148");
}

stylesheet!(motion {
    .in { opacity: 1; animation: rise 60ms; transition: opacity 60ms, color 60ms }
    .out { opacity: 0; color: red }
    @keyframes rise { from { opacity: 0 } to { opacity: 1 } }
});

/// Elements that are taken away before their animations and transitions end.
#[test]
fn motion_goes_with_its_element() {
    let app = app();
    let document = app.document().clone();
    document.adopt_stylesheet(&motion::SHEET).unwrap();
    let body = document.body();
    let mut shown = std::collections::VecDeque::new();
    soak(&app, (30, 3_000), &[], |number| {
        let element = Element::create(&document, "div").unwrap();
        element.set_class("in").unwrap();
        element.set_text("Moving").unwrap();
        body.append_child(&element).unwrap();
        shown.push_back(element);
        if shown.len() > 4 {
            shown[2].set_class("in out").unwrap();
            let gone = shown.pop_front().unwrap();
            if number % 3 == 0 {
                gone.set_class("out").unwrap();
            }
            body.remove_child(&gone).unwrap();
        }
    });
}

stylesheet!(floating {
    .button { anchor-name: --button; width: 20px; height: 10px }
    .menu { position: absolute; position-anchor: --button; inset: auto;
        top: anchor(bottom); left: anchor(left) }
    .fading { transition: opacity 40ms, display 40ms allow-discrete, overlay 40ms allow-discrete;
        opacity: 0 }
    .fading[open] { opacity: 1 }
    @starting-style { .fading[open] { opacity: 0 } }
});

/// Menus beside their buttons, dialogs that fade, pictures that wait until
/// they come near, observers with and without a target, and messages for
/// screen readers.
#[test]
fn floating_and_observed_elements_leave_nothing() {
    let app = app();
    let document = app.document().clone();
    document.adopt_stylesheet(&floating::SHEET).unwrap();
    let seen = Rc::new(Cell::new(0));
    let observer = |seen: &Rc<Cell<usize>>| {
        let seen = seen.clone();
        IntersectionObserver::new(&document, Default::default(), move |entries, _| {
            seen.set(seen.get() + entries.len());
        })
        .unwrap()
    };
    let lasting = observer(&seen);
    let make = |tag: &str, class: &str| {
        let element = Element::create(&document, tag).unwrap();
        element.set_class(class).unwrap();
        element
    };
    let mut last: Option<Element> = None;
    soak(&app, (150, 1_000), &[], |number| {
        if let Some(page) = last.take() {
            document.body().remove_child(&page).unwrap();
        }
        let page = make("div", "page");
        let menu = make("div", "menu");
        let dialog = make("dialog", "fading");
        let below = make("div", "below");
        below.set_attribute("style", "height: 9000px").unwrap();
        let picture = make("img", "lazy");
        picture.set_attribute("loading", "lazy").unwrap();
        let source = format!("not-there-{number}.png 1x");
        picture.set_attribute("srcset", &source).unwrap();
        for child in [&make("div", "button"), &menu, &dialog, &below, &picture] {
            page.append_child(child).unwrap();
        }
        document.body().append_child(&page).unwrap();
        dialog.show_modal().unwrap();
        document.update_all().unwrap();
        // Leaving with its page, or closed and still fading out then.
        if number % 2 == 0 {
            dialog.close(None).unwrap();
        }
        lasting.observe(&menu);
        observer(&seen).observe(&picture);
        document.aria_notify("Page shown").unwrap();
        last = Some(page);
    });
    assert!(size(&document, "anchored boxes") <= 1);
    // Each menu was seen, and each picture's own observer went with its page.
    assert_eq!(seen.get(), 1_150);
}

/// A film for each video, and one that plays in all of them.
#[test]
fn videos_go_with_their_elements() {
    let app = app();
    let document = app.document().clone();
    let shared = VideoSource::new();
    let mut last: Option<Element> = None;
    soak(&app, (70, 1_000), &[], |number| {
        if let Some(last) = last.take() {
            document.body().remove_child(&last).unwrap();
        }
        let video = HtmlVideoElement::create(&document).unwrap();
        let own = VideoSource::new();
        let film = if number % 2 == 0 { &own } else { &shared };
        video.set_src_object(Some(film)).unwrap();
        document.body().append_child(video.element()).unwrap();
        let shade = u8::try_from(number % 256).unwrap();
        film.push(VideoFrame::rgba(1, 1, &[shade, 0, 0, 255]).unwrap());
        last = Some(video.element().clone());
    });
    assert!(size(&document, "video frames") <= 1);
}

#[test]
fn dialogs_and_popovers_leave_nothing() {
    let app = app();
    let document = app.document().clone();
    let opener = Element::create(&document, "button").unwrap();
    document.body().append_child(&opener).unwrap();
    soak(&app, (30, 1_000), &[], |number| {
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

/// Every touch is a new pointer. Some drag the thumb of a range that goes
/// before the finger lifts, some capture, some are cancelled.
#[test]
fn touches_leave_nothing() {
    let app = app();
    let document = app.document().clone();
    let body = document.body();
    body.set_attribute("style", "margin: 0").unwrap();
    soak(&app, (30, 3_000), &[], |number| {
        let range = Element::create(&document, "input").unwrap();
        range.set_attribute("type", "range").unwrap();
        range
            .set_attribute("style", "display: block; margin: 0; width: 100px")
            .unwrap();
        body.append_child(&range).unwrap();
        document.update_all().unwrap();
        let finger = PointerId(2 + number as i32);
        if number % 5 == 0 {
            range
                .on("pointerdown", move |event| {
                    let range = event.current_target().unwrap();
                    range.set_pointer_capture(finger).unwrap();
                })
                .unwrap();
        }
        let input = |kind, x| {
            let touch = PointerInput::touch(finger, kind, x, 8.0);
            let touch = touch.at_time(number as f64 * 16.0);
            document.dispatch_pointer_input(touch).unwrap();
        };
        input(PointerInputKind::Down, 50.0);
        input(PointerInputKind::Move, 70.0);
        if number % 2 == 0 {
            body.remove_child(&range).unwrap();
        }
        let end = if number % 3 == 0 {
            PointerInputKind::Cancel
        } else {
            PointerInputKind::Up
        };
        input(end, 80.0);
        if number % 2 == 1 {
            body.remove_child(&range).unwrap();
        }
    });
}

fn size(document: &Document, name: &str) -> usize {
    let sizes: BTreeMap<_, _> = retained_sizes(document).unwrap().into_iter().collect();
    sizes[name]
}

fn block(document: &Document, image: &Image) -> Element {
    let element = Element::create(document, "div").unwrap();
    let style = format!("width: 8px; height: 8px; background: url({})", image.url());
    element.set_attribute("style", &style).unwrap();
    element
}

/// A block on the page that shows `image`, which the app then lets go of.
fn show(document: &Document, image: Image) -> Element {
    let element = block(document, &image);
    document.body().append_child(&element).unwrap();
    document.update_all().unwrap();
    element
}

/// The red, green and blue of the pixel in a corner.
fn corner(app: &HeadlessApp, time: f64) -> [u8; 3] {
    let pixels = app.render_at(time).unwrap();
    let mut color = [0; 3];
    color.copy_from_slice(&pixels.pixels()[..3]);
    color
}

#[test]
fn pictures_go_with_the_last_element_that_shows_them() {
    let app = app();
    let document = app.document().clone();
    let shown = Element::create(&document, "img").unwrap();
    let block = Element::create(&document, "div").unwrap();
    document.body().append_child(&shown).unwrap();
    document.body().append_child(&block).unwrap();
    soak(
        &app,
        (100, 2_000),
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
    // Two in use, and at most twice 32 of the others: half of them loaded.
    assert!((34..=66).contains(&size(&document, "image URLs")));
    assert!((18..=34).contains(&size(&document, "image resources")));
}

#[test]
fn large_pictures_go_sooner() {
    let app = app();
    let document = app.document().clone();
    for number in 0..12 {
        let filler = format!("{number}").repeat(3 * 1024 * 1024);
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><!--{filler}--></svg>"#
        );
        let element = show(&document, Image::from_bytes(svg.into_bytes()).unwrap());
        // It was loaded, whatever went at the same time.
        assert!(size(&document, "image resources") > 0);
        document.body().remove_child(&element).unwrap();
        document.update_all().unwrap();
        document.update_all().unwrap();
        // Of 3 MB each, two take less than the 8 MB a document keeps. It
        // looks again after another 8 MB, and this one can still be in use.
        assert!(size(&document, "image resources") <= 6, "{number}");
    }
}

/// A picture that an element still has stays when others are let go, on the
/// page and out of it.
#[test]
fn a_background_in_use_stays_when_others_go() {
    let app = app();
    let document = app.document().clone();
    let body = document.body();
    body.set_attribute("style", "margin: 0").unwrap();
    let on_page = show(&document, picture(usize::MAX));
    let away = show(&document, picture(usize::MAX - 1));
    away.detach().unwrap();
    assert_eq!(corner(&app, 0.0), [255, 0, 0]);
    let before = app.render_at(0.0).unwrap();
    for number in 0..100 {
        let passing = show(&document, picture(number));
        body.remove_child(&passing).unwrap();
    }
    document.update_all().unwrap();
    assert!((34..=66).contains(&size(&document, "image resources")));
    assert!(app.render_at(16.0).unwrap().pixels() == before.pixels());
    on_page.detach().unwrap();
    body.append_child(&away).unwrap();
    assert!(app.render_at(32.0).unwrap().pixels() == before.pixels());
}

stylesheet!(parts {
    p { margin: 0; height: 8px }
    .before::before {
        content: "";
        display: block;
        height: 8px;
        background: var(--picture);
    }
    .letter::first-letter { background: var(--picture) }
    .mask { height: 8px; background: blue; mask: var(--picture) no-repeat }
    .frame { height: 8px; border: 4px solid; border-image: var(--picture) 2 }
    .moves, .still { background: var(--picture) }
    .moves { animation: go 100000s infinite steps(1) }
    @keyframes go { from { background: none } to { background: none } }
    dialog { width: 20px; height: 8px; padding: 0; border: 0 }
    dialog::backdrop { background: var(--picture) }
});

/// The same for the places besides an element's own background: the boxes and
/// styles of its pseudo-elements, its mask and border image, and the style
/// under an animation that covers it.
#[test]
fn a_picture_of_a_part_stays_when_others_go() {
    for (number, part) in ["before", "letter", "mask", "frame", "moves", "dialog"]
        .into_iter()
        .enumerate()
    {
        let app = app();
        let document = app.document().clone();
        document.adopt_stylesheet(&parts::SHEET).unwrap();
        let body = document.body();
        let name = if part == "dialog" { part } else { "p" };
        let element = Element::create(&document, name).unwrap();
        element.set_class(part).unwrap();
        element.set_text("Text").unwrap();
        let image = picture(usize::MAX - number);
        let variable = format!("--picture: url({})", image.url());
        element.set_attribute("style", &variable).unwrap();
        body.append_child(&element).unwrap();
        if part == "dialog" {
            element.show_modal().unwrap();
        }
        document.update_all().unwrap();
        let shown = |time| {
            if part != "moves" {
                return app.render_at(time).unwrap();
            }
            element.set_class("still").unwrap();
            let still = app.render_at(time).unwrap();
            element.set_class("moves").unwrap();
            document.update_all().unwrap();
            still
        };
        shown(0.0);
        assert_eq!(size(&document, "image resources"), 1, "{part}");
        drop(image);
        let before = shown(0.0);
        for number in 0..100 {
            let passing = show(&document, picture(number));
            body.remove_child(&passing).unwrap();
        }
        document.update_all().unwrap();
        assert!((33..=66).contains(&size(&document, "image resources")));
        assert!(shown(16.0).pixels() == before.pixels(), "{part}");
        // It was seen all the time.
        element.set_attribute("style", "--picture: none").unwrap();
        assert!(shown(32.0).pixels() != before.pixels(), "{part}");
    }
}

/// A page with many pictures goes without another one coming.
#[test]
fn the_pictures_of_a_closed_page_go_with_it() {
    let app = app();
    let document = app.document().clone();
    let page = Element::create(&document, "div").unwrap();
    document.body().append_child(&page).unwrap();
    let images: Vec<_> = (0..200).map(picture).collect();
    for image in &images {
        page.append_child(&block(&document, image)).unwrap();
    }
    document.update_all().unwrap();
    drop(images);
    assert_eq!(size(&document, "image resources"), 200);
    // Out of the page it still has them.
    page.detach().unwrap();
    document.update_all().unwrap();
    document.update_all().unwrap();
    assert_eq!(size(&document, "image resources"), 200);
    document.body().append_child(&page).unwrap();
    document.body().remove_child(&page).unwrap();
    document.update_all().unwrap();
    document.update_all().unwrap();
    assert_eq!(size(&document, "image resources"), 32);
}

/// As under the pointer: the app has let go of its [`Image`], and the
/// document shows the picture again without it.
#[test]
fn a_background_that_comes_back_soon_is_still_there() {
    let app = app();
    let document = app.document().clone();
    let body = document.body();
    body.set_attribute("style", "margin: 0").unwrap();
    let element = show(&document, picture(usize::MAX));
    let style = element.get_attribute("style").unwrap().unwrap();
    assert_eq!(corner(&app, 0.0), [255, 0, 0]);
    let before = app.render_at(0.0).unwrap();
    for number in 0..40 {
        element.remove_attribute("style").unwrap();
        let other = show(&document, picture(number % 20));
        app.render_at(f64::from(number as u32) * 16.0).unwrap();
        document.body().remove_child(&other).unwrap();
        element.set_attribute("style", &style).unwrap();
        let again = app
            .render_at(f64::from(number as u32) * 16.0 + 8.0)
            .unwrap();
        assert!(again.pixels() == before.pixels(), "{number}");
    }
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

stylesheet!(states {
    [data-state="on"], [value="on"] { color: red }
});

/// A minimized window draws no frames, and its page still changes. What the
/// engine writes in an attribute, such as a field's `value`, restyles with the
/// next frame.
#[test]
fn changes_without_a_frame_are_limited() {
    let app = app();
    let document = app.document().clone();
    document.adopt_stylesheet(&states::SHEET).unwrap();
    let field = Element::create(&document, "input").unwrap();
    document.body().append_child(&field).unwrap();
    document.update_all().unwrap();
    let mut most = 0;
    for number in 0..20_000 {
        let value = if number % 2 == 0 { "on" } else { "off" };
        field.set_control_value(value).unwrap();
        most = most.max(size(&document, "pending restyles"));
    }
    assert!((1..200).contains(&most), "{most}");
    field.set_control_value("on").unwrap();
    document.update_all().unwrap();
    let color = field.computed_style().unwrap().color;
    assert_eq!((color.r, color.g, color.b), (1.0, 0.0, 0.0));
}

/// Only a frame looks whether a lazy picture has come near.
#[test]
fn lazy_pictures_that_go_without_a_frame_are_forgotten() {
    let app = app();
    let document = app.document().clone();
    let lasting = Element::create(&document, "img").unwrap();
    lasting.set_attribute("loading", "lazy").unwrap();
    document.body().append_child(&lasting).unwrap();
    let mut most = 0;
    for number in 0..5_000 {
        let source = format!("not-there-{number}.png");
        lasting.set_attribute("src", &source).unwrap();
        let picture = Element::create(&document, "img").unwrap();
        picture.set_attribute("loading", "lazy").unwrap();
        picture.set_attribute("src", &source).unwrap();
        document.body().append_child(&picture).unwrap();
        document.dispatch_pending_events().unwrap();
        document.body().remove_child(&picture).unwrap();
        most = most.max(size(&document, "waiting images"));
    }
    assert!((1..200).contains(&most), "{most}");
}

/// Pages, text and pictures come and go for hours without a frame.
#[test]
fn a_minimized_window_keeps_nothing_more() {
    let mut app = app();
    let document = app.document().clone();
    document.adopt_stylesheet(&states::SHEET).unwrap();
    document.adopt_stylesheet(&motion::SHEET).unwrap();
    let number = create_signal(0_usize);
    app.mount(move || {
        view! {
            <p data-state={move || if number.get() % 2 == 0 { "on" } else { "off" }}>
                {number.get()}
            </p>
            {For(
                move || (number.get()..number.get() + 4).collect(),
                |row| *row,
                |row| {
                    let image = picture(row);
                    let style = format!("background: url({})", image.url());
                    view! {
                        <div class="in" style={style}>
                            <button on:click={|_| ()}>{row}</button>
                            <img src={image} />
                        </div>
                    }
                },
            )}
        }
    })
    .unwrap();
    document.update_all().unwrap();
    let mut sizes = Sizes::new(500);
    for round in 0..5_000 {
        number.set(round);
        document.dispatch_pending_events().unwrap();
        // The next frame looks for the images to load.
        sizes.check(&document, round, &["image URLs"]);
    }
    // Shown again, it is the page of the last round.
    app.render_at(5_000.0).unwrap();
    assert!(size(&document, "image URLs") <= 68);
    assert!(size(&document, "image resources") <= 72);
    assert!(document.body().text_content().unwrap().ends_with("5002"));
}
