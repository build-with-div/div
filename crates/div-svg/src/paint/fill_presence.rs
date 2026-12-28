//! Whether a shape's resolved `fill` asks for any fill at all.
//!
//! Written from SVG 2, Chapter 13 (Painting), and checked against the
//! Chrome 147 recording `tests/fidelity/fixtures/svg-has-fill-v1`
//! (`tools/qualification/capture_svg_has_fill_oracle.py`).
//!
//! - **§13.2 Specifying paint.** Of the `<paint>` values only `none` means
//!   "no paint is applied in this layer". A `<color>` is a solid colour
//!   paint whatever its alpha, and a `<url>` that resolves to a paint
//!   server paints with that server; its fallback is used only when the
//!   reference cannot be resolved. A reference that resolves to nothing,
//!   and `context-fill` without a context element, are resolved by the
//!   caller into their fallback or into `none` before they reach here.
//! - **§13.4.1 The `fill` property** paints the interior of the shape with
//!   that `<paint>`.
//! - **§13.4.3 `fill-opacity`** multiplies the paint later, when it is
//!   prepared; a zero opacity still leaves a fill.
//!
//! The recording agrees: with `pointer-events: painted`, which hits a
//! shape's interior only when it has a fill, Chrome misses `fill: none`, an
//! unresolved `url()` without a colour fallback and a context paint without
//! a context (the hit falls through to the `<svg>`), and hits every colour
//! (also `transparent`, a zero-alpha colour and `fill-opacity: 0`), every
//! gradient (also with the fallback `none`) and hidden and fully
//! transparent shapes.

use super::SvgPaint;

/// Whether the shape whose resolved `fill` is `fill` has a fill to paint
/// (SVG 2 §13.2 and §13.4.1): false only for `none`.
///
/// A colour has a fill even when fully transparent, and a paint server has
/// one whether or not it has a fallback colour: §13.2 applies the fallback
/// only to a reference that does not resolve, which the caller has already
/// turned into its fallback colour or into `none`. Opacity is not an input
/// (§13.4.3).
pub(super) fn has_fill(fill: &SvgPaint) -> bool {
    match fill {
        // §13.2: `none` applies no paint in this layer.
        SvgPaint::None => false,
        // §13.2: a `<color>` is a solid colour paint, at any alpha.
        SvgPaint::Color(_) => true,
        // §13.2: a resolved paint server paints the layer.
        SvgPaint::Server { .. } => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::length::LengthContext;
    use crate::paint_server::{GradientAttributes, GradientKind, PaintServer, Pattern, Units};
    use crate::transform::Matrix;
    use crate::viewport::PreserveAspectRatio;
    use crate::Rect;
    use serde_json::Value;
    use skia_safe::Color4f;
    use std::path::Path;
    use std::sync::Arc;

    fn context() -> LengthContext {
        LengthContext {
            viewport_width: 400.0,
            viewport_height: 300.0,
            font_size: 16.0,
            root_font_size: 16.0,
            x_height: 8.0,
        }
    }

    /// A linear gradient with the given stops, in its initial geometry.
    fn gradient(stops: Option<Vec<(f32, Color4f)>>) -> Arc<PaintServer> {
        let mut attributes = GradientAttributes::new(GradientKind::Linear);
        attributes.stops = stops.map(crate::paint_server::gradient_stops);
        Arc::new(PaintServer::Gradient(attributes.resolve(&context())))
    }

    /// A pattern with no children and a tile of zero area: a valid server
    /// that does not apply to any box.
    fn empty_pattern() -> Arc<PaintServer> {
        Arc::new(PaintServer::Pattern(Pattern {
            units: Units::UserSpaceOnUse,
            content_units: Units::UserSpaceOnUse,
            transform: Matrix::IDENTITY,
            tile: Rect::new(0.0, 0.0, 0.0, 0.0),
            view_box: None,
            preserve_aspect_ratio: PreserveAspectRatio::default(),
            content: None,
        }))
    }

    #[test]
    fn none_has_no_fill() {
        assert!(!has_fill(&SvgPaint::None));
    }

    #[test]
    fn every_colour_has_a_fill_whatever_its_alpha() {
        for color in [
            Color4f::new(1.0, 0.0, 0.0, 1.0),
            Color4f::new(0.0, 0.0, 0.0, 1.0),
            // `transparent` and `rgba(255, 0, 0, 0)`.
            Color4f::new(0.0, 0.0, 0.0, 0.0),
            Color4f::new(1.0, 0.0, 0.0, 0.0),
            Color4f::new(0.2, 0.4, 0.6, 0.5),
        ] {
            assert!(has_fill(&SvgPaint::Color(color)), "{color:?}");
        }
    }

    #[test]
    fn every_paint_server_has_a_fill_with_or_without_a_fallback() {
        let blue = Color4f::new(0.0, 0.0, 1.0, 1.0);
        let yellow = Color4f::new(1.0, 1.0, 0.0, 1.0);
        let servers = [
            gradient(Some(vec![(0.0, blue), (1.0, yellow)])),
            // A gradient with no stops is still a paint server.
            gradient(None),
            empty_pattern(),
        ];
        for server in servers {
            for fallback in [None, Some(Color4f::new(1.0, 0.0, 0.0, 1.0))] {
                let paint = SvgPaint::Server {
                    server: Arc::clone(&server),
                    fallback,
                };
                assert!(has_fill(&paint), "{paint:?}");
            }
        }
    }

    #[test]
    fn the_style_reports_the_same_answer() {
        let mut style = super::super::SvgPaintStyle::default();
        assert!(style.has_fill(), "the initial fill is black");
        style.fill = SvgPaint::None;
        assert!(!style.has_fill());
        style.fill = SvgPaint::Color(Color4f::new(1.0, 0.0, 0.0, 1.0));
        style.fill_opacity = 0.0;
        assert!(style.has_fill(), "fill-opacity is applied later");
    }

    /// A recorded `rgb(r, g, b)` or `rgba(r, g, b, a)`, with or without
    /// spaces after the commas.
    fn parse_color(text: &str) -> Color4f {
        let (body, has_alpha) = if let Some(rest) = text.strip_prefix("rgba(") {
            (rest, true)
        } else if let Some(rest) = text.strip_prefix("rgb(") {
            (rest, false)
        } else {
            panic!("not a recorded colour: {text}");
        };
        let body = body.strip_suffix(')').expect("a closing parenthesis");
        let parts: Vec<f32> = body
            .split(',')
            .map(|part| part.trim().parse().expect("a number"))
            .collect();
        assert_eq!(parts.len(), if has_alpha { 4 } else { 3 }, "{text}");
        Color4f::new(
            parts[0] / 255.0,
            parts[1] / 255.0,
            parts[2] / 255.0,
            if has_alpha { parts[3] } else { 1.0 },
        )
    }

    /// A recorded fallback: absent, `none`, or a colour.
    fn parse_fallback(text: &str) -> Option<Color4f> {
        match text.trim() {
            "" | "none" => None,
            color => Some(parse_color(color)),
        }
    }

    /// Whether the recorded page defines `id` as a paint server element
    /// (§13.2: `linearGradient`, `radialGradient` or `pattern`).
    fn names_a_server(page: &str, id: &str) -> bool {
        ["linearGradient", "radialGradient", "pattern"]
            .iter()
            .any(|element| page.contains(&format!("<{element} id={id}>")))
    }

    /// The resolved paint for a recorded computed `fill`, as the caller
    /// resolves it before asking: a `url()` to a server is that server with
    /// its fallback, any other `url()` is its fallback or `none`, and
    /// `context-fill` is the context element's fill (a marker's referencing
    /// path, recorded in `kind`) or `none` without one.
    fn resolve(computed: &str, kind: &str, page: &str, server: &Arc<PaintServer>) -> SvgPaint {
        if computed == "context-fill" {
            return match kind.strip_prefix("marker:") {
                Some(context) => resolve(context, "rect", page, server),
                None => SvgPaint::None,
            };
        }
        if computed == "none" {
            return SvgPaint::None;
        }
        if let Some(rest) = computed.strip_prefix("url(\"#") {
            let (id, fallback) = rest.split_once("\")").expect("a closing url()");
            let fallback = parse_fallback(fallback);
            if names_a_server(page, id) {
                return SvgPaint::Server {
                    server: Arc::clone(server),
                    fallback,
                };
            }
            return fallback.map_or(SvgPaint::None, SvgPaint::Color);
        }
        SvgPaint::Color(parse_color(computed))
    }

    /// The Chrome 147 recording: a shape has a fill exactly when
    /// `pointer-events: painted` hits it (or, inside a marker, the path
    /// that references the marker) at its centre rather than falling
    /// through to its `svg`; and any non-white pixel at the centre comes
    /// from a fill.
    #[test]
    fn matches_the_chrome_147_recording() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fidelity/fixtures/svg-has-fill-v1/chromium-linux.json");
        let text = std::fs::read_to_string(&path).expect("the svg-has-fill-v1 recording");
        let oracle: Value = serde_json::from_str(&text).expect("JSON");
        assert_eq!(oracle["chromium"], "147.0.7727.50");
        let page = oracle["page"].as_str().expect("the page");
        let results = oracle["results"].as_array().expect("results");
        assert_eq!(results.len(), 18);
        let server = gradient(Some(vec![
            (0.0, Color4f::new(0.0, 0.0, 1.0, 1.0)),
            (1.0, Color4f::new(1.0, 1.0, 0.0, 1.0)),
        ]));
        let mut with_fill = 0;
        for (index, result) in results.iter().enumerate() {
            let case = result["case"].as_str().expect("case");
            let computed = result["computed_fill"].as_str().expect("computed_fill");
            let kind = result["kind"].as_str().expect("kind");
            let paint = resolve(computed, kind, page, &server);
            let hit = result["hit"]["painted"].as_str().expect("painted hit");
            let expected = hit != format!("svg-{index}");
            assert_eq!(has_fill(&paint), expected, "{case}: {paint:?}, hit {hit}");
            let pixel: Vec<u64> = result["pixel"]
                .as_array()
                .expect("pixel")
                .iter()
                .map(|channel| channel.as_u64().expect("channel"))
                .collect();
            if pixel != [255, 255, 255] {
                assert!(has_fill(&paint), "{case} paints {pixel:?}");
            }
            with_fill += usize::from(expected);
        }
        // `none`, three unresolved references and two context paints
        // without a context have no fill; the other twelve cases do.
        assert_eq!(with_fill, 12);
    }
}
