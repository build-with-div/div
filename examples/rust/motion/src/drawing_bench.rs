use super::*;

#[test]
fn drawing_bench_motion() {
    div::drawing_bench::run("motion", SIZE, |app| {
        app.document().adopt_stylesheet(&sheet::SHEET).unwrap();
        app.mount(view).unwrap();
        |document: &div::Document, i: u32| {
            if i % 30 == 1 {
                document
                    .element_by_id("play-sequence")
                    .unwrap()
                    .unwrap()
                    .dispatch_click_event()
                    .unwrap();
            }
        }
    });
}
