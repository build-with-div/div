//! Where a `background-attachment: fixed` picture is placed. Its area is the
//! viewport, which no scroller moves (CSS Backgrounds 3, section 2.5), while
//! the content that shows it is painted on a canvas that scrollers moved. This
//! keeps how far they moved it, so that the area can go the other way.

use skia_safe::Rect;
use std::cell::Cell;

thread_local! {
    static SCROLLED: Cell<(f32, f32)> = const { Cell::new((0.0, 0.0)) };
}

/// The canvas is moved by a scroller's translation until this is dropped.
pub(crate) struct ScrolledContents {
    outer: (f32, f32),
}

impl ScrolledContents {
    pub(crate) fn enter((x, y): (f32, f32)) -> Self {
        let outer = SCROLLED.with(Cell::get);
        SCROLLED.with(|scrolled| scrolled.set((outer.0 + x, outer.1 + y)));
        Self { outer }
    }
}

impl Drop for ScrolledContents {
    fn drop(&mut self) {
        SCROLLED.with(|scrolled| scrolled.set(self.outer));
    }
}

/// The viewport's rectangle on the canvas as it is moved now.
pub(crate) fn viewport_area((width, height): (f32, f32)) -> Rect {
    let (x, y) = SCROLLED.with(Cell::get);
    Rect::from_xywh(0.0 - x, 0.0 - y, width, height)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_area_undoes_every_scroller_around_it() {
        let view = (400.0, 300.0);
        assert_eq!(viewport_area(view), Rect::from_xywh(0.0, 0.0, 400.0, 300.0));
        let page = ScrolledContents::enter((0.0, -600.0));
        assert_eq!(
            viewport_area(view),
            Rect::from_xywh(0.0, 600.0, 400.0, 300.0)
        );
        let inner = ScrolledContents::enter((-10.0, -5.0));
        assert_eq!(
            viewport_area(view),
            Rect::from_xywh(10.0, 605.0, 400.0, 300.0)
        );
        // A fixed box undoes the page's scrolling and starts over.
        let fixed = ScrolledContents::enter((10.0, 605.0));
        assert_eq!(viewport_area(view), Rect::from_xywh(0.0, 0.0, 400.0, 300.0));
        drop(fixed);
        drop(inner);
        assert_eq!(viewport_area(view).top, 600.0);
        drop(page);
        assert_eq!(viewport_area(view).top, 0.0);
    }
}
