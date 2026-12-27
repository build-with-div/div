//! SVG: inline `<svg>` in `view!`, styled by the cascade and updated by state.

use div::prelude::*;
#[cfg(test)]
use div::testing::TestApp;

#[component]
fn CheckIcon() -> ViewNode {
    view! {
        <svg width="24" height="24" viewBox="0 0 24 24" fill="none"
             stroke="currentColor" stroke-width="4" style:display="block">
            <path d="M4 12h16"/>
        </svg>
    }
}

fn gauge() -> ViewNode {
    let done = create_signal(false);
    let color = move || {
        if done.get() {
            Color::from_hex(0x008000, false)
        } else {
            Color::from_hex(0xff0000, false)
        }
    };
    view! {
        <div id="gauge" style:color={color()} on:click={move |_| done.set(true)}>
            <CheckIcon />
        </div>
    }
}

#[cfg(test)]
fn pixel(app: &TestApp, x: usize, y: usize) -> [u8; 3] {
    let bitmap = app.document().render_to_bitmap().expect("a frame");
    let at = y * bitmap.stride() + x * 4;
    bitmap.pixels()[at..at + 3].try_into().expect("three bytes")
}

#[test]
fn the_icon_takes_the_text_color() {
    let mut app = TestApp::new(LogicalSize::new(100.0, 60.0)).mount(gauge);
    let gauge = app.by_id("gauge").bounding_rect().unwrap().unwrap();
    let (x, y) = (gauge.x as usize + 12, gauge.y as usize + 12);
    // Green is the middle byte in both channel orders; red has none of it.
    assert_eq!(pixel(&app, x, y)[1], 0);
    app.click(&app.by_id("gauge"));
    assert_eq!(pixel(&app, x, y), [0, 128, 0]);
}
