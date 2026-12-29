//! RFC 0006 A3: the frames a native window gets carry their damage, and a
//! presenter that copies only the damage onto the frame it showed ends with
//! the frame itself.
#![cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]

use div::{App, Document, Element, ViewportMetrics, WindowOptions};
use div_platform::{PlatformApplication, PlatformEvent, SoftwareFrame};

/// The buffer a presenter shows after presenting `frame` onto `shown`.
/// Returns whether only the damage was copied.
fn present(shown: &mut Option<SoftwareFrame>, frame: &SoftwareFrame) -> bool {
    let partial = match (shown.as_mut(), frame.damage.as_deref()) {
        (Some(buffer), Some(damage))
            if (buffer.width, buffer.height, buffer.stride)
                == (frame.width, frame.height, frame.stride) =>
        {
            for rect in damage {
                assert!(rect.x + rect.width <= frame.width && rect.y + rect.height <= frame.height);
                for y in rect.y as usize..(rect.y + rect.height) as usize {
                    let start = y * frame.stride + rect.x as usize * 4;
                    let end = start + rect.width as usize * 4;
                    buffer.pixels[start..end].copy_from_slice(&frame.pixels[start..end]);
                }
            }
            true
        }
        _ => {
            *shown = Some(frame.clone());
            false
        }
    };
    let buffer = shown.as_ref().unwrap();
    assert!(
        buffer.pixels == frame.pixels,
        "the presented buffer differs from the frame"
    );
    partial
}

fn boxes(document: &Document, count: usize) -> Vec<Element> {
    (0..count)
        .map(|index| {
            let element = Element::create(document, "div").unwrap();
            element
                .set_attribute(
                    "style",
                    &format!(
                        "width: {}px; height: 30px; margin: 3.5px; background: rgb({}, 90, 200); opacity: 0.8",
                        40 + index * 13,
                        index * 20
                    ),
                )
                .unwrap();
            element.set_text(&format!("box {index}")).unwrap();
            document.body().append_child(&element).unwrap();
            element
        })
        .collect()
}

#[test]
fn presenting_only_the_damage_gives_the_whole_frame() {
    let document = Document::new(900, 600).unwrap();
    let elements = boxes(&document, 8);
    let mut app = App::from_document(document.clone(), WindowOptions::default()).unwrap();
    let mut shown = None;
    let first = app.render(0.0).unwrap();
    assert_eq!(first.damage, None, "the first frame");
    assert!(!present(&mut shown, &first));

    let changes: Vec<(&str, Box<dyn Fn()>)> = vec![
        ("background", {
            let e = elements[0].clone();
            Box::new(move || {
                e.set_attribute("style", "width: 40px; height: 30px; background: black")
                    .unwrap()
            })
        }),
        ("text", {
            let e = elements[3].clone();
            Box::new(move || e.set_text("a longer label").unwrap())
        }),
        ("append", {
            let d = document.clone();
            Box::new(move || {
                let element = Element::create(&d, "div").unwrap();
                element.set_text("appended").unwrap();
                d.body().append_child(&element).unwrap();
            })
        }),
        ("remove", {
            let e = elements[5].clone();
            Box::new(move || e.remove().unwrap())
        }),
        ("nothing", Box::new(|| {})),
    ];
    let mut partial = 0;
    for (name, change) in &changes {
        change();
        let frame = app.render(0.0).unwrap();
        let copied_only_damage = present(&mut shown, &frame);
        assert!(copied_only_damage, "{name}");
        partial += 1;
        if *name == "nothing" {
            assert_eq!(frame.damage.as_deref(), Some(&[][..]), "{name}");
        } else {
            assert_ne!(frame.damage.as_deref(), Some(&[][..]), "{name}");
        }
    }
    assert_eq!(partial, changes.len());

    // A new size has no damage, so it is presented whole.
    app.event(PlatformEvent::Resized(
        ViewportMetrics::from_physical_size(700, 500, 1.0).unwrap(),
    ))
    .unwrap();
    let resized = app.render(0.0).unwrap();
    assert_eq!(resized.damage, None);
    assert!(!present(&mut shown, &resized));
    elements[1].set_text("after the resize").unwrap();
    let next = app.render(0.0).unwrap();
    assert!(present(&mut shown, &next));
}
