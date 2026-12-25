//! The `background` shorthand.
//!
//! Div has properties for the colour, the attachment, the clip and whole image
//! layers. An image has no literal yet, so a value with one is an error that
//! says so. Without an image, `background-position`, `-size`, `-repeat` and
//! `-origin` have no effect: their parts are checked, and no declaration comes
//! of them.

use crate::literals_box::{length_percentage, non_negative};
use crate::shorthand::{component, initial, repeated, Longhands, Part, Shorthand};
use crate::{BackgroundAttachment, BackgroundClip, RendererStyleValue, StyleProperty, StyleValue};

/// `<bg-layer>#`, where only the last layer takes the colour.
///
/// Div paints the colour with one attachment and one clip, the last layer's.
pub(crate) fn background(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    use StyleProperty as P;
    let mut declarations = vec![
        initial(P::BackgroundLayers),
        initial(P::BackgroundLinearGradient),
    ];
    let mut layers = parts.split(|part| part.is(",")).peekable();
    while let Some(layer) = layers.next() {
        if layer.is_empty() {
            return Err("`background` has an empty layer beside a `,`".into());
        }
        let last = layers.peek().is_none();
        let Layer {
            attachment,
            clip,
            color,
        } = Layer::parse(shorthand, layer, last)?;
        if last {
            declarations.push(match attachment {
                Some(value) => (
                    P::BackgroundAttachment,
                    StyleValue::Renderer(RendererStyleValue::BackgroundAttachment(value)),
                ),
                None => initial(P::BackgroundAttachment),
            });
            declarations.push(match clip {
                Some(value) => (
                    P::BackgroundClip,
                    StyleValue::Renderer(RendererStyleValue::BackgroundClip(value)),
                ),
                None => initial(P::BackgroundClip),
            });
            declarations.push(match color {
                Some(value) => (P::BackgroundColor, value),
                None => initial(P::BackgroundColor),
            });
        }
    }
    Ok(declarations)
}

#[derive(Default)]
struct Layer {
    attachment: Option<BackgroundAttachment>,
    clip: Option<BackgroundClip>,
    color: Option<StyleValue>,
}

impl Layer {
    /// `<bg-image> || <bg-position> [ / <bg-size> ]? || <repeat-style> ||
    /// <attachment> || <visual-box> || <bg-clip>`, and the colour in the last
    /// layer.
    fn parse(shorthand: Shorthand, parts: &[Part], last: bool) -> Result<Self, String> {
        use StyleProperty as P;
        let mut layer = Self::default();
        let (mut image, mut position, mut repeat) = (false, false, false);
        // The first box is the origin, and the clip too unless there is a
        // second one. `text` is only ever the clip.
        let mut boxes = 0;
        let mut text = false;
        let mut index = 0;
        while let Some(part) = parts.get(index) {
            let twice = |what: &str| {
                Err(format!(
                    "`{}` in `background` is a second value for `{what}`",
                    part.text
                ))
            };
            index += 1;
            if part.is("none") {
                if std::mem::replace(&mut image, true) {
                    return twice("background-image");
                }
            } else if is_image(part) {
                return Err(format!(
                    "`{}` in `background`: Div has no `background-image` yet",
                    part.text
                ));
            } else if is_position(part) {
                if std::mem::replace(&mut position, true) {
                    return twice("background-position");
                }
                let start = index - 1;
                let length = parts[start..]
                    .iter()
                    .take_while(|part| is_position(part))
                    .count();
                if !valid_position(&parts[start..start + length]) {
                    return Err(format!(
                        "`{}` in `background` starts no `background-position`",
                        part.text
                    ));
                }
                index = start + length;
                if parts.get(index).is_some_and(|part| part.is("/")) {
                    index += 1 + size_length(&parts[index + 1..])?;
                }
            } else if let Some(axes) = repeat_axes(part) {
                if std::mem::replace(&mut repeat, true) {
                    return twice("background-repeat");
                }
                if axes == 1 && parts.get(index).and_then(repeat_axes) == Some(1) {
                    index += 1;
                }
            } else if let Some(value) = attachment(part) {
                if layer.attachment.replace(value).is_some() {
                    return Err(repeated(shorthand, part, P::BackgroundAttachment));
                }
            } else if part.is("text") {
                if std::mem::replace(&mut text, true) || boxes > 1 {
                    return Err(repeated(shorthand, part, P::BackgroundClip));
                }
                layer.clip = Some(BackgroundClip::Text);
            } else if let Some(value) = visual_box(part) {
                boxes += 1;
                if boxes + usize::from(text) > 2 {
                    return Err(repeated(shorthand, part, P::BackgroundClip));
                }
                if !text {
                    layer.clip = Some(value);
                }
            } else {
                let (_, value) = component(shorthand, P::BackgroundColor, part)?;
                if !last {
                    return Err(format!(
                        "`{}` in `background`: only the last layer takes a `background-color`",
                        part.text
                    ));
                }
                if layer.color.replace(value).is_some() {
                    return Err(repeated(shorthand, part, P::BackgroundColor));
                }
            }
        }
        Ok(layer)
    }
}

/// An image function: `url()`, a gradient, and those Chrome reads too.
fn is_image(part: &Part) -> bool {
    let Some((name, _)) = part.text.split_once('(') else {
        return false;
    };
    let name = name.to_ascii_lowercase();
    let name = name.strip_prefix("-webkit-").unwrap_or(&name);
    name.ends_with("-gradient") || matches!(name, "url" | "image-set" | "cross-fade")
}

fn is_position(part: &Part) -> bool {
    ["left", "center", "right", "top", "bottom"]
        .iter()
        .any(|keyword| part.is(keyword))
        || length_percentage(&part.text.to_ascii_lowercase()).is_some()
}

/// `<bg-position>` of CSS Backgrounds 3: one or two values, or two edges with
/// at least one offset between them.
fn valid_position(parts: &[Part]) -> bool {
    let horizontal = |part: &Part| part.is("left") || part.is("right");
    let vertical = |part: &Part| part.is("top") || part.is("bottom");
    let center = |part: &Part| part.is("center");
    let offset = |part: &Part| !horizontal(part) && !vertical(part) && !center(part);
    match parts {
        [_] => true,
        [first, second] => {
            !vertical(first) && !horizontal(second)
                || !horizontal(first) && !offset(first) && !vertical(second) && !offset(second)
        }
        [_, _, _] | [_, _, _, _] => {
            // Each axis is an edge with an optional offset, or `center`.
            let first = 1 + usize::from(offset(&parts[1]));
            let (one, two) = parts.split_at(first);
            let axis = |axis: &[Part]| match axis {
                [edge] => !offset(edge),
                [edge, length] => (horizontal(edge) || vertical(edge)) && offset(length),
                _ => false,
            };
            axis(one)
                && axis(two)
                && !(horizontal(&one[0]) && horizontal(&two[0]))
                && !(vertical(&one[0]) && vertical(&two[0]))
        }
        _ => false,
    }
}

/// How many parts the `<bg-size>` after a `/` takes.
fn size_length(parts: &[Part]) -> Result<usize, String> {
    let Some(first) = parts.first() else {
        return Err("`/` in `background` needs a `background-size`".into());
    };
    if first.is("cover") || first.is("contain") {
        return Ok(1);
    }
    let length = parts
        .iter()
        .take(2)
        .take_while(|part| {
            part.is("auto") || non_negative(&part.text.to_ascii_lowercase()).is_some()
        })
        .count();
    if length == 0 {
        return Err(format!(
            "`{}` in `background` is not a value for `background-size`",
            first.text
        ));
    }
    Ok(length)
}

/// How many axes a `<repeat-style>` keyword sets.
fn repeat_axes(part: &Part) -> Option<usize> {
    if part.is("repeat-x") || part.is("repeat-y") {
        return Some(2);
    }
    ["repeat", "space", "round", "no-repeat"]
        .iter()
        .any(|keyword| part.is(keyword))
        .then_some(1)
}

fn attachment(part: &Part) -> Option<BackgroundAttachment> {
    [
        ("scroll", BackgroundAttachment::Scroll),
        ("fixed", BackgroundAttachment::Fixed),
        ("local", BackgroundAttachment::Local),
    ]
    .into_iter()
    .find_map(|(keyword, value)| part.is(keyword).then_some(value))
}

fn visual_box(part: &Part) -> Option<BackgroundClip> {
    [
        ("border-box", BackgroundClip::BorderBox),
        ("padding-box", BackgroundClip::PaddingBox),
        ("content-box", BackgroundClip::ContentBox),
    ]
    .into_iter()
    .find_map(|(keyword, value)| part.is(keyword).then_some(value))
}
