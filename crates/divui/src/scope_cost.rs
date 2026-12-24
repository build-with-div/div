//! A record, not a gate, of what a component costs in scopes and time.
//!
//! Run by hand with
//! `cargo test -p divui --lib scope_cost -- --ignored --nocapture`.

use std::time::Instant;

use crate::prelude::*;
use crate::runtime::RUNTIME;

/// The smallest component.
#[component]
fn Leaf(index: u32) -> ViewNode {
    view! { <i>{index}</i> }
}

/// Scopes alive in the runtime.
fn live_scopes() -> usize {
    RUNTIME.with(|rt| {
        rt.borrow()
            .scopes
            .iter()
            .filter(|scope| scope.is_some())
            .count()
    })
}

#[test]
#[ignore = "a record of cost, run by hand"]
fn record_the_cost_of_ten_thousand_components() {
    let mut app =
        HeadlessApp::new(ViewportMetrics::from_logical_size(64.0, 64.0, 1.0).unwrap()).unwrap();
    let before = live_scopes();
    let start = Instant::now();
    app.mount(|| {
        let leaves: Vec<ViewNode> = (0..10_000)
            .map(|index| view! { <Leaf index=index /> })
            .collect();
        view! { <div>{leaves}</div> }
    })
    .unwrap();
    let mounted = start.elapsed();
    let alive = live_scopes();
    let start = Instant::now();
    app.mount(|| view! { <div /> }).unwrap();
    let remounted = start.elapsed();
    let after = live_scopes();
    println!(
        "10000 components: mount {mounted:?}, remount (disposes them) {remounted:?}, \
         live scopes {before} before, {alive} mounted, {after} after remount"
    );
}
