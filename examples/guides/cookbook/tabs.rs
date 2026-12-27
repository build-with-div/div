//! Tabs: one signal chooses the panel.

use div::prelude::*;
#[cfg(test)]
use div::testing::TestApp;

fn tabs() -> ViewNode {
    let selected = create_signal(0_usize);
    let tab = move |index: usize, label: &'static str| {
        view! {
            <button id={format!("tab-{index}")} role="tab"
                    style:font-weight={if selected.get() == index { "700" } else { "400" }}
                    on:click={move |_| selected.set(index)}>
                {label}
            </button>
        }
    };
    view! {
        <div>
            <div role="tablist">{tab(0, "General")}{tab(1, "Advanced")}</div>
            {Show(
                move || selected.get() == 0,
                || view! { <p id="panel">"Advanced settings"</p> },
                || view! { <p id="panel">"General settings"</p> },
            )}
        </div>
    }
}

#[test]
fn a_tab_shows_its_panel() {
    let mut app = TestApp::new(LogicalSize::new(300.0, 200.0)).mount(tabs);
    app.click(&app.by_id("tab-1"));
    assert_eq!(
        app.by_id("panel").text_content().unwrap(),
        "Advanced settings"
    );
}
