//! Literals of the component longhands that had none: sizing, containment,
//! counters, generated content, images, corners and the UI properties, and
//! the shorthands `border-*-radius`, `container`, `contain-intrinsic-size`
//! and the scroll ones.

use div_geometry::Length;

use crate::literals_box::extra_part;
use crate::shorthand::{component, initial, parts, unexpected, Longhands, Part, Shorthand};
use crate::ui_properties::*;
use crate::value_parts::{
    angle, comma_list, function, keyword, length_percentage, non_negative, number_or_percentage,
    pixels, position,
};
use crate::*;

/// The value of a longhand this file owns, or `None` for other properties.
pub(crate) fn literal(property: StyleProperty, input: &str) -> Option<Option<StyleValue>> {
    use RendererStyleValue as R;
    use StyleProperty as P;
    let value = match property {
        P::Width | P::Height | P::MinWidth | P::MinHeight | P::MaxWidth | P::MaxHeight => {
            return sizing(property, input)
        }
        // `auto` is the initial value, which has no typed form.
        P::ZIndex if input == "auto" => {
            return Some(Some(StyleValue::Wide(crate::CssWideKeyword::Initial)))
        }
        P::TextShadow if input != "none" => {
            return Some(text_shadow(input).map(|shadows| {
                StyleValue::Typography(crate::TypographyValue::TextShadows(shadows))
            }))
        }
        P::OverflowClipMargin if input.ends_with(|c: char| !c.is_ascii_digit()) => pixels(input)
            .filter(|margin| *margin >= 0.0)
            .map(R::OverflowClipMargin),
        P::WebkitTapHighlightColor => {
            color(input).map(|color| R::WebkitTapHighlightColor(Some(color.into())))
        }
        P::ListStyleType => {
            return Some(crate::counter_names::list_style_type(input).map(StyleValue::ListStyle))
        }
        P::ShapeOutside => shape_outside(input).map(R::ShapeOutside),
        P::FontSize => {
            if let Some(size) = font_size(input) {
                return Some(Some(size));
            }
            // A size below zero is invalid, and a calculation of one is zero.
            return match crate::property::length(input) {
                Some(LengthValue::Computed(value))
                    if !value.is_calculated() && value.value() < 0.0 =>
                {
                    Some(
                        input
                            .contains('(')
                            .then(|| StyleValue::Length(LengthValue::px(0.0))),
                    )
                }
                _ => None,
            };
        }
        P::BoxShadow => crate::shadow_literal::box_shadow(input).map(R::BoxShadow),
        P::Filter => crate::filter::literal(input).map(R::Filter),
        P::BackdropFilter => crate::filter::literal(input).map(R::BackdropFilter),
        P::ClipPath => crate::SvgReference::parse(input)
            .or_else(|| {
                Some(crate::SvgReference::Shape(crate::clip_path::literal(
                    input,
                )??))
            })
            .map(R::ClipPath),
        P::Translate => translate(input).map(R::Translate),
        P::Rotate => rotate(input).map(R::Rotate),
        P::Scale => scale(input).map(R::Scale),
        P::AspectRatio => aspect_ratio(input).map(R::AspectRatio),
        P::ObjectFit => keyword(
            input,
            &[
                ("fill", ObjectFit::Fill),
                ("contain", ObjectFit::Contain),
                ("cover", ObjectFit::Cover),
                ("none", ObjectFit::None),
                ("scale-down", ObjectFit::ScaleDown),
            ],
        )
        .map(R::ObjectFit),
        P::ObjectPosition => {
            position(&parts(input), false).map(|(x, y)| R::ObjectPosition(ObjectPosition { x, y }))
        }
        P::TransformOrigin => transform_origin(input).map(R::TransformOrigin),
        P::OutlineOffset => {
            // A bare integer is what Div's own components write.
            if let Ok(offset) = input.parse::<i32>() {
                return Some(Some(StyleValue::Integer(offset)));
            }
            return Some(pixels(input).map(|offset| StyleValue::Integer(offset as i32)));
        }
        P::Float => keyword(
            input,
            &[
                ("none", Float::None),
                ("left", Float::Left),
                ("right", Float::Right),
            ],
        )
        .map(R::Float),
        P::Clear => keyword(
            input,
            &[
                ("none", Clear::None),
                ("left", Clear::Left),
                ("right", Clear::Right),
                ("both", Clear::Both),
            ],
        )
        .map(R::Clear),
        P::Resize => keyword(
            input,
            &[
                ("none", Resize::None),
                ("both", Resize::Both),
                ("horizontal", Resize::Horizontal),
                ("vertical", Resize::Vertical),
                ("block", Resize::Block),
                ("inline", Resize::Inline),
            ],
        )
        .map(R::Resize),
        P::TableLayout => keyword(
            input,
            &[("auto", TableLayout::Auto), ("fixed", TableLayout::Fixed)],
        )
        .map(R::TableLayout),
        P::CaptionSide => keyword(
            input,
            &[("top", CaptionSide::Top), ("bottom", CaptionSide::Bottom)],
        )
        .map(R::CaptionSide),
        P::EmptyCells => keyword(
            input,
            &[("show", EmptyCells::Show), ("hide", EmptyCells::Hide)],
        )
        .map(R::EmptyCells),
        P::ContentVisibility => keyword(
            input,
            &[
                ("visible", ContentVisibility::Visible),
                ("auto", ContentVisibility::Auto),
                ("hidden", ContentVisibility::Hidden),
            ],
        )
        .map(R::ContentVisibility),
        P::ContainerType => keyword(
            input,
            &[
                ("normal", ContainerType::Normal),
                ("inline-size", ContainerType::InlineSize),
                ("size", ContainerType::Size),
            ],
        )
        .map(R::ContainerType),
        P::ContainerName => container_name(input).map(R::ContainerName),
        P::Contain => contain(input).map(R::Contain),
        P::ContainIntrinsicWidth => intrinsic_size(input).map(R::ContainIntrinsicWidth),
        P::ContainIntrinsicHeight => intrinsic_size(input).map(R::ContainIntrinsicHeight),
        P::Content => content(input).map(R::Content),
        P::Quotes => quotes(input).map(R::Quotes),
        P::CounterReset => counters(input, 0).map(R::CounterReset),
        P::CounterIncrement => counters(input, 1).map(R::CounterIncrement),
        P::CounterSet => counters(input, 0).map(R::CounterSet),
        P::GridAutoFlow => auto_flow(input).map(R::GridAutoFlow),
        P::GridTemplateAreas => template_areas(input).map(R::GridTemplateAreas),
        P::AnchorName => match input {
            "none" => Some(None),
            _ => crate::anchor_positioning::dashed_names(input).map(|names| Some(names.join(", "))),
        }
        .map(R::AnchorName),
        P::AnchorScope => crate::AnchorScope::parse(input).map(R::AnchorScope),
        P::PositionArea => crate::PositionArea::parse(input).map(R::PositionArea),
        P::PositionTryFallbacks => {
            crate::anchor_positioning::parse_fallbacks(input).map(R::PositionTryFallbacks)
        }
        P::PositionTryOrder => crate::PositionTryOrder::parse(input).map(R::PositionTryOrder),
        P::PositionVisibility => crate::PositionVisibility::parse(input).map(R::PositionVisibility),
        P::PositionAnchor => match input {
            "auto" | "none" => Some(None),
            _ => dashed_name(input).filter(Option::is_some),
        }
        .map(R::PositionAnchor),
        P::WebkitBoxOrient => keyword(
            input,
            &[
                ("horizontal", WebkitBoxOrient::Horizontal),
                ("inline-axis", WebkitBoxOrient::Horizontal),
                ("vertical", WebkitBoxOrient::Vertical),
                ("block-axis", WebkitBoxOrient::Vertical),
            ],
        )
        .map(R::WebkitBoxOrient),
        P::MixBlendMode => BlendMode::from_css(input).map(R::MixBlendMode),
        P::BackgroundBlendModes => {
            crate::mask_literal::blend_modes(input).map(R::BackgroundBlendModes)
        }
        P::Perspective if input == "none" => {
            return Some(Some(StyleValue::Length(LengthValue::Computed(
                Length::none(),
            ))))
        }
        P::Perspective => {
            let length = crate::property::length(input);
            return Some(length.filter(|_| !input.contains('%')).and_then(|value| {
                // Below zero is no perspective.
                let negative = matches!(&value, LengthValue::Computed(value)
                    if value.is_fixed() && value.value() < 0.0);
                (!negative).then_some(StyleValue::Length(value))
            }));
        }
        P::PerspectiveOrigin => transform_origin(input).map(R::PerspectiveOrigin),
        P::TransformStyle => TransformStyle::from_css(input).map(R::TransformStyle),
        P::TransformBox => TransformBox::from_css(input).map(R::TransformBox),
        P::BackfaceVisibility => BackfaceVisibility::from_css(input).map(R::BackfaceVisibility),
        P::FieldSizing => FieldSizing::from_css(input).map(R::FieldSizing),
        P::PrintColorAdjust => PrintColorAdjust::from_css(input).map(R::PrintColorAdjust),
        P::ForcedColorAdjust => ForcedColorAdjust::from_css(input).map(R::ForcedColorAdjust),
        P::Zoom => {
            let zoom = if input == "normal" {
                Some(1.0)
            } else {
                number_or_percentage(input).filter(|zoom| *zoom >= 0.0)
            };
            // Zero stands for `normal`.
            return Some(zoom.map(|zoom| StyleValue::Number(if zoom == 0.0 { 1.0 } else { zoom })));
        }
        P::WebkitTextStrokeColor => {
            color(input).map(|color| R::WebkitTextStrokeColor(color.into()))
        }
        P::WebkitTextStrokeWidth => {
            let named = keyword(input, &[("thin", 1.0), ("medium", 3.0), ("thick", 5.0)]);
            let value = named
                .map(LengthValue::px)
                .or_else(|| crate::property::length(input))
                .filter(|_| !input.contains('%'));
            return Some(value.map(StyleValue::Length));
        }
        P::Isolation => keyword(
            input,
            &[("auto", Isolation::Auto), ("isolate", Isolation::Isolate)],
        )
        .map(R::Isolation),
        P::WillChange => will_change(input).map(R::WillChange),
        P::UserSelect => UserSelect::from_css(input).map(R::UserSelect),
        P::TouchAction => TouchAction::from_css(input).map(R::TouchAction),
        P::Appearance => Appearance::from_css(input).map(R::Appearance),
        P::ColorScheme => ColorScheme::from_css(input).map(R::ColorScheme),
        P::ImageRendering => ImageRendering::from_css(input).map(R::ImageRendering),
        P::CaretColor => auto_color(input).map(R::CaretColor),
        P::AccentColor => auto_color(input).map(R::AccentColor),
        P::ScrollBehavior => keyword(
            input,
            &[
                ("auto", ScrollBehavior::Auto),
                ("smooth", ScrollBehavior::Smooth),
            ],
        )
        .map(R::ScrollBehavior),
        P::OverscrollBehaviorX => OverscrollBehavior::from_css(input).map(R::OverscrollBehaviorX),
        P::OverscrollBehaviorY => OverscrollBehavior::from_css(input).map(R::OverscrollBehaviorY),
        P::GridRowStart => grid_line(input).map(|start| {
            R::GridRow(GridPlacement {
                start,
                ..GridPlacement::default()
            })
        }),
        P::GridRowEnd => grid_line(input).map(|end| {
            R::GridRow(GridPlacement {
                end,
                ..GridPlacement::default()
            })
        }),
        P::GridColumnStart => grid_line(input).map(|start| {
            R::GridColumn(GridPlacement {
                start,
                ..GridPlacement::default()
            })
        }),
        P::GridColumnEnd => grid_line(input).map(|end| {
            R::GridColumn(GridPlacement {
                end,
                ..GridPlacement::default()
            })
        }),
        _ => return None,
    };
    Some(value.map(StyleValue::Renderer))
}

/// Each shadow has two or three lengths and a colour.
fn text_shadow(input: &str) -> Option<crate::TextShadowList> {
    crate::value_parts::each(input, |shadow| {
        let (lengths, color) = crate::shadow_literal::shadow(shadow)?;
        let [offset_x, offset_y, ref blur @ ..] = *lengths else {
            return None;
        };
        Some(crate::TextShadow {
            offset_x,
            offset_y,
            blur_radius: match *blur {
                [] => 0.0,
                [blur] if blur >= 0.0 => blur,
                _ => return None,
            },
            color,
        })
    })
    .map(crate::TextShadowList)
}

/// The shapes and boxes Div's floats have; `ellipse()`, `path()` and a shape
/// beside a box are not read.
fn shape_outside(input: &str) -> Option<crate::ShapeOutside> {
    use crate::{ClipShape, RadialGradientSize, ShapeOutside};
    if let Some(area) = keyword(
        input,
        &[
            ("none", ShapeOutside::None),
            ("margin-box", ShapeOutside::MarginBox),
            ("border-box", ShapeOutside::BorderBox),
            ("padding-box", ShapeOutside::PaddingBox),
            ("content-box", ShapeOutside::ContentBox),
        ],
    ) {
        return Some(area);
    }
    match crate::clip_path::literal(input)?? {
        ClipShape::Inset { offsets, radii } => Some(ShapeOutside::Inset {
            offsets,
            radii: {
                if !radii.iter().all(|(x, y)| x.is_fixed() && y.is_fixed()) {
                    return None;
                }
                radii.map(|(x, y)| (x.value(), y.value()))
            },
        }),
        ClipShape::Circle {
            radius: RadialGradientSize::Explicit(radius, _),
            center: (center_x, center_y),
        } => Some(ShapeOutside::Circle {
            radius,
            center_x,
            center_y,
        }),
        ClipShape::Polygon {
            even_odd: false,
            points,
        } => Some(ShapeOutside::Polygon(points)),
        _ => None,
    }
}

/// A size: a non-negative length-percentage or an intrinsic keyword.
/// A calculation with relative lengths keeps the typed path of
/// [`parse_literal`].
fn sizing(property: StyleProperty, input: &str) -> Option<Option<StyleValue>> {
    let maximum = matches!(property, StyleProperty::MaxWidth | StyleProperty::MaxHeight);
    let keyword = match input {
        "auto" if !maximum => Length::auto(),
        "none" if maximum => Length::none(),
        "min-content" => Length::min_content(),
        "max-content" => Length::max_content(),
        "fit-content" => Length::fit_content(),
        "stretch" | "-webkit-fill-available" => Length::stretch(),
        "auto" | "none" => return Some(None),
        _ => {
            let value = crate::property::length(input)?;
            let LengthValue::Computed(length) = value else {
                // The typed path reads a relative length, which may not be
                // negative either.
                let pixels = value.resolve((100.0, 100.0), 16.0, 16.0).value();
                return (pixels < 0.0).then_some(None);
            };
            return Some(
                crate::value_parts::in_non_negative_range(input, length)
                    .map(|length| StyleValue::Length(LengthValue::Computed(length))),
            );
        }
    };
    Some(Some(StyleValue::Length(LengthValue::Computed(keyword))))
}

/// The absolute and relative size keywords. `medium` is 16px, and Chromium
/// computes the others as in `everyday-css-v1`. Other values are left to
/// [`parse_literal`].
fn font_size(input: &str) -> Option<StyleValue> {
    let size = keyword(
        input,
        &[
            ("xx-small", 9.0),
            ("x-small", 10.0),
            ("small", 13.0),
            ("medium", 16.0),
            ("large", 18.0),
            ("x-large", 24.0),
            ("xx-large", 32.0),
            ("xxx-large", 48.0),
        ],
    )
    .map(LengthValue::px)
    .or_else(|| {
        keyword(
            input,
            &[
                ("larger", LengthValue::percent(120.0)),
                ("smaller", LengthValue::percent(100.0 / 1.2)),
            ],
        )
    })?;
    Some(StyleValue::Length(size))
}

fn auto_color(input: &str) -> Option<Option<StyleColor>> {
    if input == "auto" {
        return Some(None);
    }
    if input.eq_ignore_ascii_case("currentcolor") {
        return Some(Some(StyleColor::CurrentColor));
    }
    crate::property::color(input).map(|color| Some(StyleColor::Resolved(color)))
}

/// `none | <length-percentage> [ <length-percentage> <length>? ]?`
fn translate(input: &str) -> Option<Option<Translate>> {
    if input == "none" {
        return Some(None);
    }
    let parts = parts(input);
    let (x, y, z) = match parts.as_slice() {
        [x] => (length_percentage(x.text)?, Length::zero(), 0.0),
        [x, y] => (length_percentage(x.text)?, length_percentage(y.text)?, 0.0),
        [x, y, z] => (
            length_percentage(x.text)?,
            length_percentage(y.text)?,
            pixels(z.text)?,
        ),
        _ => return None,
    };
    Some(Some(Translate { x, y, z }))
}

/// `none | <angle> | [ x | y | z | <number>{3} ] && <angle>`
fn rotate(input: &str) -> Option<Option<Rotate>> {
    if input == "none" {
        return Some(None);
    }
    let parts = parts(input);
    let (axis, degrees) = match parts.as_slice() {
        [only] => (&[][..], angle(only.text)?),
        [first, rest @ ..] if angle(first.text).is_some() => (rest, angle(first.text)?),
        [rest @ .., last] => (rest, angle(last.text)?),
        [] => return None,
    };
    let axis = match axis {
        [] => [0.0, 0.0, 1.0],
        [name] => keyword(
            name.text,
            &[
                ("x", [1.0, 0.0, 0.0]),
                ("y", [0.0, 1.0, 0.0]),
                ("z", [0.0, 0.0, 1.0]),
            ],
        )?,
        [x, y, z] => {
            let number = |part: &Part| crate::literals_box::number(part.text);
            [number(x)?, number(y)?, number(z)?]
        }
        _ => return None,
    };
    Some(Some(Rotate { axis, degrees }))
}

/// `none | [ <number> | <percentage> ]{1,3}`
fn scale(input: &str) -> Option<Option<Scale>> {
    if input == "none" {
        return Some(None);
    }
    let factors = parts(input)
        .iter()
        .map(|part| number_or_percentage(part.text))
        .collect::<Option<Vec<_>>>()?;
    Some(Some(match *factors.as_slice() {
        [both] => Scale([both, both, 1.0]),
        [x, y] => Scale([x, y, 1.0]),
        [x, y, z] => Scale([x, y, z]),
        _ => return None,
    }))
}

/// `auto || <ratio>`
fn aspect_ratio(input: &str) -> Option<Option<AspectRatio>> {
    let mut parts = parts(input);
    let before = parts.len();
    if parts.first()?.is("auto") {
        parts.remove(0);
    } else if parts.last()?.is("auto") {
        parts.pop();
    }
    let auto_flag = parts.len() != before;
    let number = |part: &Part| crate::literals_box::number(part.text).filter(|value| *value >= 0.0);
    let ratio = match parts.as_slice() {
        [] if auto_flag => return Some(None),
        [width] => (number(width)?, 1.0),
        [width, slash, height] if slash.is("/") => (number(width)?, number(height)?),
        _ => return None,
    };
    Some(Some(AspectRatio { ratio, auto_flag }))
}

/// `[ left | center | right | top | bottom | <length-percentage> ]` once or
/// twice, and a depth that a flat page does not show.
fn transform_origin(input: &str) -> Option<(Length, Length)> {
    let mut parts = parts(input);
    if parts.len() == 3 {
        pixels(parts.pop()?.text)?;
    }
    let length = |position| match position {
        BackgroundPosition::Percent(percent) => Some(Length::percent(percent)),
        BackgroundPosition::Length(length) => Some(length),
        BackgroundPosition::Edge { .. } => None,
    };
    let (x, y) = position(&parts, false).filter(|_| parts.len() < 3)?;
    Some((length(x)?, length(y)?))
}

fn custom_ident(part: &Part) -> Option<String> {
    let reserved = part.is("default") || CssWideKeyword::from_css(part.text).is_some();
    (part.is_ident() && !reserved).then(|| part.decoded())
}

/// The legacy page break shorthands (CSS Fragmentation 3, section 3.4), each
/// of one `break-*` property: `always` is `page`, and the rest keep their name.
pub(crate) fn page_break(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    let property = shorthand.longhands()[0];
    let text = match parts {
        [part] if part.is("always") && property != StyleProperty::BreakInside => "page",
        [part] if part.is("auto") || part.is("avoid") => part.text,
        [part]
            if (part.is("left") || part.is("right")) && property != StyleProperty::BreakInside =>
        {
            part.text
        }
        _ => return Err(format!("`{}` has another keyword", shorthand.css_name())),
    };
    Ok(vec![(property, parse_value(property, text)?)])
}

fn container_name(input: &str) -> Option<Vec<String>> {
    if input == "none" {
        return Some(Vec::new());
    }
    let parts = parts(input);
    let excluded = |part: &Part| {
        ["none", "and", "or", "not"]
            .iter()
            .any(|word| part.is(word))
    };
    if parts.is_empty() || parts.iter().any(excluded) {
        return None;
    }
    parts.iter().map(custom_ident).collect()
}

fn contain(input: &str) -> Option<Containment> {
    if let Some(all) = keyword(
        input,
        &[
            ("none", Containment::NONE),
            ("strict", Containment::STRICT),
            ("content", Containment::CONTENT),
        ],
    ) {
        return Some(all);
    }
    let mut result = Containment::NONE;
    for word in input.split_ascii_whitespace() {
        let value = keyword(
            word,
            &[
                ("size", Containment::SIZE),
                ("inline-size", Containment::INLINE_SIZE),
                ("layout", Containment::LAYOUT),
                ("style", Containment::STYLE),
                ("paint", Containment::PAINT),
            ],
        )?;
        if result.contains(value) {
            return None;
        }
        result |= value;
    }
    let both = result.contains(Containment::SIZE) && result.contains(Containment::INLINE_SIZE);
    (result != Containment::NONE && !both).then_some(result)
}

/// `auto? [ none | <length [0,∞]> ]`
fn intrinsic_size(input: &str) -> Option<ContainIntrinsicLength> {
    let parts = parts(input);
    let (auto, size) = match parts.as_slice() {
        [auto, size] if auto.is("auto") => (true, size),
        [size] => (false, size),
        _ => return None,
    };
    let fallback = if size.is("none") {
        None
    } else {
        Some(Length::px(
            pixels(size.text).filter(|pixels| *pixels >= 0.0)?,
        ))
    };
    Some(ContainIntrinsicLength { auto, fallback })
}

fn counter_style(part: &Part) -> Option<CounterStyle> {
    keyword(
        part.text,
        &[
            ("decimal", CounterStyle::Decimal),
            ("decimal-leading-zero", CounterStyle::DecimalLeadingZero),
            ("lower-alpha", CounterStyle::LowerAlpha),
            ("lower-latin", CounterStyle::LowerAlpha),
            ("upper-alpha", CounterStyle::UpperAlpha),
            ("upper-latin", CounterStyle::UpperAlpha),
            ("lower-roman", CounterStyle::LowerRoman),
            ("upper-roman", CounterStyle::UpperRoman),
        ],
    )
}

/// `none | normal | [ <string> | <counter> | <quote> | attr() ]+`, with an
/// alternative text that Div does not read.
fn content(input: &str) -> Option<Option<Vec<GeneratedContentItem>>> {
    if input == "normal" {
        return Some(None);
    }
    if input == "none" {
        return Some(Some(Vec::new()));
    }
    let mut all = parts(input);
    if let Some(slash) = all.iter().position(|part| part.is("/")) {
        if !all[slash + 1..].iter().all(Part::is_string) || slash + 1 == all.len() {
            return None;
        }
        all.truncate(slash);
    }
    if all.is_empty() {
        return None;
    }
    let items = all.iter().map(|part| {
        if part.is_string() {
            return Some(GeneratedContentItem::String(part.decoded()));
        }
        if let Some(quote) = keyword(
            part.text,
            &[
                ("open-quote", GeneratedContentItem::OpenQuote),
                ("close-quote", GeneratedContentItem::CloseQuote),
                ("no-open-quote", GeneratedContentItem::NoOpenQuote),
                ("no-close-quote", GeneratedContentItem::NoCloseQuote),
            ],
        ) {
            return Some(quote);
        }
        let (name, body) = function(part.text)?;
        let arguments = parts(body);
        let arguments = comma_list(&arguments)?;
        let style = |index: usize| match arguments.get(index) {
            None => Some(CounterStyle::Decimal),
            Some([part]) => counter_style(part),
            Some(_) => None,
        };
        let [name_part] = arguments[0] else {
            return None;
        };
        match (name.as_str(), arguments.len()) {
            ("attr", 1) if name_part.is_ident() => {
                Some(GeneratedContentItem::Attribute(name_part.decoded()))
            }
            ("counter", 1 | 2) => Some(GeneratedContentItem::Counter {
                name: custom_ident(name_part)?,
                style: style(1)?,
            }),
            ("counters", 2 | 3) => {
                let [separator] = arguments[1] else {
                    return None;
                };
                Some(GeneratedContentItem::Counters {
                    name: custom_ident(name_part)?,
                    separator: separator.is_string().then(|| separator.decoded())?,
                    style: style(2)?,
                })
            }
            _ => None,
        }
    });
    let mut joined: Vec<GeneratedContentItem> = Vec::with_capacity(all.len());
    for item in items {
        match (joined.last_mut(), item?) {
            // Strings next to each other are one text.
            (Some(GeneratedContentItem::String(text)), GeneratedContentItem::String(more)) => {
                text.push_str(&more);
            }
            (_, item) => joined.push(item),
        }
    }
    Some(Some(joined))
}

/// `none | [ <string> <string> ]+`. `auto` is the initial value.
fn quotes(input: &str) -> Option<Vec<QuotePair>> {
    match input {
        "none" => return Some(Vec::new()),
        "auto" => return Some(ComputedStyle::initial().fields.quotes.clone()),
        _ => {}
    }
    let parts = parts(input);
    if parts.is_empty() || parts.len() % 2 != 0 || !parts.iter().all(Part::is_string) {
        return None;
    }
    Some(
        parts
            .chunks(2)
            .map(|pair| QuotePair {
                open: pair[0].decoded(),
                close: pair[1].decoded(),
            })
            .collect(),
    )
}

/// `none | [ <counter-name> <integer>? ]+`
fn counters(input: &str, default: i32) -> Option<Vec<CounterOperation>> {
    if input == "none" {
        return Some(Vec::new());
    }
    let mut operations: Vec<CounterOperation> = Vec::new();
    let mut named = false;
    for part in parts(input) {
        if let Some(value) = crate::literals_misc::integer(part.text) {
            if !std::mem::replace(&mut named, false) {
                return None;
            }
            operations.last_mut()?.value = value;
        } else {
            let name = custom_ident(&part).filter(|_| !part.is("none"))?;
            operations.push(CounterOperation {
                name,
                value: default,
            });
            named = true;
        }
    }
    (!operations.is_empty()).then_some(operations)
}

/// `[ row | column ] || dense`
pub(crate) fn auto_flow(input: &str) -> Option<GridAutoFlow> {
    let mut direction = None;
    let mut dense = false;
    for word in input.split_ascii_whitespace() {
        if word.eq_ignore_ascii_case("dense") {
            if std::mem::replace(&mut dense, true) {
                return None;
            }
        } else {
            let value = keyword(
                word,
                &[
                    ("row", GridAutoFlowDirection::Row),
                    ("column", GridAutoFlowDirection::Column),
                ],
            )?;
            if direction.replace(value).is_some() {
                return None;
            }
        }
    }
    (dense || direction.is_some()).then(|| GridAutoFlow {
        direction: direction.unwrap_or_default(),
        dense,
    })
}

/// `none | <string>+`: a row for each string. Every named area is a
/// rectangle (CSS Grid 2, 7.3).
fn template_areas(input: &str) -> Option<GridTemplateAreas> {
    if input == "none" {
        return Some(GridTemplateAreas::default());
    }
    let parts = parts(input);
    if parts.is_empty() || !parts.iter().all(Part::is_string) {
        return None;
    }
    areas(&parts.iter().map(Part::decoded).collect::<Vec<_>>())
}

pub(crate) fn areas(rows: &[String]) -> Option<GridTemplateAreas> {
    let rows = rows
        .iter()
        .map(|row| {
            row.split_ascii_whitespace()
                .map(|cell| {
                    let valid = cell.chars().all(|character| {
                        character.is_alphanumeric()
                            || matches!(character, '-' | '_')
                            || !character.is_ascii()
                    });
                    if cell.bytes().all(|byte| byte == b'.') {
                        Some(None)
                    } else {
                        valid.then(|| Some(cell.to_owned()))
                    }
                })
                .collect::<Option<Vec<_>>>()
        })
        .collect::<Option<Vec<_>>>()?;
    let width = rows.first()?.len();
    if width == 0 || rows.iter().any(|row| row.len() != width) {
        return None;
    }
    let mut names: Vec<&String> = rows.iter().flatten().flatten().collect();
    names.sort();
    names.dedup();
    for name in names {
        let is = |row: usize, column: usize| rows[row][column].as_ref() == Some(name);
        let cells: Vec<(usize, usize)> = (0..rows.len())
            .flat_map(|row| (0..width).map(move |column| (row, column)))
            .filter(|(row, column)| is(*row, *column))
            .collect();
        let bounds = |values: Vec<usize>| {
            let first = values.iter().min().copied().unwrap_or(0);
            let last = values.iter().max().copied().unwrap_or(0);
            last - first + 1
        };
        let height = bounds(cells.iter().map(|cell| cell.0).collect());
        let width = bounds(cells.iter().map(|cell| cell.1).collect());
        if height * width != cells.len() {
            return None;
        }
    }
    Some(GridTemplateAreas { rows })
}

/// `position-try`: the order, unless it is `normal`, and the fallbacks.
pub(crate) fn position_try(_shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    let ordered = parts
        .first()
        .is_some_and(|part| crate::PositionTryOrder::parse(part.text).is_some());
    let (order, fallbacks) = match parts {
        [order, rest @ ..] if ordered => (order.text, rest),
        parts => ("normal", parts),
    };
    let mut text = String::new();
    for part in fallbacks {
        if !text.is_empty() && !part.is(",") {
            text.push(' ');
        }
        text.push_str(part.text);
    }
    Ok(vec![
        (
            StyleProperty::PositionTryOrder,
            parse_value(StyleProperty::PositionTryOrder, order)?,
        ),
        (
            StyleProperty::PositionTryFallbacks,
            parse_value(StyleProperty::PositionTryFallbacks, &text)?,
        ),
    ])
}

fn dashed_name(input: &str) -> Option<Option<String>> {
    if input == "none" {
        return Some(None);
    }
    match parts(input).as_slice() {
        [part] if part.is_ident() && part.text.starts_with("--") => Some(Some(part.decoded())),
        _ => None,
    }
}

/// `auto | <animateable-feature>#`
fn will_change(input: &str) -> Option<Vec<String>> {
    if input == "auto" {
        return Some(Vec::new());
    }
    crate::value_parts::each(input, |parts| match parts {
        [part] if !part.is("auto") && !part.is("none") && !part.is("all") => {
            custom_ident(part).map(|name| name.to_ascii_lowercase())
        }
        _ => None,
    })
}

fn grid_line(input: &str) -> Option<GridLine> {
    crate::literals_misc::grid_line(&parts(input))
}

/// `border-top-left-radius` and its siblings: a horizontal and a vertical
/// radius, or one for both.
pub(crate) fn corner(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    let [x, y] = shorthand.longhands() else {
        return Err(unexpected(shorthand, &parts[0], shorthand.longhands()));
    };
    if let Some(extra) = parts.get(2) {
        return Err(extra_part(shorthand, extra, 2));
    }
    Ok(vec![
        component(shorthand, *x, &parts[0])?,
        component(shorthand, *y, parts.last().unwrap_or(&parts[0]))?,
    ])
}

/// `<container-name> [ / <container-type> ]?`
pub(crate) fn container(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    let slash = parts.iter().position(|part| part.is("/"));
    let names: Vec<_> = parts[..slash.unwrap_or(parts.len())]
        .iter()
        .map(|part| part.text)
        .collect();
    let name = parse_value(StyleProperty::ContainerName, &names.join(" "))?;
    let kind = match slash.map(|slash| &parts[slash + 1..]) {
        None => initial(StyleProperty::ContainerType),
        Some([kind]) => component(shorthand, StyleProperty::ContainerType, kind)?,
        Some(_) => return Err("`/` in `container` needs one `container-type` after it".into()),
    };
    Ok(vec![(StyleProperty::ContainerName, name), kind])
}

/// `[ auto? [ none | <length> ] ]{1,2}`
pub(crate) fn contain_intrinsic_size(
    shorthand: Shorthand,
    parts: &[Part],
) -> Result<Longhands, String> {
    let mut sizes = Vec::new();
    let mut index = 0;
    while index < parts.len() {
        let length = if parts[index].is("auto") { 2 } else { 1 };
        let words: Vec<_> = parts[index..(index + length).min(parts.len())]
            .iter()
            .map(|part| part.text)
            .collect();
        sizes.push(words.join(" "));
        index += length;
    }
    let (width, height) = match sizes.as_slice() {
        [both] => (both, both),
        [width, height] => (width, height),
        _ => return Err(extra_part(shorthand, &parts[parts.len() - 1], 2)),
    };
    Ok(vec![
        (
            StyleProperty::ContainIntrinsicWidth,
            parse_value(StyleProperty::ContainIntrinsicWidth, width)?,
        ),
        (
            StyleProperty::ContainIntrinsicHeight,
            parse_value(StyleProperty::ContainIntrinsicHeight, height)?,
        ),
    ])
}

/// `none | [ x | y | block | inline | both ] [ mandatory | proximity ]?`
pub(crate) fn scroll_snap_type(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    if let Some(extra) = parts.get(2) {
        return Err(extra_part(shorthand, extra, 2));
    }
    let strictness = match parts.get(1) {
        None if parts[0].is("none") => {
            crate::shorthand::initial(StyleProperty::ScrollSnapStrictness)
        }
        Some(part) => component(shorthand, StyleProperty::ScrollSnapStrictness, part)?,
        None => (
            StyleProperty::ScrollSnapStrictness,
            StyleValue::Renderer(RendererStyleValue::ScrollSnapStrictness(
                ScrollSnapStrictness::Proximity,
            )),
        ),
    };
    Ok(vec![
        component(shorthand, StyleProperty::ScrollSnapAxis, &parts[0])?,
        strictness,
    ])
}

/// `auto | <color>{2}`: the thumb, then the track.
pub(crate) fn scrollbar_color(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    let (thumb, track) = match parts {
        [auto] if auto.is("auto") => (auto, auto),
        [thumb, track] if !thumb.is("auto") && !track.is("auto") => (thumb, track),
        _ => return Err("`scrollbar-color` takes `auto` or two colours".into()),
    };
    Ok(vec![
        component(shorthand, StyleProperty::ScrollbarThumbColor, thumb)?,
        component(shorthand, StyleProperty::ScrollbarTrackColor, track)?,
    ])
}

/// `none | <source> || <slice> [ / <width> [ / <outset> ]? ]? || <repeat>`
/// with a gradient as its source.
pub(crate) fn border_image(shorthand: Shorthand, all: &[Part]) -> Result<Longhands, String> {
    let error = |part: &Part| format!("`{}` in `border-image` is no part of it", part.text);
    let none = || vec![initial(StyleProperty::BorderImage)];
    let mut source = None;
    let mut fill = false;
    let mut groups: Vec<Vec<BorderImageLength>> = vec![Vec::new()];
    let mut repeats = Vec::new();
    for part in all {
        if part.is("none") && all.len() == 1 {
            return Ok(none());
        }
        let repeat = keyword(
            part.text,
            &[
                ("stretch", BorderImageRepeat::Stretch),
                ("repeat", BorderImageRepeat::Repeat),
                ("round", BorderImageRepeat::Round),
                ("space", BorderImageRepeat::Space),
            ],
        );
        if part.is("/") {
            groups.push(Vec::new());
        } else if part.is("fill") {
            fill = true;
        } else if let Some(repeat) = repeat {
            repeats.push(repeat);
        } else if let Some(image) = crate::gradient_literal::image(part.text) {
            if source.replace(image).is_some() {
                return Err(error(part));
            }
        } else {
            let value = if part.is("auto") && groups.len() == 2 {
                BorderImageLength::Auto
            } else if let Some(number) = crate::literals_box::number(part.text) {
                BorderImageLength::Number(number)
            } else {
                BorderImageLength::Length(non_negative(part.text).ok_or_else(|| error(part))?)
            };
            groups.last_mut().expect("never empty").push(value);
        }
    }
    if groups.len() > 3 || repeats.len() > 2 {
        return Err("`border-image` has too many parts".into());
    }
    let sides = |index: usize, initial: BorderImageLength| {
        let values = groups.get(index).map_or(&[][..], Vec::as_slice);
        let [top, right, bottom, left] = match values {
            [] => return Some([initial.clone(), initial.clone(), initial.clone(), initial]),
            [all] => [all, all, all, all],
            [block, inline] => [block, inline, block, inline],
            [top, inline, bottom] => [top, inline, bottom, inline],
            [top, right, bottom, left] => [top, right, bottom, left],
            _ => return None,
        };
        Some([top.clone(), right.clone(), bottom.clone(), left.clone()])
    };
    let many = || "a part of `border-image` takes at most four values".to_owned();
    let slice = sides(0, BorderImageLength::Length(Length::percent(100.0))).ok_or_else(many)?;
    let width = sides(1, BorderImageLength::Number(1.0)).ok_or_else(many)?;
    let outset = sides(2, BorderImageLength::Number(0.0)).ok_or_else(many)?;
    let Some(source) = source else {
        let _ = shorthand;
        return Ok(none());
    };
    let repeat_x = repeats
        .first()
        .copied()
        .unwrap_or(BorderImageRepeat::Stretch);
    Ok(vec![(
        StyleProperty::BorderImage,
        StyleValue::Renderer(RendererStyleValue::BorderImage(Some(BorderImage {
            source,
            slice,
            fill,
            width,
            outset,
            repeat_x,
            repeat_y: repeats.get(1).copied().unwrap_or(repeat_x),
        }))),
    )])
}

/// `<visual-box> || <length [0,∞]>`
pub(crate) fn overflow_clip_margin(
    shorthand: Shorthand,
    parts: &[Part],
) -> Result<Longhands, String> {
    let mut margin = None;
    let mut area = None;
    for part in parts {
        let found = keyword(
            part.text,
            &[
                ("border-box", crate::OverflowClipBox::BorderBox),
                ("padding-box", crate::OverflowClipBox::PaddingBox),
                ("content-box", crate::OverflowClipBox::ContentBox),
            ],
        );
        // Chromium takes no unitless zero here.
        let length = pixels(part.text).filter(|_| part.text != "0");
        match (found, length) {
            (Some(found), _) if area.is_none() => area = Some(found),
            (None, Some(length)) if margin.is_none() && length >= 0.0 => margin = Some(length),
            _ => {
                return Err(crate::shorthand::unexpected(
                    shorthand,
                    part,
                    shorthand.longhands(),
                ))
            }
        }
    }
    Ok(vec![
        (
            StyleProperty::OverflowClipMargin,
            StyleValue::Renderer(RendererStyleValue::OverflowClipMargin(
                margin.unwrap_or(0.0),
            )),
        ),
        (
            StyleProperty::OverflowClipBox,
            StyleValue::Renderer(RendererStyleValue::OverflowClipBox(
                area.unwrap_or(crate::OverflowClipBox::PaddingBox),
            )),
        ),
    ])
}
