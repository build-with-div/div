//! Faults a review of the reactive runtime and its document calls found.

use div::prelude::*;
use div::{
    create_effect, create_signal, AttributeNamespace, Document, Image, Namespace, Node,
    RenderOptions,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const ICON: &[u8] = include_bytes!("../../../brand/icon/favicon-32.png");

fn app() -> HeadlessApp {
    HeadlessApp::new(ViewportMetrics::from_logical_size(200.0, 100.0, 1.0).unwrap()).unwrap()
}

fn element(document: &Document, id: &str) -> Element {
    document.element_by_id(id).unwrap().unwrap()
}

#[test]
fn text_inside_a_dynamic_child_does_not_rebuild_it() {
    let mut app = app();
    let builds = Rc::new(Cell::new(0));
    let page = create_signal(0);
    let count = create_signal(0);
    let built = builds.clone();
    app.mount(move || {
        let built = built.clone();
        DynChild(move || {
            page.get();
            built.set(built.get() + 1);
            let own = create_signal(0);
            view! {
                <div>
                    <button id="own" on:click={move |_: &Event| own.update(|n| *n += 1)}>
                        {own.get()}
                    </button>
                    <p id="outer">{count.get()}</p>
                </div>
            }
        })
    })
    .unwrap();
    let document = app.document().clone();
    let button = element(&document, "own");
    for expected in ["1", "2"] {
        button.click().unwrap();
        assert_eq!(button.text_content().unwrap(), expected);
    }
    count.set(5);
    assert_eq!(element(&document, "outer").text_content().unwrap(), "5");
    assert!(button.is_connected().unwrap());
    assert_eq!(builds.get(), 1);
    // What the child itself reads still builds it again.
    page.set(1);
    assert_eq!(builds.get(), 2);
    assert_eq!(element(&document, "own").text_content().unwrap(), "0");
}

#[test]
fn items_with_equal_keys_keep_their_own_rows() {
    let mut app = app();
    let tags = create_signal(vec![("a", 1), ("a", 2)]);
    let ended = Rc::new(RefCell::new(Vec::new()));
    let log = ended.clone();
    app.mount(move || {
        let log = log.clone();
        let rows = For(
            move || tags.get(),
            |(key, _)| *key,
            move |(key, number)| {
                let log = log.clone();
                on_cleanup(move || log.borrow_mut().push(number));
                view! { <i>{format!("{key}{number} ")}</i> }
            },
        );
        view! { <div id="rows">{rows}</div> }
    })
    .unwrap();
    let rows = element(app.document(), "rows");
    let text = || rows.text_content().unwrap();
    assert_eq!(text(), "a1 a2 ");
    for _ in 0..3 {
        tags.set(vec![("a", 1), ("a", 2)]);
        assert_eq!(text(), "a1 a2 ");
    }
    assert!(ended.borrow().is_empty());
    tags.set(vec![("b", 3), ("a", 1), ("a", 2), ("a", 4)]);
    assert_eq!(text(), "b3 a1 a2 a4 ");
    // Fewer items with a key: the last rows go.
    tags.set(vec![("a", 1), ("b", 3)]);
    assert_eq!(text(), "a1 b3 ");
    assert_eq!(*ended.borrow(), [2, 4]);
}

#[test]
fn what_an_error_handler_makes_outlives_the_effect_that_failed() {
    let mut app = app();
    let css = create_signal("1px".to_owned());
    let reads = create_signal(0);
    let made = Rc::new(Cell::new(None));
    let runs = Rc::new(Cell::new(0));
    let (kept, ran) = (made.clone(), runs.clone());
    app.document().on_error(move |_| {
        reads.get();
        ran.set(ran.get() + 1);
        kept.set(Some(create_signal(7)));
    });
    app.mount(move || view! { <div style:width={css.get()}>"a"</div> })
        .unwrap();
    css.set("bogus".into());
    let toast = made.get().expect("the handler ran");
    // The effect that wrote the style did not subscribe to the handler's read.
    reads.set(1);
    assert_eq!(runs.get(), 1);
    css.set("10px".into());
    assert_eq!(toast.try_get(), Some(7));
}

#[test]
fn an_attribute_set_without_a_namespace_is_the_one_an_image_follows() {
    let none = AttributeNamespace::None;
    let mut app = app();
    let document = app.document().clone();
    let image = Element::create(&document, "img").unwrap();
    document.body().append_child(&image).unwrap();
    let size = || {
        let bounds = image.bounding_rect().unwrap().unwrap();
        (bounds.width, bounds.height)
    };
    let empty = size();
    let logo = Image::from_bytes(ICON).unwrap();
    // On an HTML element `SRC` is another attribute here.
    image.set_attribute_ns(none, "SRC", logo.url()).unwrap();
    assert_eq!(size(), empty);
    image.set_attribute_ns(none, "src", logo.url()).unwrap();
    assert_eq!(size(), (32.0, 32.0));
    image.set_attribute_ns(none, "width", "64").unwrap();
    assert_eq!(size(), (64.0, 64.0));
    assert!(image.remove_attribute_ns(none, "width").unwrap());
    assert!(image.remove_attribute_ns(none, "src").unwrap());
    assert_eq!(size(), empty);

    let refused = Rc::new(Cell::new(false));
    let seen = refused.clone();
    document
        .on("click", move |event| {
            let viewport = event.current_target().unwrap();
            seen.set(
                viewport
                    .set_attribute_ns(AttributeNamespace::None, "style", "color: red")
                    .is_err(),
            );
        })
        .unwrap();
    document.body().click().unwrap();
    assert!(refused.get());
    app.render(RenderOptions::default()).unwrap();
}

#[test]
fn a_node_has_the_name_of_its_element() {
    let app = app();
    let document = app.document();
    for (namespace, name, expected) in [
        (Namespace::Svg, "clipPath", "clipPath"),
        (Namespace::Svg, "svg:clipPath", "svg:clipPath"),
        (Namespace::Html, "div", "DIV"),
    ] {
        let element = Element::create_ns(document, namespace, name).unwrap();
        assert_eq!(Node::from(&element).node_name().unwrap(), expected);
        assert_eq!(element.node_name().unwrap(), expected);
    }
}

#[cfg(feature = "async")]
#[test]
fn a_fetch_started_by_a_result_is_loading() {
    use div::task::time;
    use std::time::Duration;

    let mut app = app();
    let loading = Rc::new(RefCell::new(Vec::new()));
    let log = loading.clone();
    let tries = create_signal(0);
    let source = Rc::new(Cell::new(None::<div::Resource<u32, String>>));
    let own = source.clone();
    let resource = div::create_resource(
        || (),
        move |()| {
            let (log, own) = (log.clone(), own.clone());
            async move {
                let attempt = tries.get_untracked();
                time::sleep(Duration::from_millis(5)).await;
                if let Some(resource) = own.get() {
                    log.borrow_mut().push(resource.loading());
                }
                if attempt < 2 {
                    Err("offline".to_owned())
                } else {
                    Ok(attempt)
                }
            }
        },
    );
    source.set(Some(resource));
    create_effect(move || {
        if let Some(Err(_)) = resource.get() {
            tries.update(|tries| *tries += 1);
            resource.refetch();
        }
    });
    app.run_until_idle().unwrap();
    assert_eq!(resource.get(), Some(Ok(2)));
    assert_eq!(*loading.borrow(), [true; 3]);
    assert!(!resource.loading());
}
