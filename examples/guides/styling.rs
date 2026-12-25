//! Styling: a stylesheet with custom properties, a pseudo-class, a media
//! query, and an inline style that follows state.

use div::prelude::*;
use div::stylesheet;
use div::testing::TestApp;
use div::typed_style::Display;

stylesheet!(sheet {
    :root { --accent: rgb(37, 99, 235); --gap: 8px }
    .card { display: flex; flex-direction: column; gap: var(--gap); padding: 16px; width: 240px }
    .title { font-weight: 700; color: var(--accent) }
    .row { display: flex; gap: var(--gap) }
    .save { padding: 4px 12px; background-color: #e4e4e7 }
    .save:hover { background-color: var(--accent); color: white }
    @media (max-width: 320px) {
        .row { flex-direction: column }
    }
});

fn card() -> ViewNode {
    current_document()
        .adopt_stylesheet(&sheet::SHEET)
        .expect("the sheet is valid");
    let failed = create_signal(true);
    let tone = move || {
        if failed.get() {
            Color::from_hex(0xb91c1c, false)
        } else {
            Color::from_hex(0x15803d, false)
        }
    };
    view! {
        <div class="card">
            <span class="title">"Build #418"</span>
            <span id="status" style:color={tone()}>
                {if failed.get() { "Failed" } else { "Passed" }}
            </span>
            <div id="row" class="row">
                <button id="retry" class="save" on:click={move |_| failed.set(false)}>"Retry"</button>
                <button class="save">"Logs"</button>
            </div>
        </div>
    }
}

#[test]
fn a_stylesheet_and_a_signal_style_the_card() {
    let mut app = TestApp::new(LogicalSize::new(640.0, 300.0)).mount(card);
    let row = app.by_id("row");
    assert_eq!(row.computed_style().unwrap().display, Display::Flex);
    let status = app.by_id("status");
    let red = status.computed_style().unwrap().color;
    app.click(&app.by_id("retry"));
    assert_ne!(status.computed_style().unwrap().color, red);
    assert_eq!(status.text_content().unwrap(), "Passed");
}
