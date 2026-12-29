//! Thumb displacement in device pixels, including a drag after a track jump.

#[derive(Debug, Clone, Copy)]
pub(super) struct ThumbDrag {
    pub(super) middle_track: bool,
    /// Where the thumb was grabbed along the bar.
    pub(super) pressed_at: f64,
    /// Scroll offset after any initial jump.
    pub(super) from: f64,
    /// How far the content goes for each pixel of the pointer.
    pub(super) per_pixel: f64,
}

impl ThumbDrag {
    pub(super) fn offset(self, pointer: f64, snap_back: bool) -> f64 {
        if snap_back {
            return self.from;
        }
        if self.middle_track {
            // In middle-track and middle-across the jump grabs the whole
            // pixel at the centre. The return drag covers 97 and 146 whole
            // device pixels of content at scales 1 and 1.5 respectively.
            self.from + ((pointer - self.pressed_at.floor()) * self.per_pixel).trunc()
        } else {
            self.from + (pointer - self.pressed_at) * self.per_pixel
        }
    }
}
