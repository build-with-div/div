//! `fillStyle` / `strokeStyle` strings from the WPT
//! `html/canvas/element/fill-and-stroke-styles` suite (`2d.fillStyle.parse.*`):
//! set `#f00`, then the string, fill the canvas and read one pixel back.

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
