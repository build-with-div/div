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
/// sizes for five files at eight densities and five display scales. A file
/// with next to no pixels in a CSS pixel has the largest length of layout.
pub(crate) fn in_layout_units(content: ReplacedContent) -> ReplacedContent {
    let (Some(width), Some((columns, rows))) = (content.intrinsic_width, content.intrinsic_ratio)
    else {
        return content;
    };
    let (columns, rows) = (columns as i64, rows as i64);
    if columns <= 0 || rows <= 0 {
        return content;
    }
    let height = i64::from((width * UNITS).round() as i32) * rows / columns;
    let width = height * columns / rows;
    if height == 0 {
        // Nothing has no ratio.
        return ReplacedContent {
            intrinsic_width: Some(0.0),
            intrinsic_height: Some(0.0),
            intrinsic_ratio: None,
            ..content
        };
    }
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
        // A size that no length can have.
        let sized = in_layout_units(picture(f32::INFINITY, f32::INFINITY, (100.0, 50.0)));
        assert_eq!(
            (sized.intrinsic_width, sized.intrinsic_height),
            (Some(33_554_432.0), Some(16_777_216.0))
        );
        // Its own size, and a ratio that is not a number of pixels.
        assert!(!has_density(&picture(90.0, 70.0, (90.0, 70.0))));
        assert!(!has_density(&picture(90.0, 60.0, (1.5, 1.0))));
    }
}
