//! A unitless calculation inherits as a factor. Preserve the precision
//! of its percentage when converting the double result to that factor.
//! In the panel capture, 1 / .75 at 15 device pixels gives a line one
//! layout unit shorter than 20px, while 12, 18 and 24 give whole pixels.

pub(super) fn from_calculation(value: f64) -> f32 {
    let percent = (value * 100.) as f32;
    if percent.is_finite() {
        percent / 100.
    } else {
        value.min(f64::from(f32::MAX)) as f32
    }
}
