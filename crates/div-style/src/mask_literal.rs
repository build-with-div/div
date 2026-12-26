//! `mask` and its longhands (CSS Masking 1, section 7). The layers are read
//! as those of `background` are; each also says how it joins the ones below.

use crate::background_literal::{image, nth_or, repeat, size, Layer};
use crate::shorthand::{initial, Longhands, Part, Shorthand};
use crate::value_parts::{comma_list, each, keyword, position};
use crate::{
    BackgroundAttachment, BackgroundClip, BackgroundLayer, BackgroundPosition, BackgroundRepeat,
    BackgroundSize, ComputedStyle, MaskComposite, RendererStyleValue, StyleProperty, StyleValue,
    SvgReference,
};

/// The boxes, with the names an SVG element has for them.
const BOXES: [(&str, BackgroundClip); 6] = [
    ("border-box", BackgroundClip::BorderBox),
    ("padding-box", BackgroundClip::PaddingBox),
    ("content-box", BackgroundClip::ContentBox),
    ("stroke-box", BackgroundClip::BorderBox),
    ("view-box", BackgroundClip::BorderBox),
    ("fill-box", BackgroundClip::ContentBox),
];

/// The value of a longhand this file owns, or `None` for other properties.
pub(crate) fn literal(property: StyleProperty, input: &str) -> Option<Option<StyleValue>> {
    use RendererStyleValue as R;
    use StyleProperty as P;
    let area = |parts: &[Part]| match parts {
        [part] => keyword(part.text, &BOXES),
        _ => None,
    };
    let value = match property {
        P::MaskImages => each(input, image).map(R::MaskImages),
        P::MaskPositions => each(input, |parts| position(parts, true)).map(R::MaskPositions),
        P::MaskSizes => each(input, size).map(R::MaskSizes),
        P::MaskRepeats => each(input, repeat).map(R::MaskRepeats),
        P::MaskOrigins => each(input, area).map(R::MaskOrigins),
        P::MaskClips => each(input, area).map(R::MaskClips),
        P::MaskComposites => each(input, |parts| match parts {
            [part] => composite(part),
            _ => None,
        })
        .map(R::MaskComposites),
        _ => return None,
    };
    Some(value.map(StyleValue::Renderer))
}

/// A compositing operator, also by the names `-webkit-mask-composite` has.
fn composite(part: &Part) -> Option<MaskComposite> {
    MaskComposite::from_css(part.text).or_else(|| {
        keyword(
            part.text,
            &[
                ("source-over", MaskComposite::Add),
                ("source-out", MaskComposite::Subtract),
                ("source-in", MaskComposite::Intersect),
                ("xor", MaskComposite::Exclude),
            ],
        )
    })
}

/// `none` or one reference to an SVG `mask` of the document. Any other
/// `url()` names an image.
fn reference(parts: &[Part]) -> Option<SvgReference> {
    let [part] = parts else {
        return None;
    };
    SvgReference::parse(part.text)
        .filter(|reference| *reference == SvgReference::None || reference.fragment().is_some())
}

fn invalid(shorthand: Shorthand, parts: &[Part]) -> String {
    let words: Vec<_> = parts.iter().map(|part| part.text).collect();
    format!(
        "invalid literal `{}` for `{}`",
        words.join(" "),
        shorthand.css_name()
    )
}

fn masks(reference: SvgReference, images: Option<RendererStyleValue>) -> Longhands {
    vec![
        initial(StyleProperty::MaskLayers),
        (
            StyleProperty::MaskImage,
            StyleValue::Renderer(RendererStyleValue::MaskImage(reference)),
        ),
        match images {
            Some(images) => (StyleProperty::MaskImages, StyleValue::Renderer(images)),
            None => initial(StyleProperty::MaskImages),
        },
    ]
}

/// `mask-image`: a reference, or a list of images.
pub(crate) fn images(shorthand: Shorthand, all: &[Part]) -> Result<Longhands, String> {
    if let Some(reference) = reference(all) {
        return Ok(masks(reference, None));
    }
    let images = comma_list(all)
        .and_then(|layers| layers.into_iter().map(image).collect::<Option<Vec<_>>>())
        .ok_or_else(|| invalid(shorthand, all))?;
    Ok(masks(
        SvgReference::None,
        Some(RendererStyleValue::MaskImages(images)),
    ))
}

const LISTS: [StyleProperty; 6] = [
    StyleProperty::MaskPositions,
    StyleProperty::MaskSizes,
    StyleProperty::MaskRepeats,
    StyleProperty::MaskOrigins,
    StyleProperty::MaskClips,
    StyleProperty::MaskComposites,
];

/// `mask`: a reference, or `<mask-layer>#`.
pub(crate) fn mask(shorthand: Shorthand, all: &[Part]) -> Result<Longhands, String> {
    use RendererStyleValue as R;
    if let Some(reference) = reference(all) {
        let mut longhands = masks(reference, None);
        longhands.extend(LISTS.map(initial));
        return Ok(longhands);
    }
    let groups = comma_list(all).ok_or_else(|| invalid(shorthand, all))?;
    let mut layers = Vec::new();
    let mut composites = Vec::new();
    for group in groups {
        let mut operator = None;
        let mut rest = Vec::new();
        for part in group {
            if let Some(value) = MaskComposite::from_css(part.text) {
                if operator.replace(value).is_some() {
                    return Err(invalid(shorthand, all));
                }
            } else if !part.is("match-source") && !part.is("alpha") {
                // An image's own alpha is what a layer masks with.
                rest.push(*part);
            }
        }
        layers.push(Layer::parse(shorthand, &rest, false)?);
        composites.push(operator.unwrap_or_default());
    }
    let mut longhands = masks(
        SvgReference::None,
        Some(R::MaskImages(
            layers.iter().map(|layer| layer.image.clone()).collect(),
        )),
    );
    let lists = [
        R::MaskPositions(layers.iter().map(|layer| layer.position).collect()),
        R::MaskSizes(layers.iter().map(|layer| layer.size.clone()).collect()),
        R::MaskRepeats(layers.iter().map(|layer| layer.repeat).collect()),
        R::MaskOrigins(layers.iter().map(|layer| layer.origin).collect()),
        R::MaskClips(layers.iter().map(|layer| layer.clip).collect()),
        R::MaskComposites(composites),
    ];
    longhands.extend(LISTS.into_iter().zip(lists.map(StyleValue::Renderer)));
    Ok(longhands)
}

/// The layers of `mask-image` with what the other lists say for each.
pub(crate) fn compose(fields: &crate::ComputedStyleFields) -> Vec<BackgroundLayer> {
    let images = fields.mask_images.iter().enumerate();
    images
        .filter_map(|(index, image)| {
            let start = (BackgroundPosition::start(), BackgroundPosition::start());
            let (position_x, position_y) = nth_or(&fields.mask_positions, index, start);
            let repeat = (BackgroundRepeat::Repeat, BackgroundRepeat::Repeat);
            let (repeat_x, repeat_y) = nth_or(&fields.mask_repeats, index, repeat);
            Some(BackgroundLayer {
                image: image.clone()?,
                repeat_x,
                repeat_y,
                position_x,
                position_y,
                size: nth_or(&fields.mask_sizes, index, BackgroundSize::Auto),
                origin: nth_or(&fields.mask_origins, index, BackgroundClip::BorderBox),
                clip: nth_or(&fields.mask_clips, index, BackgroundClip::BorderBox),
                attachment: BackgroundAttachment::default(),
            })
        })
        .collect()
}

/// `list`'s values for the layers that have an image, in their order.
fn per_layer<T: Clone, I>(images: &[Option<I>], list: &[T], initial: T) -> Vec<T> {
    images
        .iter()
        .enumerate()
        .filter(|(_, image)| image.is_some())
        .map(|(index, _)| nth_or(list, index, initial.clone()))
        .collect()
}

impl ComputedStyle {
    /// How each of the mask layers joins the ones below it. Empty when all
    /// of them add up.
    #[doc(hidden)]
    pub fn mask_operators(&self) -> Vec<MaskComposite> {
        if self
            .mask_composites
            .iter()
            .all(|operator| *operator == MaskComposite::Add)
        {
            return Vec::new();
        }
        per_layer(&self.mask_images, &self.mask_composites, MaskComposite::Add)
    }

    /// The blend mode of each of the background layers. Empty when none
    /// blends.
    #[doc(hidden)]
    pub fn background_layer_blends(&self) -> Vec<crate::BlendMode> {
        let normal = crate::BlendMode::Normal;
        if self
            .background_blend_modes
            .iter()
            .all(|mode| *mode == normal)
        {
            return Vec::new();
        }
        per_layer(
            &self.background_images,
            &self.background_blend_modes,
            normal,
        )
    }
}

/// `-webkit-text-stroke`: a width and a colour in either order.
pub(crate) fn text_stroke(shorthand: Shorthand, all: &[Part]) -> Result<Longhands, String> {
    let mut width = None;
    let mut color = None;
    for part in all {
        let slot = |property| {
            crate::shorthand::component(shorthand, property, part)
                .ok()
                .map(|declaration| declaration.1)
        };
        if let (None, Some(value)) = (&width, slot(StyleProperty::WebkitTextStrokeWidth)) {
            width = Some(value);
        } else if let (None, Some(value)) = (&color, slot(StyleProperty::WebkitTextStrokeColor)) {
            color = Some(value);
        } else {
            return Err(invalid(shorthand, all));
        }
    }
    let or_initial = |property, value: Option<StyleValue>| match value {
        Some(value) => (property, value),
        None => initial(property),
    };
    Ok(vec![
        or_initial(StyleProperty::WebkitTextStrokeWidth, width),
        or_initial(StyleProperty::WebkitTextStrokeColor, color),
    ])
}

/// `background-blend-mode`: a list of blend modes.
pub(crate) fn blend_modes(input: &str) -> Option<Vec<crate::BlendMode>> {
    each(input, |parts| match parts {
        [part] => crate::BlendMode::from_css(part.text),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn declared(name: &str, text: &str) -> Longhands {
        let shorthand = Shorthand::from_css_name(name).unwrap();
        shorthand.expand(text).unwrap()
    }

    #[test]
    fn a_layer_says_how_it_joins_the_ones_below() {
        let all = declared(
            "mask",
            "linear-gradient(#000 0 0) content-box exclude, linear-gradient(#000 0 0)",
        );
        let value = |property| {
            let found = all.iter().find(|(known, _)| *known == property);
            found.unwrap().1.clone()
        };
        assert_eq!(
            value(StyleProperty::MaskComposites),
            StyleValue::Renderer(RendererStyleValue::MaskComposites(vec![
                MaskComposite::Exclude,
                MaskComposite::Add,
            ]))
        );
        assert_eq!(
            value(StyleProperty::MaskClips),
            StyleValue::Renderer(RendererStyleValue::MaskClips(vec![
                BackgroundClip::ContentBox,
                BackgroundClip::BorderBox,
            ]))
        );
    }
}
