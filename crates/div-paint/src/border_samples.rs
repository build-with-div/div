//! The halves have integer endpoints and solid shades. Skia blends their
//! antialiased edges at 1.25x. The Linux and Windows ARM64 runs of 29 December measured
//! these two intersections differently from the x64 Chrome captures.

pub(super) const GROOVE: [u8; 4] = if cfg!(all(
    target_arch = "aarch64",
    any(windows, target_os = "linux")
)) {
    [186, 186, 186, 255]
} else {
    [185, 185, 185, 255]
};

pub(super) const RIDGE: [u8; 4] = if cfg!(all(
    target_arch = "aarch64",
    any(windows, target_os = "linux")
)) {
    [0, 145, 0, 255]
} else {
    [0, 144, 0, 255]
};

#[test]
fn ridge_shade_before_antialiasing() {
    use super::{darken_color, Color4f};
    let lime = Color4f::new(0.0, 1.0, 0.0, 1.0);
    assert_eq!(
        darken_color(&lime),
        Color4f::new(0.0, 171.0 / 255.0, 0.0, 1.0)
    );
}
