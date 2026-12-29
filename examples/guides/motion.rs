//! Motion from style sheets: a popover that fades in and out, and a bar that
//! follows the scroll offset.

use div::prelude::*;
use div::stylesheet;
use div::testing::TestApp;

stylesheet!(sheet {
    #tip {
        opacity: 0;
        transition: opacity 200ms, display 200ms allow-discrete, overlay 200ms allow-discrete;
        &:popover-open {
            opacity: 1;
            /* The style of the first frame. */
            @starting-style { opacity: 0 }
        }
    }

    @keyframes fill { from { width: 0% } }
    .article { height: 120px; overflow-y: auto; scroll-timeline: --reading }
    .bar {
        position: sticky; top: 0px; width: 100%; height: 4px;
        background-color: rgb(37, 99, 235);
        animation: fill linear;
        animation-timeline: --reading;
    }
    .text { height: 600px }
});

fn motion_view() -> ViewNode {
    current_document()
        .adopt_stylesheet(&sheet::SHEET)
        .expect("the sheet is valid");
    view! {
        <div>
            <button id="help" popovertarget="tip">"Help"</button>
            <div id="tip" popover="auto">"Scroll to read on."</div>
            <div id="article" class="article">
                <div id="bar" class="bar"></div>
                <div class="text">"A long article"</div>
            </div>
        </div>
    }
}

#[test]
fn the_popover_fades_and_the_bar_follows_the_scroll_offset() {
    let mut app = TestApp::new(LogicalSize::new(400.0, 300.0)).mount(motion_view);
    let opacity = |app: &TestApp| app.by_id("tip").computed_style().unwrap().opacity;
    app.click(&app.by_id("help"));
    assert_eq!(opacity(&app), 0.0);
    app.advance_frames(2, 250.0);
    assert_eq!(opacity(&app), 1.0);

    let bar = app.by_id("bar");
    let width = || bar.bounding_rect().unwrap().unwrap().width;
    let article = app.by_id("article");
    article.scroll_to(0.0, 0.0).unwrap();
    assert_eq!(width(), 0.0);
    article.scroll_to(0.0, 10_000.0).unwrap();
    let full = width();
    article
        .scroll_to(0.0, article.scroll_top().unwrap() / 2.0)
        .unwrap();
    assert_eq!(width(), full / 2.0);
}
