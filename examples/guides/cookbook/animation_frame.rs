//! Move something on every frame.

use div::prelude::*;
#[cfg(test)]
use div::testing::TestApp;

fn step(element: Element, x: Signal<f64>) {
    let document = current_document();
    document.request_animation_frame(move |_time_ms| {
        x.update(|x| *x += 2.0);
        if element
            .set_style("margin-left", &format!("{}px", x.get()))
            .is_ok()
            && x.get() < 100.0
        {
            step(element, x);
        }
    });
}

fn slider() -> ViewNode {
    let x = create_signal(0.0);
    view! {
        <div>
            <div id="dot" style:width="10px" style:height="10px" style:background-color="red"
                 ref={move |dot: &Element| step(dot.clone(), x)}></div>
        </div>
    }
}

#[test]
fn each_frame_moves_the_dot() {
    let mut app = TestApp::new(LogicalSize::new(200.0, 100.0)).mount(slider);
    let left = |app: &TestApp| app.by_id("dot").bounding_rect().unwrap().unwrap().x;
    let start = left(&app);
    app.advance_frames(5, 16.0);
    assert!(left(&app) > start);
}
