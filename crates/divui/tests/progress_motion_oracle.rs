//! The moving bar of a progress element without a value against pinned
//! Chromium 147.
//!
//! `tests/fidelity/fixtures/progress-motion-v1/chromium.json` comes from
//! `tools/qualification/capture_progress_motion.py`: where the bars were in
//! screenshots, and the page's clock before and after each. Chromium moves
//! them every 125 ms, at the next frame, to where the time that has passed
//! puts them.

use div::prelude::*;
use div::StylePreset;
use serde_json::Value;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/progress-motion-v1/chromium.json");
/// Chromium draws 60 frames a second.
const FRAME: f64 = 1000.0 / 60.0;
const ROUND: u32 = 2500;
const STEP: u32 = 125;

/// A bar of a fifth of the track, `time` milliseconds after it started.
fn bar(direction: &str, width: i32, time: u32) -> [i64; 2] {
    let time = i64::from(time % ROUND);
    let round = i64::from(ROUND);
    let length = i64::from(width) / 5;
    let start = time.min(round - time) * (i64::from(width) - length) / (round / 2);
    if direction == "rtl" {
        [i64::from(width) - start - length, i64::from(width) - start]
    } else {
        [start, start + length]
    }
}

/// Whether the bars are where `time` puts them. The track's round ends hide
/// some of a bar's pixels there, so edges near them don't count.
fn are_at(bars: &[Vec<i64>], widths: &[(String, i32)], time: u32) -> bool {
    const HIDDEN: i64 = 4;
    bars.iter().zip(widths).all(|(found, (direction, width))| {
        let wanted = bar(direction, *width, time);
        let ends = HIDDEN..=i64::from(*width) - HIDDEN;
        found
            .iter()
            .zip(wanted)
            .all(|(found, wanted)| *found == wanted || !ends.contains(&wanted))
    })
}

fn spans(document: &Document, widths: &[(String, i32)]) -> Vec<Vec<i64>> {
    let picture = document.render_to_bitmap().unwrap();
    let red = |x: i32, y: i32| {
        let at = ((y * picture.width() as i32 + x) * 4) as usize;
        let pixel = &picture.pixels()[at..at + 3];
        pixel[0] > 200 && pixel[1] < 60
    };
    widths
        .iter()
        .enumerate()
        .map(|(index, (_, width))| {
            let row = 18 + 30 * index as i32;
            let mut columns = (0..*width).filter(|x| red(20 + x, row));
            let first = columns.next().unwrap();
            vec![
                i64::from(first),
                i64::from(columns.last().unwrap_or(first) + 1),
            ]
        })
        .collect()
}

#[test]
fn a_bar_without_a_value_moves_as_in_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let widths: Vec<(String, i32)> = serde_json::from_value(oracle["widths"].clone()).unwrap();
    let document = Document::new(600, 200).unwrap();
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    let mut elements = Vec::new();
    for (index, (direction, width)) in widths.iter().enumerate() {
        let bar = Element::create(&document, "progress").unwrap();
        let top = 10 + 30 * index;
        let style = format!(
            "position:absolute;left:20px;top:{top}px;width:{width}px;height:16px;accent-color:red"
        );
        bar.set_attribute("dir", direction).unwrap();
        bar.set_attribute("style", &style).unwrap();
        document.body().append_child(&bar).unwrap();
        elements.push(bar);
    }
    document.update_all().unwrap();
    assert!(document.is_animating().unwrap());
    let samples = oracle["samples"].as_array().unwrap();
    let recorded: Vec<Vec<Vec<i64>>> = samples
        .iter()
        .map(|sample| serde_json::from_value(sample["bars"].clone()).unwrap())
        .collect();
    // When Chromium's bars started is not recorded. One such moment must
    // explain every sample, with all of its bars at one time: at most a step
    // and the wait for two frames before the screenshot.
    let explained = |start: f64| {
        let late = f64::from(STEP) + 2.0 * FRAME;
        let at = |sample: &Value, name: &str| sample[name].as_f64().unwrap() - start;
        samples
            .iter()
            .zip(&recorded)
            .filter(|(sample, bars)| {
                let from = (at(sample, "before") - late).max(0.0) as u32;
                let to = at(sample, "after").max(0.0) as u32;
                (from..=to).any(|time| are_at(bars, &widths, time))
            })
            .count()
    };
    let first = samples[0]["after"].as_f64().unwrap();
    let best = (0..=first as u32)
        .map(|start| explained(start.into()))
        .max();
    assert_eq!(best, Some(samples.len()), "samples that one start explains");

    // Div is at the same places, a step apart, for more than a round.
    for time in (0..ROUND + 500).step_by(25) {
        document.advance_time(f64::from(time)).unwrap();
        document.update_all().unwrap();
        let shown = spans(&document, &widths);
        let step = time - time % STEP;
        assert!(are_at(&shown, &widths, step), "at {time} ms: {shown:?}");
    }
    // A bar with a value doesn't move.
    for bar in &elements {
        bar.set_attribute("value", "0.5").unwrap();
    }
    document.update_all().unwrap();
    assert!(!document.is_animating().unwrap());
}
