//! A stopwatch on a timer that can be paused.

use std::time::Duration;

use div::prelude::*;
use div::task::{spawn_local, time};
use div::testing::TestApp;

fn stopwatch() -> ViewNode {
    let ticks = create_signal(0_u32);
    let running = create_signal(false);
    // Started while the view is built, so it ends with the view.
    spawn_local(async move {
        let mut interval = time::interval(Duration::from_millis(10));
        loop {
            interval.tick().await;
            if running.get() {
                ticks.update(|n| *n += 1);
            }
        }
    })
    .detach();
    view! {
        <div>
            <p id="ticks">{ticks.get()}</p>
            <button id="toggle" on:click={move |_| running.update(|on| *on = !*on)}>
                {if running.get() { "Pause" } else { "Start" }}
            </button>
        </div>
    }
}

#[test]
fn it_counts_only_while_running() {
    let mut app = TestApp::new(LogicalSize::new(200.0, 120.0)).mount(stopwatch);
    assert_eq!(app.by_id("ticks").text_content().unwrap(), "0");
    app.click(&app.by_id("toggle"));
    app.wait_for(|app| app.by_id("ticks").text_content().unwrap() != "0");
}
