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
