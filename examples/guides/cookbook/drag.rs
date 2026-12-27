//! Drag a box with the pointer.

use div::prelude::*;
#[cfg(test)]
use div::testing::TestApp;

fn board() -> ViewNode {
    let at = create_signal((20.0_f32, 20.0_f32));
    let grab = create_signal(None::<(f32, f32)>);
    let down = move |event: &Event| {
        let target = event.current_target().expect("a listener's element");
        if let Some(pointer) = event.pointer_info() {
            // Capture keeps the moves coming when the pointer leaves the box.
            let _ = target.set_pointer_capture(pointer.pointer_id);
        }
        let (x, y) = at.get();
        grab.set(Some((event.mouse_x - x, event.mouse_y - y)));
    };
    let moved = move |event: &Event| {
        if let Some((dx, dy)) = grab.get() {
            at.set((event.mouse_x - dx, event.mouse_y - dy));
        }
    };
    view! {
        <div style:position="relative" style:width="300px" style:height="200px">
            <div id="box" style:position="absolute" style:width="40px" style:height="40px"
                 style:background-color="#2563eb"
                 style:left={format!("{}px", at.get().0)}
                 style:top={format!("{}px", at.get().1)}
                 on:pointerdown={down}
                 on:pointermove={moved}
                 on:pointerup={move |_| grab.set(None)}></div>
        </div>
    }
}

#[test]
fn the_box_follows_the_pointer() {
    let mut app = TestApp::new(LogicalSize::new(400.0, 300.0)).mount(board);
    let start = app.center_of(&app.by_id("box"));
    let end = Point {
        x: start.x + 100.0,
        y: start.y + 50.0,
    };
    app.drag(start, end, 4);
    let center = app.center_of(&app.by_id("box"));
    assert_eq!((center.x, center.y), (end.x, end.y));
}
