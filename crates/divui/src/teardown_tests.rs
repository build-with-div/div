//! A closed window frees its document, and a dropped view its elements.

use std::cell::{Cell, RefCell};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::{Rc, Weak};

use crate::document::DocumentInner;
use crate::lifecycle_counts::LifecycleCounts;
use crate::prelude::*;
use crate::{App, WindowOptions};

fn app() -> HeadlessApp {
    HeadlessApp::new(ViewportMetrics::from_logical_size(200.0, 100.0, 1.0).unwrap()).unwrap()
}

fn weak(app: &HeadlessApp) -> Weak<DocumentInner> {
    Rc::downgrade(&app.document().inner)
}

/// Mount `view`, close the app, and say whether the document is gone.
fn frees<V: IntoView>(view: impl FnOnce() -> V) -> bool {
    let mut app = app();
    app.mount(view).unwrap();
    let document = weak(&app);
    drop(app);
    document.upgrade().is_none()
}

#[test]
fn a_listener_may_hold_an_element_or_the_document() {
    assert!(frees(|| {
        let document = current_document();
        view! { <button on:click={move |_| { let _ = document.focused_element(); }}>"Note"</button> }
    }));
    assert!(frees(|| {
        let output = Element::create(&current_document(), "p").unwrap();
        let shown = output.clone();
        view! {
            <div>
                <input on:input={move |_| shown.set_text("typed").unwrap()} />
                {output}
            </div>
        }
    }));
}

#[test]
fn every_callback_a_document_keeps_may_hold_it() {
    type Register = fn(Document);
    let all: [(&str, Register); 8] = [
        ("document listener", |document| {
            let held = document.clone();
            document.on("keydown", move |_| drop(held.body())).unwrap();
        }),
        ("html listener", |document| {
            let html = document.document_element();
            let held = html.clone();
            html.on("click", move |_| drop(held.clone())).unwrap();
        }),
        ("body listener", |document| {
            let body = document.body();
            let held = body.clone();
            body.on("click", move |_| drop(held.clone())).unwrap();
        }),
        ("media query", |document| {
            let held = document.clone();
            let list = document.match_media("(width > 10px)").unwrap();
            list.on_change(move |_| drop(held.clone())).unwrap();
        }),
        ("error handler", |document| {
            let held = document.clone();
            document.on_error(move |_| drop(held.clone()));
        }),
        ("animation frame", |document| {
            let held = document.clone();
            document.request_animation_frame(move |_| drop(held));
        }),
        ("resource provider", |document| {
            let held = document.clone();
            let provide = move |_: &str| held.body().text_content().ok().map(|_| Vec::new());
            document.set_resource_provider(provide).unwrap();
        }),
        ("effect without a scope", |document| {
            let body = document.body();
            let title = Rc::new(Cell::new(None));
            crate::runtime::unowned(|| {
                let title = title.clone();
                create_effect(move || {
                    let signal = title.get().unwrap_or_else(|| create_signal(0));
                    title.set(Some(signal));
                    let _ = body.set_attribute("title", &signal.get().to_string());
                });
            });
        }),
    ];
    for (name, register) in all {
        assert!(
            frees(move || {
                register(current_document());
                ViewNode::Empty
            }),
            "{name}"
        );
    }
}

#[component]
fn Named(#[prop(into)] name: String) -> ViewNode {
    let root = Element::create(&current_document(), "b").unwrap();
    let held = root.clone();
    on_cleanup(move || drop(held));
    mount_view(&root, view! { <i>{name}</i> });
    ViewNode::Element(root)
}

#[test]
fn what_a_listener_builds_goes_with_the_window() {
    let before = crate::runtime::live_counts();
    let mut app = app();
    let button: Rc<RefCell<Option<Element>>> = Rc::default();
    let out = button.clone();
    app.mount(move || {
        let list = Element::create(&current_document(), "ul").unwrap();
        let add = Element::create(&current_document(), "button").unwrap();
        let target = list.clone();
        add.on("click", move |_| {
            let label = "Note".to_owned();
            mount_view(&target, view! { <li>{label}<Named name="row" /></li> });
        })
        .unwrap();
        *out.borrow_mut() = Some(add.clone());
        view! { <div>{add}{list}</div> }
    })
    .unwrap();
    let add = button.borrow_mut().take().unwrap();
    for _ in 0..3 {
        add.click().unwrap();
    }
    let rows = add.next_sibling().unwrap().unwrap();
    assert_eq!(rows.text_content().unwrap(), "NoterowNoterowNoterow");
    let document = weak(&app);
    drop((add, rows, app));
    assert!(document.upgrade().is_none());
    assert_eq!(crate::runtime::live_counts(), before);
}

#[test]
fn an_open_list_of_a_select_goes_with_the_window() {
    let mut app = app();
    app.mount(|| {
        view! {
            <select style="position: absolute; left: 0; top: 0; width: 100px; height: 30px">
                <option>"One"</option>
                <option>"Two"</option>
            </select>
        }
    })
    .unwrap();
    app.document()
        .dispatch_mouse_event(
            crate::MouseEventType::Down,
            20.0,
            10.0,
            crate::MouseButton::Main,
            crate::Modifiers::NONE,
        )
        .unwrap();
    assert_eq!(app.document().open_popups(), 1);
    let document = weak(&app);
    drop(app);
    assert!(document.upgrade().is_none());
}

/// A handle the program keeps stays valid, on an empty document.
#[test]
fn a_document_that_is_still_held_is_emptied() {
    let mut app = app();
    let token = Rc::new(());
    let held = token.clone();
    app.mount(move || view! { <p on:click={move |_| drop(held.clone())}>"text"</p> })
        .unwrap();
    let document = app.document().clone();
    assert_eq!(Rc::strong_count(&token), 2);
    drop(app);
    assert_eq!(Rc::strong_count(&token), 1);
    assert_eq!(document.body().text_content().unwrap(), "");
    assert_eq!(LifecycleCounts::read(&document).unwrap().listeners, 0);
}

/// `from_document` presents a document that is the caller's.
#[test]
fn a_document_the_caller_made_keeps_its_content_and_listeners() {
    let document = Document::new(80, 40).unwrap();
    let clicks = Rc::new(Cell::new(0));
    let counted = clicks.clone();
    let button = Element::create(&document, "button").unwrap();
    button
        .on("click", move |_| counted.set(counted.get() + 1))
        .unwrap();
    document.body().append_child(&button).unwrap();
    drop(App::from_document(document.clone(), WindowOptions::default()).unwrap());
    button.click().unwrap();
    assert_eq!(clicks.get(), 1);
    assert!(button.is_connected().unwrap());
}

#[test]
fn cleanups_see_the_whole_page_and_a_panic_in_one_frees_the_rest() {
    let seen = Rc::new(RefCell::new(String::new()));
    let text = seen.clone();
    let mut app = app();
    app.mount(move || {
        on_cleanup(move || {
            let body = current_document().body();
            *text.borrow_mut() = body.text_content().unwrap();
            panic!("a cleanup fails");
        });
        let document = current_document();
        view! { <p on:click={move |_| drop(document.clone())}>"page"</p> }
    })
    .unwrap();
    let document = weak(&app);
    let dropped = catch_unwind(AssertUnwindSafe(|| drop(app)));
    assert!(dropped.is_err());
    assert_eq!(*seen.borrow(), "page");
    assert!(document.upgrade().is_none());
}

/// Mount a view that depends on a count, and compare what is alive after a
/// few changes with what is alive after many.
fn stays_flat(name: &str, view: impl Fn(Signal<i32>) -> ViewNode + 'static) {
    let mut app = app();
    let slot: Rc<Cell<Option<Signal<i32>>>> = Rc::default();
    let out = slot.clone();
    app.mount(move || {
        let count = create_signal(0);
        out.set(Some(count));
        let content = DynChild(move || view(count));
        view! { <main>{content}</main> }
    })
    .unwrap();
    let count = slot.get().unwrap();
    let counts = || {
        let counts = LifecycleCounts::read(app.document()).unwrap();
        (counts.engine.live_nodes, counts.listeners, counts.reactive)
    };
    count.set(1);
    let early = counts();
    for value in 2..50 {
        count.set(value);
    }
    assert_eq!(counts(), early, "{name}");
}

/// Takes children and shows none.
#[component]
fn Closed(children: Vec<ViewNode>) -> ViewNode {
    drop(children);
    view! { <hr /> }
}

#[test]
fn a_view_nobody_mounts_goes_with_the_scope_that_built_it() {
    stays_flat("an element", |count| {
        let n = count.get();
        let extra = view! { <button on:click={move |_| drop(n)}>"More"</button> };
        if n > 100 {
            view! { <div>{extra}</div> }
        } else {
            ViewNode::Empty
        }
    });
    stays_flat("two elements", |count| {
        count.get();
        drop(view! { <i>"a"</i><b on:click={|_| ()}>"b"</b> });
        ViewNode::Empty
    });
    stays_flat("a component", |count| {
        let name = count.get().to_string();
        drop(view! { <Named name={name} /> });
        ViewNode::Empty
    });
    stays_flat("children", |count| {
        count.get();
        view! { <Closed><button on:click={|_| ()}>"a"</button><Named name="b" />"c"</Closed> }
    });
    stays_flat("changing content", |count| {
        count.get();
        drop(Show(
            || true,
            || ViewNode::Empty,
            || view! { <i>"shown"</i>"text" },
        ));
        ViewNode::Empty
    });
}

#[test]
fn a_mounted_or_detached_element_outlives_the_scope_that_built_it() {
    let app = app();
    with_document(app.document(), || {
        let mut built = Vec::new();
        let scope = create_scope(|| {
            for name in ["mounted", "detached", "dropped"] {
                let ViewNode::Element(element) = (view! { <p title={name} /> }) else {
                    unreachable!()
                };
                built.push(element);
            }
        });
        let body = app.document().body();
        body.append_child(&built[0]).unwrap();
        body.append_child(&built[1]).unwrap();
        built[1].detach().unwrap();
        dispose_scope(scope);
        assert!(built[0].is_connected().unwrap());
        body.append_child(&built[1]).unwrap();
        let title = built[1].get_attribute("title").unwrap();
        assert_eq!(title.as_deref(), Some("detached"));
        assert!(built[2].get_attribute("title").is_err());
    });
}

/// The document forgets a detached element once it is gone.
#[test]
fn detaching_many_elements_keeps_no_list_of_them() {
    let app = app();
    let document = app.document();
    for _ in 0..1_000 {
        let element = Element::create(document, "p").unwrap();
        document.body().append_child(&element).unwrap();
        element.detach().unwrap();
        element.remove().unwrap();
    }
    assert!(document.detached_elements() <= super::FIRST_PRUNE);
}

/// An effect owns the app, and the end of the thread drops the effect, before
/// or after the slot of the current document.
#[test]
fn an_app_may_be_dropped_by_the_end_of_its_thread() {
    for document_first in [true, false] {
        let thread = std::thread::spawn(move || {
            if document_first {
                drop(crate::context::current_document_weak());
            } else {
                create_signal(0);
            }
            let mut app = app();
            app.mount(|| {
                let document = current_document();
                view! { <p on:click={move |_| drop(document.clone())}>"text"</p> }
            })
            .unwrap();
            create_effect(move || drop(app.document().body()));
        });
        assert!(thread.join().is_ok());
    }
}
