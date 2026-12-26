//! Exercise the small headless screens used in the image, node ref, and panic policy docs.
use div::prelude::*;

// Leave 128 KiB for callers above the framework on a 1 MiB Windows stack.
const STACK: usize = 1024 * 1024 - 128 * 1024;

fn image() {
    let mut app =
        HeadlessApp::new(ViewportMetrics::from_logical_size(80.0, 60.0, 1.0).unwrap()).unwrap();
    app.mount(|| {
        let failed = create_signal(false);
        view! {
            <img
                src="photo.png"
                alt="A lake"
                on:load={|event: &Event| {
                    let image = event.target().expect("the image");
                    println!("{} pixels wide", image.natural_width().unwrap());
                }}
                on:error={move |_: &Event| failed.set(true)}
            />
        }
    })
    .unwrap();
}

fn node_ref() {
    let mut app =
        HeadlessApp::new(ViewportMetrics::from_logical_size(100.0, 100.0, 1.0).unwrap()).unwrap();
    app.mount(|| {
        let field = create_node_ref();
        view! {
            <input ref={field} />
            <button on:click={move |_| field.get().unwrap().focus().unwrap()}>"Edit"</button>
        }
    })
    .unwrap();
}

fn panic_policy() {
    let mut app =
        HeadlessApp::new(ViewportMetrics::from_logical_size(200.0, 100.0, 1.0).unwrap()).unwrap();
    let document = app.document().clone();
    document.set_panic_policy(PanicPolicy::Report);
    let reported = std::rc::Rc::new(std::cell::Cell::new(false));
    let did_report = reported.clone();
    document.on_error(move |error| {
        assert_eq!(error.message, "no such row");
        did_report.set(true);
    });
    let button = create_node_ref();
    app.mount(move || {
        view! {
            <button ref=button on:click=|_| panic!("no such row")>"Open"</button>
        }
    })
    .unwrap();
    button.get().unwrap().click().unwrap();
    assert!(reported.get());
}

fn on_small_stack(screen: fn()) {
    std::thread::Builder::new()
        .stack_size(STACK)
        .spawn(screen)
        .unwrap()
        .join()
        .expect("headless screen panicked");
}

#[test]
fn image_screen() {
    on_small_stack(image);
}

#[test]
fn node_ref_screen() {
    on_small_stack(node_ref);
}

#[test]
fn panic_policy_screen() {
    on_small_stack(panic_policy);
}
