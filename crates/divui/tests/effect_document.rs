//! An effect re-run makes the effect's own document current again
//! (sample-git gap 25), and an effect never keeps its document alive.
use div::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

fn document() -> Document {
    Document::with_viewport_metrics(ViewportMetrics::from_logical_size(64.0, 64.0, 1.0).unwrap())
        .unwrap()
}

/// Whether the current document is `document`, compared by its root.
fn is_current(document: &Document) -> bool {
    current_document()
        .body()
        .is_same_node(&document.body())
        .unwrap()
}

fn children(element: &Element) -> usize {
    let mut count = 0;
    let mut child = element.first_child().unwrap();
    while let Some(current) = child {
        count += 1;
        child = current.next_sibling().unwrap();
    }
    count
}

#[test]
fn a_re_run_sees_the_document_the_effect_was_created_in() {
    let first = document();
    let second = document();
    let count = create_signal(0);
    let runs: Rc<RefCell<Vec<bool>>> = Rc::default();
    {
        let runs = runs.clone();
        let first_root = first.body();
        with_document(&first, move || {
            create_effect(move || {
                count.get();
                // `view!` and `current_document()` both need a document.
                let created = Element::create(&current_document(), "div").unwrap();
                first_root.append_child(&created).unwrap();
                runs.borrow_mut()
                    .push(current_document().body().is_same_node(&first_root).unwrap());
            });
        });
    }
    assert_eq!(*runs.borrow(), [true]);

    // A re-run outside any document.
    count.set(1);
    // A re-run while another window's document is current: the effect sees
    // its own, and the other is current again afterwards.
    with_document(&second, || {
        count.set(2);
        assert!(is_current(&second));
    });
    assert_eq!(*runs.borrow(), [true, true, true]);
    assert_eq!(children(&first.body()), 3);
}

#[test]
fn an_effect_created_without_a_document_runs_without_one() {
    let count = create_signal(0);
    let runs = Rc::new(Cell::new(0));
    let effect_runs = runs.clone();
    create_effect(move || {
        count.get();
        effect_runs.set(effect_runs.get() + 1);
    });
    count.set(1);
    assert_eq!(runs.get(), 2);
}

/// Set when the effect's closure is dropped.
struct DropFlag(Rc<Cell<bool>>);

impl Drop for DropFlag {
    fn drop(&mut self) {
        self.0.set(true);
    }
}

#[test]
fn dropping_the_document_stops_the_effect_without_keeping_it_alive() {
    let count = create_signal(0);
    let runs = Rc::new(Cell::new(0));
    let dropped = Rc::new(Cell::new(false));
    let root = {
        let document = document();
        let effect_runs = runs.clone();
        let flag = DropFlag(dropped.clone());
        with_document(&document, move || {
            create_effect(move || {
                let _keep = &flag;
                count.get();
                current_document();
                effect_runs.set(effect_runs.get() + 1);
            });
        });
        count.set(1);
        assert_eq!(runs.get(), 2);
        document.body().downgrade()
    };

    // The effect held the document weakly, so it is gone.
    assert!(root.upgrade().is_none());
    assert!(!dropped.get());

    // The signal is still live. The re-run is skipped, not run without a
    // document, and the effect's closure is released.
    count.set(2);
    assert_eq!(runs.get(), 2);
    assert!(dropped.get());
    count.set(3);
    assert_eq!(runs.get(), 2);
}
