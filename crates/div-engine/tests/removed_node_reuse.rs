//! Removed nodes give their storage back, and a document that reuses it lays
//! out and paints like one that never did.
//!
//! Run it without debug assertions too, because that is how applications are
//! built:
//! `cargo test -p div-engine --test removed_node_reuse --config 'profile.dev.package.div-engine.debug-assertions=false'`

use div_compositor::SoftwareCompositor;
use div_dom::ElementTag;
use div_engine::{Engine, NodeHandle, ViewportMetrics};
use div_style::{parse_literal, StyleProperty};

const ROUNDS: usize = 2_000;

fn engine() -> Engine {
    Engine::new(ViewportMetrics::from_logical_size(200.0, 160.0, 1.0).unwrap()).unwrap()
}

fn style(engine: &mut Engine, node: NodeHandle, declarations: &[(StyleProperty, &str)]) {
    for (property, value) in declarations {
        let value = parse_literal(*property, value).unwrap();
        engine.set_property(node, *property, value).unwrap();
    }
}

fn element(engine: &mut Engine, declarations: &[(StyleProperty, &str)]) -> NodeHandle {
    let node = engine.create_element(ElementTag::Div).unwrap();
    style(engine, node, declarations);
    node
}

fn render(engine: &mut Engine) -> Vec<u8> {
    let scene = engine.scene().unwrap();
    SoftwareCompositor::default()
        .render(&scene)
        .unwrap()
        .pixels
        .into_vec()
}

/// A box with a colour, a text child and a nested box.
fn row(engine: &mut Engine, round: usize) -> NodeHandle {
    let row = element(
        engine,
        &[
            (StyleProperty::Display, "block"),
            (StyleProperty::Width, &format!("{}px", 20 + round % 50)),
            (StyleProperty::Height, "20px"),
            (StyleProperty::BackgroundColor, "#4080c0"),
        ],
    );
    let nested = element(engine, &[(StyleProperty::Display, "block")]);
    let text = engine.create_text(format!("row {round}")).unwrap();
    engine.append_child(nested, text).unwrap();
    engine.append_child(row, nested).unwrap();
    row
}

#[test]
fn creating_and_removing_nodes_keeps_the_arena_flat() {
    // How many rounds pass between two layouts; none at all in the last case.
    for layout_every in [1, 7, usize::MAX] {
        let mut engine = engine();
        let root = engine.root();
        let kept = row(&mut engine, 0);
        engine.append_child(root, kept).unwrap();
        engine.update().unwrap();
        let live = engine.object_counts().live_nodes;
        let mut high_water = None;
        for round in 0..ROUNDS {
            let row = row(&mut engine, round);
            engine.append_child(root, row).unwrap();
            if round % layout_every == layout_every - 1 {
                engine.update().unwrap();
            }
            engine.remove(row).unwrap();
            if round == 20 {
                high_water = Some(engine.object_counts().arena_nodes);
            }
        }
        let counts = engine.object_counts();
        assert_eq!(counts.live_nodes, live);
        assert_eq!(Some(counts.arena_nodes), high_water, "{layout_every}");
        assert!(counts.arena_nodes <= live + 9, "{counts:?}");

        engine.update().unwrap();
        let counts = engine.object_counts();
        assert_eq!(counts.arena_nodes - counts.reusable_arena_nodes, live);
    }
}

#[test]
fn replacing_text_keeps_the_arena_flat() {
    let mut engine = engine();
    let root = engine.root();
    let label = element(&mut engine, &[(StyleProperty::Display, "block")]);
    engine.append_child(root, label).unwrap();
    engine.set_text_content(label, "start").unwrap();
    engine.update().unwrap();
    for round in 0..ROUNDS {
        engine.set_text_content(label, format!("{round}")).unwrap();
        if round % 2 == 0 {
            engine.update().unwrap();
        }
    }
    let counts = engine.object_counts();
    assert_eq!(counts.live_nodes, 3);
    assert!(counts.arena_nodes <= 5, "{counts:?}");
}

#[test]
fn removing_many_nodes_at_once_makes_all_of_them_reusable() {
    let mut engine = engine();
    let root = engine.root();
    let list = element(&mut engine, &[(StyleProperty::Display, "block")]);
    engine.append_child(root, list).unwrap();
    let mut arena = None;
    for _ in 0..3 {
        for _ in 0..ROUNDS {
            let item = element(&mut engine, &[]);
            engine.append_child(list, item).unwrap();
        }
        engine.update().unwrap();
        engine.remove_children(list).unwrap();
        engine.update().unwrap();
        let counts = engine.object_counts();
        assert_eq!(counts.reusable_arena_nodes, ROUNDS);
        assert_eq!(*arena.get_or_insert(counts.arena_nodes), counts.arena_nodes);
    }
}

#[test]
fn a_document_that_reused_nodes_renders_like_a_new_one() {
    let build = |engine: &mut Engine| {
        let root = engine.root();
        for round in [3, 14, 40] {
            let row = row(engine, round);
            engine.append_child(root, row).unwrap();
        }
    };
    let mut fresh = engine();
    build(&mut fresh);
    let expected = render(&mut fresh);

    let mut reused = engine();
    let root = reused.root();
    for round in 0..30 {
        // The font family is one input of the surface the whole document is
        // painted on, so the removed text must no longer count.
        let row = row(&mut reused, round);
        style(&mut reused, row, &[(StyleProperty::FontFamily, "Georgia")]);
        reused.append_child(root, row).unwrap();
        if round % 3 == 0 {
            render(&mut reused);
        }
        if round % 4 != 0 {
            reused.remove(row).unwrap();
        }
    }
    reused.remove_children(root).unwrap();
    build(&mut reused);
    assert!(render(&mut reused) == expected);
}

/// Focus navigation continues from where a removed element was. New elements
/// that reuse the removed ones' storage elsewhere do not move that place.
#[test]
fn navigation_after_a_removal_ignores_reused_nodes() {
    let button = |engine: &mut Engine, parent| {
        let button = engine.create_native_element(ElementTag::Button).unwrap();
        engine.append_child(parent, button).unwrap();
        button
    };
    let mut engine = engine();
    let root = engine.root();
    let first = button(&mut engine, root);
    let section = element(&mut engine, &[(StyleProperty::Display, "block")]);
    engine.append_child(root, section).unwrap();
    let focused = button(&mut engine, section);
    let following = button(&mut engine, section);
    let last = button(&mut engine, root);
    engine.update().unwrap();
    engine.focus(focused).unwrap();
    for removed in [focused, following, section] {
        engine.remove(removed).unwrap();
        engine.update().unwrap();
        assert!(engine.object_counts().reusable_arena_nodes > 0);
        for _ in 0..3 {
            let new = engine.create_native_element(ElementTag::Button).unwrap();
            engine.insert_before(root, new, first).unwrap();
        }
        assert_eq!(engine.object_counts().reusable_arena_nodes, 0);
        let next = if removed == focused { following } else { last };
        assert_eq!(engine.next_focus_target(1).unwrap(), Some(next));
        assert_eq!(engine.next_focus_target(-1).unwrap(), Some(first));
    }
}

/// Inline boxes in a three-column row, each with `per_owner` positioned boxes
/// that cross the columns, so that they are painted as one sequence in tree
/// order. `backwards` creates the same tree from its last element to its
/// first, as reused storage can.
fn fragmented_inlines(owners: usize, per_owner: usize, backwards: bool) -> Engine {
    const COLORS: [&str; 3] = ["#c00000", "#0000c0", "#00a000"];
    const BACKGROUNDS: [&str; 3] = ["#ffd0d0", "#d0d0ff", "#d0ffd0"];
    let mut engine = engine();
    let mut elements: Vec<_> = (0..1 + owners * (1 + per_owner))
        .map(|_| engine.create_element(ElementTag::Div).unwrap())
        .collect();
    if backwards {
        elements.reverse();
    }
    let mut elements = elements.into_iter();
    let columns = elements.next().unwrap();
    style(
        &mut engine,
        columns,
        &[
            (StyleProperty::Display, "block"),
            (StyleProperty::ColumnCount, "3"),
            (StyleProperty::ColumnGap, "0px"),
            (StyleProperty::ColumnFill, "auto"),
            (StyleProperty::Width, "180px"),
            (StyleProperty::Height, "60px"),
            (StyleProperty::FontSize, "16px"),
        ],
    );
    engine.append_child(engine.root(), columns).unwrap();
    for owner_index in 0..owners {
        let owner = elements.next().unwrap();
        style(
            &mut engine,
            owner,
            &[
                (StyleProperty::Display, "inline"),
                (StyleProperty::Position, "relative"),
                (StyleProperty::BackgroundColor, BACKGROUNDS[owner_index]),
            ],
        );
        for index in 0..per_owner {
            let text = engine.create_text("aaaa bbbb ").unwrap();
            engine.append_child(owner, text).unwrap();
            let positioned = elements.next().unwrap();
            style(
                &mut engine,
                positioned,
                &[
                    (StyleProperty::Display, "block"),
                    (StyleProperty::Position, "absolute"),
                    (
                        StyleProperty::Left,
                        &format!("{}px", 10 + 9 * owner_index + 12 * index),
                    ),
                    (StyleProperty::Width, "30px"),
                    (StyleProperty::Height, "50px"),
                    (
                        StyleProperty::BackgroundColor,
                        COLORS[(owner_index + index) % 3],
                    ),
                ],
            );
            engine.append_child(owner, positioned).unwrap();
        }
        let text = engine.create_text("cccc dddd ").unwrap();
        engine.append_child(owner, text).unwrap();
        engine.append_child(columns, owner).unwrap();
    }
    engine
}

#[test]
fn fragmented_inlines_paint_in_tree_order_whatever_order_created_them() {
    for (owners, per_owner) in [(2, 1), (3, 1), (2, 2), (3, 2)] {
        let expected = render(&mut fragmented_inlines(owners, per_owner, false));
        let backwards = render(&mut fragmented_inlines(owners, per_owner, true));
        assert!(backwards == expected, "{owners} owners, {per_owner} each");
    }
}
