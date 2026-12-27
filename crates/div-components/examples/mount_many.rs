//! Time mounting many components one by one into a page with [`PRESET`].
//!
//! `cargo run --release -p div-components --example mount_many [-- COUNT PRESET]`,
//! where PRESET is `on` or `off`. Each component is its own `mount_view` into
//! the body, with a style and layout update after it if the third argument is
//! `update`. It is a measurement, not a test.

use std::time::Instant;

use div::prelude::*;
use div_components::*;

#[inline(never)]
fn mount_one(body: &Element, index: usize) {
    let view = match index % 4 {
        0 => view! { <Button>{format!("Button {index}")}</Button> }.into_view(),
        1 => view! { <Badge>{format!("Badge {index}")}</Badge> }.into_view(),
        2 => view! {
            <Card css={&[]}>
                <CardHeader>
                    <CardTitle>{format!("Card {index}")}</CardTitle>
                    <CardDescription>"What it is about"</CardDescription>
                </CardHeader>
                <CardContent><p>"Content"</p></CardContent>
            </Card>
        }
        .into_view(),
        _ => view! { <Label>{format!("Label {index}")}</Label> }.into_view(),
    };
    mount_view(body, view);
}

/// A debug build needs more stack than Windows gives the main thread.
fn main() {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(measure)
        .expect("a thread")
        .join()
        .expect("the measurement");
}

fn measure() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let count: usize = arguments
        .first()
        .map_or(80, |count| count.parse().expect("a number"));
    let preset = arguments.get(1).is_none_or(|value| value != "off");
    let updates = arguments.get(2).is_some_and(|value| value == "update");
    let document = Document::new(800, 600).expect("a document");
    if preset {
        document.set_style_preset(PRESET).expect("the preset");
    }
    let start = Instant::now();
    let mut marks = Vec::new();
    with_document(&document, || {
        create_scope(|| {
            let body = document.body();
            for index in 0..count {
                let one = Instant::now();
                mount_one(&body, index);
                if updates {
                    document.update_all().expect("an update");
                }
                marks.push(one.elapsed().as_secs_f64() * 1000.0);
            }
        });
    });
    let mounted = start.elapsed().as_secs_f64() * 1000.0;
    let start = Instant::now();
    document.update_all().expect("an update");
    let updated = start.elapsed().as_secs_f64() * 1000.0;
    let quarter = (count / 4).max(1);
    let mean = |marks: &[f64]| marks.iter().sum::<f64>() / marks.len() as f64;
    println!(
        "{count} components, preset {preset}, updates {updates}: mounted in {mounted:.1} ms, \
         first quarter {:.2} ms each, last quarter {:.2} ms each, update {updated:.1} ms",
        mean(&marks[..quarter]),
        mean(&marks[count - quarter..]),
    );
}
