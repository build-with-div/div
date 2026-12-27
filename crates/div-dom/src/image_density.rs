//! The size of a picture whose file has more or fewer pixels than its natural
//! size, such as a `2x` one from a `srcset`.

use crate::{ReplacedContent, ReplacedResourceKind};

/// Layout units in a pixel.
const UNITS: f32 = 64.0;

/// Whether this is a file of pixels, `intrinsic_ratio`, at another size.
pub(crate) fn has_density(content: &ReplacedContent) -> bool {
    let ReplacedContent {
        resource: ReplacedResourceKind::Image(_),
        intrinsic_width: Some(width),
        intrinsic_height: Some(_),
        intrinsic_ratio: Some((columns, rows)),
    } = *content
    else {
        return false;
    };
    width != columns && columns.fract() == 0.0 && rows.fract() == 0.0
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

#[cfg(test)]
mod tests {
    use super::{has_density, in_layout_units};
    use crate::{ReplacedContent, ReplacedResourceKind};
    use div_style::ImageResourceId;

    fn picture(width: f32, height: f32, ratio: (f32, f32)) -> ReplacedContent {
        ReplacedContent {
            resource: ReplacedResourceKind::Image(ImageResourceId(1)),
            intrinsic_width: Some(width),
            intrinsic_height: Some(height),
            intrinsic_ratio: Some(ratio),
        }
    }

    #[test]
    fn a_picture_at_a_density_has_chromiums_size() {
        // A 90 by 70 file as `1.5x`, at a scale of 1.
        let content = picture(60.0, 70.0 / 1.5, (90.0, 70.0));
        assert!(has_density(&content));
        let sized = in_layout_units(content);
        assert_eq!(
            (sized.intrinsic_width, sized.intrinsic_height),
            (Some(59.984375), Some(46.65625))
        );
        // Its own size, and a ratio that is not a number of pixels.
        assert!(!has_density(&picture(90.0, 70.0, (90.0, 70.0))));
        assert!(!has_density(&picture(90.0, 60.0, (1.5, 1.0))));
    }
}
