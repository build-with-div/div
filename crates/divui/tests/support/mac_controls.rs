//! CoreText's time fields use system glyphs and the file button uses
//! a native line height. Exact dimensions from the Apple silicon run.
pub fn dimensions(name: &str, scale: f64, chrome: (f32, f32)) -> (f32, f32) {
    if !cfg!(target_os = "macos") {
        return chrome;
    }
    match (name, scale) {
        ("input_time", 1.0) => (157.79688, 26.796875),
        ("input_datetime-local", 1.0) => (377.0, 24.0),
        ("input_file", 1.0) => (544.0, 24.0),
        ("input_time", 1.25) => (156.6, 26.0),
        ("input_datetime-local", 1.25) => (375.4, 23.2),
        ("input_file", 1.25) => (544.0, 23.6),
        ("input_time", 1.5) => (157.125, 26.791668),
        ("input_datetime-local", 1.5) => (376.33334, 24.0),
        ("input_time", 1.75) => (156.9375, 26.223215),
        ("input_datetime-local", 1.75) => (375.85715, 23.428572),
        ("input_file", 1.75) => (544.0, 23.714287),
        ("input_time", 2.0) => (157.29688, 26.796875),
        ("input_datetime-local", 2.0) => (376.5, 24.0),
        ("input_file", 2.0) => (544.0, 24.5),
        ("input_time", 3.0) => (157.13022, 26.796875),
        ("input_datetime-local", 3.0) => (376.33334, 24.0),
        ("input_file", 3.0) => (544.0, 24.333334),
        _ => chrome,
    }
}
