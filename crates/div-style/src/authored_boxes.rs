//! What the renderer uses of properties that CSS keeps apart: background
//! lists become layers, and `translate`, `rotate` and `scale` join the
//! transform list.

use std::sync::atomic::{AtomicBool, Ordering};

use div_geometry::Length;

use crate::{ComputedStyle, LengthValue, TransformList, TransformOperation};

static BLENDS: AtomicBool = AtomicBool::new(false);

/// Whether any style of the process has had a `mix-blend-mode`. Paint then
/// looks for the groups that blending needs.
#[doc(hidden)]
pub fn any_style_blends() -> bool {
    BLENDS.load(Ordering::Relaxed)
}

impl ComputedStyle {
    /// The clamp to use in layout. A prefixed count still computes even
    /// without the vertical legacy box that enables its layout effect.
    pub fn used_line_clamp(&self) -> crate::LineClamp {
        use crate::LineClamp;
        match self.line_clamp {
            LineClamp::LegacyLines(lines) if self.legacy_webkit_line_clamp => {
                LineClamp::Lines(lines)
            }
            LineClamp::LegacyLines(_) => LineClamp::None,
            ref value => value.clone(),
        }
    }

    /// Forget what [`Self::compose_authored_boxes`] joined, before an
    /// animation changes the parts.
    #[doc(hidden)]
    pub fn part_authored_boxes(&mut self) {
        let fields = &mut self.fields;
        if !fields.background_images.is_empty() {
            fields.background_layers.clear();
        }
        if !fields.mask_images.is_empty() {
            fields.mask_layers.clear();
        }
    }

    /// Join the declared parts once every declaration has been applied, and
    /// again after an animation has changed some.
    #[doc(hidden)]
    pub fn compose_authored_boxes(&mut self) {
        let fields = &mut self.fields;
        if !fields.background_images.is_empty() {
            // Paint draws the colour with the last layer's box and
            // attachment.
            let last = fields.background_images.len() - 1;
            if let Some(clip) = nth(&fields.background_clips, last) {
                fields.background_clip = clip;
            }
            if let Some(attachment) = nth(&fields.background_attachments, last) {
                fields.background_attachment = attachment;
            }
            fields.background_layers = crate::background_literal::compose(fields);
        }
        if !fields.mask_images.is_empty() {
            fields.mask_layers = crate::mask_literal::compose(fields);
        }
        let will_change = |names: &[&str]| {
            fields
                .will_change
                .iter()
                .any(|name| names.contains(&name.as_str()))
        };
        let moves = will_change(&["transform", "translate", "rotate", "scale", "perspective"]);
        let filters = will_change(&["filter", "backdrop-filter"]);
        if moves {
            fields.will_change_transform = true;
            fields.establishes_transform_containing_block = true;
        }
        if filters
            || !fields.filter.is_empty()
            || !fields.perspective.is_none()
            || fields.transform_style == crate::TransformStyle::Preserve3d
            || !fields.backdrop_filter.is_empty()
        {
            fields.establishes_transform_containing_block = true;
        }
        if fields.mix_blend_mode != crate::BlendMode::Normal {
            BLENDS.store(true, Ordering::Relaxed);
        }
        self.compose_legacy_text_limits();
        self.compose_individual_transforms();
    }

    /// `translate`, then `rotate`, then `scale`, then the list of `transform`
    /// (CSS Transforms 2, section 6).
    fn compose_individual_transforms(&mut self) {
        let fields = &self.fields;
        let mut operations = Vec::new();
        if let Some(translate) = fields.translate {
            operations.push(if translate.z == 0.0 {
                TransformOperation::Translate(translate.x.into(), translate.y.into())
            } else {
                TransformOperation::Translate3d(
                    translate.x.into(),
                    translate.y.into(),
                    LengthValue::Computed(Length::px(translate.z)),
                )
            });
        }
        if let Some(rotate) = fields.rotate {
            operations.push(if rotate.axis[..2] == [0.0, 0.0] && rotate.axis[2] > 0.0 {
                TransformOperation::Rotate(rotate.degrees)
            } else {
                let [x, y, z] = rotate.axis;
                TransformOperation::Rotate3d {
                    x,
                    y,
                    z,
                    degrees: rotate.degrees,
                }
            });
        }
        if let Some(crate::Scale([x, y, z])) = fields.scale {
            operations.push(if z == 1.0 {
                TransformOperation::Scale(x, y)
            } else {
                TransformOperation::Scale3d(x, y, z)
            });
        }
        if operations.is_empty() && fields.own_transform.is_none() {
            return;
        }
        let own = match (&fields.own_transform, &fields.native_transform) {
            (Some(list), _) | (None, Some(list)) => list.clone(),
            (None, None) => TransformList::default(),
        };
        let joined = !operations.is_empty();
        operations.extend(own.0.iter().cloned());
        // The list is typed, so applying it cannot fail.
        let _ = crate::apply_to_computed(
            self,
            crate::StyleProperty::Transform,
            &crate::StyleValue::Transform(TransformList(operations)),
            (0.0, 0.0),
        );
        self.fields.own_transform = joined.then_some(own);
    }

    /// Whether the element is drawn through a filter.
    #[doc(hidden)]
    #[inline]
    pub fn has_filter(&self) -> bool {
        self.fields.filter_blur > 0.0
            || self.fields.filter_grayscale > 0.0
            || !self.fields.filter.is_empty()
    }

    /// Whether the element is drawn as one image into its backdrop, for an
    /// effect that has no older field.
    #[doc(hidden)]
    #[inline]
    pub fn has_compositing_effect(&self) -> bool {
        !self.fields.backdrop_filter.is_empty()
            || self.fields.mix_blend_mode != crate::BlendMode::Normal
            || self.fields.isolation == crate::Isolation::Isolate
            || self.fields.clip_path.shape().is_some()
            || !self.fields.filter.is_empty()
    }

    /// Whether children keep their depth in this element's 3D space. An
    /// effect that draws the element as one image flattens them (CSS
    /// Transforms 2, section 5.1).
    #[doc(hidden)]
    pub fn preserves_3d(&self) -> bool {
        self.fields.transform_style == crate::TransformStyle::Preserve3d
            && self.fields.opacity >= 1.0
            && self.fields.mask_layers.is_empty()
            && !self.has_filter()
            && !self.has_clip_path()
            && !self.has_compositing_effect()
            && !self.is_scroll_container()
            && self.fields.overflow_x != crate::Overflow::Clip
            && self.fields.overflow_y != crate::Overflow::Clip
    }

    /// The distance of `perspective`, at least one pixel.
    #[doc(hidden)]
    pub fn perspective_distance(&self) -> Option<f64> {
        let distance = self.fields.perspective;
        distance
            .is_fixed()
            .then(|| f64::from(distance.value()).max(1.0))
    }
}

impl crate::ComputedStyleFields {
    /// Take away the effects an outer drawing of the element already has.
    #[doc(hidden)]
    pub fn reset_effects(&mut self) {
        self.filter.clear();
        self.backdrop_filter.clear();
        self.mix_blend_mode = crate::BlendMode::Normal;
        self.isolation = crate::Isolation::Auto;
        self.clip_path = crate::SvgReference::None;
        self.clip = None;
    }
}

fn nth<T: Copy>(list: &[T], index: usize) -> Option<T> {
    list.get(index % list.len().max(1)).copied()
}
