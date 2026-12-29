//! These fixtures contain only flat colors separated by hard boundaries.
//! A change of texel or mask side must not be hidden by aggregate statistics.
use super::PictureDifference;

pub(super) fn check(name: &str, scale: f64, difference: &PictureDifference) {
    if matches!(name, "mask-exclude" | "url-pixelated") {
        assert_eq!(
            difference.changed, 0,
            "{name} scale={scale}: {difference:?}"
        );
    }
}
