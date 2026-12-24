//! The scope a component runs in: what a component creates goes when the
//! content that rendered it goes. This test uses no context API, so it also
//! runs on a base without per-component scopes, for comparison.

use std::cell::Cell;
use std::rc::Rc;

use div::prelude::*;

/// Sets its flag when dropped.
struct Probe(Rc<Cell<bool>>);

impl Drop for Probe {
    fn drop(&mut self) {
        self.0.set(true);
    }
}

fn probe() -> (Rc<Probe>, Rc<Cell<bool>>) {
    let dropped = Rc::new(Cell::new(false));
    (Rc::new(Probe(dropped.clone())), dropped)
}

fn headless() -> HeadlessApp {
    HeadlessApp::new(ViewportMetrics::from_logical_size(64.0, 64.0, 1.0).unwrap()).unwrap()
}

/// An effect and a listener whose closures each hold a probe.
#[component]
fn Watcher(
    trigger: Signal<u32>,
    runs: Rc<Cell<u32>>,
    effect_probe: Rc<Probe>,
    listener_probe: Rc<Probe>,
) -> ViewNode {
    create_effect(move || {
        trigger.get();
        let _keep = &effect_probe;
        runs.set(runs.get() + 1);
    });
    view! { <button id="watcher" on:click=move |_| { let _keep = &listener_probe; }>"w"</button> }
}

#[test]
fn a_components_effects_and_listeners_go_when_its_show_branch_switches_away() {
    let open = create_signal(true);
    let trigger = create_signal(0_u32);
    let runs = Rc::new(Cell::new(0));
    let (effect_probe, effect_dropped) = probe();
    let (listener_probe, listener_dropped) = probe();
    let mut app = headless();
    {
        let runs = runs.clone();
        let effect_probe = Rc::new(Cell::new(Some(effect_probe)));
        let listener_probe = Rc::new(Cell::new(Some(listener_probe)));
        app.mount(move || {
            let runs = runs.clone();
            let effect_probe = effect_probe.clone();
            let listener_probe = listener_probe.clone();
            view! {
                <div>
                    {Show(
                        move || open.get(),
                        || "closed",
                        move || match (effect_probe.take(), listener_probe.take()) {
                            (Some(effect_probe), Some(listener_probe)) => view! {
                                <Watcher
                                    trigger=trigger
                                    runs={runs.clone()}
                                    effect_probe=effect_probe
                                    listener_probe=listener_probe
                                />
                            },
                            _ => ViewNode::Empty,
                        },
                    )}
                </div>
            }
        })
        .unwrap();
    }
    assert_eq!(runs.get(), 1);
    trigger.set(1);
    assert_eq!(runs.get(), 2);
    assert!(app.document().element_by_id("watcher").unwrap().is_some());

    open.set(false);
    assert!(app.document().element_by_id("watcher").unwrap().is_none());
    trigger.set(2);
    assert_eq!(runs.get(), 2, "the effect no longer runs");
    assert!(effect_dropped.get(), "the effect's closure is dropped");
    assert!(listener_dropped.get(), "the listener's closure is dropped");
}
