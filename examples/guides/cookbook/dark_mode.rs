//! A dark mode switch that starts from the system's colour scheme.

use div::prelude::*;
#[cfg(test)]
use div::testing::TestApp;
use div::{stylesheet, ColorScheme};

stylesheet!(sheet {
    .app { background: white; color: black; height: 100px }
    .app.dark { background: rgb(9, 9, 11); color: white }
});

fn app_view() -> ViewNode {
    let document = current_document();
    document
        .adopt_stylesheet(&sheet::SHEET)
        .expect("the sheet is valid");
    let system = document.color_scheme().expect("the document answers");
    let dark = create_signal(system == ColorScheme::Dark);
    view! {
        <div id="app" class="app" class:dark={dark.get()}>
            <button id="toggle" on:click={move |_| dark.update(|on| *on = !*on)}>
                {if dark.get() { "Light" } else { "Dark" }}
            </button>
        </div>
    }
}

#[test]
fn the_switch_adds_the_class() {
    let mut app = TestApp::new(LogicalSize::new(300.0, 120.0)).mount(app_view);
    app.click(&app.by_id("toggle"));
    assert!(app.by_id("app").has_class("dark").unwrap());
    assert!(app.find_text("Light").is_some());
}
