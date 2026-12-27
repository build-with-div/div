//! Styling: a stylesheet with custom properties, a pseudo-class, a media
//! query, and an inline style that follows state.

use div::prelude::*;
#[cfg(test)]
use div::testing::TestApp;
#[cfg(test)]
use div::typed_style::{Display, FlexDirection};
use div::{style, stylesheet};

stylesheet!(sheet {
    @layer defaults, components;
    @layer defaults {
        .card .title { color: black }
    }
    @layer components {
        :root { --accent: rgb(37, 99, 235); --gap: 8px }
        .card { display: flex; flex-direction: column; gap: var(--gap); width: calc(200px + 40px) }
        .title { font-weight: 700; color: var(--accent) }
    }
    .row { display: flex; gap: var(--gap) }
    .save { padding: 4px 12px; background-color: #e4e4e7 }
    .save:hover { background-color: var(--accent); color: white }
    @media (max-width: 320px) {
        .row { flex-direction: column }
    }
});

fn card_view() -> ViewNode {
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
    let padding = style!("padding: 16px; box-sizing: border-box");
    view! {
        <div id="card" class="card" style={padding}>
            <span id="title" class="title">"Build #418"</span>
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
    let mut app = TestApp::new(LogicalSize::new(640.0, 300.0)).mount(card_view);
    let row = app.by_id("row");
    let style = row.computed_style().unwrap();
    assert_eq!(style.display, Display::Flex);
    assert_eq!(style.flex_direction, FlexDirection::Row);
    let card = app.by_id("card").bounding_rect().unwrap().unwrap();
    assert_eq!(card.width, 240.0);
    // CSS Cascade section 6.4: the later layer wins before comparing specificity.
    let title = app.by_id("title").computed_style().unwrap();
    assert_eq!(title.color, Color::from_rgba8(37, 99, 235, 255));
    let status = app.by_id("status");
    assert_eq!(
        status.computed_style().unwrap().color,
        Color::from_hex(0xb91c1c, false)
    );
    app.click(&app.by_id("retry"));
    assert_eq!(
        status.computed_style().unwrap().color,
        Color::from_hex(0x15803d, false)
    );
    assert_eq!(status.text_content().unwrap(), "Passed");

    let narrow = TestApp::new(LogicalSize::new(320.0, 300.0)).mount(card_view);
    assert_eq!(
        narrow.by_id("row").computed_style().unwrap().flex_direction,
        FlexDirection::Column
    );
}
