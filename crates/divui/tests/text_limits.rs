//! Public API cases from the pinned Chromium 147 text-limits capture.

use div::{Document, Element};

fn oracle() -> serde_json::Value {
    serde_json::from_str(include_str!(
        "../../../tests/fidelity/fixtures/text-limits-v1/chromium-linux.json"
    ))
    .unwrap()
}

#[test]
fn textarea_default_is_child_text_even_with_a_value_attribute() {
    let capture = oracle();
    assert_eq!(capture["chromium"], "147.0.7727.50");
    let document = Document::new(400, 300).unwrap();
    let form = Element::create(&document, "form").unwrap();
    let area = Element::create(&document, "textarea").unwrap();
    document.body().append_child(&form).unwrap();
    form.append_child(&area).unwrap();
    let read = |step: usize| {
        let row = &capture["textarea"][step];
        let expected = row[1].as_str().unwrap();
        assert_eq!(
            area.control_value().unwrap().as_deref(),
            Some(expected),
            "{}",
            row[0]
        );
    };
    read(0);
    area.set_text("one").unwrap();
    read(1);
    area.create_text_child("\ntwo").unwrap();
    read(2);
    area.set_attribute("value", "attribute").unwrap();
    read(3);
    area.set_text("").unwrap();
    read(4);
    area.create_text_child("a").unwrap();
    let bold = Element::create(&document, "b").unwrap();
    bold.set_text("bold").unwrap();
    area.append_child(&bold).unwrap();
    area.create_text_child("c").unwrap();
    read(5);
    area.set_text("\nx\r\ny\rz").unwrap();
    read(6);
    area.set_control_value("typed").unwrap();
    assert_eq!(
        area.get_attribute("value").unwrap().as_deref(),
        Some("attribute")
    );
    read(7);
    area.set_text("later").unwrap();
    read(8);
    form.reset().unwrap();
    read(9);
    area.set_text("after reset").unwrap();
    read(10);
}

fn ahem_document(capture: &serde_json::Value) -> Document {
    use std::sync::Arc;

    let document = Document::new(320, 240).unwrap();
    document
        .register_font_face(
            Arc::<[u8]>::from(include_bytes!("../../div-text/fonts/Ahem.ttf").as_slice()),
            div::FontFaceDescriptor::new("Ahem"),
        )
        .unwrap();
    document
        .body()
        .set_attribute("style", capture["body"].as_str().unwrap())
        .unwrap();
    document
}

type Ids = std::collections::BTreeMap<String, Element>;

fn build(document: &Document, parent: &Element, node: &serde_json::Value, ids: &mut Ids) {
    if let Some(text) = node.as_str() {
        parent.create_text_child(text).unwrap();
        return;
    }
    let child = Element::create(document, node[0].as_str().unwrap()).unwrap();
    for (name, value) in node[1].as_object().unwrap() {
        let value = value.as_str().unwrap();
        child.set_attribute(name, value).unwrap();
        if name == "id" {
            ids.insert(value.to_owned(), child.clone());
        }
    }
    for item in node[2].as_array().unwrap() {
        build(document, &child, item, ids);
    }
    parent.append_child(&child).unwrap();
}

fn spans(mut dark_at: impl FnMut(usize) -> bool, end: usize) -> Vec<[usize; 2]> {
    let mut spans = Vec::new();
    let mut start = None;
    for at in 0..=end {
        match (at < end && dark_at(at), start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                spans.push([from, at]);
                start = None;
            }
            _ => {}
        }
    }
    spans
}

fn assert_layout(capture: &serde_json::Value, name: &str) {
    let document = ahem_document(capture);
    let case = &capture["layouts"][name];
    let mut ids = Ids::new();
    for node in case["children"].as_array().unwrap() {
        build(&document, &document.body(), node, &mut ids);
    }
    for (id, box_) in case["boxes"].as_object().unwrap() {
        let rect = ids[id].bounding_rect().unwrap().unwrap();
        let expected: [f32; 4] = serde_json::from_value(box_["rect"].clone()).unwrap();
        assert_eq!(
            [rect.x, rect.y, rect.width, rect.height],
            expected,
            "{name}: {id}"
        );
    }
    let bitmap = document.render_to_bitmap().unwrap();
    let dark = |x, y| bitmap.pixels()[y * bitmap.stride() + x * 4] < 128;
    for row in case["rows"].as_array().unwrap() {
        let y = row[0].as_u64().unwrap() as usize;
        let expected: Vec<[usize; 2]> = serde_json::from_value(row[1].clone()).unwrap();
        assert_eq!(
            spans(|x| dark(x, y), bitmap.width() as usize),
            expected,
            "{name}: row {y}"
        );
    }
    for column in case["columns"].as_array().unwrap() {
        let x = column[0].as_u64().unwrap() as usize;
        let expected: Vec<[usize; 2]> = serde_json::from_value(column[1].clone()).unwrap();
        assert_eq!(
            spans(|y| dark(x, y), bitmap.height() as usize),
            expected,
            "{name}: column {x}"
        );
    }
}

#[test]
fn legacy_clamp_needs_the_vertical_legacy_box() {
    let capture = oracle();
    for name in [
        "clamp-2",
        "clamp-exact",
        "clamp-block",
        "clamp-flow-root",
        "clamp-in-grid",
    ] {
        assert_layout(&capture, name);
    }
    let document = ahem_document(&capture);
    let div = Element::create(&document, "div").unwrap();
    for text in ["0", "-1", "2.5", "auto", "3 'x'"] {
        assert!(div.set_style("-webkit-line-clamp", text).is_err(), "{text}");
    }
    for text in ["none", "1", "3", "calc(1 + 1)", "var(--limit, 2)"] {
        div.set_style("-webkit-line-clamp", text).unwrap();
    }
}

#[test]
fn standard_clamp_does_not_require_legacy_display() {
    // CSS Overflow 4, § Line Clamping: the Nth line stays in flow, and
    // remaining lines are discarded. This count uses the capture's font.
    let capture = oracle();
    let document = ahem_document(&capture);
    let div = Element::create(&document, "div").unwrap();
    div.set_attribute("style", "width:100px; line-clamp:2")
        .unwrap();
    div.set_text("aaa bbb ccc ddd eee fff ggg hhh iii jjj kkk")
        .unwrap();
    document.body().append_child(&div).unwrap();
    assert_eq!(div.bounding_rect().unwrap().unwrap().height, 20.0);
    div.set_style("line-clamp", "none").unwrap();
    assert_eq!(div.bounding_rect().unwrap().unwrap().height, 60.0);
}

#[test]
fn content_sizing_uses_editor_text_and_wraps_at_used_width() {
    let capture = oracle();
    for name in [
        "field-input-empty",
        "field-input-value-placeholder",
        "field-input-spaces",
        "field-input-max",
        "field-textarea-lines",
        "field-textarea-last-newline",
        "field-textarea-width",
        "field-textarea-max-width",
        "field-textarea-full",
        "field-textarea-grown",
        "field-textarea-max-height",
        "field-textarea-height",
    ] {
        assert_layout(&capture, name);
    }
    let document = ahem_document(&capture);
    let mut ids = Ids::new();
    for node in capture["layouts"]["field-textarea-full"]["children"]
        .as_array()
        .unwrap()
    {
        build(&document, &document.body(), node, &mut ids);
    }
    let area = &ids["t"];
    let check = |sample: &str| {
        let height = capture["layouts"][sample]["boxes"]["t"]["rect"][3]
            .as_f64()
            .unwrap();
        assert_eq!(
            f64::from(area.bounding_rect().unwrap().unwrap().height),
            height
        );
    };
    check("field-textarea-full");
    area.set_control_value("a\nb\nc\nd\ne\nf\ng").unwrap();
    check("field-textarea-grown");
    area.set_control_value("abc").unwrap();
    check("field-textarea-full");
}

#[test]
fn ellipsis_goes_at_inline_end_in_each_writing_direction() {
    let capture = oracle();
    for name in [
        "dots-ltr",
        "dots-rtl",
        "dots-vertical-rl-ltr",
        "dots-vertical-rl-rtl",
        "dots-vertical-lr-ltr",
        "dots-vertical-lr-rtl",
        "dots-sideways-rl-ltr",
        "dots-sideways-rl-rtl",
        "dots-sideways-lr-ltr",
        "dots-sideways-lr-rtl",
    ] {
        assert_layout(&capture, name);
    }
}

#[test]
fn ellipsis_does_not_hide_a_line_start_atomic_inline() {
    assert_layout(&oracle(), "dots-atomic-first");
}

fn wrap_line_starts(case: &serde_json::Value, mode: &str) -> Vec<usize> {
    let capture = oracle();
    let document = ahem_document(&capture);
    let div = Element::create(&document, "div").unwrap();
    div.set_attribute(
        "style",
        &format!(
            "font:{};width:{}px;{};text-wrap:{mode}",
            case["font"].as_str().unwrap(),
            case["width"],
            case["style"].as_str().unwrap()
        ),
    )
    .unwrap();
    let mut words = Vec::new();
    for (index, word) in case["words"].as_array().unwrap().iter().enumerate() {
        if let Some(text) = word.as_str() {
            if index > 0 && !case["words"][index - 1].is_null() {
                div.create_text_child(" ").unwrap();
            }
            let span = Element::create(&document, "span").unwrap();
            span.set_text(text).unwrap();
            div.append_child(&span).unwrap();
            words.push(span);
        } else {
            div.append_child(&Element::create(&document, "br").unwrap())
                .unwrap();
        }
    }
    document.body().append_child(&div).unwrap();
    let mut starts = Vec::new();
    let mut top: Option<f32> = None;
    for (index, word) in words.iter().enumerate() {
        let y = word.client_rects().unwrap()[0].y;
        if top.is_none_or(|old| y > old + 1.0) {
            starts.push(index);
            top = Some(y);
        }
    }
    starts
}

#[test]
fn wrap_balance_and_pretty_use_the_captured_line_breaks() {
    let capture = oracle();
    for index in [0, 3, 4, 5, 14, 20, 23, 38] {
        let case = &capture["wraps"][index];
        for (mode, recorded) in [
            ("wrap", "auto"),
            ("balance", "balance"),
            ("pretty", "pretty"),
        ] {
            let expected: Vec<usize> =
                serde_json::from_value(case["lines"][recorded].clone()).unwrap();
            assert_eq!(
                wrap_line_starts(case, mode),
                expected,
                "paragraph {index}: {mode}"
            );
        }
    }
}

#[test]
fn line_clamp_shorthand_sets_and_resets_its_marker() {
    // CSS Overflow 4, Line Clamping and Block Overflow Ellipsis.
    use div::typed_style::BlockEllipsis;
    let capture = oracle();
    let document = ahem_document(&capture);
    let div = Element::create(&document, "div").unwrap();
    div.set_style("width", "100px").unwrap();
    div.set_text("aaa bbb ccc ddd eee fff").unwrap();
    document.body().append_child(&div).unwrap();
    div.set_style("line-clamp", "no-ellipsis 2").unwrap();
    assert_eq!(div.bounding_rect().unwrap().unwrap().height, 20.0);
    assert_eq!(
        div.computed_style().unwrap().block_ellipsis(),
        &BlockEllipsis::NoEllipsis
    );
    div.set_style("line-clamp", "2 'more'").unwrap();
    assert_eq!(
        div.computed_style().unwrap().block_ellipsis(),
        &BlockEllipsis::String("more".into())
    );
    div.set_style("line-clamp", "2").unwrap();
    assert_eq!(
        div.computed_style().unwrap().block_ellipsis(),
        &BlockEllipsis::Auto
    );
    for text in ["0", "2 3", "none no-ellipsis", "2 auto 'x'"] {
        assert!(div.set_style("line-clamp", text).is_err(), "{text}");
    }
}

#[test]
fn unfocused_input_ellipsizes_value_and_placeholder() {
    let capture = oracle();
    assert_layout(&capture, "dots-input");
    // Placeholder glyph ink starts one column earlier in Div. Check the
    // captured marker's inline-end edge independently of that glyph edge.
    let document = ahem_document(&capture);
    let case = &capture["layouts"]["dots-placeholder"];
    for node in case["children"].as_array().unwrap() {
        build(&document, &document.body(), node, &mut Ids::new());
    }
    let bitmap = document.render_to_bitmap().unwrap();
    let row = &case["rows"][0];
    let y = row[0].as_u64().unwrap() as usize;
    let actual = spans(
        |x| bitmap.pixels()[y * bitmap.stride() + x * 4] < 128,
        bitmap.width() as usize,
    );
    let expected: Vec<[usize; 2]> = serde_json::from_value(row[1].clone()).unwrap();
    assert_eq!(actual.last().unwrap()[1], expected.last().unwrap()[1]);
}
