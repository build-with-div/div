//! Open a second window that shares state with the first.

use div::prelude::*;
use div::window;

fn main_view(count: Signal<u32>) -> ViewNode {
    view! {
        <div style:padding="16px">
            <p>{format!("Count: {}", count.get())}</p>
            <button on:click={move |_| open_controls(count)}>"Controls"</button>
        </div>
    }
}

fn open_controls(count: Signal<u32>) {
    // A key that is already open focuses that window.
    window::open(
        WindowSpec::new("controls")
            .title("Controls")
            .size(240.0, 160.0),
        move || view! { <button on:click={move |_| count.update(|n| *n += 1)}>"Add one"</button> },
    );
}

/// What `main` runs. Create shared signals here, outside any window.
pub fn run() -> Result<(), Error> {
    let count = create_signal(0);
    App::new("dev.example.counter")
        .style_preset(div::StylePreset::BROWSER)
        .window(WindowSpec::new("main").title("Counter"), move || {
            main_view(count)
        })
        .run()
}
