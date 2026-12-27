//! The size of a picture whose file has more or fewer pixels than its natural
//! size, such as a `2x` one from a `srcset`.

use crate::{ReplacedContent, ReplacedResourceKind};

/// Layout units in a pixel.
const UNITS: f32 = 64.0;

/// Whether this is a file of pixels, `intrinsic_ratio`, at another size.
pub(crate) fn has_density(content: &ReplacedContent) -> bool {
    matches!(content.resource, ReplacedResourceKind::Image(_))
        && content
            .intrinsic_ratio
            .is_some_and(|(width, _)| content.intrinsic_width.is_some_and(|own| own != width))
}

/// The natural size in whole layout units: the width is rounded, the height
/// follows from it by the file's pixels, and the width again from the height.
/// `tests/fidelity/fixtures/details-and-sources-v1` has pinned Chromium 147's
/// sizes for five files at eight densities and five display scales.
pub(crate) fn in_layout_units(content: ReplacedContent) -> ReplacedContent {
    let (Some(width), Some((columns, rows))) = (content.intrinsic_width, content.intrinsic_ratio)
    else {
        return content;
    };
    let (columns, rows) = (columns as i64, rows as i64);
    if columns <= 0 || rows <= 0 {
        return content;
    }
    let height = (width * UNITS).round() as i64 * rows / columns;
    let width = height * columns / rows;
    ReplacedContent {
        intrinsic_width: Some(width as f32 / UNITS),
        intrinsic_height: Some(height as f32 / UNITS),
        ..content
    }
}
