//! Differences from x64 Chrome 147 on the two ARM64 runners, 29 Dec 2026.
//! Each entry fixes the count and maximum channel difference exactly.
//! Includes the older gaps that still differ. A missing entry means exact.
//! Reading pixels back from translucent layers can amplify small differences
//! in Skia's premultiplied samples. Trace observations are checked separately.

use std::collections::BTreeMap;

type Sample = (&'static str, usize, u8);

pub fn expected(filters: bool, platform: &str) -> BTreeMap<&'static str, (usize, u8)> {
    if !cfg!(target_arch = "aarch64") {
        return BTreeMap::new();
    }
    let (common, system): (&[Sample], &[Sample]) = match (filters, platform) {
        (true, "linux") => (FILTERS, &[]),
        (true, _) => (&[], &[]),
        (false, "linux") => (BOTH, LINUX),
        (false, "windows") => (BOTH, WINDOWS),
        _ => unreachable!(),
    };
    common
        .iter()
        .chain(system)
        .map(|&(name, count, max)| (name, (count, max)))
        .collect()
}

// Skia compositing, shader sampling and shadow layers.
const BOTH: &[Sample] = &[
    ("composite-modes.m00", 17, 29),
    ("composite-modes.m05", 123, 2),
    ("composite-modes.m06", 45, 128),
    ("composite-modes.m08", 5, 2),
    ("composite-modes.m10", 161, 128),
    ("composite-modes.m11", 55, 128),
    ("composite-modes.m12", 167, 128),
    ("composite-modes.m13", 55, 128),
    ("composite-modes.m14", 56, 128),
    ("composite-modes.m15", 165, 128),
    ("composite-modes.m16", 165, 128),
    ("composite-modes.m19", 53, 128),
    ("composite-modes.m21", 166, 128),
    ("composite-modes.m22", 165, 128),
    ("draw-image-basic.a", 316, 1),
    ("draw-image-basic.off", 66, 1),
    ("draw-image-quality.qhigh", 701, 1),
    ("draw-image-quality.qlow", 701, 1),
    ("draw-image-quality.qmedium", 701, 1),
    ("draw-image-shadow.s", 1413, 19),
    ("draw-image-transform.m-multiply", 153, 2),
    ("draw-image-transform.m-xor", 138, 3),
    ("draw-image-transform.t", 1050, 17),
    ("gradient-composite.destination-atop", 52, 2),
    ("gradient-conic-more.css-colors", 3, 1),
    ("gradient-conic-more.hsl-oklab", 5, 1),
    ("gradient-conic-more.srgb-oklab", 5, 1),
    ("gradient-conic-more.wide-gamut", 1, 1),
    ("pattern-basic.p", 967, 14),
    ("pattern-sources.psh", 66, 1),
    ("shadow-composite.destination-atop", 79, 4),
    ("shadow-composite.destination-out", 2, 3),
    ("shadow-composite.multiply", 171, 2),
    ("shadow-composite.source-atop", 93, 2),
    ("shadow-composite.xor", 97, 3),
    ("shadow-konva.c", 731, 8),
];

// Includes glyph rasterization on each platform.
const LINUX: &[Sample] = &[
    ("gradient-conic-more.rgb-oklab", 6, 1),
    ("text-transform-composite.c", 317, 58),
    ("text-transform-composite.g", 15, 1),
];

const WINDOWS: &[Sample] = &[
    ("gradient-conic-more.rgb-oklab", 7, 1),
    ("shadow-text.c", 12, 31),
    ("text-align-baseline.c", 3, 42),
    ("text-fill.c", 25, 255),
    ("text-kerning-spacing.em-refont", 11, 42),
    ("text-kerning-spacing.kern-sans", 30, 42),
    ("text-kerning-spacing.kern-serif", 17, 42),
    ("text-kerning-spacing.liga-spacing", 18, 42),
    ("text-kerning-spacing.render-13-auto", 2, 46),
    ("text-kerning-spacing.render-13-geometric", 2, 46),
    ("text-kerning-spacing.render-13-legibility", 2, 46),
    ("text-kerning-spacing.render-13-speed", 2, 46),
    ("text-kerning-spacing.render-22-auto", 23, 15),
    ("text-kerning-spacing.render-22-geometric", 23, 15),
    ("text-kerning-spacing.render-22-legibility", 23, 15),
    ("text-kerning-spacing.render-22-speed", 23, 15),
    ("text-kerning-spacing.render-kern-geometric-none", 1, 42),
    ("text-kerning-spacing.render-kern-legibility-none", 1, 42),
    ("text-kerning-spacing.render-kern-speed-auto", 2, 26),
    ("text-kerning-spacing.render-kern-speed-normal", 2, 26),
    ("text-kerning-spacing.spaced-max", 5, 53),
    ("text-kerning-spacing.spaced-scaled", 19, 10),
    ("text-kerning-spacing.units", 36, 45),
    ("text-kerning-spacing.words", 18, 42),
    ("text-spacing-rtl.c", 6, 42),
    ("text-stroke-max-width.c", 6, 33),
    ("text-transform-composite.c", 13, 14),
    ("text-transform-composite.g", 17, 42),
];

// Skia image filters. Three x64 shadow gaps are exact here.
const FILTERS: &[Sample] = &[
    ("filter-composite.destination-atop-shadow", 20, 2),
    ("filter-composite.multiply-shadow", 95, 1),
    ("filter-composite.source-atop-shadow", 42, 1),
    ("filter-composite.xor-shadow", 38, 2),
    ("filter-functions.blur", 1211, 128),
    ("filter-functions.blur-default", 7, 1),
    ("filter-functions.blur-small", 7, 1),
    ("filter-functions.calc", 824, 85),
    ("filter-functions.chain", 535, 43),
    ("filter-functions.chain-order", 21, 41),
    ("filter-functions.drop-shadow", 481, 7),
    ("filter-functions.drop-shadow-black", 9, 1),
    ("filter-functions.drop-shadow-sharp", 17, 2),
    ("filter-images.chain", 168, 4),
    ("filter-sources.text", 136, 25),
    ("filter-state.alpha", 1066, 127),
    ("filter-state.rotated", 24, 128),
    ("filter-state.scaled", 330, 128),
    ("filter-state.shadow-blur", 164, 64),
];
