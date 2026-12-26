//! `For`, `Show`, `DynChild`, `ErrorBoundary` and `PresenceFor` put what they
//! show straight into the parent. The tests use a style sheet with structural
//! selectors, move rows that hold state, and read the accessibility tree.
//!
//! What a move keeps is recorded in `list-rows-v1` (`list_rows_oracle.rs`).

use accesskit_consumer::{common_filter, NodeRef, Tree};
use div::prelude::*;
use div::AccessibilityRole as Role;
use div::{Node, PresenceFor, PresenceMode, SelectionType};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;

div::stylesheet!(list {
    li { color: rgb(0, 0, 1); display: block; height: 20px }
    ul > li:first-child { color: rgb(0, 0, 2) }
    ul > li:nth-child(3) { color: rgb(0, 0, 3) }
    ul > li:last-child { background-color: rgb(9, 9, 9) }
    ul > li + li { margin-top: 5px }
    ul:empty { height: 77px }
});

fn headless() -> HeadlessApp {
    let app =
        HeadlessApp::new(ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap()).unwrap();
    app.document().adopt_stylesheet(&list::SHEET).unwrap();
    app
}

fn by_id(app: &HeadlessApp, id: &str) -> Element {
    app.document().element_by_id(id).unwrap().unwrap()
}

/// An element's children as written in HTML, with `""` for empty text.
fn outline(element: &Element) -> String {
    let child = |node: &Node| match node {
        Node::Element(element) => {
            let id = element.get_attribute("id").unwrap().unwrap_or_default();
            format!("<{}{id}>", element.local_name().unwrap().unwrap())
        }
        Node::Text(text) => format!("{:?}", text.data().unwrap()),
    };
    let children = element.child_nodes().unwrap();
    children.iter().map(child).collect::<Vec<_>>().join(" ")
}

fn row(id: u32) -> ViewNode {
    view! { <li id={format!("{id}")}>{format!("row {id}")}</li> }
}

/// Each row's marks: first, third, last, and behind another row.
fn marks(app: &HeadlessApp, list: &Element) -> String {
    app.document().update_all().unwrap();
    let mut marks = Vec::new();
    let mut next = list.first_child().unwrap();
    while let Some(row) = next {
        let style = row.computed_style().unwrap();
        let mut mark = String::new();
        if style.color == Color::from_rgba8(0, 0, 2, 255) {
            mark.push('f');
        }
        if style.color == Color::from_rgba8(0, 0, 3, 255) {
            mark.push('3');
        }
        if style.background_color == Color::from_rgba8(9, 9, 9, 255) {
            mark.push('l');
        }
        if *style.margin_top() == Length::px(5.0) {
            mark.push('+');
        }
        marks.push(mark);
        next = row.next_sibling().unwrap();
    }
    marks.join(" ")
}

#[test]
fn rows_are_children_of_the_list_and_match_structural_selectors() {
    let mut app = headless();
    let items = create_signal(vec![1, 2, 3, 4]);
    app.mount(move || {
        view! { <ul id="list">{For(move || items.get(), |id| *id, |id| row(id))}</ul> }
    })
    .unwrap();
    let list = by_id(&app, "list");
    assert_eq!(outline(&list), r#"<li1> <li2> <li3> <li4> """#);
    assert_eq!(marks(&app, &list), "f + 3+ l+");

    items.set(vec![4, 2, 5]);
    assert_eq!(outline(&list), r#"<li4> <li2> <li5> """#);
    assert_eq!(marks(&app, &list), "f + 3l+");

    items.set(vec![2]);
    assert_eq!(marks(&app, &list), "fl");

    // An empty list is `:empty`, and is filled again in place.
    items.set(vec![]);
    assert_eq!(outline(&list), r#""""#);
    app.document().update_all().unwrap();
    assert_eq!(list.bounding_rect().unwrap().unwrap().height, 77.0);
    items.set(vec![7, 8]);
    assert_eq!(outline(&list), r#"<li7> <li8> """#);
    assert_eq!(marks(&app, &list), "f l+");
    assert_eq!(list.bounding_rect().unwrap().unwrap().height, 45.0);
}

#[test]
fn regions_share_a_parent_with_each_other_and_with_static_children() {
    let mut app = headless();
    let (first, second) = (create_signal(vec![1]), create_signal(Vec::new()));
    let open = create_signal(false);
    app.mount(move || {
        view! {
            <ul id="list">
                {Show(move || open.get(), || ViewNode::Empty, || row(90))}
                {For(move || first.get(), |id| *id, |id| row(id))}
                <li id="50">"static"</li>
                {For(move || second.get(), |id| *id, |id| row(id))}
            </ul>
        }
    })
    .unwrap();
    let list = by_id(&app, "list");
    assert_eq!(outline(&list), r#""" <li1> "" <li50> """#);
    second.set(vec![20, 21]);
    open.set(true);
    first.set(vec![2, 1, 3]);
    assert_eq!(
        outline(&list),
        r#"<li90> "" <li2> <li1> <li3> "" <li50> <li20> <li21> """#
    );
    assert_eq!(marks(&app, &list), "f + 3+ + + + l+");
    open.set(false);
    first.set(vec![]);
    assert_eq!(outline(&list), r#""" "" <li50> <li20> <li21> """#);
    assert_eq!(marks(&app, &list), "f + 3l+");
}

/// A `For` in a `Show`, and rows that are a `Show`, a fragment, text or
/// nothing: an update of one keeps the order of all.
#[test]
fn regions_nest() {
    let mut app = headless();
    let open = create_signal(true);
    let items = create_signal(vec![1, 2, 3, 4, 5]);
    let wide = create_signal(false);
    app.mount(move || {
        view! {
            <ul id="list">
                <li id="0" />
                {Show(
                    move || open.get(),
                    || "closed",
                    move || For(move || items.get(), |id| *id, move |id| match id {
                        1 => Show(move || wide.get(), || row(10), || {
                            ViewNode::Fragment(vec![row(11), row(12)])
                        }),
                        2 => ViewNode::Empty,
                        3 => ViewNode::Text("three".into()),
                        _ => row(id),
                    }),
                )}
                <li id="9" />
            </ul>
        }
    })
    .unwrap();
    let list = by_id(&app, "list");
    let shown = |rows: &str| format!("<li0> {rows} \"\" \"\" <li9>");
    assert_eq!(outline(&list), shown(r#"<li10> "" "three" <li4> <li5>"#));
    wide.set(true);
    assert_eq!(
        outline(&list),
        shown(r#"<li11> <li12> "" "three" <li4> <li5>"#)
    );
    items.set(vec![5, 3, 2, 1, 6]);
    assert_eq!(
        outline(&list),
        shown(r#"<li5> "three" <li11> <li12> "" <li6>"#)
    );
    wide.set(false);
    assert_eq!(outline(&list), shown(r#"<li5> "three" <li10> "" <li6>"#));
    open.set(false);
    assert_eq!(outline(&list), r#"<li0> "closed" "" <li9>"#);
    // What changed meanwhile is there when it opens again.
    items.set(vec![2, 1]);
    open.set(true);
    assert_eq!(outline(&list), shown(r#"<li10> """#));
}

/// Text beside changing content is not joined with it or replaced by it.
#[test]
fn text_next_to_changing_content_stays_in_order() {
    let mut app = headless();
    let (name, many) = (create_signal("Ada".to_owned()), create_signal(false));
    app.mount(move || {
        view! {
            <p id="line">
                "Hello " {name.get()} ", "
                {Show(move || many.get(), || "one", || view! { <b>"many"</b> })}
                {DynChild(move || format!(" of {}", name.get().len()))}
                "."
            </p>
        }
    })
    .unwrap();
    let line = by_id(&app, "line");
    let width = |app: &HeadlessApp, id: &str| {
        let line = by_id(app, id);
        line.set_attribute("style", "display: inline-block")
            .unwrap();
        app.document().update_all().unwrap();
        line.bounding_rect().unwrap().unwrap().width
    };
    assert_eq!(line.text_content().unwrap(), "Hello Ada, one of 3.");
    many.set(true);
    name.set("Grace".to_owned());
    assert_eq!(line.text_content().unwrap(), "Hello Grace, many of 5.");
    name.set(String::new());
    many.set(false);
    assert_eq!(line.text_content().unwrap(), "Hello , one of 0.");
    // The line is as wide as the same texts without empty ones between them.
    let plain = Element::create(app.document(), "p").unwrap();
    plain.set_attribute("id", "plain").unwrap();
    for text in line.child_nodes().unwrap() {
        let text = text.as_text().unwrap().data().unwrap();
        if !text.is_empty() {
            plain.append_text_node(&text).unwrap();
        }
    }
    app.document().body().append_child(&plain).unwrap();
    assert_eq!(width(&app, "line"), width(&app, "plain"));
}

/// In a flex container with a gap, only the rows are items.
#[test]
fn a_region_adds_no_flex_item() {
    let mut app = headless();
    let items = create_signal(vec![1, 2, 3]);
    app.mount(move || {
        view! {
            <div id="line" style="display: flex; gap: 10px; width: 300px">
                {Show(|| false, || ViewNode::Empty, || "never")}
                {For(move || items.get(), |id| *id, |id| view! {
                    <div id={format!("{id}")} style="width: 40px" />
                })}
                {Show(|| false, || ViewNode::Empty, || "never")}
            </div>
        }
    })
    .unwrap();
    let left = |app: &HeadlessApp, id: &str| {
        app.document().update_all().unwrap();
        by_id(app, id).bounding_rect().unwrap().unwrap().x
    };
    assert_eq!(["1", "2", "3"].map(|id| left(&app, id)), [0.0, 50.0, 100.0]);
    items.set(vec![3, 1]);
    assert_eq!(["3", "1"].map(|id| left(&app, id)), [0.0, 50.0]);
}

struct Stateful {
    app: HeadlessApp,
    items: Signal<Vec<u32>>,
    events: Rc<Cell<u32>>,
}

/// Rows with a text field, a scroller and an animated element.
fn stateful(ids: Vec<u32>) -> Stateful {
    let mut app = headless();
    let items = create_signal(ids);
    let events = Rc::new(Cell::new(0));
    let (blurred, focused) = (events.clone(), events.clone());
    app.mount(move || {
        let count = |events: &Rc<Cell<u32>>| {
            let events = events.clone();
            move |_: &Event| events.set(events.get() + 1)
        };
        view! {
            <ul id="list" on:focusout={count(&blurred)} on:focusin={count(&focused)}>
                {For(move || items.get(), |id| *id, |id| view! {
                    <li id={format!("{id}")}>
                        <span id={format!("text{id}")}>{format!("row {id}")}</span>
                        <input id={format!("field{id}")} value={format!("value {id}")} />
                        <div id={format!("scroller{id}")} style="height: 10px; overflow: auto">
                            <div style="height: 200px" />
                        </div>
                    </li>
                })}
            </ul>
        }
    })
    .unwrap();
    app.advance_frame(16.0).unwrap();
    Stateful { app, items, events }
}

#[test]
fn a_row_that_moves_keeps_focus_scroll_and_animations() {
    let Stateful { app, items, events } = stateful(vec![1, 2, 3, 4]);
    let field = by_id(&app, "field3");
    field.focus().unwrap();
    field.set_selection(1, 3).unwrap();
    by_id(&app, "scroller3").scroll_to(0.0, 60.0).unwrap();
    let animation = by_id(&app, "3")
        .animate(
            StyleProperty::Opacity,
            Keyframes::from_values(0.2_f32, 0.8_f32),
            AnimationOptions {
                duration_ms: 1000.0,
                ..Default::default()
            },
        )
        .unwrap();
    app.advance_frame(100.0).unwrap();
    app.advance_frame(100.0).unwrap();
    let opacity = by_id(&app, "3").computed_style().unwrap().opacity;
    assert!(opacity > 0.2 && opacity < 0.8, "it runs: {opacity}");
    events.set(0);

    // The third row moves itself, others move around it, and rows come and go.
    for order in [
        vec![3, 1, 2, 4],
        vec![4, 2, 1, 3],
        vec![5, 3, 6, 1],
        vec![3],
        vec![7, 8, 3],
    ] {
        items.set(order.clone());
        let focused = app.document().focused_element().unwrap().unwrap();
        assert!(focused.is_same_node(&field).unwrap(), "{order:?}");
        assert_eq!(field.selection().unwrap(), Some((1, 3)), "{order:?}");
        let scroller = by_id(&app, "scroller3");
        assert_eq!(scroller.scroll_top().unwrap(), 60.0, "{order:?}");
        let state = app.document().animation_state(animation).unwrap();
        assert_eq!(state.play_state, PlayState::Running, "{order:?}");
        assert_eq!(by_id(&app, "3").computed_style().unwrap().opacity, opacity);
    }
    assert_eq!(events.get(), 0, "no focus event is sent");
    app.advance_frame(100.0).unwrap();
    assert!(by_id(&app, "3").computed_style().unwrap().opacity > opacity);
}

/// Chromium drops a text selection from a row that `moveBefore` moves, so
/// `For` moves the fewest rows it can.
#[test]
fn text_stays_selected_in_the_rows_that_need_not_move() {
    let Stateful { app, items, .. } = stateful(vec![1, 2, 3, 4, 5]);
    let text = |id: u32| {
        let span = by_id(&app, &format!("text{id}"));
        span.first_child_node().unwrap().unwrap()
    };
    let selection = app.document().selection();
    selection
        .set_base_and_extent(&text(2), 0, &text(3), 5)
        .unwrap();
    let selected = |start: u32, end: u32| {
        let (anchor, focus) = (selection.anchor().unwrap(), selection.focus().unwrap());
        let (anchor, focus) = (anchor.unwrap(), focus.unwrap());
        anchor.node.is_same_node(&text(start)).unwrap()
            && anchor.offset == 0
            && focus.node.is_same_node(&text(end)).unwrap()
            && focus.offset == 5
    };
    // The last goes to the front, the first to the end, one goes and one
    // comes in between: the second and third row stay.
    for order in [
        vec![5, 1, 2, 3, 4],
        vec![1, 2, 3, 4, 5],
        vec![2, 3, 4, 5, 1],
        vec![2, 3, 5, 1],
        vec![2, 9, 3, 5, 1],
        vec![2, 9, 3, 5, 1, 10, 11],
    ] {
        items.set(order.clone());
        assert!(selected(2, 3), "{order:?}");
    }
    // The row with the anchor goes: the range starts at the place it had.
    items.set(vec![9, 3, 5]);
    let anchor = selection.anchor().unwrap().unwrap();
    assert!(anchor
        .node
        .is_same_node(&by_id(&app, "list").into())
        .unwrap());
    assert_eq!(anchor.offset, 0);
    assert_eq!(selection.selection_type().unwrap(), SelectionType::Range);
}

/// A row that the app took out of the list is shown again, and one that it
/// destroyed is built again.
#[test]
fn rows_the_app_took_out_come_back() {
    let Stateful { app, items, .. } = stateful(vec![1, 2, 3]);
    let list = by_id(&app, "list");
    let field = by_id(&app, "field2");
    by_id(&app, "2").detach().unwrap();
    by_id(&app, "1").remove().unwrap();
    assert_eq!(outline(&list), r#"<li3> """#);
    items.set(vec![1, 2, 3, 4]);
    assert_eq!(outline(&list), r#"<li1> <li2> <li3> <li4> """#);
    assert!(by_id(&app, "field2").is_same_node(&field).unwrap());
}

/// With the place gone, a change of the list shows nothing and is no error.
#[test]
fn a_list_whose_parent_was_emptied_stays_empty() {
    let Stateful { mut app, items, .. } = stateful(vec![1, 2]);
    let list = by_id(&app, "list");
    list.remove_all_children().unwrap();
    items.set(vec![2, 3]);
    assert_eq!(outline(&list), "");
    app.mount(|| row(1)).unwrap();
}

#[test]
fn an_error_boundary_and_a_dynamic_child_add_no_element() {
    let mut app = headless();
    let broken = create_signal(false);
    let ordered = create_signal(false);
    app.mount(move || {
        view! {
            <ul id="list">
                {ErrorBoundary(
                    |_, _| row(8),
                    move || ViewNode::Fragment(vec![
                        row(1),
                        Show(move || broken.get(), || row(2), || -> ViewNode { panic!("broken") }),
                    ]),
                )}
                {DynChild(move || if ordered.get() { row(3) } else { row(4) })}
            </ul>
        }
    })
    .unwrap();
    let list = by_id(&app, "list");
    assert_eq!(outline(&list), r#"<li1> <li2> "" "" <li4> """#);
    ordered.set(true);
    assert_eq!(outline(&list), r#"<li1> <li2> "" "" <li3> """#);
    assert_eq!(marks(&app, &list), "f + 3l+");
    broken.set(true);
    assert_eq!(outline(&list), r#"<li8> "" <li3> """#);
    assert_eq!(marks(&app, &list), "f l+");
}

#[test]
fn a_leaving_child_stays_among_the_others() {
    let mut app = headless();
    let items = create_signal(vec![1, 2, 3]);
    let holds = Rc::new(std::cell::RefCell::new(BTreeMap::new()));
    let held = holds.clone();
    app.mount(move || {
        view! {
            <ul id="list">
                {PresenceFor(move || items.get(), |id| *id, move |id| {
                    if id == 2 {
                        let hold = div::use_presence().unwrap().hold();
                        held.borrow_mut().insert(id, hold);
                    }
                    row(id)
                }, PresenceMode::Sync)}
            </ul>
        }
    })
    .unwrap();
    let list = by_id(&app, "list");
    items.set(vec![4, 3, 1]);
    assert_eq!(outline(&list), r#"<li4> <li3> <li1> <li2> """#);
    assert_eq!(marks(&app, &list), "f + 3+ l+");
    holds.borrow()[&2].release();
    assert_eq!(outline(&list), r#"<li4> <li3> <li1> """#);
}

/// What the platform adapters show of a list whose rows changed from
/// `before` to `after`: each child's role, place, set size and text.
fn exposed(before: Vec<u32>, after: Vec<u32>) -> Vec<(Role, Option<usize>, Option<usize>, String)> {
    let mut app = headless();
    let items = create_signal(before);
    app.mount(move || {
        view! {
            <ul id="list">
                {Show(|| true, || ViewNode::Empty, move || {
                    For(move || items.get(), |id| *id, |id| row(id))
                })}
            </ul>
        }
    })
    .unwrap();
    app.document().update_all().unwrap();
    items.set(after);
    app.document().update_all().unwrap();
    let tree = Tree::new(app.document().accessibility_update().unwrap(), true);
    let mut pending = vec![tree.state().root()];
    while let Some(node) = pending.pop() {
        if node.role() != Role::List {
            pending.extend(node.children());
            continue;
        }
        let text = |item: NodeRef| {
            let texts = item.filtered_children(common_filter);
            texts.filter_map(|text| text.value()).collect::<String>()
        };
        return node
            .filtered_children(common_filter)
            .map(|item| {
                let size = item.size_of_set_from_container(&common_filter);
                (item.role(), item.position_in_set(), size, text(item))
            })
            .collect();
    }
    panic!("no list");
}

/// A list's items are the list's children for assistive technology too.
#[test]
fn a_list_exposes_its_items() {
    let item =
        |at: usize, of: usize, text: &str| (Role::ListItem, Some(at), Some(of), text.to_owned());
    assert_eq!(
        exposed(vec![1, 2], vec![3, 1, 2]),
        [
            item(0, 3, "row 3"),
            item(1, 3, "row 1"),
            item(2, 3, "row 2")
        ]
    );
    assert_eq!(exposed(vec![1, 2], vec![2]), [item(0, 1, "row 2")]);
}

/// The rows built before the one that panics are shown, in order, with the
/// rows not looked at yet behind them.
#[test]
fn a_row_that_panics_leaves_the_others_shown() {
    let mut app = headless();
    app.document().set_panic_policy(div::PanicPolicy::Propagate);
    let items = create_signal(vec![1, 2, 3]);
    app.mount(move || {
        view! {
            <ul id="list">
                {For(move || items.get(), |id| *id, |id| {
                    assert!(id != 13, "unlucky");
                    row(id)
                })}
            </ul>
        }
    })
    .unwrap();
    let list = by_id(&app, "list");
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        items.set(vec![4, 3, 13, 1, 2]);
    }));
    assert!(failed.is_err());
    assert_eq!(outline(&list), r#"<li4> <li3> <li1> <li2> """#);
    items.set(vec![2, 4]);
    assert_eq!(outline(&list), r#"<li2> <li4> """#);
}
