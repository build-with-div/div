//! `Children`, built when a component asks for them, and `#[prop(into)]`
//! (RFC 0003 request 1, part B): a compound root provides context and then
//! builds its parts, which find it.

#![allow(non_snake_case)]

use std::rc::Rc;

use div::prelude::*;

fn headless() -> HeadlessApp {
    HeadlessApp::new(ViewportMetrics::from_logical_size(64.0, 64.0, 1.0).unwrap()).unwrap()
}

fn text_of(app: &HeadlessApp, id: &str) -> String {
    app.document()
        .element_by_id(id)
        .unwrap()
        .unwrap()
        .text_content()
        .unwrap()
}

/// The state a compound root shares with its parts.
#[derive(Clone)]
struct Group(Rc<str>);

/// A compound root: provides its group, then builds its parts.
#[component]
fn Root(name: &'static str, children: Children) -> ViewNode {
    provide_context(Group(name.into()));
    view! { <section>{children.build()}</section> }
}

/// A part: the given group, else the nearest root's.
#[component]
fn Part(id: &'static str, #[prop(optional, into)] group: Option<Group>) -> ViewNode {
    let group = group
        .or_else(use_context::<Group>)
        .unwrap_or_else(|| panic!("Part must be inside a Root, or be given a group"));
    let name = group.0.to_string();
    view! { <b id={id}>{name}</b> }
}

#[test]
fn parts_find_the_root_that_built_them() {
    let mut app = headless();
    app.mount(|| {
        view! {
            <div>
                <Root name={"outer"}>
                    <Part id={"first"} />
                    <Root name={"inner"}>
                        <Part id={"nested"} />
                    </Root>
                    <Part id={"after"} />
                </Root>
            </div>
        }
    })
    .unwrap();
    assert_eq!(text_of(&app, "first"), "outer");
    assert_eq!(text_of(&app, "nested"), "inner");
    assert_eq!(text_of(&app, "after"), "outer");
}

#[test]
fn a_given_prop_overrides_the_context() {
    let mut app = headless();
    app.mount(|| {
        view! {
            <Root name={"root"}>
                <Part id={"given"} group={Group("given".into())} />
                <Part id={"found"} />
            </Root>
        }
    })
    .unwrap();
    assert_eq!(text_of(&app, "given"), "given");
    assert_eq!(text_of(&app, "found"), "root");
}

#[test]
#[should_panic(expected = "Part must be inside a Root, or be given a group")]
fn a_part_outside_its_root_panics_with_the_parts_message() {
    let mut app = headless();
    let _ = app.mount(|| view! { <Part id={"alone"} /> });
}

#[test]
fn parts_built_later_inside_the_root_find_it() {
    let open = create_signal(false);
    let mut app = headless();
    app.mount(move || {
        view! {
            <Root name={"root"}>
                <p id="later">{Show(move || open.get(), || "closed", || view! { <Part id={"shown"} /> })}</p>
            </Root>
        }
    })
    .unwrap();
    assert_eq!(text_of(&app, "later"), "closed");
    open.set(true);
    assert_eq!(text_of(&app, "shown"), "root");
}

/// Eager children: built before the component's body, as before.
#[component]
fn List(children: Vec<ViewNode>) -> ViewNode {
    let count = children.len().to_string();
    view! { <ul id="list" data-count={count}>{children}</ul> }
}

#[test]
fn a_vec_children_prop_takes_them_built() {
    let mut app = headless();
    app.mount(|| view! { <List><li>"a"</li><li>"b"</li></List> })
        .unwrap();
    let list = app.document().element_by_id("list").unwrap().unwrap();
    assert_eq!(
        list.get_attribute("data-count").unwrap().as_deref(),
        Some("2")
    );
    assert_eq!(list.text_content().unwrap(), "ab");
}

#[test]
fn children_borrow_the_caller() {
    let mut app = headless();
    let group = Group("borrowed".into());
    app.mount(|| {
        // The children's closure borrows `group` rather than moving it, so it
        // is still usable after the view is built.
        let view = view! { <Root name={"root"}><Part id={"part"} group={group.clone()} /></Root> };
        assert_eq!(&*group.0, "borrowed");
        view
    })
    .unwrap();
    assert_eq!(&*group.0, "borrowed");
    assert_eq!(text_of(&app, "part"), "borrowed");
}

#[test]
fn explicit_children_and_no_children() {
    let mut app = headless();
    app.mount(|| {
        let built: Vec<ViewNode> = vec![view! { <i id="explicit">"x"</i> }];
        view! {
            <div>
                <Root name={"a"} children={built} />
                <List children={Vec::new()} />
            </div>
        }
    })
    .unwrap();
    assert_eq!(text_of(&app, "explicit"), "x");
    assert_eq!(text_of(&app, "list"), "");

    assert!(Children::default().build().is_empty());
    let built: Vec<ViewNode> = Children::from(vec![ViewNode::Text("t".into())]).build();
    assert_eq!(built.len(), 1);
}

/// `into` on a required prop and on an optional `Option` prop.
#[component]
fn Labelled(
    #[prop(into)] label: String,
    #[prop(optional, into)] note: Option<String>,
    #[prop(optional)] plain: Option<u32>,
) -> ViewNode {
    let text = format!("{label}|{}|{plain:?}", note.as_deref().unwrap_or("-"));
    view! { <p id="labelled">{text}</p> }
}

#[test]
fn into_props_take_values_that_convert() {
    let mut app = headless();
    // `into` takes one conversion: a `String` for `Option<String>`, a `&str`
    // for `String`.
    app.mount(|| view! { <Labelled label={"a"} note={String::from("n")} plain={Some(3)} /> })
        .unwrap();
    assert_eq!(text_of(&app, "labelled"), "a|n|Some(3)");
    app.mount(|| view! { <Labelled label={String::from("b")} /> })
        .unwrap();
    assert_eq!(text_of(&app, "labelled"), "b|-|None");
}
