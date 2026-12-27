//! Follow an element's size with `ResizeObserver`.

use div::prelude::*;
#[cfg(test)]
use div::testing::TestApp;

fn panel() -> ViewNode {
    let width = create_signal(0.0_f32);
    let wide = create_signal(false);
    let observer = ResizeObserver::new(&current_document(), move |entries, _| {
        if let Some(entry) = entries.last() {
            width.set(entry.content_rect.width);
        }
    });
    on_cleanup({
        let observer = observer.clone();
        move || observer.disconnect()
    });
    view! {
        <div>
            <div id="panel" style:width={if wide.get() { "200px" } else { "100px" }}
                 ref={move |panel: &Element| observer.observe(panel, ResizeObserverBox::ContentBox)}>
                "Panel"
            </div>
            <p id="width">{format!("{} px", width.get())}</p>
            <button id="widen" on:click={move |_| wide.set(true)}>"Widen"</button>
        </div>
    }
}

#[test]
fn the_width_is_reported() {
    let mut app = TestApp::new(LogicalSize::new(300.0, 200.0)).mount(panel);
    app.advance_frame(16.0);
    assert_eq!(app.by_id("width").text_content().unwrap(), "100 px");
    app.click(&app.by_id("widen"));
    app.advance_frame(16.0);
    assert_eq!(app.by_id("width").text_content().unwrap(), "200 px");
}
