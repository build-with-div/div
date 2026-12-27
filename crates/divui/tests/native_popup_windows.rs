//! Native popups in windows of their own, as the desktop runtime shows them
//! where it can place windows (Windows, X11): a select's list near the
//! window's lower edge reaches past it, within the monitor's work area that
//! the platform reports, takes the pointer there in the window's
//! coordinates, and isn't drawn inside the window. These tests ask the `App`
//! itself; those in `src/app_spec.rs` ask the application that the window
//! loop holds.

#![cfg(any(
    all(feature = "windows", windows),
    all(feature = "linux", target_os = "linux")
))]

use std::cell::RefCell;
use std::rc::Rc;

use div::{App, Element, StylePreset};
use div_platform::{
    Modifiers, PlatformApplication, PlatformEvent, PointerButton, PointerPhase, PopupFrame,
};

const OPTIONS: usize = 6;

fn app() -> (App, Element, Rc<RefCell<Vec<String>>>) {
    let mut app = App::builder()
        .size(div::LogicalSize::new(300.0, 200.0))
        .style_preset(StylePreset::BROWSER)
        .build()
        .unwrap();
    let document = app.document().clone();
    document.body().set_attribute("style", "margin: 0").unwrap();
    let select = Element::create(&document, "select").unwrap();
    select
        .set_attribute(
            "style",
            "position: absolute; left: 10px; top: 170px; width: 120px; height: 20px; margin: 0",
        )
        .unwrap();
    for index in 0..OPTIONS {
        let option = Element::create(&document, "option").unwrap();
        option.set_text(&format!("Option {index}")).unwrap();
        select.append_child(&option).unwrap();
    }
    document.body().append_child(&select).unwrap();
    let log: Rc<RefCell<Vec<String>>> = Rc::default();
    for kind in ["input", "change"] {
        let log = log.clone();
        select
            .on(kind, move |_| log.borrow_mut().push(kind.to_owned()))
            .unwrap();
    }
    app.render(0.0).unwrap();
    (app, select, log)
}

fn press(app: &mut App, x: f32, y: f32) {
    for phase in [PointerPhase::Down, PointerPhase::Up] {
        app.event(PlatformEvent::Pointer {
            pointer_id: 0,
            phase,
            x,
            y,
            button: PointerButton::Left,
            modifiers: Modifiers::default(),
        })
        .unwrap();
    }
    app.dispatch_pending_events().unwrap();
}

fn screen(app: &mut App, x: f32, y: f32, width: f32, height: f32) {
    app.event(PlatformEvent::ScreenArea {
        x,
        y,
        width,
        height,
    })
    .unwrap();
}

fn frames(app: &mut App, time: f64) -> Option<Vec<PopupFrame>> {
    app.render(time).unwrap();
    app.popup_frames().unwrap()
}

#[test]
fn a_list_near_the_lower_edge_reaches_past_the_window_onto_the_screen() {
    let (mut app, select, log) = app();
    screen(&mut app, -100.0, -50.0, 1000.0, 600.0);
    press(&mut app, 50.0, 180.0);
    assert!(select.is_picker_open().unwrap());
    let shown = frames(&mut app, 16.0).expect("the popup is given to the platform");
    assert_eq!(shown.len(), 1);
    let popup = &shown[0];
    // Below the select, past the window's 200px, as tall as its options.
    assert_eq!((popup.x, popup.y), (10.0, 190.0));
    let height = popup.frame.viewport.logical_height() as f32;
    assert!(
        popup.y + height > 200.0 && height >= OPTIONS as f32 * 15.0,
        "{height}"
    );
    // Drawn by its own window, not over the page.
    assert_eq!(frames(&mut app, 32.0).map(|frames| frames.len()), None);
    // The last option is outside the window; a press there chooses it.
    let row = height / OPTIONS as f32;
    press(&mut app, 40.0, popup.y + height - row / 2.0);
    assert!(!select.is_picker_open().unwrap());
    assert_eq!(
        select.control_value().unwrap().as_deref(),
        Some(format!("Option {}", OPTIONS - 1).as_str())
    );
    assert_eq!(*log.borrow(), ["input", "change"]);
    assert_eq!(frames(&mut app, 48.0).map(|frames| frames.len()), Some(0));
}

/// The open list is made again when its options change: as tall as they are
/// now, and as wide as the longest.
#[test]
fn an_open_list_grows_and_shrinks_with_its_options() {
    let (mut app, select, _) = app();
    screen(&mut app, -100.0, -50.0, 1000.0, 600.0);
    press(&mut app, 50.0, 180.0);
    let size = |shown: &[PopupFrame]| {
        let viewport = shown[0].frame.viewport;
        (viewport.logical_width(), viewport.logical_height())
    };
    let shown = frames(&mut app, 16.0).unwrap();
    let (id, (width, height)) = (shown[0].id, size(&shown));
    // Six rows inside a border of one pixel.
    let row = (height - 2.0) / OPTIONS as f64;

    let document = app.document().clone();
    let more = Element::create(&document, "option").unwrap();
    more.set_text("An option with a much longer text than the others")
        .unwrap();
    select.append_child(&more).unwrap();
    let shown = frames(&mut app, 32.0).expect("the list is drawn again");
    assert_eq!(shown[0].id, id, "in the same window");
    let (wide, tall) = size(&shown);
    assert_eq!(tall, height + row);
    assert!(wide > width, "{wide} is wider than {width}");

    more.remove().unwrap();
    let shown = frames(&mut app, 48.0).expect("the list is drawn again");
    assert_eq!(size(&shown), (width, height));

    // Nothing changed, so nothing is drawn again.
    assert!(frames(&mut app, 64.0).is_none());
    assert!(select.is_picker_open().unwrap());
}

#[test]
fn a_list_near_the_screen_edge_opens_above_and_a_move_closes_it() {
    let (mut app, select, _) = app();
    // The window's lower edge is 20px from the screen's.
    screen(&mut app, -100.0, -300.0, 1000.0, 520.0);
    press(&mut app, 50.0, 180.0);
    let shown = frames(&mut app, 16.0).unwrap();
    let popup = &shown[0];
    let height = popup.frame.viewport.logical_height() as f32;
    assert_eq!(popup.y + height, 170.0, "above the select");
    // The window moved: the work area is somewhere else from it.
    screen(&mut app, -120.0, -300.0, 1000.0, 520.0);
    assert!(!select.is_picker_open().unwrap());
    assert_eq!(frames(&mut app, 32.0).map(|frames| frames.len()), Some(0));
}

#[test]
fn without_a_screen_area_the_list_stays_inside_the_window() {
    let (mut app, select, _) = app();
    press(&mut app, 50.0, 180.0);
    assert!(select.is_picker_open().unwrap());
    assert!(frames(&mut app, 16.0).is_none());
    assert!(app.document().has_open_popup());
}
