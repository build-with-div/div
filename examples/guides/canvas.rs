//! Canvas: draw with the 2D context, and redraw when state changes.

use div::prelude::*;
#[cfg(test)]
use div::testing::TestApp;
use div::{CanvasRenderingContext2dSettings, HtmlCanvasElement};

fn bar_chart() -> ViewNode {
    let values = create_signal(vec![40.0_f64, 90.0, 60.0]);
    let node = create_node_ref();
    create_effect(move || {
        // The ref is filled when the view is built, and the effect runs again.
        let Some(element) = node.get() else { return };
        let canvas = HtmlCanvasElement::from_element(&element).expect("a <canvas>");
        let context = canvas
            .get_context_2d(CanvasRenderingContext2dSettings::default())
            .expect("the canvas answers")
            .expect("no other context");
        context.clear_rect(0.0, 0.0, 200.0, 100.0);
        context.set_fill_style("#2563eb");
        for (index, value) in values.get().iter().enumerate() {
            context.fill_rect(index as f64 * 60.0, 100.0 - value, 40.0, *value);
        }
    });
    view! {
        <div>
            <canvas id="chart" ref={node} width="200" height="100" style:display="block"></canvas>
            <button id="grow" on:click={move |_| values.update(|v| v[0] = 100.0)}>"Grow"</button>
        </div>
    }
}

/// The colour at a CSS pixel, at scale 1; blue is `[_, 0x63, _]` in either
/// channel order.
#[cfg(test)]
fn green_channel(app: &TestApp, x: usize, y: usize) -> u8 {
    let bitmap = app.document().render_to_bitmap().expect("a frame");
    bitmap.pixels()[y * bitmap.stride() + x * 4 + 1]
}

#[test]
fn the_bars_follow_the_values() {
    let mut app = TestApp::new(LogicalSize::new(300.0, 200.0)).mount(bar_chart);
    let chart = app.by_id("chart").bounding_rect().unwrap().unwrap();
    let (x, y) = (chart.x as usize, chart.y as usize);
    // The first bar is 40 tall: white above it, blue inside it.
    assert_eq!(green_channel(&app, x + 20, y + 20), 0xff);
    assert_eq!(green_channel(&app, x + 20, y + 80), 0x63);
    app.click(&app.by_id("grow"));
    assert_eq!(green_channel(&app, x + 20, y + 20), 0x63);
}
