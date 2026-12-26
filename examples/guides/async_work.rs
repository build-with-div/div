//! Async work: a resource reruns its fetch when its source changes, and
//! blocking work runs off the UI thread.

use std::time::Duration;

use div::create_resource;
use div::prelude::*;
use div::task::{spawn_blocking, spawn_local, time};
#[cfg(test)]
use div::testing::TestApp;

fn lookup() -> ViewNode {
    let id = create_signal(1_u32);
    let user = create_resource(
        move || id.get(),
        |id| async move {
            time::sleep(Duration::from_millis(5)).await;
            if id == 0 {
                Err("no such user".to_owned())
            } else {
                Ok(format!("user {id}"))
            }
        },
    );
    let squares = create_signal(0_u64);
    spawn_local(async move {
        let sum = spawn_blocking(|| (1..=100_u64).map(|n| n * n).sum()).await;
        squares.set(sum);
    })
    .detach();

    let shown = move || match user.get() {
        None => "Loading…".to_owned(),
        Some(Ok(name)) => name,
        Some(Err(error)) => format!("Error: {error}"),
    };
    view! {
        <div>
            <p id="user">{shown()}</p>
            <p id="squares">{format!("{}", squares.get())}</p>
            <button id="next" on:click={move |_| id.update(|n| *n += 1)}>"Next"</button>
            <button id="none" on:click={move |_| id.set(0)}>"Nobody"</button>
        </div>
    }
}

#[test]
fn the_resource_follows_its_source() {
    let mut app = TestApp::new(LogicalSize::new(300.0, 200.0)).mount(lookup);
    app.wait_for(|app| app.find_text("user 1").is_some());
    app.wait_for(|app| app.find_text("338350").is_some());
    app.click(&app.by_id("next"));
    app.wait_for(|app| app.find_text("user 2").is_some());
    app.click(&app.by_id("none"));
    app.wait_for(|app| app.find_text("Error: no such user").is_some());
}
