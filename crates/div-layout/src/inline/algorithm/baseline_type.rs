//! The baseline type an inline formatting context aligns on.
//!
//! Every line of an inline formatting context lines its content up on one
//! dominant baseline. With `dominant-baseline: auto` that baseline depends
//! only on the formatting context root's `writing-mode` and
//! `text-orientation` (CSS Inline Layout 3, §4.1 "Dominant Baselines: the
//! `dominant-baseline` property"; CSS Writing Modes 4, §4.2 "Text
//! Baselines"). Font metrics on the line are then measured from that
//! baseline, and atomic inlines without a baseline of their own get one
//! synthesized for it (CSS Inline Layout 3, §A.3 "Synthesizing Baselines for
//! Atomic Inlines"; CSS Writing Modes 4, §4.3 "Atomic Inline Baselines").

use div_style::{TextOrientation, WritingMode};
use div_text::FontBaseline;

/// The baseline type of an inline formatting context whose root has the
/// computed `writing_mode` and `text_orientation`: its dominant baseline when
/// `dominant-baseline` is `auto`.
///
/// The rules, in order:
///
/// - **Horizontal typographic mode: alphabetic.** `horizontal-tb` lines are
///   horizontal and `text-orientation` has no effect on them (CSS Writing
///   Modes 4, §5.1 "Orienting Text"). `sideways-rl` and `sideways-lr` lines are
///   vertical, but their typographic mode is horizontal: all text is typeset
///   sideways whatever `text-orientation` says (CSS Writing Modes 4, §3.2,
///   the `sideways-rl` and `sideways-lr` values). `auto` is alphabetic in both
///   cases (CSS Inline Layout 3, §4.1).
/// - **Vertical typographic mode, `text-orientation: sideways`: alphabetic.**
///   All text lies sideways, as in a horizontal line turned 90° clockwise
///   (CSS Writing Modes 4, §5.1 and §4.2).
/// - **Vertical typographic mode, `mixed` or `upright`: central.** Some or all
///   text stands upright, so glyphs centre on the line (CSS Writing Modes 4,
///   §4.2; CSS Inline Layout 3, §4.1).
///
/// The recorded Chrome 147 lines in
/// `tests/fidelity/fixtures/baseline-type-v1/chromium-linux.json` agree on all
/// fifteen combinations of the five writing modes and three orientations.
pub(super) fn line_baseline_type(
    writing_mode: WritingMode,
    text_orientation: TextOrientation,
) -> FontBaseline {
    if !has_vertical_typographic_mode(writing_mode) {
        return FontBaseline::Alphabetic;
    }
    match text_orientation {
        TextOrientation::Sideways => FontBaseline::Alphabetic,
        TextOrientation::Mixed | TextOrientation::Upright => FontBaseline::Central,
    }
}

/// Whether text in `writing_mode` is set in vertical typographic mode: only
/// `vertical-rl` and `vertical-lr`. `horizontal-tb` is horizontal in both
/// writing and typographic mode; `sideways-rl` and `sideways-lr` have vertical
/// lines but a horizontal typographic mode (CSS Writing Modes 4, §3.2 "Block
/// Flow Direction: the `writing-mode` property").
fn has_vertical_typographic_mode(writing_mode: WritingMode) -> bool {
    match writing_mode {
        WritingMode::VerticalRl | WritingMode::VerticalLr => true,
        WritingMode::HorizontalTb | WritingMode::SidewaysRl | WritingMode::SidewaysLr => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WRITING_MODES: [WritingMode; 5] = [
        WritingMode::HorizontalTb,
        WritingMode::VerticalRl,
        WritingMode::VerticalLr,
        WritingMode::SidewaysRl,
        WritingMode::SidewaysLr,
    ];

    const ORIENTATIONS: [TextOrientation; 3] = [
        TextOrientation::Mixed,
        TextOrientation::Upright,
        TextOrientation::Sideways,
    ];

    /// The Chrome 147 recording of one line per writing mode and orientation.
    const ORACLE: &str = "../../tests/fidelity/fixtures/baseline-type-v1/chromium-linux.json";

    /// CSS Inline Layout 3, §4.1: `auto` is alphabetic in horizontal writing
    /// modes, whatever `text-orientation` says (CSS Writing Modes 4, §5.1:
    /// the property has no effect in horizontal typographic mode).
    #[test]
    fn horizontal_lines_are_alphabetic_for_every_orientation() {
        for orientation in ORIENTATIONS {
            assert_eq!(
                line_baseline_type(WritingMode::HorizontalTb, orientation),
                FontBaseline::Alphabetic,
                "horizontal-tb, {orientation:?}"
            );
        }
    }

    /// CSS Writing Modes 4, §4.2: central when text in vertical typographic
    /// mode is `mixed` or `upright`.
    #[test]
    fn vertical_upright_or_mixed_text_is_central() {
        for mode in [WritingMode::VerticalRl, WritingMode::VerticalLr] {
            for orientation in [TextOrientation::Mixed, TextOrientation::Upright] {
                assert_eq!(
                    line_baseline_type(mode, orientation),
                    FontBaseline::Central,
                    "{mode:?}, {orientation:?}"
                );
            }
        }
    }

    /// CSS Writing Modes 4, §4.2 and §5.1: vertical lines of sideways text
    /// align on the alphabetic baseline.
    #[test]
    fn vertical_sideways_text_is_alphabetic() {
        for mode in [WritingMode::VerticalRl, WritingMode::VerticalLr] {
            assert_eq!(
                line_baseline_type(mode, TextOrientation::Sideways),
                FontBaseline::Alphabetic,
                "{mode:?}"
            );
        }
    }

    /// CSS Writing Modes 4, §3.2: `sideways-rl` and `sideways-lr` typeset all
    /// text sideways, so `text-orientation` cannot make them central.
    #[test]
    fn sideways_writing_modes_are_alphabetic_for_every_orientation() {
        for mode in [WritingMode::SidewaysRl, WritingMode::SidewaysLr] {
            for orientation in ORIENTATIONS {
                assert_eq!(
                    line_baseline_type(mode, orientation),
                    FontBaseline::Alphabetic,
                    "{mode:?}, {orientation:?}"
                );
            }
        }
    }

    fn writing_mode_named(name: &str) -> Option<WritingMode> {
        WRITING_MODES
            .into_iter()
            .find(|&mode| writing_mode_name(mode) == name)
    }

    fn writing_mode_name(mode: WritingMode) -> &'static str {
        match mode {
            WritingMode::HorizontalTb => "horizontal-tb",
            WritingMode::VerticalRl => "vertical-rl",
            WritingMode::VerticalLr => "vertical-lr",
            WritingMode::SidewaysRl => "sideways-rl",
            WritingMode::SidewaysLr => "sideways-lr",
        }
    }

    fn orientation_named(name: &str) -> Option<TextOrientation> {
        ORIENTATIONS
            .into_iter()
            .find(|&orientation| orientation_name(orientation) == name)
    }

    fn orientation_name(orientation: TextOrientation) -> &'static str {
        match orientation {
            TextOrientation::Mixed => "mixed",
            TextOrientation::Upright => "upright",
            TextOrientation::Sideways => "sideways",
        }
    }

    /// A box's extent along the line's block axis, `(start, size)`, from a
    /// recorded `[x, y, width, height]` rectangle.
    fn block_extent(case: &serde_json::Value, id: &str, horizontal: bool) -> (f64, f64) {
        let rect: Vec<f64> = case[id]
            .as_array()
            .unwrap_or_else(|| panic!("{id} has a rectangle"))
            .iter()
            .map(|v| v.as_f64().expect("rectangle values are numbers"))
            .collect();
        assert_eq!(rect.len(), 4, "{id} is [x, y, w, h]");
        if horizontal {
            (rect[1], rect[3])
        } else {
            (rect[0], rect[2])
        }
    }

    /// The baseline type Chrome used for a recorded line, read from where it
    /// put two atomic inlines that have no baseline of their own: the empty
    /// inline-block (`ib`) and the image (`img`). Each gets a synthesized
    /// baseline: its centre for central, its under margin edge for
    /// alphabetic (CSS Writing Modes 4, §4.3; CSS Inline Layout 3, §A.3). Both
    /// sit on the line's dominant baseline, so their centres meet on a
    /// central line and one pair of block-axis edges meets on an alphabetic
    /// one. Their block sizes differ, so at most one of these can hold.
    fn recorded_baseline(case: &serde_json::Value, horizontal: bool) -> FontBaseline {
        let (ib_start, ib_size) = block_extent(case, "ib", horizontal);
        let (img_start, img_size) = block_extent(case, "img", horizontal);
        assert_ne!(ib_size, img_size, "the two boxes need different sizes");
        let centres_meet = ib_start + ib_size / 2.0 == img_start + img_size / 2.0;
        let edges_meet = ib_start == img_start || ib_start + ib_size == img_start + img_size;
        match (centres_meet, edges_meet) {
            (true, false) => FontBaseline::Central,
            (false, true) => FontBaseline::Alphabetic,
            other => panic!("the boxes show no single baseline: {other:?}"),
        }
    }

    /// Chrome 147 on Linux (`baseline-type-v1/chromium-linux.json`): every
    /// recorded combination of `writing-mode` and `text-orientation` aligns
    /// on the baseline this function returns, and the recording covers all
    /// fifteen.
    #[test]
    fn matches_the_chrome_recording() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(ORACLE);
        let json = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
        let oracle: serde_json::Value = serde_json::from_str(&json).expect("the oracle is JSON");
        assert_eq!(oracle["chromium"].as_str(), Some("147.0.7727.50"));
        let cases = oracle["results"]
            .as_array()
            .expect("the oracle has results");

        let mut seen = Vec::new();
        for case in cases {
            let computed = &case["computed"];
            let mode_text = computed["writing_mode"].as_str().expect("a writing mode");
            let orientation_text = computed["text_orientation"]
                .as_str()
                .expect("a text orientation");
            let mode = writing_mode_named(mode_text)
                .unwrap_or_else(|| panic!("unknown writing mode {mode_text}"));
            let orientation = orientation_named(orientation_text)
                .unwrap_or_else(|| panic!("unknown text orientation {orientation_text}"));
            assert_eq!(case["writing_mode"].as_str(), Some(mode_text));
            assert_eq!(case["text_orientation"].as_str(), Some(orientation_text));

            assert_eq!(
                line_baseline_type(mode, orientation),
                recorded_baseline(case, mode.is_horizontal()),
                "{mode_text}, {orientation_text}"
            );
            seen.push((mode, orientation));
        }

        for mode in WRITING_MODES {
            for orientation in ORIENTATIONS {
                assert_eq!(
                    seen.iter().filter(|&&c| c == (mode, orientation)).count(),
                    1,
                    "{}, {} is recorded once",
                    writing_mode_name(mode),
                    orientation_name(orientation)
                );
            }
        }
    }
}
