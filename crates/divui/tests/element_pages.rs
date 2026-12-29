//! What the website's element pages say about Div, where no comparison with a
//! recorded browser covers it: what differs with and without the browser
//! preset, what is not there, and Div's own rules. A failing test here means
//! that a page in `site/src/content/docs/elements` has to change too.

#![cfg(feature = "testing")]

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use std::cell::RefCell;
use std::rc::Rc;

use div::prelude::*;
use div::testing::{Key, TestApp};
use div::typed_style::Display;
use div::{Image, LogicalSize, StylePreset};

const PRESETS: [StylePreset; 2] = [StylePreset::NONE, StylePreset::BROWSER];
/// A box that is the same with both presets.
const BOX: (&str, &str) = ("style", "display:block;width:100px;height:20px");

fn app(preset: StylePreset) -> TestApp {
    TestApp::new(LogicalSize::new(600.0, 800.0)).style_preset(preset)
}

fn make(app: &TestApp, tag: &str, attributes: &[(&str, &str)]) -> Element {
    let element = Element::create(app.document(), tag).unwrap();
    for (name, value) in attributes {
        element.set_attribute(name, value).unwrap();
    }
    app.document().body().append_child(&element).unwrap();
    element
}

fn size(element: &Element) -> Option<(f32, f32)> {
    let rect = element.bounding_rect().unwrap()?;
    Some((rect.width, rect.height))
}

fn display(element: &Element) -> Display {
    element.computed_style().unwrap().display
}

/// The colors inside an element's box, without the page's white.
fn colors(app: &TestApp, element: &Element) -> Vec<[u8; 3]> {
    let rect = element.bounding_rect().unwrap().unwrap();
    let bitmap = app.document().render_to_bitmap().unwrap();
    let mut colors = Vec::new();
    for y in rect.y as usize..(rect.y + rect.height) as usize {
        for x in rect.x as usize..(rect.x + rect.width) as usize {
            let at = y * bitmap.stride() + x * 4;
            let color: [u8; 3] = bitmap.pixels()[at..at + 3].try_into().unwrap();
            if color != [255; 3] && !colors.contains(&color) {
                colors.push(color);
            }
        }
    }
    colors
}

/// Records the named events of `element`.
fn heard(element: &Element, events: &[&'static str]) -> Rc<RefCell<Vec<&'static str>>> {
    let log = Rc::new(RefCell::new(Vec::new()));
    for event in events.iter().copied() {
        let log = log.clone();
        element
            .on(event, move |_: &Event| log.borrow_mut().push(event))
            .unwrap();
    }
    log
}

// elements/index.mdx, div.mdx, input.mdx, meter-progress.mdx, embedded.mdx
#[test]
fn the_preset_decides_the_size_of_text_and_controls() {
    let sizes = |preset| {
        let app = app(preset);
        let h1 = make(&app, "h1", &[]);
        assert_eq!(h1.computed_style().unwrap().color, Color::BLACK);
        let mut sizes = vec![Some((*h1.computed_style().unwrap().font_size(), 0.0))];
        for kind in ["checkbox", "radio", "date", "color", "file", "submit"] {
            sizes.push(size(&make(&app, "input", &[("type", kind)])));
        }
        for tag in ["meter", "progress", "canvas"] {
            sizes.push(size(&make(&app, tag, &[])));
        }
        sizes
    };
    let plain = sizes(StylePreset::NONE);
    assert_eq!(plain[0], Some((16.0, 0.0)));
    assert_eq!(plain[1..9], [Some((0.0, 0.0)); 8]);
    let browser = sizes(StylePreset::BROWSER);
    assert_eq!(browser[0], Some((32.0, 0.0)));
    assert!(browser[1..9].iter().all(|size| size.unwrap().0 > 0.0));
    assert_eq!(browser[7], Some((80.0, 16.0)));
    assert_eq!(browser[8], Some((160.0, 16.0)));
    for sizes in [plain, browser] {
        assert_eq!(sizes[9], Some((300.0, 150.0)));
    }
}

// The unstyled inputs have no swatch or slider track to contribute to the
// widths of intrinsically sized ancestors, even with a percentage width.
#[test]
fn unstyled_color_and_range_inputs_have_no_intrinsic_chrome() {
    let app = app(StylePreset::NONE);
    for kind in ["color", "range"] {
        for width in ["auto", "100%"] {
            let wrapper = make(
                &app,
                "div",
                &[("style", "display:inline-grid;width:min-content")],
            );
            let input = make(
                &app,
                "input",
                &[("type", kind), ("style", &format!("width:{width}"))],
            );
            wrapper.append_child(&input).unwrap();
            assert_eq!(size(&wrapper), Some((0.0, 0.0)), "{kind}, width: {width}");
        }
    }
}

// elements/index.mdx, input.mdx
#[test]
fn hidden_and_dir_need_the_preset_and_hidden_inputs_do_not() {
    for preset in PRESETS {
        let app = app(preset);
        let browser = preset == StylePreset::BROWSER;
        let hidden = make(&app, "input", &[("type", "hidden")]);
        assert_eq!(display(&hidden), Display::None);
        let hidden = make(&app, "p", &[("hidden", "")]);
        assert_eq!(display(&hidden) == Display::None, browser);
        let rtl = make(&app, "p", &[("dir", "rtl")]);
        let direction = *rtl.computed_style().unwrap().direction();
        assert_eq!(direction != make_direction(&app), browser);
    }
}

fn make_direction(app: &TestApp) -> div::typed_style::Direction {
    let element = make(app, "p", &[]);
    let style = element.computed_style().unwrap();
    *style.direction()
}

// elements/index.mdx, input.mdx
#[test]
fn a_datalist_and_its_options_have_no_boxes_by_default() {
    let app = app(StylePreset::BROWSER);
    let list = make(&app, "datalist", &[]);
    let option = Element::create(app.document(), "option").unwrap();
    option.set_text("a suggestion").unwrap();
    list.append_child(&option).unwrap();
    // The Chrome UA defaults capture (label/dl) records display:none and no box.
    assert_eq!(display(&list), Display::None);
    assert_eq!(size(&list), None);
    assert_eq!(size(&option), None);
}

// elements/index.mdx, embedded.mdx
#[test]
fn names_without_behavior_are_inline_or_refused() {
    let app = app(StylePreset::BROWSER);
    for name in ["widget", "slot", "path", "x-card"] {
        assert_eq!(display(&make(&app, name, &[])), Display::Inline, "{name}");
    }
    for name in [
        "area", "base", "head", "link", "meta", "noscript", "script", "style", "template", "title",
        "html", "body", "1x",
    ] {
        let created = Element::create(app.document(), name);
        assert!(matches!(created, Err(Error::UnknownTag(_))), "{name}");
    }
    for name in ["iframe", "object", "embed", "audio"] {
        let element = make(&app, name, &[("src", "https://div.build/")]);
        element.set_text("fallback").unwrap();
    }
}

// elements/button.mdx
#[test]
fn only_a_primary_press_and_release_on_the_button_clicks_it() {
    for preset in PRESETS {
        let mut app = app(preset);
        let button = make(&app, "button", &[BOX]);
        let other = make(&app, "div", &[BOX]);
        let log = heard(&button, &["click", "auxclick", "contextmenu"]);
        app.right_click(&button);
        // On Windows it comes with the release, as `contextmenu_oracle`
        // recorded in Chrome. Off Windows, Div sends it with the press.
        let mut events = ["auxclick", "contextmenu"];
        if !cfg!(windows) {
            events.reverse();
        }
        assert_eq!(log.take(), events);
        let (from, to) = (app.center_of(&other), app.center_of(&button));
        app.drag(from, to, 4);
        assert!(log.take().is_empty());
        app.click(&button);
        assert_eq!(log.take(), ["click"]);
    }
}

// elements/input.mdx, form.mdx
#[test]
fn the_value_attribute_is_live_and_pattern_is_not_checked() {
    for preset in PRESETS {
        let mut app = app(preset);
        let field = make(&app, "input", &[("value", "a"), ("maxlength", "3"), BOX]);
        app.click(&field);
        app.press(Key::End);
        app.type_text("bcd");
        assert_eq!(field.control_value().unwrap().as_deref(), Some("abc"));
        let attribute = field.get_attribute("value").unwrap();
        assert_eq!(attribute.as_deref(), Some("abc"));

        let field = make(&app, "input", &[("pattern", "[0-9]+"), ("value", "a")]);
        assert!(field.check_validity().unwrap());
        let field = make(&app, "input", &[("type", "email"), ("value", "a")]);
        assert!(!field.check_validity().unwrap());
        assert!(!field.validation_message().unwrap().is_empty());

        let number = make(&app, "input", &[("type", "number"), ("value", "4"), BOX]);
        app.click(&number);
        app.press(Key::ArrowUp);
        app.type_text("a");
        assert_eq!(number.control_value().unwrap().as_deref(), Some("5"));
    }
}

// elements/span.mdx
#[test]
fn a_link_takes_focus_and_clicks_and_goes_nowhere() {
    let mut app = app(StylePreset::NONE);
    let link = make(&app, "a", &[("href", "https://div.build"), BOX]);
    let log = heard(&link, &["click"]);
    app.click(&link);
    app.press(Key::Enter);
    assert_eq!(log.take(), ["click", "click"]);
    assert!(link.has_focus().unwrap());
    let plain = make(&app, "a", &[BOX]);
    app.click(&plain);
    assert!(!plain.has_focus().unwrap());
}

// elements/span.mdx: a line is drawn below an inline element's text.
#[test]
fn an_underline_is_drawn_on_an_inline_element() {
    let app = app(StylePreset::NONE);
    let ink = |style: &str| {
        let text = make(&app, "div", &[("style", "width:40px;color:#ff0000")]);
        let span = Element::create(app.document(), "span").unwrap();
        span.set_attribute("style", style).unwrap();
        span.set_text("\u{a0}\u{a0}\u{a0}").unwrap();
        text.append_child(&span).unwrap();
        !colors(&app, &text).is_empty()
    };
    assert!(!ink(""));
    assert!(ink("text-decoration: underline"));
}

// elements/meter-progress.mdx
#[test]
fn gauges_read_their_range() {
    for preset in PRESETS {
        let app = app(preset);
        let gauge = |tag, attributes: &[(&str, &str)]| {
            let element = make(&app, tag, &[attributes, &[BOX]].concat());
            colors(&app, &element)
        };
        let of_100 = gauge("progress", &[("value", "30"), ("max", "100")]);
        assert_eq!(of_100, gauge("progress", &[("value", "0.3")]));
        assert_ne!(of_100, gauge("progress", &[("value", "0"), ("max", "100")]));
        let range = [("low", "0.3"), ("high", "0.7"), ("optimum", "0.1")];
        // Green, yellow and red.
        for (value, bar) in [
            ("0.2", [16, 124, 16]),
            ("0.5", [255, 185, 0]),
            ("0.9", [216, 59, 1]),
        ] {
            let seen = gauge("meter", &[&[("value", value)], &range[..]].concat());
            let bgr = [bar[2], bar[1], bar[0]];
            assert!(seen.contains(&bar) || seen.contains(&bgr), "{value}");
        }
    }
}

// elements/lists.mdx
#[test]
fn an_ordered_list_counts_with_the_preset() {
    use div::typed_style::ListStyleType;
    for (preset, marker) in [
        (StylePreset::NONE, ListStyleType::Disc),
        (StylePreset::BROWSER, ListStyleType::Decimal),
    ] {
        let app = app(preset);
        let list = make(&app, "ol", &[]);
        assert_eq!(*list.computed_style().unwrap().list_style_type(), marker);
    }
}

// elements/textarea.mdx
#[test]
fn a_textarea_draws_its_text_inside_the_padding() {
    for preset in PRESETS {
        let app = app(preset);
        let first_ink = |padding: &str| {
            let style = format!("display:block;border:0;width:99px;height:40px;padding:{padding}");
            let field = make(&app, "textarea", &[("style", &style)]);
            field.set_text("MMM").unwrap();
            assert_eq!(field.control_value().unwrap().as_deref(), Some("MMM"));
            let rect = field.bounding_rect().unwrap().unwrap();
            let bitmap = app.document().render_to_bitmap().unwrap();
            let row = |y: usize| &bitmap.pixels()[y * bitmap.stride()..][..200];
            let top = rect.y as usize;
            (top..top + rect.height as usize).position(|y| row(y).iter().any(|c| *c < 128))
        };
        let plain = first_ink("0").expect("the text");
        assert_eq!(first_ink("30px 0 0"), Some(plain + 30));
    }
}

// elements/img.mdx
#[test]
fn an_image_has_its_natural_size_and_says_how_loading_ended() {
    let png = include_bytes!("../../../site/showcase/assets/landscape.png");
    let image = Image::from_bytes(png.as_slice()).unwrap();
    let mut app = app(StylePreset::NONE);
    let img = make(&app, "img", &[]);
    let log = heard(&img, &["load", "error"]);
    img.set_image(&image).unwrap();
    app.run_until_idle();
    assert_eq!(size(&img), Some((240.0, 150.0)));
    assert_eq!(log.take(), ["load"]);
    img.set_attribute("src", "missing.png").unwrap();
    app.wait_for(|_| !log.borrow().is_empty());
    assert_eq!(log.take(), ["error"]);
    let webp = b"RIFF\x24\0\0\0WEBPVP8 \x18\0\0\0".as_slice();
    assert!(Image::from_bytes(webp).is_err());
}

// CSS 2.2, section 9.4.2: a line that holds only an image is not empty. The
// anonymous line before or after a block used to be dropped with its image.
#[test]
fn an_image_beside_a_block_has_a_line_of_its_own() {
    let png = include_bytes!("../../../site/showcase/assets/landscape.png");
    let image = Image::from_bytes(png.as_slice()).unwrap();
    for image_first in [true, false] {
        let app = app(StylePreset::NONE);
        let parent = make(&app, "div", &[]);
        let img = Element::create(app.document(), "img").unwrap();
        img.set_image(&image).unwrap();
        let caption = Element::create(app.document(), "div").unwrap();
        caption.set_attribute("style", "height: 20px").unwrap();
        for child in [&img, &caption, &img]
            .into_iter()
            .skip(!image_first as usize)
            .take(2)
        {
            parent.append_child(child).unwrap();
        }
        assert_eq!(size(&img), Some((240.0, 150.0)));
        assert!(size(&parent).unwrap().1 >= 170.0);
    }
}

// elements/embedded.mdx
#[test]
fn a_video_takes_its_size_from_attributes_and_styles() {
    for preset in PRESETS {
        let app = app(preset);
        let video = make(&app, "video", &[("width", "160"), ("height", "96")]);
        assert_eq!(size(&video), Some((160.0, 96.0)));
        let style = ("style", "width: 160px; height: 96px");
        assert_eq!(size(&make(&app, "video", &[style])), Some((160.0, 96.0)));
        assert_eq!(size(&make(&app, "video", &[])), Some((300.0, 150.0)));
    }
}

// elements/input.mdx: controls keep their size on a scaled display.
// `native_control_scales.rs` compares every control with Chrome at each scale,
// exactly.
#[test]
fn controls_keep_their_size_on_a_scaled_display() {
    let width = |kind: &str, scale: f64| {
        let metrics = ViewportMetrics::from_logical_size(600.0, 100.0, scale).unwrap();
        let document = Document::with_viewport_metrics(metrics).unwrap();
        document.set_style_preset(StylePreset::BROWSER).unwrap();
        let input = Element::create(&document, "input").unwrap();
        input.set_attribute("type", kind).unwrap();
        document.body().append_child(&input).unwrap();
        size(&input).unwrap().0
    };
    for kind in [
        "checkbox", "radio", "range", "color", "date", "time", "file",
    ] {
        // Up to one device pixel at 2 of rounding, as in Chrome.
        assert!((width(kind, 2.0) - width(kind, 1.0)).abs() <= 0.5, "{kind}");
    }
}

// elements/select.mdx
#[test]
fn a_select_opens_its_list_with_and_without_the_preset() {
    for preset in PRESETS {
        let mut app = app(preset);
        let select = make(&app, "select", &[BOX]);
        let place = "position:absolute;left:400px;top:0;width:50px;height:50px";
        let beside = make(&app, "div", &[("style", place)]);
        for (name, attributes) in [
            ("Light", vec![("value", "light")]),
            ("Dark", vec![("label", "Night")]),
            ("System", vec![("selected", ""), ("value", "system")]),
        ] {
            let option = Element::create(app.document(), "option").unwrap();
            for (attribute, value) in attributes {
                option.set_attribute(attribute, value).unwrap();
            }
            option.set_text(name).unwrap();
            select.append_child(&option).unwrap();
        }
        assert_eq!(select.control_value().unwrap().as_deref(), Some("system"));
        assert_eq!(select.selected_indices().unwrap(), [2]);

        let log = heard(&select, &["input", "change"]);
        app.click(&select);
        assert!(app.document().has_open_popup(), "{preset:?}");
        assert!(select.is_picker_open().unwrap());
        app.press(Key::ArrowUp);
        app.press(Key::Enter);
        assert!(!app.document().has_open_popup());
        // Without a `value` the option's text is the value, not its label.
        assert_eq!(select.control_value().unwrap().as_deref(), Some("Dark"));
        assert_eq!(*log.borrow(), ["input", "change"]);

        // Escape takes the marked option too, and so does a click outside.
        app.press(Key::Enter);
        assert!(select.is_picker_open().unwrap());
        app.press(Key::ArrowDown);
        assert_eq!(select.control_value().unwrap().as_deref(), Some("Dark"));
        app.press(Key::Escape);
        assert!(!select.is_picker_open().unwrap());
        assert_eq!(select.control_value().unwrap().as_deref(), Some("system"));
        app.press(Key::Space);
        app.press(Key::Home);
        app.click(&beside);
        assert!(!select.is_picker_open().unwrap());
        assert_eq!(select.control_value().unwrap().as_deref(), Some("light"));
    }
}

// elements/select.mdx
#[test]
fn a_select_without_a_chosen_option_takes_the_first_and_a_list_box_takes_several() {
    let app = app(StylePreset::BROWSER);
    let fill = |select: &Element| {
        for name in ["One", "Two", "Three"] {
            let option = Element::create(app.document(), "option").unwrap();
            option.set_text(name).unwrap();
            select.append_child(&option).unwrap();
        }
    };
    let drop_down = make(&app, "select", &[]);
    fill(&drop_down);
    assert_eq!(drop_down.control_value().unwrap().as_deref(), Some("One"));

    let several = make(&app, "select", &[("multiple", "")]);
    fill(&several);
    assert_eq!(several.selected_indices().unwrap(), [0; 0]);
    several.set_selected_indices(&[0, 2]).unwrap();
    assert_eq!(several.selected_indices().unwrap(), [0, 2]);
    // A list box shows its rows in the page and is taller with more of them.
    let two = make(&app, "select", &[("size", "2")]);
    fill(&two);
    let height = |select: &Element| size(select).unwrap().1;
    assert!(height(&two) > height(&drop_down));
    assert!(height(&several) > height(&two));
}

// elements/select.mdx: without the preset the options are also drawn inside
// the closed box.
#[test]
fn a_closed_select_hides_its_options_with_the_preset_only() {
    for (preset, shown) in PRESETS.into_iter().zip([true, false]) {
        let app = app(preset);
        let select = make(&app, "select", &[]);
        let option = Element::create(app.document(), "option").unwrap();
        option.set_text("Light").unwrap();
        select.append_child(&option).unwrap();
        assert_eq!(size(&option).is_some(), shown);
    }
}

// elements/details.mdx: what opens it, its event and its triangle.
#[test]
fn a_press_or_a_key_on_the_summary_opens_its_details() {
    for (preset, marker) in PRESETS.into_iter().zip([Display::Block, Display::ListItem]) {
        let mut app = app(preset);
        let details = make(&app, "details", &[]);
        let summary = Element::create(app.document(), "summary").unwrap();
        let inside = Element::create(app.document(), "span").unwrap();
        inside.set_text("More").unwrap();
        summary.append_child(&inside).unwrap();
        details.append_child(&summary).unwrap();
        app.advance_frame(16.0);
        assert_eq!(display(&summary), marker);
        let log = heard(&details, &["toggle", "input", "change"]);
        for (target, open) in [(&inside, true), (&summary, false)] {
            app.click(target);
            app.advance_frame(16.0);
            assert!(summary.has_focus().unwrap());
            assert_eq!(details.is_open().unwrap(), open);
            assert_eq!(log.take(), ["toggle"]);
        }
        for (key, open) in [(Key::Enter, true), (Key::Space, false), (Key::Space, true)] {
            app.press(key);
            app.advance_frame(16.0);
            assert_eq!(details.is_open().unwrap(), open);
            assert_eq!(log.take(), ["toggle"]);
        }
        // The same event from code.
        details.set_open(false).unwrap();
        app.advance_frame(16.0);
        assert!(!details.is_open().unwrap());
        assert_eq!(log.take(), ["toggle"]);
    }
}
