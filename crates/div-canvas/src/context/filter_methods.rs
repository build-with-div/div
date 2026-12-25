//! The `filter` attribute (HTML Standard, section 4.12.5.1.19, "Filters").
//!
//! Original work.

use super::CanvasRenderingContext2D;
use crate::filter::CanvasFilter;

/// The size of the initial `font`, `10px sans-serif`.
const DEFAULT_FONT_SIZE: f32 = 10.0;

impl CanvasRenderingContext2D {
    /// `filter`: the string last set that was valid, `none` at first.
    pub fn filter(&self) -> &str {
        &self.state().filter.text
    }

    /// Sets `filter` to `none` or a list of CSS filter functions; any other
    /// string is ignored. Font-relative lengths resolve against the current
    /// `font`, and `currentcolor` against [`Self::set_current_color`], as
    /// they are when the value is set. A `url()` reference is accepted and
    /// kept in the string but filters nothing.
    pub fn set_filter(&mut self, value: &str) {
        let font_size = self
            .state()
            .text
            .font
            .as_ref()
            .map_or(DEFAULT_FONT_SIZE, |font| font.specified_size);
        if let Some(filter) = CanvasFilter::parse(value, font_size, self.current_color) {
            self.state_mut().filter = filter;
        }
    }
}
