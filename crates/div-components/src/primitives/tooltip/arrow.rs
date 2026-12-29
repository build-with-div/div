//! The tooltip square starts on the panel edge. Its inset and turn are
//! transforms. Adding the inset to layout instead snaps the square's
//! background at a different pixel phase at fractional device scales.

use super::{set, Element, Placement, Side, TooltipState, ARROW_INSET, ARROW_SIZE};

impl TooltipState {
    pub(crate) fn square_arrow(&self) -> Element {
        let arrow = self.arrow();
        self.tooltip.square_arrow.set(true);
        arrow
    }
}

pub(super) fn position(arrow: &Element, placement: Placement, square: bool) {
    let (mut left, mut top) = (placement.arrow_x, placement.arrow_y);
    if square {
        let half = ARROW_SIZE * 0.5;
        let (x, y, angle) = match placement.side {
            Side::Top => (0., -half - ARROW_INSET, 45),
            Side::Bottom => (0., ARROW_INSET - half, 225),
            Side::Left => (-half - ARROW_INSET, 0., 315),
            Side::Right => (ARROW_INSET - half, 0., 135),
        };
        left -= x;
        top -= y;
        let transform = format!("translate({x}px, {y}px) rotate({angle}deg)");
        set(arrow, &[("transform", &transform)]);
    }
    set(
        arrow,
        &[("left", &format!("{left}px")), ("top", &format!("{top}px"))],
    );
}
