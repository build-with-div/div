//! Layout fits a Windows main thread. A Windows executable's main thread has
//! a 1 MiB stack, and a debug build of the `tasks` example once overflowed
//! it while laying out the text of an inline-block `<button>`: each nested
//! layout level held several `Fragment` and `ComputedStyle` values by value.
//! This builds the same tree and runs `update()` on a thread whose stack is
//! 1 MiB less 128 KiB, the share left to the platform's window-message frames
//! and the application, so a frame-size regression fails here first. An
//! overflow aborts the test binary instead of failing this test alone.
use div_dom::ElementTag;
use div_engine::{Engine, FontCollection, NodeHandle};
use div_geometry::ViewportMetrics;
use div_style::{Edges, LengthValue, StyleProperty, StyleValue};

const STACK: usize = 1024 * 1024 - 128 * 1024;

fn set(
    engine: &mut Engine,
    node: NodeHandle,
    property: StyleProperty,
    value: impl Into<StyleValue>,
) {
    engine.set_property(node, property, value.into()).unwrap();
}

fn element(engine: &mut Engine, parent: NodeHandle, tag: ElementTag, name: &str) -> NodeHandle {
    let node = engine.create_native_element_named(tag, name).unwrap();
    engine.append_child(parent, node).unwrap();
    node
}

fn text(engine: &mut Engine, parent: NodeHandle, value: &str) {
    let node = engine.create_text(value).unwrap();
    engine.append_child(parent, node).unwrap();
}

/// The `tasks` example's view: a padded `div` with paragraphs and two
/// inline-block buttons, each holding a line of text.
fn tasks_tree(engine: &mut Engine) {
    let root = engine.root();
    let column = element(engine, root, ElementTag::Div, "div");
    set(
        engine,
        column,
        StyleProperty::Padding,
        Edges::all(LengthValue::px(16.0)),
    );
    for (paragraph, button) in [
        ("Running for 3 s", Some("Count further")),
        ("17984 primes below 200000", None),
        ("3 squared is 9", Some("Next square")),
    ] {
        let p = element(engine, column, ElementTag::Div, "p");
        text(engine, p, paragraph);
        if let Some(label) = button {
            let button = element(engine, column, ElementTag::Button, "button");
            set(
                engine,
                button,
                StyleProperty::Padding,
                Edges::all(LengthValue::px(6.0)),
            );
            set(
                engine,
                button,
                StyleProperty::Margin,
                Edges::all(LengthValue::px(4.0)),
            );
            text(engine, button, label);
        }
    }
}

#[test]
fn tasks_layout_fits_a_windows_main_thread_stack() {
    std::thread::Builder::new()
        .name("layout-stack-budget".into())
        .stack_size(STACK)
        .spawn(|| {
            let mut engine = Engine::new_with_font_collection(
                ViewportMetrics::from_logical_size(420.0, 260.0, 1.0).unwrap(),
                FontCollection::deterministic_test(),
            )
            .unwrap();
            tasks_tree(&mut engine);
            engine.update().unwrap();
        })
        .unwrap()
        .join()
        .expect("layout panicked");
}
