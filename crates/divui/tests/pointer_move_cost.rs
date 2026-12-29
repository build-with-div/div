//! Time dispatch on a page without scroll bars. No wall-clock threshold.
use div::prelude::*;
use div::{PointerInput, PointerInputKind};
use std::time::Instant;

#[test]
fn moves_over_the_last_of_six_thousand_boxes() {
    let document = Document::with_viewport_metrics(
        ViewportMetrics::from_logical_size(640.0, 6100.0, 1.0).unwrap(),
    )
    .unwrap();
    let body = document.body();
    body.set_attribute("style", "margin:0").unwrap();
    let mut last = body.clone();
    for _ in 0..6000 {
        last = Element::create(&document, "div").unwrap();
        last.set_attribute("style", "height:1px").unwrap();
        body.append_child(&last).unwrap();
    }
    let batch = |count| {
        for i in 0..count {
            let x = 20.0 + (i % 100) as f32;
            document
                .dispatch_pointer_input(PointerInput::mouse(PointerInputKind::Move, x, 5999.5))
                .unwrap();
        }
    };
    batch(100);
    assert!(last.is_hovered().unwrap());
    let count = if cfg!(debug_assertions) { 10 } else { 2000 };
    let mut samples = [0.0; 9];
    for sample in &mut samples {
        let start = Instant::now();
        batch(count);
        *sample = start.elapsed().as_secs_f64() * 1e6 / f64::from(count);
    }
    assert!(last.is_hovered().unwrap());
    samples.sort_by(f64::total_cmp);
    eprintln!(
        "microseconds per move, median {:.3}, batches {samples:.3?}",
        samples[4]
    );
}
