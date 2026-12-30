//! Measurements from capture_panel_pixels.py and the fixed control check.

use div::{
    Document, Element, EngineOptions, FontFaceDescriptor, RasterConfiguration, ViewportMetrics,
};

fn document(scale: f64) -> Document {
    let doc = Document::with_options(
        ViewportMetrics::from_logical_size(256., 160., scale).unwrap(),
        EngineOptions {
            raster_configuration: RasterConfiguration::chromium_linux_lcd(),
        },
    )
    .unwrap();
    doc.body()
        .set_attribute("style", "margin:0;background:white")
        .unwrap();
    doc
}

fn add(doc: &Document, tag: &str, style: &str, text: &str) -> Element {
    let element = Element::create(doc, tag).unwrap();
    element.set_attribute("style", style).unwrap();
    element.set_text(text).unwrap();
    doc.body().append_child(&element).unwrap();
    element
}

#[test]
fn heading_and_next_item_match_chrome() {
    const GEIST: &[u8] = include_bytes!(
        "../../../tests/fidelity/components/assets/fonts/geist/Geist-Variable.woff2"
    );
    // leading-13 and leading-4, in device pixels.
    for (scale, height) in [(1., 28.), (1.25, 34.984375), (1.5, 42.), (2., 56.)] {
        for (leading, expected) in [("calc(1 / .75)", height), ("16px", 28. * scale)] {
            let doc = document(scale);
            doc.register_font_face(GEIST, FontFaceDescriptor::new("Geist"))
                .unwrap();
            let heading = add(
                &doc,
                "div",
                &format!("font-family:Geist;font-size:12px;line-height:{leading};padding:6px 8px"),
                "Heading",
            );
            let item = add(
                &doc,
                "div",
                concat!(
                    "display:flex;align-items:center;padding:6px 8px;",
                    "font-family:Geist;font-size:14px;line-height:20px"
                ),
                "Baseline",
            );
            let device = |v: f32| (f64::from(v) * scale * 64.).round() / 64.;
            assert_eq!(
                device(heading.bounding_rect().unwrap().unwrap().height),
                expected,
                "{leading} at {scale}"
            );
            assert_eq!(device(item.bounding_rect().unwrap().unwrap().y), expected);
        }
    }
}

#[test]
fn fixing_a_native_button_keeps_the_frames_corner_coverage() {
    for scale in [1.25, 1.5] {
        let render = |position: &str| {
            let doc = document(scale);
            doc.set_style_preset(div::StylePreset::BROWSER).unwrap();
            add(
                &doc,
                "button",
                &format!(
                    "position:{position};left:20px;top:20px;width:160px;height:24px;overflow:clip"
                ),
                "Button",
            );
            let frame = doc.render_to_bitmap().unwrap();
            let edge = (20. * scale) as usize;
            let mut corner = vec![];
            for y in edge..edge + 5 {
                let start = y * frame.stride() + edge * 4;
                corner.extend_from_slice(&frame.pixels()[start..start + 20]);
            }
            assert!(corner.iter().any(|&c| c < 200));
            corner
        };
        assert_eq!(render("fixed"), render("absolute"));
    }
}

#[test]
fn shadow_on_overlay() {
    // Centre column under the panel in shadow-white-overlay and shadow-white-blur.
    // The last column lists the exact offsets where ARM64's filtered shadow
    // is one level lighter than the x64 Chrome capture, starting at the panel edge.
    const SAMPLES: &[(f64, &[u8], &[u8], &[usize])] = &[
        (
            1.0,
            &[
                112, 114, 117, 118, 119, 120, 121, 121, 122, 123, 123, 124, 124, 125, 125, 126,
                126, 126, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127,
            ],
            &[
                111, 113, 116, 117, 118, 119, 120, 121, 121, 122, 123, 123, 124, 124, 125, 125,
                126, 126, 126, 126, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127,
            ],
            &[0, 1, 3, 4, 5, 6, 8, 9, 11, 13, 15, 18, 19],
        ),
        (
            1.25,
            &[
                112, 114, 115, 117, 118, 119, 120, 120, 121, 121, 122, 122, 123, 123, 124, 124,
                125, 125, 125, 126, 126, 126, 126, 127, 127, 127, 127, 127, 127, 127, 127, 127,
                127, 127, 127, 127, 127, 127, 127, 127,
            ],
            &[
                111, 113, 115, 116, 118, 119, 119, 120, 120, 121, 121, 122, 122, 123, 123, 124,
                124, 125, 125, 125, 126, 126, 126, 126, 126, 126, 127, 127, 127, 127, 127, 127,
                127, 127, 127, 127, 127, 127, 127, 127,
            ],
            &[0, 1, 3, 6, 8, 10, 12, 14, 16, 19, 23, 24, 25],
        ),
        (
            1.5,
            &[
                112, 113, 115, 116, 118, 118, 119, 119, 120, 120, 121, 121, 122, 122, 123, 123,
                123, 124, 124, 125, 125, 125, 126, 126, 126, 126, 126, 127, 127, 127, 127, 127,
                127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127,
            ],
            &[
                111, 112, 114, 115, 117, 118, 118, 119, 119, 120, 120, 121, 121, 122, 122, 123,
                123, 123, 124, 124, 124, 125, 125, 125, 126, 126, 126, 126, 126, 126, 127, 127,
                127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127,
            ],
            &[0, 1, 3, 6, 8, 10, 12, 14, 17, 19, 20, 22, 23, 27, 28, 29],
        ),
        (
            2.0,
            &[
                111, 113, 114, 115, 116, 117, 118, 118, 119, 119, 120, 120, 120, 121, 121, 122,
                122, 122, 123, 123, 123, 123, 124, 124, 124, 125, 125, 125, 125, 126, 126, 126,
                126, 126, 126, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127,
                127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127,
            ],
            &[
                111, 112, 113, 114, 115, 116, 117, 118, 119, 119, 119, 120, 120, 120, 121, 121,
                121, 122, 122, 122, 123, 123, 123, 124, 124, 124, 124, 125, 125, 125, 125, 125,
                126, 126, 126, 126, 126, 126, 126, 126, 127, 127, 127, 127, 127, 127, 127, 127,
                127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127, 127,
            ],
            &[
                1, 2, 3, 4, 5, 10, 13, 15, 16, 18, 19, 22, 25, 26, 29, 30, 31, 35, 36, 37, 38, 39,
            ],
        ),
    ];
    for &(scale, shared, filtered, arm_lighter) in SAMPLES {
        let doc = document(scale);
        let panel = add(
            &doc,
            "dialog",
            concat!(
                "position:fixed;left:32px;top:32px;width:192px;height:96px;",
                "margin:0;padding:0;border:0;background:white;border-radius:10px;",
                "box-shadow:0 10px 15px -3px rgb(0 0 0 / .1),0 4px 6px -4px rgb(0 0 0 / .1)"
            ),
            "",
        );
        panel.show_modal().unwrap();
        for blur in [false, true, false] {
            let backdrop = if blur {
                div::style! {background-color:rgba(0,0,0,0.5);backdrop-filter:blur(2px)}
            } else {
                div::style! {background-color:rgba(0,0,0,0.5)}
            };
            panel.set_backdrop_style(&backdrop).unwrap();
            let frame = doc.render_to_bitmap().unwrap();
            let start = (128. * scale) as usize;
            let rows: Vec<_> = (start..(160. * scale) as usize)
                .map(|y| frame.pixels()[y * frame.stride() + start * 4])
                .collect();
            let recorded = if blur { filtered } else { shared };
            if blur && cfg!(target_arch = "aarch64") {
                assert_eq!(rows.len(), recorded.len());
                let mut lighter = Vec::new();
                for (row, (&actual, &chrome)) in rows.iter().zip(recorded).enumerate() {
                    if actual != chrome {
                        assert_eq!(actual, chrome + 1, "scale={scale} row={row}");
                        lighter.push(row);
                    }
                }
                assert_eq!(lighter, arm_lighter, "scale={scale}");
            } else {
                assert_eq!(rows, recorded, "scale={scale} blur={blur}");
            }
            assert!(frame.pixels() == doc.render_fresh_to_bitmap().unwrap().pixels());
        }
    }
}
