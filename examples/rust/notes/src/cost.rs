//! Run with cargo test --release -p notes -- --ignored --nocapture.
use super::*;
use std::time::Instant;

#[test]
#[ignore = "headless release timing"]
fn open_and_type() {
    for n in [300, 1000] {
        let folder = Folder::new();
        for id in 1..=n {
            std::fs::write(
                folder.0.join(format!("{id}.txt")),
                format!("Note {id}\nPreview"),
            )
            .unwrap();
        }
        let start = Instant::now();
        let mut app = folder.open();
        let opened = start.elapsed();
        app.click(&app.by_role("textbox", "Note"));
        let mut times = Vec::new();
        for _ in 0..11 {
            let start = Instant::now();
            app.type_text("x");
            app.advance_frames(1, 16.);
            times.push(start.elapsed());
        }
        times.sort();
        println!(
            "{n} notes opened in {opened:.2?}, editor key {:.2?}",
            times[5]
        );
    }
}
