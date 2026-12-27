use crate::{
    apply_to_computed, parse_literal, BorderImage, BorderImageLength, BorderImageRepeat, Color,
    ComputedStyle, CssImage, GradientStopPosition, ImageResourceId, LineHeight, LinearGradient,
    LinearGradientStop, StyleProperty, Transform2D, TransformList, TransformMatrix,
    TransformOperation,
};
use div_geometry::{Length, RasterConfiguration};

const VIEWPORT: (f32, f32) = (800.0, 600.0);

fn styled(mut style: ComputedStyle, declarations: &[(&str, &str)]) -> ComputedStyle {
    for (name, value) in declarations {
        let property =
            StyleProperty::from_css_name(name).unwrap_or_else(|| panic!("no property {name}"));
        let value = parse_literal(property, value)
            .unwrap_or_else(|error| panic!("{name}: {value}: {error:?}"));
        apply_to_computed(&mut style, property, &value, VIEWPORT)
            .unwrap_or_else(|error| panic!("{name}: {error:?}"));
    }
    style
}

/// `value` with every `<number>px` in it doubled.
fn doubled(value: &str) -> String {
    let mut out = String::new();
    let mut rest = value;
    while let Some(end) = rest.find("px") {
        let head = &rest[..end];
        let start = head
            .rfind(|c: char| !c.is_ascii_digit() && !matches!(c, '.' | '-'))
            .map_or(0, |index| index + 1);
        out.push_str(&head[..start]);
        let number: f32 = head[start..].parse().expect("a pixel value");
        out.push_str(&format!("{}px", number * 2.0));
        rest = &rest[end + 2..];
    }
    out + rest
}

/// The used style of `declarations` at a zoom of 2 is the computed style of
/// the same declarations with every length doubled.
fn assert_doubles(declarations: &[(&str, &str)]) {
    let twice: Vec<_> = declarations
        .iter()
        .map(|(name, value)| (*name, doubled(value)))
        .collect();
    let twice: Vec<_> = twice
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    let once = styled(ComputedStyle::initial(), declarations);
    let zoomed = once.zoomed(2.0);
    assert!(zoomed != once, "{declarations:?}");
    // The initial line widths and font size are zoomed too.
    let authored = styled(ComputedStyle::initial().zoomed(2.0), &twice);
    assert!(
        authored != ComputedStyle::initial().zoomed(2.0),
        "{declarations:?} has no length"
    );
    assert!(zoomed == authored, "{declarations:?}");
}

#[test]
fn lengths_of_every_box_property_follow_the_zoom() {
    for name in [
        "width",
        "height",
        "min-width",
        "min-height",
        "max-width",
        "max-height",
        "margin-top",
        "margin-right",
        "margin-bottom",
        "margin-left",
        "top",
        "right",
        "bottom",
        "left",
        "padding-top",
        "padding-right",
        "padding-bottom",
        "padding-left",
        "flex-basis",
        "row-gap",
        "column-gap",
        "text-indent",
    ] {
        assert_doubles(&[(name, "7.5px")]);
    }
}

#[test]
fn percentages_and_keywords_stay() {
    let style = styled(
        ComputedStyle::initial(),
        &[
            ("width", "50%"),
            ("height", "auto"),
            ("max-width", "none"),
            ("line-height", "1.5"),
        ],
    );
    let zoomed = style.zoomed(1.25);
    assert_eq!(zoomed.width, style.width);
    assert_eq!(zoomed.height, style.height);
    assert_eq!(zoomed.max_width, style.max_width);
    assert_eq!(zoomed.line_height, style.line_height);
}

#[test]
fn only_the_pixels_of_a_calc_are_zoomed() {
    let mut style = ComputedStyle::initial();
    style.update_derived(|fields| {
        fields.width = Length::calc_percent_px(25.0, 10.0);
        fields.max_height = Length::fit_content_px(40.0);
    });
    let zoomed = style.zoomed(1.5);
    assert_eq!(zoomed.width, Length::calc_percent_px(25.0, 15.0));
    assert_eq!(zoomed.max_height, Length::fit_content_px(60.0));
}

#[test]
fn line_widths_are_whole_device_pixels() {
    let mut style = ComputedStyle::initial();
    style.update_derived(|fields| {
        fields.border_top_width = 1;
        fields.border_right_width = 2;
        fields.border_bottom_width = 3;
        fields.border_left_width = 0;
        fields.outline_width = 5;
        fields.column_rule_width = 1;
    });
    let widths = |zoom: f64| {
        let used = style.zoomed(zoom);
        [
            used.border_top_width,
            used.border_right_width,
            used.border_bottom_width,
            used.border_left_width,
            used.outline_width,
            used.column_rule_width,
        ]
    };
    assert_eq!(widths(1.0), [1, 2, 3, 0, 5, 1]);
    assert_eq!(widths(1.25), [1, 2, 3, 0, 6, 1]);
    assert_eq!(widths(1.5), [1, 3, 4, 0, 7, 1]);
    assert_eq!(widths(2.0), [2, 4, 6, 0, 10, 2]);
    assert_eq!(widths(0.5), [1, 1, 1, 0, 2, 1]);
}

/// The computed line widths of Chromium 147 (`style-fixes-v1`) times the
/// scale. `divui` checks the whole table.
#[test]
fn fractional_line_widths_round_once_in_device_pixels() {
    for (width, zoom, device) in [
        ("0.1px", 2.0, 1),
        ("0.5px", 2.0, 1),
        ("1.2px", 2.0, 2),
        ("1.5px", 2.0, 3),
        ("2.5px", 2.0, 5),
        ("0.8px", 3.0, 2),
        ("0.05em", 3.0, 2),
        ("1.5px", 1.25, 1),
        ("1.9px", 1.25, 2),
        ("3.4px", 1.5, 5),
        ("2.5px", 1.0, 2),
    ] {
        let names = [
            "border-top-width",
            "border-right-width",
            "border-bottom-width",
            "border-left-width",
            "outline-width",
            "column-rule-width",
        ];
        let used = styled(ComputedStyle::initial(), &names.map(|name| (name, width))).zoomed(zoom);
        let widths = [
            used.border_top_width,
            used.border_right_width,
            used.border_bottom_width,
            used.border_left_width,
            used.outline_width,
            used.column_rule_width,
        ];
        assert_eq!(widths, [device; 6], "{width} at {zoom}");
    }
}

#[test]
fn a_typed_border_has_the_width_of_the_same_text() {
    for width in [0.0, 0.5, 1.0, 1.5, 2.5] {
        let mut typed = ComputedStyle::initial();
        let border = crate::StyleValue::Border(crate::Border {
            width,
            style: crate::BorderStyle::Solid,
            color: Color::BLACK,
        });
        apply_to_computed(&mut typed, StyleProperty::Border, &border, VIEWPORT).unwrap();
        let text = styled(
            ComputedStyle::initial(),
            &[("border-top-width", &format!("{width}px"))],
        );
        for zoom in [1.0, 2.0] {
            assert_eq!(
                typed.zoomed(zoom).border_top_width,
                text.zoomed(zoom).border_top_width,
                "{width} at {zoom}"
            );
        }
    }
}

#[test]
fn a_later_whole_width_replaces_a_fraction() {
    let style = styled(
        ComputedStyle::initial(),
        &[("border-top-width", "1.5px"), ("border-top-width", "1px")],
    );
    assert_eq!(style.zoomed(2.0).border_top_width, 2);
}

#[test]
fn a_reference_and_a_typed_clip_or_mask_replace_each_other() {
    let mut style = ComputedStyle::initial();
    style.update_derived(|fields| {
        fields.clip_path_inset = Some([Length::px(1.0); 4]);
        fields.mask_layers = vec![crate::BackgroundLayer::new(CssImage::Raster(
            ImageResourceId(1).into(),
        ))];
    });
    assert!(style.has_clip_path() && style.has_mask());
    let style = styled(style, &[("clip-path", "none"), ("mask-image", "none")]);
    assert!(!style.has_clip_path() && !style.has_mask());
}

#[test]
fn text_lengths_follow_the_zoom() {
    let mut style = ComputedStyle::initial();
    style.update_derived(|fields| {
        fields.font_size = 13.0;
        fields.letter_spacing = 0.5;
        fields.word_spacing = -1.0;
        fields.line_height = LineHeight::Length(20.0);
    });
    let zoomed = style.zoomed(1.25);
    assert_eq!(zoomed.font_size, 16.25);
    assert_eq!(zoomed.letter_spacing, 0.625);
    assert_eq!(zoomed.word_spacing, -1.25);
    assert_eq!(zoomed.line_height, LineHeight::Length(25.0));
}

#[test]
fn a_matrix_keeps_its_linear_part() {
    let mut matrix = [0.0; 16];
    for (index, value) in matrix.iter_mut().enumerate() {
        *value = (index + 1) as f64;
    }
    let mut style = ComputedStyle::initial();
    style.update_derived(|fields| {
        fields.transform = Transform2D {
            a: 0.5,
            b: 0.25,
            c: -0.25,
            d: 0.5,
            e: 10.0,
            f: -4.0,
        };
        fields.transform_matrix = Some(TransformMatrix(matrix));
        fields.native_transform = Some(TransformList(vec![TransformOperation::Matrix(
            fields.transform,
        )]));
    });
    let zoomed = style.zoomed(2.0);
    let expected = Transform2D {
        e: 20.0,
        f: -8.0,
        ..style.transform
    };
    assert_eq!(zoomed.transform, expected);
    assert_eq!(
        zoomed.native_transform,
        Some(TransformList(vec![TransformOperation::Matrix(expected)]))
    );
    // Column-major: the last row (4, 8, 12) divides, the translation column
    // (13, 14, 15) multiplies, and everything else stays.
    assert_eq!(
        zoomed.transform_matrix.expect("a matrix").0,
        [1.0, 2.0, 3.0, 2.0, 5.0, 6.0, 7.0, 4.0, 9.0, 10.0, 11.0, 6.0, 26.0, 28.0, 30.0, 16.0]
    );
}

#[test]
fn a_border_image_keeps_its_slices() {
    let mut style = ComputedStyle::initial();
    style.update_derived(|fields| {
        fields.border_image = Some(BorderImage {
            source: CssImage::Raster(ImageResourceId(1).into()),
            slice: std::array::from_fn(|_| BorderImageLength::Number(3.0)),
            fill: false,
            width: std::array::from_fn(|_| BorderImageLength::Length(Length::px(6.0))),
            outset: std::array::from_fn(|_| BorderImageLength::Number(1.0)),
            repeat_x: BorderImageRepeat::Stretch,
            repeat_y: BorderImageRepeat::Stretch,
        });
    });
    let zoomed = style.zoomed(1.5);
    let image = zoomed.border_image.as_ref().expect("a border image");
    assert_eq!(image.slice[0], BorderImageLength::Number(3.0));
    assert_eq!(image.width[0], BorderImageLength::Length(Length::px(9.0)));
    assert_eq!(image.outset[0], BorderImageLength::Number(1.0));
}

#[test]
fn gradient_stops_follow_the_zoom() {
    let stop = |position| LinearGradientStop {
        color: Color::BLACK,
        position,
    };
    let mut style = ComputedStyle::initial();
    style.update_derived(|fields| {
        fields.background_linear_gradient = Some(LinearGradient {
            angle_degrees: 45.0,
            repeating: true,
            stops: vec![
                stop(GradientStopPosition::Px(4.0)),
                stop(GradientStopPosition::Percent(50.0)),
                stop(GradientStopPosition::Calc {
                    percent: 100.0,
                    px: -2.0,
                }),
            ],
        });
    });
    let zoomed = style.zoomed(1.5);
    let gradient = zoomed.background_linear_gradient.as_ref();
    let gradient = gradient.expect("a gradient");
    assert_eq!(gradient.angle_degrees, 45.0);
    assert_eq!(
        gradient.stops,
        [
            stop(GradientStopPosition::Px(6.0)),
            stop(GradientStopPosition::Percent(50.0)),
            stop(GradientStopPosition::Calc {
                percent: 100.0,
                px: -3.0,
            }),
        ]
    );
}

#[test]
fn a_zoom_of_one_changes_nothing() {
    let mut style = styled(
        ComputedStyle::initial(),
        &[("width", "33.3px"), ("margin-left", "-7px")],
    );
    style.set_raster_context(RasterConfiguration::default(), 1.0);
    assert_eq!(style.zoomed(1.0), style);
}
