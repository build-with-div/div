//! A stopwatch with a timer that runs only while active.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use div::prelude::*;
use div::task::{spawn_local, time, Task};
#[cfg(test)]
use div::testing::TestApp;

fn stopwatch() -> ViewNode {
    let elapsed = create_signal(Duration::ZERO);
    let running = create_signal(false);
    let timer = Rc::new(RefCell::new(None::<Task<()>>));
    let toggle = move |_: &Event| {
        if running.get() {
            timer.borrow_mut().take(); // Dropping a Task cancels it.
        } else {
            let previous = elapsed.get();
            let started = Instant::now();
            *timer.borrow_mut() = Some(spawn_local(async move {
                let mut interval = time::interval(Duration::from_millis(25));
                loop {
                    interval.tick().await;
                    elapsed.set(previous + started.elapsed());
                }
            }));
        }
        running.update(|on| *on = !*on);
    };
    view! {
        <div>
            <p id="elapsed">{elapsed.get().as_millis()}</p>
            <button id="toggle" on:click={toggle}>
                {if running.get() { "Pause" } else { "Start" }}
            </button>
        </div>
    }
}

#[test]
fn pause_cancels_the_timer() {
    let mut app = TestApp::new(LogicalSize::new(200.0, 120.0)).mount(stopwatch);
    let elapsed = app.by_id("elapsed");
    assert_eq!(elapsed.text_content().unwrap(), "0");
    app.click(&app.by_id("toggle"));
    app.wait_for(|_| elapsed.text_content().unwrap() != "0");
    app.click(&app.by_id("toggle"));
    let paused = elapsed.text_content().unwrap();
    app.run_until_idle();
    assert_eq!(elapsed.text_content().unwrap(), paused);
}
