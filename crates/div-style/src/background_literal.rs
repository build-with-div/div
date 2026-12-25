//! The `background-*` longhands and the `background` and `mask` shorthands
//! (CSS Backgrounds 3, section 2).
//!
//! Each longhand is a list with a value per layer. The style keeps the lists
//! as written, because a later rule may replace one of them, and
//! [`crate::ComputedStyle::compose_authored_boxes`] joins them into the
//! layers that paint uses.

use div_geometry::Length;

use crate::shorthand::{component, initial, Longhands, Part, Shorthand};
use crate::value_parts::{axis_position, comma_list, each, keyword, non_negative, position};
use crate::{
    BackgroundAttachment, BackgroundClip, BackgroundLayer, BackgroundPosition, BackgroundRepeat,
    BackgroundSize, CssImage, RendererStyleValue, StyleProperty, StyleValue,
};

const REPEATS: [(&str, BackgroundRepeat); 4] = [
    ("repeat", BackgroundRepeat::Repeat),
    ("no-repeat", BackgroundRepeat::NoRepeat),
    ("round", BackgroundRepeat::Round),
    ("space", BackgroundRepeat::Space),
];
const ATTACHMENTS: [(&str, BackgroundAttachment); 3] = [
    ("scroll", BackgroundAttachment::Scroll),
    ("fixed", BackgroundAttachment::Fixed),
    ("local", BackgroundAttachment::Local),
];
const BOXES: [(&str, BackgroundClip); 3] = [
    ("border-box", BackgroundClip::BorderBox),
    ("padding-box", BackgroundClip::PaddingBox),
    ("content-box", BackgroundClip::ContentBox),
];

/// The value of a longhand this file owns, or `None` for other properties.
pub(crate) fn literal(property: StyleProperty, input: &str) -> Option<Option<StyleValue>> {
    use RendererStyleValue as R;
    use StyleProperty as P;
    let one = |parts: &[Part]| match parts {
        [part] => Some(part.text.to_owned()),
        _ => None,
    };
    let value =
        match property {
            P::BackgroundImages => each(input, image).map(R::BackgroundImages),
            P::BackgroundPositionX => each(input, |parts| axis_position(parts, "left", "right"))
                .map(R::BackgroundPositionX),
            P::BackgroundPositionY => each(input, |parts| axis_position(parts, "top", "bottom"))
                .map(R::BackgroundPositionY),
            P::BackgroundSizes => each(input, size).map(R::BackgroundSizes),
            P::BackgroundRepeats => each(input, repeat).map(R::BackgroundRepeats),
            P::BackgroundOrigins => {
                each(input, |parts| keyword(&one(parts)?, &BOXES)).map(R::BackgroundOrigins)
            }
            P::BackgroundClips => each(input, |parts| clip(&one(parts)?)).map(R::BackgroundClips),
            P::BackgroundAttachments => each(input, |parts| keyword(&one(parts)?, &ATTACHMENTS))
                .map(R::BackgroundAttachments),
            P::BackgroundClip => clip(input).map(R::BackgroundClip),
            P::BackgroundAttachment => keyword(input, &ATTACHMENTS).map(R::BackgroundAttachment),
            _ => return None,
        };
    Some(value.map(StyleValue::Renderer))
}

/// `none` or a gradient.
fn image(parts: &[Part]) -> Option<Option<CssImage>> {
    match parts {
        [part] if part.is("none") => Some(None),
        [part] => crate::gradient_literal::image(part.text).map(Some),
        _ => None,
    }
}

fn clip(text: &str) -> Option<BackgroundClip> {
    if text.eq_ignore_ascii_case("text") {
        return Some(BackgroundClip::Text);
    }
    keyword(text, &BOXES)
}

fn repeat(parts: &[Part]) -> Option<(BackgroundRepeat, BackgroundRepeat)> {
    match parts {
        [part] if part.is("repeat-x") => {
            Some((BackgroundRepeat::Repeat, BackgroundRepeat::NoRepeat))
        }
        [part] if part.is("repeat-y") => {
            Some((BackgroundRepeat::NoRepeat, BackgroundRepeat::Repeat))
        }
        [part] => keyword(part.text, &REPEATS).map(|both| (both, both)),
        [x, y] => Some((keyword(x.text, &REPEATS)?, keyword(y.text, &REPEATS)?)),
        _ => None,
    }
}

fn size(parts: &[Part]) -> Option<BackgroundSize> {
    let axis = |part: &Part| {
        if part.is("auto") {
            Some(Length::auto())
        } else {
            non_negative(part.text)
        }
    };
    match parts {
        [part] if part.is("cover") => Some(BackgroundSize::Cover),
        [part] if part.is("contain") => Some(BackgroundSize::Contain),
        [part] if part.is("auto") => Some(BackgroundSize::Auto),
        [part] => Some(BackgroundSize::Explicit(axis(part)?, Length::auto())),
        [x, y] if x.is("auto") && y.is("auto") => Some(BackgroundSize::Auto),
        [x, y] => Some(BackgroundSize::Explicit(axis(x)?, axis(y)?)),
        _ => None,
    }
}

/// `background-position` for its two axes.
pub(crate) fn positions(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    let positions = comma_list(parts)
        .and_then(|layers| {
            layers
                .into_iter()
                .map(|layer| position(layer, true))
                .collect::<Option<Vec<_>>>()
        })
        .ok_or_else(|| invalid(shorthand, parts))?;
    let (x, y) = positions.into_iter().unzip();
    Ok(position_longhands(x, y))
}

fn position_longhands(x: Vec<BackgroundPosition>, y: Vec<BackgroundPosition>) -> Longhands {
    use RendererStyleValue as R;
    vec![
        (
            StyleProperty::BackgroundPositionX,
            StyleValue::Renderer(R::BackgroundPositionX(x)),
        ),
        (
            StyleProperty::BackgroundPositionY,
            StyleValue::Renderer(R::BackgroundPositionY(y)),
        ),
    ]
}

/// `background-clip` and `background-attachment` also set the value Div
/// paints a colour with, which needs no image.
pub(crate) fn listed(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    let error = || invalid(shorthand, parts);
    let text = join(parts);
    let first = parts.first().ok_or_else(error)?.text;
    shorthand
        .longhands()
        .iter()
        .map(|&property| {
            let single = matches!(
                property,
                StyleProperty::BackgroundClip | StyleProperty::BackgroundAttachment
            );
            literal(property, if single { first } else { &text })
                .flatten()
                .map(|value| (property, value))
                .ok_or_else(error)
        })
        .collect()
}

/// One property under its CSS name. `background-image` replaces what the
/// typed layer properties hold.
pub(crate) fn images(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    let text = join(parts);
    let value = literal(StyleProperty::BackgroundImages, &text)
        .flatten()
        .ok_or_else(|| invalid(shorthand, parts))?;
    Ok(vec![
        (StyleProperty::BackgroundImages, value),
        initial(StyleProperty::BackgroundLayers),
        initial(StyleProperty::BackgroundLinearGradient),
    ])
}

fn join(parts: &[Part]) -> String {
    let words: Vec<_> = parts.iter().map(|part| part.text).collect();
    words.join(" ")
}

fn invalid(shorthand: Shorthand, parts: &[Part]) -> String {
    let text = join(parts);
    let name = shorthand.css_name();
    format!("invalid literal `{text}` for `{name}`")
}

struct Layer {
    image: Option<CssImage>,
    position: (BackgroundPosition, BackgroundPosition),
    size: BackgroundSize,
    repeat: (BackgroundRepeat, BackgroundRepeat),
    attachment: BackgroundAttachment,
    origin: BackgroundClip,
    clip: BackgroundClip,
    color: Option<StyleValue>,
}

/// `<bg-layer>#`, where only the last layer takes the colour.
pub(crate) fn background(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    use RendererStyleValue as R;
    use StyleProperty as P;
    let groups: Vec<_> = parts.split(|part| part.is(",")).collect();
    let mut layers = Vec::with_capacity(groups.len());
    for (index, group) in groups.iter().enumerate() {
        if group.is_empty() {
            return Err("`background` has an empty layer beside a `,`".into());
        }
        layers.push(Layer::parse(shorthand, group, index + 1 == groups.len())?);
    }
    let last = layers.last_mut().ok_or("`background` has no value")?;
    let color = match last.color.take() {
        Some(value) => (P::BackgroundColor, value),
        None => initial(P::BackgroundColor),
    };
    let (clip, attachment) = (last.clip, last.attachment);
    let mut declarations = vec![
        initial(P::BackgroundLayers),
        initial(P::BackgroundLinearGradient),
        (
            P::BackgroundAttachment,
            StyleValue::Renderer(R::BackgroundAttachment(attachment)),
        ),
        (
            P::BackgroundClip,
            StyleValue::Renderer(R::BackgroundClip(clip)),
        ),
        color,
    ];
    // A colour alone leaves every list at its initial value, which is empty.
    let repeat = (BackgroundRepeat::Repeat, BackgroundRepeat::Repeat);
    let start = (BackgroundPosition::start(), BackgroundPosition::start());
    if layers.iter().all(|layer| {
        layer.image.is_none()
            && layer.position == start
            && layer.size == BackgroundSize::Auto
            && layer.repeat == repeat
            && layer.origin == BackgroundClip::PaddingBox
            && layer.clip == BackgroundClip::BorderBox
            && layer.attachment == BackgroundAttachment::Scroll
    }) {
        declarations.extend(LISTS.map(initial));
        return Ok(declarations);
    }
    let (x, y) = layers.iter().map(|layer| layer.position).unzip();
    declarations.extend(position_longhands(x, y));
    declarations.extend(
        [
            (
                P::BackgroundSizes,
                R::BackgroundSizes(layers.iter().map(|layer| layer.size.clone()).collect()),
            ),
            (
                P::BackgroundRepeats,
                R::BackgroundRepeats(layers.iter().map(|layer| layer.repeat).collect()),
            ),
            (
                P::BackgroundOrigins,
                R::BackgroundOrigins(layers.iter().map(|layer| layer.origin).collect()),
            ),
            (
                P::BackgroundClips,
                R::BackgroundClips(layers.iter().map(|layer| layer.clip).collect()),
            ),
            (
                P::BackgroundAttachments,
                R::BackgroundAttachments(layers.iter().map(|layer| layer.attachment).collect()),
            ),
            (
                P::BackgroundImages,
                R::BackgroundImages(layers.into_iter().map(|layer| layer.image).collect()),
            ),
        ]
        .map(|(property, value)| (property, StyleValue::Renderer(value))),
    );
    Ok(declarations)
}

const LISTS: [StyleProperty; 8] = [
    StyleProperty::BackgroundImages,
    StyleProperty::BackgroundPositionX,
    StyleProperty::BackgroundPositionY,
    StyleProperty::BackgroundSizes,
    StyleProperty::BackgroundRepeats,
    StyleProperty::BackgroundOrigins,
    StyleProperty::BackgroundClips,
    StyleProperty::BackgroundAttachments,
];

/// `mask`: one reference to an SVG mask, or layers without a colour, joined at
/// once because Div has no other `mask-*` longhand.
pub(crate) fn mask(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    let value = |layers, reference| {
        Ok(vec![
            (
                StyleProperty::MaskLayers,
                StyleValue::Renderer(RendererStyleValue::MaskLayers(layers)),
            ),
            (
                StyleProperty::MaskImage,
                StyleValue::Renderer(RendererStyleValue::MaskImage(reference)),
            ),
        ])
    };
    if let [part] = parts {
        // Any other `url()` is an image.
        let reference = crate::SvgReference::parse(part.text).filter(|reference| {
            *reference == crate::SvgReference::None || reference.fragment().is_some()
        });
        if let Some(reference) = reference {
            return value(Vec::new(), reference);
        }
    }
    let groups = comma_list(parts).ok_or_else(|| invalid(shorthand, parts))?;
    let mut layers = Vec::new();
    for group in groups {
        let layer = Layer::parse(shorthand, group, false)?;
        // `none` is a layer that hides nothing.
        let Some(image) = layer.image else { continue };
        layers.push(BackgroundLayer {
            image,
            repeat_x: layer.repeat.0,
            repeat_y: layer.repeat.1,
            position_x: layer.position.0,
            position_y: layer.position.1,
            size: layer.size,
            origin: layer.origin,
            clip: layer.clip,
            attachment: layer.attachment,
        });
    }
    value(layers, crate::SvgReference::None)
}

impl Layer {
    /// `<bg-image> || <bg-position> [ / <bg-size> ]? || <repeat-style> ||
    /// <attachment> || <visual-box> || <bg-clip>`, and the colour in the last
    /// layer.
    fn parse(shorthand: Shorthand, parts: &[Part], last: bool) -> Result<Self, String> {
        let name = shorthand.css_name();
        let mask = matches!(shorthand, Shorthand::Mask | Shorthand::MaskImage);
        // The initial origin of a mask is the border box.
        let start = if mask {
            BackgroundClip::BorderBox
        } else {
            BackgroundClip::PaddingBox
        };
        let mut layer = Self {
            image: None,
            position: (BackgroundPosition::start(), BackgroundPosition::start()),
            size: BackgroundSize::Auto,
            repeat: (BackgroundRepeat::Repeat, BackgroundRepeat::Repeat),
            attachment: BackgroundAttachment::Scroll,
            origin: start,
            clip: BackgroundClip::BorderBox,
            color: None,
        };
        let (mut has_image, mut has_position, mut has_repeat, mut has_attachment) =
            (false, false, false, false);
        // The first box is the origin, and the clip too unless there is a
        // second one. `text` is only ever the clip.
        let mut boxes = 0;
        let mut text = false;
        let mut index = 0;
        while let Some(part) = parts.get(index) {
            let twice = |what: &str| {
                format!(
                    "`{}` in `{name}` is a second value for `{name}-{what}`",
                    part.text
                )
            };
            index += 1;
            if let Some(image) = image(std::slice::from_ref(part)) {
                if std::mem::replace(&mut has_image, true) {
                    return Err(twice("image"));
                }
                layer.image = image;
            } else if is_position(part) {
                if std::mem::replace(&mut has_position, true) {
                    return Err(twice("position"));
                }
                let start = index - 1;
                let length = parts[start..]
                    .iter()
                    .take_while(|part| is_position(part))
                    .count();
                index = start + length;
                layer.position = position(&parts[start..index], true).ok_or_else(|| {
                    format!("`{}` in `{name}` starts no `{name}-position`", part.text)
                })?;
                if parts.get(index).is_some_and(|part| part.is("/")) {
                    let rest = &parts[index + 1..];
                    let length = if rest.len() > 1 && size(&rest[..2]).is_some() {
                        2
                    } else {
                        1
                    };
                    layer.size = rest
                        .get(..length)
                        .and_then(size)
                        .ok_or_else(|| format!("`/` in `{name}` needs a `{name}-size` after it"))?;
                    index += 1 + length;
                }
            } else if let Some(one) = repeat(std::slice::from_ref(part)) {
                if std::mem::replace(&mut has_repeat, true) {
                    return Err(twice("repeat"));
                }
                layer.repeat = one;
                if !part.is("repeat-x") && !part.is("repeat-y") {
                    if let Some(two) = parts.get(index - 1..index + 1).and_then(repeat) {
                        layer.repeat = two;
                        index += 1;
                    }
                }
            } else if let (Some(value), false) = (keyword(part.text, &ATTACHMENTS), mask) {
                if std::mem::replace(&mut has_attachment, true) {
                    return Err(twice("attachment"));
                }
                layer.attachment = value;
            } else if part.is("text") {
                if std::mem::replace(&mut text, true) || boxes > 1 {
                    return Err(twice("clip"));
                }
                layer.clip = BackgroundClip::Text;
            } else if let Some(value) = keyword(part.text, &BOXES) {
                boxes += 1;
                if boxes + usize::from(text) > 2 {
                    return Err(twice("clip"));
                }
                if boxes == 1 {
                    layer.origin = value;
                }
                if !text {
                    layer.clip = value;
                }
            } else {
                if is_url(part) {
                    return Err(format!(
                        "`{}` in `{name}`: Div has no `url()` images in CSS yet",
                        part.text
                    ));
                }
                if mask {
                    return Err(format!("`{}` in `mask` is no part of a layer", part.text));
                }
                let (_, value) = component(shorthand, StyleProperty::BackgroundColor, part)?;
                if !last {
                    return Err(format!(
                        "`{}` in `background`: only the last layer takes a `background-color`",
                        part.text
                    ));
                }
                if layer.color.replace(value).is_some() {
                    return Err(twice("color"));
                }
            }
        }
        Ok(layer)
    }
}

fn is_url(part: &Part) -> bool {
    part.text.to_ascii_lowercase().starts_with("url(")
}

fn is_position(part: &Part) -> bool {
    ["left", "center", "right", "top", "bottom"]
        .iter()
        .any(|keyword| part.is(keyword))
        || crate::value_parts::length_percentage(part.text).is_some()
}

/// The layers of the lists: as many as there are images. A shorter list
/// repeats and a longer one is cut (CSS Backgrounds 3, 2.1).
pub(crate) fn compose(fields: &crate::ComputedStyleFields) -> Vec<BackgroundLayer> {
    fn at<T: Clone>(list: &[T], index: usize, initial: T) -> T {
        list.get(index % list.len().max(1))
            .cloned()
            .unwrap_or(initial)
    }
    fields
        .background_images
        .iter()
        .enumerate()
        .filter_map(|(index, image)| {
            let (repeat_x, repeat_y) = at(
                &fields.background_repeats,
                index,
                (BackgroundRepeat::Repeat, BackgroundRepeat::Repeat),
            );
            Some(BackgroundLayer {
                image: image.clone()?,
                repeat_x,
                repeat_y,
                position_x: at(
                    &fields.background_position_x,
                    index,
                    BackgroundPosition::start(),
                ),
                position_y: at(
                    &fields.background_position_y,
                    index,
                    BackgroundPosition::start(),
                ),
                size: at(&fields.background_sizes, index, BackgroundSize::Auto),
                origin: at(
                    &fields.background_origins,
                    index,
                    BackgroundClip::PaddingBox,
                ),
                clip: at(&fields.background_clips, index, BackgroundClip::BorderBox),
                attachment: at(
                    &fields.background_attachments,
                    index,
                    BackgroundAttachment::Scroll,
                ),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shorthand::parts;

    #[test]
    fn positions_take_up_to_four_values() {
        let read = |text: &str| position(&parts(text), true);
        let px = |value| BackgroundPosition::Length(Length::px(value));
        let percent = BackgroundPosition::Percent;
        assert_eq!(read("top 10px left 5px"), Some((px(5.0), px(10.0))));
        assert_eq!(read("bottom right"), Some((percent(100.0), percent(100.0))));
        assert_eq!(
            read("center right 5px"),
            Some((
                BackgroundPosition::Length(Length::calc_percent_px(100.0, -5.0)),
                percent(50.0)
            ))
        );
        assert_eq!(read("top 10px"), None);
        assert_eq!(read("left left"), None);
    }
}
