use super::App;
use div_engine::Engine;

#[cfg(test)]
mod fixed_child;

impl App {
    /// A popup routes a held drag to its own document, even outside its panel.
    pub(super) fn scroll_bar_has_cursor(&self) -> Result<bool, crate::Error> {
        if let Some(popup) = self.document.top_popup() {
            if popup.document.with_engine(Engine::holds_scroll_bar)? {
                return Ok(true);
            }
        }
        self.document.with_engine(Engine::holds_scroll_bar)
    }
}

#[cfg(test)]
mod tests {
    use super::App;
    use crate::{Element, LogicalSize, PointerInput, PointerInputKind};
    use div_platform::{CursorIcon, PlatformApplication};

    #[test]
    fn thumb_keeps_the_arrow_over_text_until_release() {
        let mut app = App::builder()
            .size(LogicalSize::new(640.0, 480.0))
            .build()
            .unwrap();
        let doc = app.document().clone();
        let div = |parent: &Element, style: &str| {
            let element = Element::create(&doc, "div").unwrap();
            element.set_attribute("style", style).unwrap();
            parent.append_child(&element).unwrap();
            element
        };
        let scroller = div(
            &doc.body(),
            "position:absolute;left:20px;top:20px;width:215px;height:215px;overflow:scroll",
        );
        div(&scroller, "width:800px;height:800px");
        let text = div(
            &doc.body(),
            "position:absolute;left:270px;top:60px;font:20px/40px sans-serif",
        );
        text.append_text_node("selectable text").unwrap();
        let send = |kind, x, y| {
            doc.dispatch_pointer_input(PointerInput::mouse(kind, x, y))
                .unwrap();
        };
        assert_eq!(app.cursor_icon(280.0, 80.0).unwrap(), CursorIcon::Text);
        send(PointerInputKind::Down, 227.0, 60.0);
        send(PointerInputKind::Move, 280.0, 80.0);
        assert!(scroller.scroll_top().unwrap() > 0.0);
        assert_eq!(app.cursor_icon(280.0, 80.0).unwrap(), CursorIcon::Default);
        send(PointerInputKind::Up, 280.0, 80.0);
        assert_eq!(app.cursor_icon(280.0, 80.0).unwrap(), CursorIcon::Text);
    }

    #[test]
    fn an_open_lists_thumb_keeps_the_arrow_outside_the_popup() {
        let mut app = App::builder()
            .size(LogicalSize::new(640.0, 600.0))
            .build()
            .unwrap();
        let doc = app.document().clone();
        let select = Element::create(&doc, "select").unwrap();
        select
            .set_attribute(
                "style",
                "position:absolute;left:20px;top:20px;width:200px;height:24px",
            )
            .unwrap();
        for n in 0..60 {
            let option = Element::create(&doc, "option").unwrap();
            option.set_text(&format!("option {n}")).unwrap();
            select.append_child(&option).unwrap();
        }
        doc.body().append_child(&select).unwrap();
        doc.body()
            .set_attribute("style", "cursor:crosshair;height:600px")
            .unwrap();
        let send = |kind, x, y| {
            doc.dispatch_pointer_input(PointerInput::mouse(kind, x, y).with_click_count(1))
                .unwrap();
        };
        send(PointerInputKind::Down, 100.0, 28.0);
        send(PointerInputKind::Up, 100.0, 28.0);
        let popup = doc.top_popup().unwrap();
        let place = popup.place.get();
        let bar = place.x + place.width - 8.0;
        let (x, y) = (bar + 60.0, place.y + 70.0);
        assert_eq!(app.cursor_icon(x, y).unwrap(), CursorIcon::Crosshair);
        send(PointerInputKind::Down, bar, place.y + 30.0);
        send(PointerInputKind::Move, x, y);
        assert!(popup.panel.scroll_top().unwrap() > 0.0);
        assert_eq!(app.cursor_icon(x, y).unwrap(), CursorIcon::Default);
        send(PointerInputKind::Up, x, y);
        assert_eq!(app.cursor_icon(x, y).unwrap(), CursorIcon::Crosshair);
    }
}
