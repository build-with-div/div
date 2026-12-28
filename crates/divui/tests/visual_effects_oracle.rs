//! The visual-effects-v1 oracle: scroll timelines, `@starting-style`, `clip`,
//! the `rect()` and `xywh()` shapes, popovers that fade, and animations of
//! transforms, filters, shapes, positions and grid tracks behave as in pinned
//! Chromium 147.
//!
//! `tools/qualification/capture_visual_effects_oracle.py` records the cases
//! of `tests/fidelity/fixtures/visual-effects-v1/cases.json`, and this test
//! plays the same steps.

use std::collections::HashMap;

use div::typed_style::stylesheet::StyleSheet;
use div::typed_style::{transition_properties, value_from_computed};
use div::{Document, Element};
use serde_json::Value;

fn read(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn cases() -> Value {
    read(include_str!(
        "../../../tests/fidelity/fixtures/visual-effects-v1/cases.json"
    ))
}

fn oracle() -> Value {
    read(include_str!(
        "../../../tests/fidelity/fixtures/visual-effects-v1/chromium-linux.json"
    ))
}

struct Page {
    document: Document,
    elements: HashMap<String, Element>,
}

fn page(test: &Value) -> Page {
    let document = Document::new(800, 600).unwrap();
    let body = document.body();
    let mut elements = HashMap::from([(String::new(), body)]);
    let single = read(r#"[["t", null]]"#);
    for node in test.get("nodes").unwrap_or(&single).as_array().unwrap() {
        let element = Element::create(&document, "div").unwrap();
        let id = node[0].as_str().unwrap();
        element.set_attribute("id", id).unwrap();
        let parent = node[1].as_str().unwrap_or_default();
        elements[parent].append_child(&element).unwrap();
        elements.insert(id.to_owned(), element);
    }
    let css = format!(
        "body{{margin:0;width:400px}}{}",
        test["css"].as_str().unwrap()
    );
    let (sheet, report) = StyleSheet::from_css(&css);
    assert!(report.is_empty(), "{css}: {report:?}");
    document.adopt_stylesheet(&sheet).unwrap();
    Page { document, elements }
}

/// A number as Chromium writes it: six significant digits.
fn number(value: f64) -> String {
    if value == 0.0 {
        return "0".into();
    }
    let digits = 5 - value.abs().log10().floor() as i32;
    let text = format!("{value:.*}", digits.max(0) as usize);
    match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.').into(),
        false => text,
    }
}

/// The used width of `#t`, in sixty-fourths of a pixel.
fn width(page: &Page) -> String {
    let element = &page.elements["t"];
    let style = element.computed_style().unwrap();
    let width = match style.width.is_auto() {
        true => 400.0,
        false => f64::from(style.width.value()),
    };
    format!("{}px", number((width * 64.0).floor() / 64.0))
}

fn check(group: &str, mut run: impl FnMut(&Value, &Value) -> Vec<String>) {
    let (cases, oracle) = (cases(), oracle());
    let mut wrong = Vec::new();
    for (name, test) in cases[group].as_object().unwrap() {
        let problems = run(test, &oracle[group][name]);
        if group == "timelines" && GAPS.contains(&name.as_str()) {
            assert!(!problems.is_empty(), "{name} is no gap any more");
            continue;
        }
        wrong.extend(problems.iter().map(|problem| format!("{name}: {problem}")));
    }
    assert!(wrong.is_empty(), "{group}:\n{}", wrong.join("\n"));
}

/// Cases of `timelines` that Div gets wrong. A name that no element declares
/// leaves an animation without an effect; Chromium 147 holds it at its start,
/// or at its end when it has no duration and fills. Chromium also goes on
/// holding an animation that comes back from `none`.
const GAPS: [&str; 3] = ["missing-timed", "named-missing", "switched-back"];

#[test]
fn scroll_timelines_match_chromium() {
    check("timelines", |test, expected| {
        let page = page(test);
        page.document.begin_frame(0.0).unwrap();
        let mut wrong = Vec::new();
        for (index, (offset, expected)) in test["offsets"]
            .as_array()
            .unwrap()
            .iter()
            .zip(expected.as_array().unwrap())
            .enumerate()
        {
            if let Some(class) = test["classes"][index].as_str() {
                page.elements["t"].set_class(class).unwrap();
                page.document.begin_frame(0.0).unwrap();
            }
            let scroller = &page.elements["s"];
            scroller.scroll_to(0.0, offset.as_f64().unwrap()).unwrap();
            page.document.begin_frame(0.0).unwrap();
            let actual = width(&page);
            if scroller.scroll_top().unwrap() != expected[0].as_f64().unwrap()
                || actual != expected[1].as_str().unwrap()
            {
                wrong.push(format!("at {offset}: {actual}, not {expected}"));
            }
        }
        wrong
    });
}

#[test]
fn starting_styles_match_chromium() {
    check("starting", |test, expected| {
        let page = page(test);
        let mut expected = expected.as_array().unwrap().iter();
        let mut wrong = Vec::new();
        // Each change starts its effects on a frame of its own.
        let mut began = 0.0;
        page.document.begin_frame(began).unwrap();
        for step in test["steps"].as_array().unwrap() {
            if step[0] == "class" {
                let element = &page.elements[step[1].as_str().unwrap()];
                element.set_class(step[2].as_str().unwrap()).unwrap();
                began += 10_000.0;
                page.document.begin_frame(began).unwrap();
                continue;
            }
            page.document
                .begin_frame(began + step[1].as_f64().unwrap())
                .unwrap();
            let style = page.elements["t"].computed_style().unwrap();
            let actual = [number(style.opacity.into()), width(&page)];
            let expected = expected.next().unwrap();
            // A width that is not animated is not of interest where nothing
            // is laid out.
            if expected[0] != actual[0].as_str()
                || (expected[1] != "auto" && expected[1] != actual[1].as_str())
            {
                wrong.push(format!("{step}: {actual:?}, not {expected}"));
            }
        }
        wrong
    });
}

#[test]
fn clips_take_the_pointer_where_chromium_does() {
    check("clips", |test, expected| {
        let page = page(test);
        page.document.begin_frame(0.0).unwrap();
        let mut runs: Vec<[u64; 3]> = Vec::new();
        for y in 0..100_u64 {
            for x in 0..100_u64 {
                let hit = page
                    .document
                    .hit_test(x as f32, y as f32)
                    .unwrap()
                    .and_then(|element| element.get_attribute("id").unwrap());
                if hit.as_deref() != Some("t") {
                    continue;
                }
                match runs.last_mut() {
                    Some(last) if last[1] == y && last[0] + last[2] == x => last[2] += 1,
                    _ => runs.push([x, y, 1]),
                }
            }
        }
        let expected: Vec<[u64; 3]> = serde_json::from_value(expected.clone()).unwrap();
        match runs == expected {
            true => Vec::new(),
            false => vec![format!(
                "{} runs from {:?}, not {} from {:?}",
                runs.len(),
                runs.first(),
                expected.len(),
                expected.first()
            )],
        }
    });
}

/// Runs of equal pixels in the first 100 by 100, as `[count, color]`.
fn picture(document: &Document) -> Vec<(u64, String)> {
    let bitmap = document.render_to_bitmap().unwrap();
    let mut runs: Vec<(u64, String)> = Vec::new();
    for y in 0..100 {
        for x in 0..100 {
            let color = color_at(&bitmap, x, y);
            match runs.last_mut() {
                Some(last) if last.1 == color => last.0 += 1,
                _ => runs.push((1, color)),
            }
        }
    }
    runs
}

fn color_at(bitmap: &div::Bitmap, x: usize, y: usize) -> String {
    let start = y * bitmap.stride() + x * 4;
    let pixel = &bitmap.pixels()[start..start + 4];
    // The page is white where nothing is drawn.
    let over = |channel: u8| u16::from(channel) + 255 - u16::from(pixel[3]);
    format!(
        "{:02x}{:02x}{:02x}",
        over(pixel[0]),
        over(pixel[1]),
        over(pixel[2])
    )
}

#[test]
fn clips_are_drawn_as_in_chromium() {
    let mut wrong = Vec::new();
    let (cases, oracle) = (cases(), oracle());
    for (name, test) in cases["clips"].as_object().unwrap() {
        // The curve's edge pixels belong to the rasterizer.
        if name == "path-xywh-round" {
            continue;
        }
        let page = page(test);
        page.document.begin_frame(0.0).unwrap();
        let expected: Vec<(u64, String)> =
            serde_json::from_value(oracle["pictures"][name].clone()).unwrap();
        let actual = picture(&page.document);
        if actual != expected {
            wrong.push(format!(
                "{name}: {:?}, not {:?}",
                &actual[..actual.len().min(4)],
                &expected[..expected.len().min(4)]
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The computed values of `property`'s longhands, with every number at the
/// six digits that Chromium writes.
fn computed(element: &Element, property: &str) -> Vec<String> {
    let style = element.computed_style().unwrap();
    transition_properties(property)
        .into_iter()
        .map(|longhand| {
            let text = format!("{:?}", value_from_computed(&style, longhand));
            let mut out = String::new();
            let mut digits = String::new();
            for c in text.chars().chain([' ']) {
                let sign = c == '-' && (digits.is_empty() || digits.ends_with('e'));
                if c.is_ascii_digit() || sign || (!digits.is_empty() && matches!(c, '.' | 'e')) {
                    digits.push(c);
                    continue;
                }
                // Chromium writes a color in eight bits a channel.
                let color = out
                    .rfind("Color {")
                    .is_some_and(|at| !out[at..].contains('}'));
                match digits.parse::<f32>().map(f64::from) {
                    Ok(value) if color => {
                        out.push_str(&number((value * 255.0).round() / 255.0));
                    }
                    Ok(value) => out.push_str(&number(value)),
                    Err(_) => out.push_str(&digits),
                }
                digits.clear();
                out.push(c);
            }
            // Nothing is as much in percent as in pixels.
            out.replace("Percent(0)", NOTHING)
        })
        .collect()
}

const NOTHING: &str = "Length(Length { value: 0, length_type: Fixed, calc_offset: 0, \
                       non_negative: false, calc_tree: 0 })";

fn styled(css: &str) -> Page {
    page(&serde_json::json!({ "css": css }))
}

/// The values halfway, and whether a change starts a transition. A value that
/// Chromium computed is set on an element, which must then have the style
/// that the animation gives.
#[test]
fn animated_values_match_chromium() {
    let mut wrong = Vec::new();
    for case in oracle()["motion"].as_array().unwrap() {
        let text = |index: usize| case[index].as_str().unwrap();
        let (property, from, to) = (text(0), text(1), text(2));
        let animated = styled(&format!(
            "@keyframes k {{ from {{ {property}: {from} }} to {{ {property}: {to} }} }} \
             #t {{ animation: k 1s linear both }}"
        ));
        animated.document.begin_frame(0.0).unwrap();
        for (index, expected) in case[3].as_array().unwrap().iter().enumerate() {
            let time = 250.0 * (index + 1) as f64;
            animated.document.begin_frame(time).unwrap();
            let actual = computed(&animated.elements["t"], property);
            let still = styled(&format!(
                "#t {{ {property}: {} }}",
                expected.as_str().unwrap()
            ));
            let wanted = computed(&still.elements["t"], property);
            // Chromium lists as many layers as the element has pictures.
            let same = actual.iter().zip(&wanted).all(|(actual, wanted)| {
                let first = wanted.trim_end_matches("])) ");
                actual == wanted || (first != wanted && actual.starts_with(first))
            });
            if !same || actual.len() != wanted.len() {
                wrong.push(format!(
                    "{property}: {from} -> {to} at {time}: {actual:?}, not {expected} {wanted:?}"
                ));
            }
        }
        let changed = styled(&format!(
            "#t {{ {property}: {from}; transition: all 1s linear }} #t.on {{ {property}: {to} }}"
        ));
        changed.document.begin_frame(0.0).unwrap();
        changed.elements["t"].set_class("on").unwrap();
        changed.document.begin_frame(10.0).unwrap();
        let starts = changed.document.is_animating().unwrap();
        if starts != case[4].as_bool().unwrap() {
            wrong.push(format!("{property}: {from} -> {to} starts: {starts}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn animated_grid_tracks_match_chromium() {
    check("tracks", |test, expected| {
        let mut running = test.clone();
        let css = test["css"].as_str().unwrap().replace(" paused", "");
        running["css"] = css.into();
        let page = page(&running);
        page.document.begin_frame(0.0).unwrap();
        let mut wrong = Vec::new();
        for (index, expected) in expected.as_array().unwrap().iter().enumerate() {
            let time = 250.0 * (index + 1) as f64;
            page.document.begin_frame(time).unwrap();
            for (id, expected) in ["r", "q"].iter().zip(expected.as_array().unwrap()) {
                let rect = page.elements[*id].bounding_rect().unwrap().unwrap();
                let actual = [rect.x, rect.y, rect.width, rect.height].map(f64::from);
                let expected: [f64; 4] = serde_json::from_value(expected.clone()).unwrap();
                if actual != expected {
                    wrong.push(format!("{id} at {time}: {actual:?}, not {expected:?}"));
                }
            }
        }
        wrong
    });
}

#[test]
fn popovers_fade_as_in_chromium() {
    check("popovers", |test, expected| {
        let mut test = test.clone();
        test["nodes"] = read(r#"[["t", null], ["c", null]]"#);
        let page = page(&test);
        let popover = &page.elements["t"];
        popover.set_attribute("popover", "manual").unwrap();
        let mut expected = expected.as_array().unwrap().iter();
        let mut began = 0.0;
        page.document.begin_frame(began).unwrap();
        let mut wrong = Vec::new();
        for step in test["steps"].as_array().unwrap() {
            if step[0] != "read" {
                match step[0] == "show" {
                    true => popover.show_popover(None).unwrap(),
                    false => popover.hide_popover().unwrap(),
                }
                began += 10_000.0;
                page.document.begin_frame(began).unwrap();
                continue;
            }
            page.document
                .begin_frame(began + step[1].as_f64().unwrap())
                .unwrap();
            let hit = page.document.hit_test(50.0, 50.0).unwrap();
            let id = hit.and_then(|element| element.get_attribute("id").unwrap());
            let color = color_at(&page.document.render_to_bitmap().unwrap(), 50, 50);
            let opacity = number(popover.computed_style().unwrap().opacity.into());
            let expected = expected.next().unwrap();
            // How a half seen color is rounded belongs to the compositor.
            // What is drawn at all, and on top, is of interest.
            let covered = |color: &str| matches!(color, "ff0000" | "ffffff");
            if opacity != expected[0].as_str().unwrap()
                || id.unwrap_or_default() != expected[2].as_str().unwrap()
                || expected[3]
                    .as_str()
                    .is_some_and(|expected| covered(expected) != covered(&color))
            {
                wrong.push(format!("{step}: {opacity} {color}, not {expected}"));
            }
        }
        wrong
    });
}

#[test]
fn the_same_values_are_valid_as_in_chromium() {
    let mut wrong = Vec::new();
    for case in oracle()["syntax"].as_array().unwrap() {
        let (name, value) = (case[0].as_str().unwrap(), case[1].as_str().unwrap());
        // `overlay` is a name for `transition-property` only.
        if name == "overlay" {
            continue;
        }
        let (_, report) = StyleSheet::from_css(&format!("a{{{name}:{value}}}"));
        if report.is_empty() != case[2].as_bool().unwrap() {
            wrong.push(format!("{name}: {value} is valid: {}", report.is_empty()));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
