use div_canvas::{CanvasRenderingContext2D, FillRule, Path2D};

// HTML Canvas "Path2D objects" and SVG 2 §§9.3.7, 9.3.8 and 9.5.4:
// implicit relative lines, radius correction, sweep and prefix recovery.
#[test]
fn svg_data_creates_a_drawable_path_and_keeps_only_complete_segments() {
    let mut context = CanvasRenderingContext2D::new(48, 32).unwrap();
    let path =
        Path2D::from_svg_path_data("m4 4 12 0 0 12 -12 0z M20 16a2 2 0 0 1 20 0z L9 M42 0h6v8z");
    let mut contains = |path, x, y| context.is_point_in_path_path2d(path, x, y, FillRule::NonZero);
    assert!(contains(&path, 8.0, 8.0));
    assert!(contains(&path, 30.0, 8.0));
    assert!(!contains(&path, 30.0, 18.0));
    assert!(!contains(&path, 46.0, 3.0));
    let empty = Path2D::from_svg_path_data("L 4 4 M0 0h30v30z");
    assert!(!contains(&empty, 8.0, 8.0));
}

#[test]
fn svg_path_trace_matches_chromium() {
    let input =
        include_str!("../../../tests/fidelity/fixtures/canvas-path2d-svg-v1/traces/svg-path.jsonl");
    // No text or platform-dependent font data: check the Linux reference on
    // both platforms until the native Windows capture is available.
    let oracle: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fidelity/fixtures/canvas-path2d-svg-v1/chromium-linux.json"
    ))
    .unwrap();
    let png = include_bytes!(
        "../../../tests/fidelity/fixtures/canvas-path2d-svg-v1/chromium-linux/svg-path.paint.png"
    );
    let mut reader = png::Decoder::new(png.as_slice()).read_info().unwrap();
    let mut expected = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut expected).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    assert_eq!(info.bit_depth, png::BitDepth::Eight);
    let result = div_canvas::trace::replay(input).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    assert_eq!(
        result.observations.as_slice(),
        oracle["traces"]["svg-path"]["observations"]
            .as_array()
            .unwrap()
    );
    assert_eq!(result.canvases.len(), 1);
    let canvas = &result.canvases["paint"];
    assert_eq!(
        (canvas.width, canvas.height),
        (info.width as i32, info.height as i32)
    );
    let expected = &expected[..info.buffer_size()];
    assert_eq!(canvas.rgba.len(), expected.len());
    let first_difference = canvas.rgba.iter().zip(expected).position(|(a, b)| a != b);
    assert_eq!(first_difference, None, "first differing RGBA byte");
}
