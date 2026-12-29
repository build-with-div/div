//! The frames of open popups: the page's clock runs them, so a held scroll
//! bar of a list scrolls on.

use super::Popup;
use crate::style::Error;
use crate::Document;

impl Popup {
    /// Whether the pointer holds a scroll bar of the popup.
    pub(super) fn holds_scroll_bar(&self) -> Result<bool, Error> {
        self.document
            .with_engine(|engine| engine.holds_scroll_bar())
    }
}

impl Document {
    /// A frame of each open popup.
    pub(crate) fn advance_popups(&self, time_ms: f64) -> Result<(), Error> {
        let open = self.inner.native_popups.open.borrow().clone();
        for popup in open {
            popup.document.advance_time(time_ms)?;
        }
        Ok(())
    }

    /// Whether an open popup needs frames.
    pub(crate) fn popup_is_animating(&self) -> bool {
        let popups = self.inner.native_popups.open.borrow();
        popups
            .iter()
            .any(|popup| popup.document.is_animating().unwrap_or(false))
    }
}

#[cfg(test)]
mod tests {
    use crate::{Document, Element, PointerInput, PointerInputKind};
    use PointerInputKind::{Down, Move, Up};

    #[test]
    fn the_scroll_bar_of_an_open_list_works_and_chooses_nothing() {
        let document = Document::new(400, 600).unwrap();
        let select = Element::create(&document, "select").unwrap();
        select
            .set_attribute(
                "style",
                "position:absolute;left:20px;top:20px;width:200px;height:24px",
            )
            .unwrap();
        for number in 0..60 {
            let option = Element::create(&document, "option").unwrap();
            option.set_text(&format!("option {number}")).unwrap();
            select.append_child(&option).unwrap();
        }
        document.body().append_child(&select).unwrap();
        document.update_all().unwrap();
        let mouse = |kind, x: f32, y: f32| {
            let input = PointerInput::mouse(kind, x, y).with_click_count(1);
            document.dispatch_pointer_input(input).unwrap();
        };
        mouse(Down, 100.0, 28.0);
        mouse(Up, 100.0, 28.0);
        let popup = document.top_popup().expect("the list is open");
        let place = popup.place.get();
        let top = || popup.panel.scroll_top().unwrap();
        let mut time = 0.0;
        let mut frames = |count: usize| {
            for _ in 0..count {
                time += 1000.0 / 60.0;
                document.begin_frame(time).unwrap();
            }
        };
        let bar = place.x + place.width - 8.0;
        let arrow = place.y + place.height - 8.0;
        mouse(Down, bar, arrow);
        frames(16);
        let first = top();
        assert!(first >= 40.0, "{first}");
        assert!(document.is_animating().unwrap());
        frames(10);
        assert!(top() > first);
        mouse(Up, bar, arrow);
        frames(1);
        assert!(!document.is_animating().unwrap());

        // The thumb, let go over a row.
        popup.panel.scroll_to(0.0, 0.0).unwrap();
        let thumb = place.y + 30.0;
        mouse(Down, bar, thumb);
        mouse(Move, bar - 60.0, thumb + 40.0);
        let dragged = top();
        assert!(dragged > 40.0, "{dragged}");
        mouse(Up, bar - 60.0, thumb + 40.0);
        frames(1);
        assert_eq!(top(), dragged);
        assert!(document.has_open_popup());
        assert_eq!(select.control_value().unwrap().as_deref(), Some("option 0"));

        // The rows still work.
        mouse(Down, bar - 60.0, thumb + 40.0);
        mouse(Up, bar - 60.0, thumb + 40.0);
        assert!(!document.has_open_popup());
        assert_ne!(select.control_value().unwrap().as_deref(), Some("option 0"));
    }
}
