//! Font-relative `letterSpacing` / `wordSpacing` and `font-variant-caps`
//! synthesis on canvas text.
//!
//! Expected values: the WPT pages
//! `html/canvas/element/text/2d.text.drawing.style.font-relative.spacing.html`
//! and `2d.text.fontVariantCaps2.html` (at web-platform-tests 09d377d9),
//! and Ahem, whose every glyph advances by one em.

use div_text::FontCollection;

use super::CanvasRenderingContext2D;

fn context() -> CanvasRenderingContext2D {
    CanvasRenderingContext2D::with_fonts(100, 50, FontCollection::deterministic_test())
        .expect("canvas")
}

#[test]
fn font_relative_spacing_serializes_in_lower_case() {
    let mut ctx = context();
    assert_eq!(ctx.letter_spacing(), "0px");
    assert_eq!(ctx.word_spacing(), "0px");
    ctx.set_letter_spacing("1EX");
    ctx.set_word_spacing("1EM");
    assert_eq!(ctx.letter_spacing(), "1ex");
    assert_eq!(ctx.word_spacing(), "1em");
    ctx.set_letter_spacing("1ch");
    ctx.set_word_spacing("1ic");
    assert_eq!(ctx.letter_spacing(), "1ch");
    assert_eq!(ctx.word_spacing(), "1ic");
    ctx.set_letter_spacing("2.5REX");
    ctx.set_word_spacing("-1Cap");
    assert_eq!(ctx.letter_spacing(), "2.5rex");
    assert_eq!(ctx.word_spacing(), "-1cap");
    ctx.set_letter_spacing("3vMin");
    assert_eq!(ctx.letter_spacing(), "3vmin");
    // Not a <length>: ignored.
    ctx.set_letter_spacing("1deg");
    ctx.set_word_spacing("1x");
    assert_eq!(ctx.letter_spacing(), "3vmin");
    assert_eq!(ctx.word_spacing(), "-1cap");
}

#[test]
fn font_relative_spacing_resolves_against_the_current_font() {
    // Widths stay under 256px, where every sum of 1/65536 px advances is
    // exact in `f32`, so equal advance totals give equal widths.
    let mut ctx = context();
    ctx.set_font("20px Ahem");
    let four_at_20 = ctx.measure_text("ABAB").width;
    // `ch` is the advance of `0`, the same as every Ahem glyph's, and the
    // letter spacing follows every character.
    ctx.set_letter_spacing("1ch");
    assert_eq!(ctx.measure_text("AB").width, four_at_20);
    // The length is resolved again against a new font.
    ctx.set_font("10px Ahem");
    let spaced_at_10 = ctx.measure_text("AB").width;
    ctx.set_letter_spacing("0px");
    assert_eq!(spaced_at_10, ctx.measure_text("ABAB").width);
    // `em` word spacing is the font size, added to the space.
    let plain = ctx.measure_text("A B").width;
    ctx.set_word_spacing("1em");
    assert_eq!(ctx.measure_text("A B").width, plain + 10.0);
    // A canvas has no viewport: viewport units are zero.
    ctx.set_word_spacing("10vw");
    assert_eq!(ctx.measure_text("A B").width, plain);
}

#[test]
fn small_caps_change_the_width() {
    let mut ctx = context();
    ctx.set_font("small-caps 32px serif");
    let small_caps = ctx.measure_text("Hello World").width;
    ctx.set_font("32px serif");
    let normal = ctx.measure_text("Hello World").width;
    assert_ne!(small_caps, normal);
}

#[test]
fn small_caps_are_synthesized_at_seventy_percent() {
    // Ahem has no small capitals. Lowercase letters become capitals at
    // round(16 * 0.7) = 11px. Widths stay under 256px (see above).
    let mut ctx = context();
    ctx.set_font("11px Ahem");
    let lower_as_capitals = ctx.measure_text("ELLOORLD").width;
    let all_as_capitals = ctx.measure_text("HELLO WORLD").width;
    ctx.set_font("16px Ahem");
    let normal = ctx.measure_text("Hello World").width;
    let others = ctx.measure_text("H W").width;
    ctx.set_font("small-caps 16px Ahem");
    assert_eq!(
        ctx.measure_text("Hello World").width,
        others + lower_as_capitals
    );
    // All small caps scales every character, the space included.
    ctx.set_font("16px Ahem");
    ctx.set_font_variant_caps("all-small-caps");
    assert_eq!(ctx.font_variant_caps(), "all-small-caps");
    assert_eq!(ctx.measure_text("Hello World").width, all_as_capitals);
    // Titling capitals are never synthesized.
    ctx.set_font_variant_caps("titling-caps");
    assert_eq!(ctx.measure_text("Hello World").width, normal);
}
