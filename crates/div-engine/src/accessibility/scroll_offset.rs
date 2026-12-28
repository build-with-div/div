//! The whole-pixel scroll offset an accessibility page scroll starts from.
//!
//! A scroller's current scroll position can be fractional (CSSOM View 1, §3.1 "Scrolling" and
//! §6.1 "Element Scrolling Members": `scrollLeft` and `scrollTop` are `unrestricted double`), and
//! it is negative on an axis whose scrolling area origin is at the right or bottom edge (CSSOM
//! View 1, §2 "Terminology", scrolling area origin). The accessibility page scroll works in whole
//! pixels, so it first rounds the current offset here.

/// The scroller's current physical scroll offset `(x, y)` as whole pixels.
///
/// Each component is rounded on its own to the nearest integer, halves away from zero, so
/// `0.5` gives `1` and `-0.5` gives `-1`. At device scale 1 the Chrome 147
/// recording `accessibility-scroll-offset-v1` shows the same rounding where Chrome snaps a
/// fractional offset written through `scrollLeft`, `scrollTop`, `scrollTo` or `scrollBy`, for
/// both positive offsets and the negative ones of right-to-left and `vertical-rl` scrollers.
///
/// Inputs the recording cannot produce still give a defined result, never a panic:
/// - a non-finite component (`NaN`, infinity or negative infinity) gives `0`, as CSSOM View 1
///   §3.2 "WebIDL values" ("normalize non-finite values") does for scroll positions;
/// - a finite component whose rounded value is outside the `i32` range gives `i32::MAX` or
///   `i32::MIN`, whichever is nearer.
pub(super) fn whole_scroll_offset(offset: (f64, f64)) -> (i32, i32) {
    (whole_pixel(offset.0), whole_pixel(offset.1))
}

/// One offset component as a whole pixel, by the rules on [`whole_scroll_offset`].
fn whole_pixel(value: f64) -> i32 {
    // CSSOM View 1 §3.2: a non-finite position is normalized to zero.
    if !value.is_finite() {
        return 0;
    }
    // `f64::round` rounds to the nearest integer with halves away from zero, and is exact for
    // every finite input (unlike adding one half and flooring, which misrounds the largest double
    // below one half).
    let rounded = value.round();
    // Saturate at the ends of the `i32` range; both bounds are exactly representable in `f64`.
    if rounded >= f64::from(i32::MAX) {
        i32::MAX
    } else if rounded <= f64::from(i32::MIN) {
        i32::MIN
    } else {
        // `rounded` is integral and strictly inside the `i32` range, so the conversion is exact.
        rounded as i32
    }
}

#[cfg(test)]
mod tests {
    use super::whole_scroll_offset;
    use serde_json::Value;
    use std::path::Path;

    /// The Chrome 147 recording of script-visible scroll offsets these tests read.
    fn oracle() -> Value {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(
            "../../tests/fidelity/fixtures/accessibility-scroll-offset-v1/chromium-linux.json",
        );
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
        serde_json::from_str(&text).expect("the scroll offset oracle is JSON")
    }

    fn number(value: &Value) -> f64 {
        value.as_f64().expect("a recorded number")
    }

    /// The `[scrollLeft, scrollTop]` pair a read recorded.
    fn pair(value: &Value) -> [f64; 2] {
        let pair = value.as_array().expect("a recorded [x, y] pair");
        assert_eq!(pair.len(), 2);
        [number(&pair[0]), number(&pair[1])]
    }

    /// The settled offset a scroller reached when it was set to `target`: one end of its range.
    fn settled_at(reads: &[Value], target: f64) -> [f64; 2] {
        let read = reads
            .iter()
            .find(|read| number(&read[0]) == target)
            .expect("the recording sets every scroller to both ends of its range");
        pair(&read[2])
    }

    /// At device scale 1 Chrome snaps each fractional offset it is given to a whole pixel, halves
    /// away from zero, and clamps it to the scroll range. Rounding the value set with
    /// `whole_scroll_offset` and clamping it to the recorded range must give every read, at once
    /// and after two frames, on every scroller of the recording.
    #[test]
    fn whole_scale_reads_are_the_set_values_rounded_half_away_from_zero() {
        let oracle = oracle();
        let scale = oracle["scales"]["1"]
            .as_object()
            .expect("scale 1 is recorded");
        let mut checked = 0;
        for (scroller, recorded) in scale {
            for (way, reads) in recorded["reads"].as_object().expect("reads by way") {
                let reads = reads.as_array().expect("a list of reads");
                let low = settled_at(reads, -1e9);
                let high = settled_at(reads, 1e9);
                for read in reads {
                    let set = number(&read[0]);
                    let (x, y) = whole_scroll_offset((set, set));
                    for (axis, whole) in [x, y].into_iter().enumerate() {
                        assert!(low[axis] <= high[axis]);
                        let expected = f64::from(whole).clamp(low[axis], high[axis]);
                        for observed in [pair(&read[1]), pair(&read[2])] {
                            assert_eq!(
                                observed[axis], expected,
                                "{scroller} {way} set {set} axis {axis}"
                            );
                        }
                    }
                    checked += 1;
                }
            }
        }
        assert_eq!(checked, 360, "six scrollers, three ways, twenty values");
    }

    /// At device scale 1.25 Chrome keeps offsets snapped to device pixels (multiples of 0.8 CSS
    /// pixels, recorded as single-precision values), so they reach this function as fractions.
    /// None of them is a tie, so each must round to the one integer less than half a pixel away,
    /// on the same side of zero.
    #[test]
    fn device_snapped_reads_round_to_the_nearest_whole_pixel() {
        let oracle = oracle();
        let scale = oracle["scales"]["1.25"]
            .as_object()
            .expect("scale 1.25 is recorded");
        let mut fractional = 0;
        let mut negative = 0;
        for recorded in scale.values() {
            for reads in recorded["reads"]
                .as_object()
                .expect("reads by way")
                .values()
            {
                for read in reads.as_array().expect("a list of reads") {
                    for observed in [pair(&read[1]), pair(&read[2])] {
                        let (x, y) = whole_scroll_offset((observed[0], observed[1]));
                        for (value, whole) in observed.into_iter().zip([x, y]) {
                            let whole = f64::from(whole);
                            assert!((value - whole).abs() < 0.5, "{value} gave {whole}");
                            assert!(value * whole >= 0.0, "{value} gave {whole}");
                            if value.fract() != 0.0 {
                                fractional += 1;
                            }
                            if value < 0.0 {
                                negative += 1;
                            }
                        }
                    }
                }
            }
        }
        assert!(fractional > 0 && negative > 0);
    }

    /// Named reads of the scale 1.25 recording: the far ends of the classic scroller
    /// (815.2, 864.8) and of the right-to-left one (-815.2), and the right-to-left read after
    /// setting -10.5 (-10.4).
    #[test]
    fn recorded_device_snapped_ends_round_as_whole_pixels() {
        let oracle = oracle();
        let scale = &oracle["scales"]["1.25"];
        let classic = scale["classic"]["reads"]["properties"]
            .as_array()
            .expect("classic reads");
        let rtl = scale["rtl"]["reads"]["properties"]
            .as_array()
            .expect("rtl reads");
        let far = settled_at(classic, 1e9);
        assert_eq!(whole_scroll_offset((far[0], far[1])), (815, 865));
        let start = settled_at(rtl, -1e9);
        assert_eq!(whole_scroll_offset((start[0], start[1])), (-815, 0));
        let near = settled_at(rtl, -10.5);
        assert_eq!(whole_scroll_offset((near[0], near[1])), (-10, 0));
    }

    /// Halves go away from zero on both sides, not to the even neighbour.
    #[test]
    fn halves_round_away_from_zero() {
        assert_eq!(whole_scroll_offset((0.5, -0.5)), (1, -1));
        assert_eq!(whole_scroll_offset((1.5, -1.5)), (2, -2));
        assert_eq!(whole_scroll_offset((2.5, -2.5)), (3, -3));
        assert_eq!(whole_scroll_offset((10.5, -10.5)), (11, -11));
        assert_eq!(whole_scroll_offset((99.5, -99.5)), (100, -100));
    }

    /// Values just off a half go to the nearer integer, and the components are independent.
    #[test]
    fn nearest_integer_on_each_axis() {
        assert_eq!(whole_scroll_offset((0.0, -0.0)), (0, 0));
        assert_eq!(whole_scroll_offset((0.3, -0.3)), (0, 0));
        assert_eq!(whole_scroll_offset((0.7, -0.7)), (1, -1));
        assert_eq!(whole_scroll_offset((99.49, 99.51)), (99, 100));
        assert_eq!(whole_scroll_offset((-99.51, -99.49)), (-100, -99));
        let below_half = 0.5 - f64::EPSILON / 4.0;
        assert!(below_half < 0.5);
        assert_eq!(whole_scroll_offset((below_half, -below_half)), (0, 0));
    }

    /// Non-finite components normalize to zero; finite ones beyond `i32` saturate.
    #[test]
    fn non_finite_and_out_of_range_components_are_defined() {
        assert_eq!(whole_scroll_offset((f64::NAN, f64::NAN)), (0, 0));
        assert_eq!(
            whole_scroll_offset((f64::INFINITY, f64::NEG_INFINITY)),
            (0, 0)
        );
        assert_eq!(whole_scroll_offset((f64::NAN, 2.5)), (0, 3));
        assert_eq!(whole_scroll_offset((3e9, -3e9)), (i32::MAX, i32::MIN));
        assert_eq!(
            whole_scroll_offset((f64::MAX, f64::MIN)),
            (i32::MAX, i32::MIN)
        );
        assert_eq!(
            whole_scroll_offset((2_147_483_646.5, -2_147_483_647.5)),
            (i32::MAX, i32::MIN)
        );
        assert_eq!(
            whole_scroll_offset((2_147_483_647.5, -2_147_483_648.5)),
            (i32::MAX, i32::MIN)
        );
        assert_eq!(
            whole_scroll_offset((2_147_483_646.4, -2_147_483_647.4)),
            (i32::MAX - 1, i32::MIN + 1)
        );
        assert_eq!(
            whole_scroll_offset((f64::MIN_POSITIVE, -f64::MIN_POSITIVE)),
            (0, 0)
        );
    }
}
