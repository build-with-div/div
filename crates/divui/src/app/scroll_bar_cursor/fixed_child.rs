use super::App;
use crate::{Element, LogicalSize, PointerInput, PointerInputKind};
use div_platform::{CursorIcon, PlatformApplication};
use std::{cell::RefCell, rc::Rc};

#[test]
fn a_fixed_child_over_the_thumb_gets_the_drag_and_cursor() {
    let mut app = App::builder()
        .size(LogicalSize::new(640.0, 480.0))
        .build()
        .unwrap();
    let doc = app.document().clone();
    let div = |parent: &Element, style: &str| {
        let el = Element::create(&doc, "div").unwrap();
        el.set_attribute("style", style).unwrap();
        parent.append_child(&el).unwrap();
        el
    };
    let scroller = div(
        &doc.body(),
        "position:absolute;left:20px;top:20px;width:215px;height:215px;overflow:scroll",
    );
    div(&scroller, "width:800px;height:800px");
    let child = div(
        &scroller,
        "position:fixed;z-index:1;left:210px;top:40px;width:40px;height:60px;cursor:crosshair",
    );
    let log = Rc::new(RefCell::new(Vec::new()));
    for kind in ["pointerdown", "pointermove", "pointerup"] {
        let log = log.clone();
        child
            .on(kind, move |_| log.borrow_mut().push(kind))
            .unwrap();
    }
    let send = |kind, y| {
        doc.dispatch_pointer_input(PointerInput::mouse(kind, 227.0, y))
            .unwrap();
    };
    assert_eq!(app.cursor_icon(227.0, 60.0).unwrap(), CursorIcon::Crosshair);
    send(PointerInputKind::Down, 60.0);
    send(PointerInputKind::Move, 80.0);
    let cursor = app.cursor_icon(227.0, 80.0).unwrap();
    send(PointerInputKind::Up, 80.0);
    assert_eq!(
        (log.take(), scroller.scroll_top().unwrap(), cursor),
        (
            vec!["pointerdown", "pointermove", "pointerup"],
            0.0,
            CursorIcon::Crosshair
        )
    );
    child.detach().unwrap();
    send(PointerInputKind::Down, 60.0);
    send(PointerInputKind::Move, 80.0);
    send(PointerInputKind::Up, 80.0);
    assert!(scroller.scroll_top().unwrap() > 0.0);
}
