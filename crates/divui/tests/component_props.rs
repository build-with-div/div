//! Component props through `view!`: optional props may be left out, a given
//! one is its plain value, and `default = expr` gives the value left out.
//! RFC 0003, request 3.

use std::cell::RefCell;
use std::rc::Rc;

use div::prelude::*;

/// A label, an optional count and a rounded flag that defaults to true.
#[component]
fn Tally(
    label: String,
    #[prop(optional)] count: u32,
    #[prop(default = true)] round: bool,
    #[prop(optional)] note: Option<String>,
) -> ViewNode {
    let text = format!(
        "{label}:{count}:{}:{}",
        if round { "round" } else { "square" },
        note.as_deref().unwrap_or("-")
    );
    view! { <p id="tally">{text}</p> }
}

/// Required children.
#[component]
fn Frame(title: String, children: Vec<ViewNode>) -> ViewNode {
    view! { <section id="frame">{title} "[" {children} "]"</section> }
}

/// Optional children: none is an empty list.
#[component]
fn Slot(#[prop(optional)] children: Vec<ViewNode>) -> ViewNode {
    let count = children.len().to_string();
    view! { <div id="slot">{count}</div> }
}

/// A component whose props are all optional takes none.
#[component]
fn Spacer(#[prop(default = 4)] size: u32) -> ViewNode {
    let text = size.to_string();
    view! { <span id="spacer">{text}</span> }
}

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

fn mount(view: impl Fn() -> ViewNode + 'static) -> HeadlessApp {
    let mut app = headless();
    app.mount(view).unwrap();
    app
}

#[test]
fn a_left_out_optional_prop_is_its_default() {
    let app = mount(|| view! { <Tally label="a" /> });
    assert_eq!(text_of(&app, "tally"), "a:0:round:-");
}

#[test]
fn given_optional_props_are_their_plain_values() {
    let note = String::from("n");
    let app =
        mount(move || view! { <Tally label="b" count=3 round=false note={Some(note.clone())} /> });
    assert_eq!(text_of(&app, "tally"), "b:3:square:n");
}

#[test]
fn props_may_come_in_any_order() {
    let app = mount(|| view! { <Tally round=false count=2 label="c" /> });
    assert_eq!(text_of(&app, "tally"), "c:2:square:-");
}

#[test]
fn a_dynamic_value_for_a_string_prop_is_its_expression() {
    let name = String::from("dynamic");
    let app = mount(move || view! { <Tally label={name.clone()} /> });
    assert_eq!(text_of(&app, "tally"), "dynamic:0:round:-");
}

#[test]
fn required_children_come_from_the_tag_body() {
    let app = mount(|| view! { <Frame title="t"><b>"x"</b><i>"y"</i></Frame> });
    assert_eq!(text_of(&app, "frame"), "t[xy]");
}

#[test]
fn children_may_also_be_given_as_the_prop() {
    let app = mount(|| view! { <Frame title="t" children={vec![view! { "z" }]} /> });
    assert_eq!(text_of(&app, "frame"), "t[z]");
}

#[test]
fn optional_children_may_be_left_out() {
    let app = mount(|| view! { <div><Slot /><Spacer /></div> });
    assert_eq!(text_of(&app, "slot"), "0");
    assert_eq!(text_of(&app, "spacer"), "4");

    let app = mount(|| view! { <Slot><b>"1"</b><b>"2"</b></Slot> });
    assert_eq!(text_of(&app, "slot"), "2");
}

#[test]
fn listeners_are_still_forwarded_with_optional_props_left_out() {
    let clicks = Rc::new(RefCell::new(0));
    let count = clicks.clone();
    let mut app = headless();
    app.mount(move || {
        let count = count.clone();
        view! { <Tally label="d" on:click={move |_: &Event| *count.borrow_mut() += 1} /> }
    })
    .unwrap();
    app.document()
        .element_by_id("tally")
        .unwrap()
        .unwrap()
        .click()
        .unwrap();
    assert_eq!(*clicks.borrow(), 1);
}

#[test]
fn a_props_struct_literal_still_works() {
    // The props struct keeps its fields: required ones as their type,
    // optional and defaulted ones as `Option`.
    let app = mount(|| {
        Tally(TallyProps {
            label: "e".into(),
            count: None,
            round: Some(false),
            note: None,
        })
    });
    assert_eq!(text_of(&app, "tally"), "e:0:square:-");
}
