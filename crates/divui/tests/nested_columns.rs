//! Columns in columns against pinned Chromium 147.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use div::prelude::*;
use div::StylePreset;
use serde_json::Value;

#[path = "../../div-layout/src/heap_limit.rs"]
mod heap_limit;

/// Adds the boxes of `[tag, style, children, attributes]` to `parent`. Most
/// have no attributes.
fn append(document: &Document, parent: &Element, part: &Value, all: &mut Vec<Element>) {
    let element = Element::create(document, part[0].as_str().unwrap()).unwrap();
    element
        .set_attribute("style", part[1].as_str().unwrap())
        .unwrap();
    for (name, value) in part[3].as_object().into_iter().flatten() {
        let value = value.as_str().unwrap();
        element.set_attribute(name, value).unwrap();
    }
    parent.append_child(&element).unwrap();
    all.push(element.clone());
    for child in part[2].as_array().unwrap() {
        append(document, &element, child, all);
    }
}

/// The client rects of each box of a page of its own.
fn rects(width: f64, boxes: &[Value]) -> Vec<Vec<[f64; 4]>> {
    let document = Document::new(400, 300).unwrap();
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    let body = document.body();
    body.set_attribute("style", "margin:0").unwrap();
    let root = Element::create(&document, "div").unwrap();
    let style =
        format!("position:absolute;left:0;top:0;height:300px;display:flow-root;width:{width}px");
    root.set_attribute("style", &style).unwrap();
    body.append_child(&root).unwrap();
    let mut all = Vec::new();
    for part in boxes {
        append(&document, &root, part, &mut all);
    }
    all.iter()
        .map(|element| {
            let rects = element.client_rects().unwrap();
            rects
                .iter()
                .map(|rect| [rect.x, rect.y, rect.width, rect.height].map(f64::from))
                .collect()
        })
        .collect()
}

/// The boxes, counted in document order, that Div breaks differently. It did
/// so before nested columns were laid out in rows and pieces of their own too,
/// where it finished the case (not `random-9031` and `random-18181`):
/// columns that are to be 1 px high (`max-height: 0`, no room below a
/// spanner), padding and spanners higher than the column, boxes inside a piece
/// that repeats its edges or that was laid out for a higher column, a box in a
/// row of columns that was laid out for the room below a spanner and then goes
/// to the next column (`layout-spanner-row`, `spanner-*`), and `column-fill: auto` without a
/// height, which Div balances.
const DIFFERENT: &[(&str, &[usize])] = &[
    ("columns-max-height-0", &[0, 1]),
    ("columns-full-spanner", &[2]),
    ("columns-full-spanner-more", &[2, 3]),
    ("columns-full-spanner-nested", &[2, 3]),
    ("columns-height-0-nested-20", &[2]),
    ("columns-height-1-nested-20", &[2]),
    ("columns-height-1-nested-max-20", &[1, 2]),
    ("columns-height-3-nested-20", &[2]),
    ("columns-unbreakable-nested", &[1]),
    ("columns-padding", &[1, 2]),
    ("columns-padding-nested", &[1, 2]),
    ("columns-spanner-nested", &[1, 2, 3, 4]),
    ("columns-three-levels", &[5, 6]),
    ("rows-block-2", &[2, 4]),
    ("rows-flex-2", &[2, 4]),
    ("rows-spanner-2", &[1, 3, 4]),
    ("rows-block-10", &[2, 4]),
    ("rows-flex-10", &[2, 4]),
    ("rows-spanner-10", &[1, 2, 3, 4]),
    ("rows-gap-nested", &[3]),
    ("clone-over", &[2]),
    ("clone-over-two-children", &[2, 3]),
    ("clone-over-avoid-child", &[2, 3]),
    ("clone-over-unbreakable-child", &[3]),
    ("clone-over-table", &[2, 3, 4, 5, 6, 7]),
    ("clone-over-table-border", &[2, 3, 4, 5, 6, 7]),
    ("clone-over-flex", &[2]),
    ("clone-over-grid", &[2]),
    ("clone-over-second", &[3]),
    ("clone-over-start-only", &[2]),
    ("clone-over-columns", &[2]),
    ("clone-over-balance", &[2]),
    ("clone-over-auto-balance", &[0, 1, 2]),
    ("clone-under", &[2]),
    ("clone-under-table", &[2, 3, 4]),
    ("clone-under-flex", &[2]),
    ("clone-under-second", &[3]),
    ("auto-clone", &[0, 1, 2, 3]),
    ("auto-slice", &[0, 1, 2, 3]),
    ("auto-grid", &[0, 1, 2, 3, 4]),
    ("auto-nested", &[0, 3]),
    ("auto-nested-13", &[3]),
    ("table-columns", &[2, 3]),
    ("basis-limit-less-nested", &[2]),
    ("basis-flex-limit-only", &[1, 2]),
    ("place-after-spanner", &[1, 2, 3]),
    ("place-below-border", &[0, 1, 2, 3]),
    ("place-in-float", &[1, 2, 3, 4]),
    ("place-second-column", &[2, 4, 5, 6]),
    ("place-next-row", &[1, 4, 5, 6]),
    ("place-next-row-far", &[1, 3, 4, 5]),
    ("place-no-room", &[1, 2, 3, 4, 5, 6, 7, 8]),
    ("place-avoid", &[1, 2, 3, 4]),
    ("place-avoid-spanner", &[1, 2, 3, 4]),
    ("empty-vertical", &[4]),
    ("layout-spanner-row", &[4]),
    ("spanner-direct", &[2, 3, 4, 5]),
    ("spanner-edges", &[2, 3, 4, 5]),
    ("spanner-clone", &[2, 3, 4, 5]),
    ("spanner-balance", &[2, 3, 4, 5]),
    ("spanner-auto", &[0, 2, 3, 4, 5]),
    ("spanner-height", &[5]),
    ("spanner-height-less", &[2, 5]),
    ("spanner-limit", &[2, 3, 4, 5]),
    ("spanner-limit-less", &[2, 3, 4, 5]),
    ("spanner-least", &[2, 3, 4, 5]),
    ("spanner-after", &[2, 3, 4, 5, 6]),
    ("spanner-breakable", &[2, 3, 4, 5]),
    ("random-20173", &[10, 11, 13, 14, 15]),
    ("random-30300", &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13]),
    (
        "random-9031",
        &[
            3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
            26, 27, 28,
        ],
    ),
    (
        "random-18181",
        &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17],
    ),
    ("random-13016", &[4]),
];

/// The heap that a case may take on top of what the process has: no case takes
/// a tenth of it, and one that does not end has it after about a second.
const HEAP_LIMIT: usize = 512 << 20;

/// For a case that does not end and keeps nothing. A busy machine can take
/// many times as long as an idle one, which needs 3 s for all of the cases.
const TIME_LIMIT: Duration = Duration::from_secs(600);

/// Runs `work` and ends the process if that goes over one of the limits.
fn within_limits<T>(name: &str, work: impl FnOnce() -> T) -> T {
    let (done, wait) = mpsc::channel::<()>();
    let (before, start) = (heap_limit::live(), Instant::now());
    std::thread::scope(|scope| {
        scope.spawn(move || {
            while wait.recv_timeout(heap_limit::EVERY) == Err(mpsc::RecvTimeoutError::Timeout) {
                let taken = heap_limit::live().saturating_sub(before);
                if taken > HEAP_LIMIT {
                    heap_limit::end(&format!(
                        "{name}: {taken} bytes on the heap, the limit is {HEAP_LIMIT}"
                    ));
                }
                if start.elapsed() > TIME_LIMIT {
                    heap_limit::end(&format!("{name}: not finished in {TIME_LIMIT:?}"));
                }
            }
        });
        let result = work();
        drop(done);
        result
    })
}

#[test]
fn boxes_break_over_nested_columns_like_in_chromium() {
    let recorded: Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fidelity/fixtures/nested-columns-v1/chromium-linux.json"
    )))
    .unwrap();
    // Layout units are 1/64 px, and a rect holds sums of two.
    let near = |a: &[f64; 4], b: &[f64; 4]| (0..4).all(|i| (a[i] - b[i]).abs() < 2.1 / 64.0);
    let mut wrong = 0;
    let mut slowest = (Duration::ZERO, "");
    let mut without_rect = Vec::new();
    for case in recorded["results"].as_array().unwrap() {
        let name = case["case"].as_str().unwrap();
        let expected: Vec<Vec<[f64; 4]>> = serde_json::from_value(case["rects"].clone()).unwrap();
        let start = Instant::now();
        let rects = within_limits(name, || {
            rects(
                case["width"].as_f64().unwrap(),
                case["boxes"].as_array().unwrap(),
            )
        });
        slowest = slowest.max((start.elapsed(), name));
        assert_eq!(expected.len(), rects.len(), "{name}");
        for (index, (expected, rects)) in expected.iter().zip(&rects).enumerate() {
            if rects.is_empty() && !expected.is_empty() {
                without_rect.push((name, index));
            }
        }
        let different: Vec<usize> = (0..rects.len())
            .filter(|&index| {
                let (a, b) = (&expected[index], &rects[index]);
                a.len() != b.len() || !a.iter().zip(b).all(|(a, b)| near(a, b))
            })
            .collect();
        let known = DIFFERENT
            .iter()
            .find(|known| known.0 == name)
            .map_or(&[][..], |known| known.1);
        if different != known {
            wrong += 1;
            println!("    (\"{name}\", &{different:?}),");
            for index in different.iter().filter(|index| !known.contains(index)) {
                let first = |rects: &[[f64; 4]]| rects.iter().take(4).copied().collect::<Vec<_>>();
                println!(
                    "box {index}: Chromium {} {:?}, Div {} {:?}",
                    expected[*index].len(),
                    first(&expected[*index]),
                    rects[*index].len(),
                    first(&rects[*index])
                );
            }
        }
    }
    let most = heap_limit::most();
    println!("the slowest case: {slowest:?}, the most on the heap at once: {most} bytes");
    assert_eq!(wrong, 0, "cases are not as recorded");
    // The two that are left lose their place to the edges that are repeated.
    let known = [("clone-over-avoid-child", 2), ("clone-over-avoid-child", 3)];
    assert_eq!(without_rect, known, "boxes that are in none of the pieces");
}
