//! `fillStyle` / `strokeStyle` strings and expected pixels from WPT pages in
//! `html/canvas/element/fill-and-stroke-styles/` (web-platform-tests as
//! pinned at Chromium 09d377d9): set `#f00`, then the string, fill the
//! canvas and read one pixel back. The pages are
//! `2d.fillStyle.parse.<name>.html` for these names: `css-color-4-hsl-1`,
//! `-2`, `-4`, `-6` and `-9`, `hsl-4`, `hsl-clamp-negative-saturation`,
//! `hsla-1`, `hsla-clamp-alpha-2`, `rgb-eof` and `rgba-solid-3`. The case
//! `hsl(0, 0% 0%)` is from `css/css-color/parsing/color-invalid-hsl.html`.

use super::CanvasRenderingContext2D;

fn fill_pixel(style: &str) -> [u8; 4] {
    let mut ctx = CanvasRenderingContext2D::new(100, 50).expect("canvas");
    ctx.set_fill_style("#f00");
    ctx.set_fill_style(style);
    ctx.fill_rect(0.0, 0.0, 100.0, 50.0);
    let image = ctx.get_image_data(50, 25, 1, 1).expect("getImageData");
    image.data().try_into().expect("one pixel")
}

#[test]
fn hsl_fill_styles_paint_the_expected_pixels() {
    for (style, expected) in [
        ("hsl(120 100.0% 50.0%)", [0, 255, 0, 255]),
        ("hsl(120 100.0% 50.0% / 0.2)", [0, 255, 0, 51]),
        ("hsl(120.0, 100.0%, 50.0%, 20%)", [0, 255, 0, 51]),
        ("hsl(0.3333333333turn, 100.0%, 50.0%)", [0, 255, 0, 255]),
        ("hsl(-360240, 100%, 50%)", [0, 255, 0, 255]),
        ("hsl(120, -200%, 49.9%)", [127, 127, 127, 255]),
        ("hsla(120, 100%, 50%, 0.499)", [0, 255, 0, 127]),
        ("hsla(120, 100%, 0%, -2)", [0, 0, 0, 0]),
        ("rgb(0, 255, 0", [0, 255, 0, 255]),
        ("rgba(  0  ,  255  ,  0  , +1  )", [0, 255, 0, 255]),
    ] {
        assert_eq!(fill_pixel(style), expected, "{style}");
    }
}

#[test]
fn hsl_invalid_fill_style_keeps_the_previous_colour() {
    for style in ["hsl(0, 0% 0%)", "hsl(120, 100, 50)", "hsl(120 100% 50% /)"] {
        assert_eq!(fill_pixel(style), [255, 0, 0, 255], "{style}");
    }
}

#[test]
fn hsl_stroke_style_paints_green() {
    let mut ctx = CanvasRenderingContext2D::new(100, 50).expect("canvas");
    ctx.set_stroke_style("#f00");
    ctx.set_stroke_style("hsl(120deg, 100.0%, 50.0%)");
    ctx.set_line_width(50.0);
    ctx.stroke_rect(25.0, 24.0, 50.0, 2.0);
    let image = ctx.get_image_data(50, 25, 1, 1).expect("getImageData");
    assert_eq!(image.data(), [0, 255, 0, 255]);
}

#[test]
fn currentcolor_is_the_color_set_when_the_style_is_assigned() {
    let mut ctx = CanvasRenderingContext2D::new(100, 50).expect("canvas");
    ctx.set_current_color(div_style::Color::from_rgba8(0, 255, 0, 255));
    ctx.set_fill_style(" currentColor ");
    // A later change does not affect the style already set.
    ctx.set_current_color(div_style::Color::BLACK);
    ctx.fill_rect(0.0, 0.0, 100.0, 50.0);
    let image = ctx.get_image_data(50, 25, 1, 1).expect("getImageData");
    assert_eq!(image.data(), [0, 255, 0, 255]);
    ctx.set_shadow_color("CURRENTCOLOR");
    assert_eq!(ctx.shadow_color(), "#000000");
}

/// WPT `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.colormix.html`,
/// `2d.fillStyle.colormix.currentcolor.html`, `2d.fillStyle.relativecolor.html`
/// and `2d.fillStyle.relativecolor.currentcolor.html`: colours that are not
/// legacy sRGB read back in their own space; legacy ones as before.
#[test]
fn colour_styles_keep_their_colour_space() {
    use crate::CanvasStyleValue;
    let mut ctx = CanvasRenderingContext2D::new(100, 50).expect("canvas");
    for (style, expected) in [
        ("color-mix(in srgb, red, blue)", "color(srgb 0.5 0 0.5)"),
        (
            "color-mix(in srgb, red, color(srgb 1 0 0))",
            "color(srgb 1 0 0)",
        ),
        ("rgb(from red g r b)", "color(srgb 0 1 0)"),
        (
            "color(from color(srgb 0.25 0.5 0.75 / 0.5) srgb r g b / alpha)",
            "color(srgb 0.25 0.5 0.75 / 0.5)",
        ),
        ("#f00", "#ff0000"),
        ("rgba(0, 255, 0, 0.5)", "rgba(0, 255, 0, 0.5)"),
        ("hsl(120 100% 50%)", "#00ff00"),
    ] {
        ctx.set_fill_style(style);
        assert_eq!(
            ctx.fill_style(),
            CanvasStyleValue::Color(expected.to_string()),
            "{style}"
        );
    }
    // The canvas element's `color: magenta`.
    ctx.set_current_color(div_style::Color::from_rgba8(255, 0, 255, 255));
    for (style, expected) in [
        (
            "color-mix(in srgb, black, currentcolor)",
            "color(srgb 0.5 0 0.5)",
        ),
        ("rgb(from currentcolor g r b)", "color(srgb 0 1 1)"),
    ] {
        ctx.set_fill_style(style);
        ctx.set_stroke_style(style);
        let expected = CanvasStyleValue::Color(expected.to_string());
        assert_eq!(ctx.fill_style(), expected, "{style}");
        assert_eq!(ctx.stroke_style(), expected, "{style}");
    }
    ctx.set_fill_style("rgb(from currentcolor g r b)");
    ctx.fill_rect(0.0, 0.0, 100.0, 50.0);
    let image = ctx.get_image_data(50, 25, 1, 1).expect("getImageData");
    assert_eq!(image.data(), [0, 255, 255, 255]);
}

/// WPT `html/canvas/element/fill-and-stroke-styles/2d.gradient.colormix.html`
/// and `2d.gradient.relativecolor.html`: a stop that is not a legacy colour makes the
/// gradient interpolate in OKLab (CSS Color 4 section 12.1). The red channel
/// at x = 25 is 212 there (sRGB would give 190); WPT allows 3 either way.
#[test]
fn a_gradient_with_a_non_legacy_stop_interpolates_in_oklab() {
    let red_at_25 = |second: &str| {
        let mut ctx = CanvasRenderingContext2D::new(100, 50).expect("canvas");
        let gradient = ctx
            .create_linear_gradient(0.0, 0.0, 100.0, 0.0)
            .expect("gradient");
        gradient.add_color_stop(0.0, "#f00").expect("first stop");
        gradient.add_color_stop(1.0, second).expect("second stop");
        ctx.set_fill_gradient(&gradient);
        ctx.fill_rect(0.0, 0.0, 100.0, 50.0);
        let image = ctx.get_image_data(25, 25, 1, 1).expect("getImageData");
        i32::from(image.data()[0])
    };
    let oklab = red_at_25("color-mix(in srgb, #0f0, #00f)");
    assert!((oklab - 212).abs() <= 3, "{oklab}");
    // The same colour as a legacy one still interpolates in sRGB.
    let srgb = red_at_25("#008080");
    assert!((srgb - 190).abs() <= 3, "{srgb}");
    // A relative colour is a colour stop; `add_color_stop` threw before.
    red_at_25("rgb(from red g r b)");
}
