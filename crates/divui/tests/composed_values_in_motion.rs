//! A value in the middle of a transition draws and takes the pointer as the
//! same value does when a rule sets it: what is joined from several
//! properties, such as `translate` with `transform` or the layers of a
//! background, is joined again on each frame.

use div::prelude::*;
use div::typed_style::stylesheet::StyleSheet;

const BASE: &str = "
    body { margin: 0px }
    #outer { padding: 40px; background-color: rgb(240, 240, 240) }
    #t { width: 80px; height: 40px; background-color: rgb(0, 0, 255) }
    #fixed { position: fixed; left: 10px; top: 10px; width: 20px; height: 20px;
             background-color: rgb(255, 0, 0) }
";

fn page(rule: &str) -> (Document, Element) {
    let document = Document::new(200, 200).unwrap();
    let mut parent = document.body();
    for id in ["outer", "t", "fixed"] {
        let element = Element::create(&document, "div").unwrap();
        element.set_attribute("id", id).unwrap();
        parent.append_child(&element).unwrap();
        parent = element;
    }
    let css = format!("{BASE}{rule}");
    let (sheet, report) = StyleSheet::from_css(&css);
    assert!(report.is_empty(), "{report:?}");
    document.adopt_stylesheet(&sheet).unwrap();
    document.begin_frame(0.0).unwrap();
    let element = parent.parent().unwrap().unwrap();
    (document, element)
}

fn hits(document: &Document) -> Vec<Option<String>> {
    (0..20)
        .flat_map(|y| (0..20).map(move |x| (x, y)))
        .map(|(x, y)| {
            let hit = document
                .hit_test(x as f32 * 10.0 + 5.0, y as f32 * 10.0 + 5.0)
                .unwrap();
            hit.and_then(|element| element.get_attribute("id").unwrap())
        })
        .collect()
}

/// The first pixel that differs, with both colors.
fn difference(a: &Document, b: &Document) -> Option<(usize, usize, Vec<u8>, Vec<u8>)> {
    let (a, b) = (a.render_to_bitmap().unwrap(), b.render_to_bitmap().unwrap());
    let at = a
        .pixels()
        .iter()
        .zip(b.pixels())
        .position(|(a, b)| a != b)?;
    let start = at / 4 * 4;
    let pixel = |bitmap: &div::Bitmap| bitmap.pixels()[start..start + 4].to_vec();
    Some((
        start % a.stride() / 4,
        start / a.stride(),
        pixel(&a),
        pixel(&b),
    ))
}

#[test]
fn a_moving_box_is_drawn_and_hit_like_one_at_rest() {
    const STRIPES: &str = "linear-gradient(90deg, rgb(0, 255, 0) 50%, rgb(0, 0, 0) 50%)";
    let background = format!("background-image: {STRIPES}; background-size: 40px 20px");
    let mask = format!("mask-image: {STRIPES}; mask-size: 40px 20px; mask-repeat: no-repeat");
    let picture = format!("background-image: {STRIPES}");
    // The property, the rest of the rule, both ends and the middle.
    for (property, other, from, to, middle) in [
        ("translate", "", "none", "60px 20px", "30px 10px"),
        ("rotate", "", "none", "90deg", "45deg"),
        ("scale", "", "none", "2", "1.5"),
        (
            "translate",
            "transform: rotate(30deg)",
            "10px",
            "60px",
            "35px",
        ),
        (
            "transform",
            "translate: 20px; scale: 0.5",
            "none",
            "rotate(90deg)",
            "rotate(45deg)",
        ),
        ("translate", "rotate: 30deg", "20px", "none", "10px"),
        (
            "transform",
            "",
            "none",
            "translate(40px)",
            "translate(20px)",
        ),
        ("perspective", "", "100px", "300px", "200px"),
        ("filter", "", "none", "blur(8px)", "blur(4px)"),
        ("clip-path", "", "inset(0px)", "inset(20px)", "inset(10px)"),
        (
            "background-position",
            &background,
            "0px 0px",
            "20px 10px",
            "10px 5px",
        ),
        (
            "background-size",
            &picture,
            "20px 20px",
            "40px 40px",
            "30px 30px",
        ),
        ("background-image", "", "none", STRIPES, STRIPES),
        ("mask-position", &mask, "0px 0px", "20px 10px", "10px 5px"),
        ("mask-size", &mask, "20px 20px", "40px 40px", "30px 30px"),
        ("margin-inline-start", "", "0px", "40px", "20px"),
        ("margin-inline", "", "0px", "40px", "20px"),
        (
            "padding-inline-start",
            "direction: rtl",
            "0px",
            "40px",
            "20px",
        ),
    ] {
        let behavior = if property == "background-image" {
            "allow-discrete"
        } else {
            ""
        };
        let (moving, element) = page(&format!(
            "#t {{ {other}; {property}: {from};
                   transition: {property} 100ms linear {behavior} }}
             #t.on {{ {property}: {to} }}"
        ));
        let at = |value: &str| page(&format!("#t {{ {other}; {property}: {value} }}")).0;
        moving.render_to_bitmap().unwrap();
        element.set_class("on").unwrap();
        moving.begin_frame(1000.0).unwrap();
        for (time, value) in [(1050.0, middle), (1100.0, to)] {
            moving.begin_frame(time).unwrap();
            let still = at(value);
            assert_eq!(difference(&moving, &still), None, "{property} at {time}");
            assert_eq!(hits(&moving), hits(&still), "{property} at {time}");
        }
        element.set_class("").unwrap();
        moving.begin_frame(2000.0).unwrap();
        moving.begin_frame(2200.0).unwrap();
        assert_eq!(difference(&moving, &at(from)), None, "{property} at rest");
        assert_eq!(hits(&moving), hits(&at(from)), "{property} at rest");
    }
}

/// `transform` reads as it was written, without the other three.
#[test]
fn transform_reads_without_the_individual_properties() {
    let (_, element) = page("#t { translate: 10px; transform: scale(2) }");
    let style = element.computed_style().unwrap();
    let read = |property| div::typed_style::value_from_computed(&style, property);
    let written = |property, text| div::typed_style::parse_literal(property, text).unwrap();
    use div::typed_style::StyleProperty as P;
    assert_eq!(read(P::Transform), written(P::Transform, "scale(2)"));
}
