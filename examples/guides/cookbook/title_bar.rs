//! A title bar of the app's own, in a window without the system's.

use div::prelude::*;
use div::window;

/// The buttons ask the system to change the window. Its state is reactive,
/// so the label also follows a change made with the keyboard or the mouse.
fn title_bar(window: window::WindowHandle) -> ViewNode {
    let maximized = {
        let window = window.clone();
        move || window.state().is_some_and(|state| state.maximized)
    };
    let label = {
        let maximized = maximized.clone();
        move || if maximized() { "Restore" } else { "Maximize" }
    };
    let (minimize, toggle, close) = (window.clone(), window.clone(), window);
    view! {
        <div style:display="flex" style:gap="8px" style:padding="8px">
            <button on:click={move |_| minimize.minimize()}>"Minimize"</button>
            <button on:click={move |_| if maximized() { toggle.restore() } else { toggle.maximize() }}>
                {label}
            </button>
            <button on:click={move |_| close.close()}>"Close"</button>
        </div>
    }
}

/// What `main` runs.
pub fn run() -> Result<(), Error> {
    let spec = WindowSpec::new("main").title("Notes").decorations(false);
    App::new("dev.example.notes")
        .window(spec, || {
            title_bar(window::current().expect("a window builds this view"))
        })
        .run()
}
