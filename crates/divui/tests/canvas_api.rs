//! The `<canvas>` API (RFC 0008 §3): `HtmlCanvasElement`, its 2D context, and
//! a drawn canvas showing in the next frame without an explicit commit.

use div::canvas::CanvasStyleValue;
use div::prelude::*;
use div::Bitmap;
use div::{
    CanvasRenderingContext2d, CanvasRenderingContext2dSettings, DomException, HtmlCanvasElement,
};
use std::cell::RefCell;
use std::rc::Rc;

fn document() -> Document {
    Document::new(400, 200).unwrap()
}

fn canvas_in(document: &Document) -> HtmlCanvasElement {
    let canvas = HtmlCanvasElement::create(document).unwrap();
    document.body().append_child(canvas.element()).unwrap();
    canvas
}

fn context(canvas: &HtmlCanvasElement) -> CanvasRenderingContext2d {
    canvas
        .get_context_2d(CanvasRenderingContext2dSettings::default())
        .unwrap()
        .expect("a fresh canvas has no other context")
}

/// The bitmap's pixel at (x, y), as its four bytes in the compositor's order.
fn pixel(bitmap: &Bitmap, x: usize, y: usize) -> [u8; 4] {
    let offset = y * bitmap.stride() + x * 4;
    bitmap.pixels()[offset..offset + 4].try_into().unwrap()
}

/// Green is the second byte in both RGBA and BGRA.
fn is_green(pixel: [u8; 4]) -> bool {
    pixel == [0, 255, 0, 255]
}

#[test]
fn a_canvas_is_300_by_150_until_its_size_is_set() {
    let document = document();
    let canvas = canvas_in(&document);
    assert_eq!(
        (canvas.width().unwrap(), canvas.height().unwrap()),
        (300, 150)
    );

    canvas.set_width(640).unwrap();
    canvas.set_height(0).unwrap();
    assert_eq!(
        (canvas.width().unwrap(), canvas.height().unwrap()),
        (640, 0)
    );
    assert_eq!(
        canvas.element().get_attribute("width").unwrap().as_deref(),
        Some("640")
    );

    // HTML's reflection of `unsigned long`: past 2147483647, the default.
    canvas.set_width(u32::MAX).unwrap();
    assert_eq!(
        canvas.element().get_attribute("width").unwrap().as_deref(),
        Some("300")
    );

    // The attribute's own parsing rules: leading digits, else the default.
    canvas.element().set_attribute("height", "75px").unwrap();
    assert_eq!(canvas.height().unwrap(), 75);
    canvas.element().set_attribute("height", "-5").unwrap();
    assert_eq!(canvas.height().unwrap(), 150);
}

#[test]
fn only_a_canvas_element_is_a_canvas() {
    let document = document();
    let div = Element::create(&document, "div").unwrap();
    assert!(HtmlCanvasElement::from_element(&div).is_none());

    let element = Element::create(&document, "canvas").unwrap();
    let canvas = HtmlCanvasElement::from_element(&element).expect("a canvas");
    assert_eq!(canvas.width().unwrap(), 300);
}

#[test]
fn every_get_context_call_reaches_the_same_context() {
    let document = document();
    let canvas = canvas_in(&document);
    let first = context(&canvas);
    first.set_fill_style("#00ff00");
    first.fill_rect(0.0, 0.0, 1.0, 1.0);

    let second = context(&HtmlCanvasElement::from_element(canvas.element()).unwrap());
    assert_eq!(
        second.fill_style(),
        CanvasStyleValue::Color("#00ff00".to_owned())
    );
    let data = second.get_image_data(0, 0, 1, 1).unwrap();
    assert_eq!(data.data(), &[0, 255, 0, 255]);
    assert_eq!(second.canvas().width().unwrap(), 300);
}

#[test]
fn setting_a_size_clears_the_bitmap_and_resets_the_state() {
    let document = document();
    let canvas = canvas_in(&document);
    let context = context(&canvas);
    context.set_fill_style("#00ff00");
    context.translate(5.0, 5.0);
    context.fill_rect(-5.0, -5.0, 2.0, 2.0);

    canvas.set_width(300).unwrap();
    assert_eq!(
        context.fill_style(),
        CanvasStyleValue::Color("#000000".to_owned())
    );
    assert_eq!(context.get_transform(), [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    assert_eq!(context.get_image_data(0, 0, 1, 1).unwrap().data(), &[0; 4]);
}

#[test]
fn throwing_members_return_the_web_error() {
    let document = document();
    let context = context(&canvas_in(&document));
    assert_eq!(
        context.arc(0.0, 0.0, -1.0, 0.0, 1.0, false),
        Err(DomException::INDEX_SIZE)
    );
    assert_eq!(context.arc(0.0, 0.0, 1.0, 0.0, 1.0, false), Ok(()));
    assert_eq!(
        context.get_image_data(0, 0, 0, 1).unwrap_err().name(),
        "IndexSizeError"
    );
    assert_eq!(
        context
            .create_radial_gradient(0.0, 0.0, -1.0, 0.0, 0.0, 1.0)
            .unwrap_err(),
        DomException::INDEX_SIZE
    );
}

#[test]
fn a_bitmap_too_large_loses_the_context_until_it_fits() {
    let document = document();
    let canvas = canvas_in(&document);
    canvas.set_width(100_000).unwrap();
    canvas.set_height(100_000).unwrap();
    let context = context(&canvas);
    assert!(context.is_context_lost());
    context.fill_rect(0.0, 0.0, 10.0, 10.0);
    assert_eq!(context.line_width(), 1.0);

    canvas.set_width(10).unwrap();
    canvas.set_height(10).unwrap();
    assert!(!context.is_context_lost());
    context.set_fill_style("#00ff00");
    context.fill_rect(0.0, 0.0, 10.0, 10.0);
    assert_eq!(
        context.get_image_data(9, 9, 1, 1).unwrap().data(),
        &[0, 255, 0, 255]
    );
}

#[test]
fn a_drawn_canvas_shows_in_the_next_frame_without_a_commit() {
    let document = document();
    let canvas = canvas_in(&document);
    let context = context(&canvas);
    // (150, 75) is inside the canvas whatever the body's margin.
    assert!(!is_green(pixel(
        &document.render_to_bitmap().unwrap(),
        150,
        75
    )));

    context.set_fill_style("#00ff00");
    context.fill_rect(0.0, 0.0, 300.0, 150.0);
    assert!(is_green(pixel(
        &document.render_to_bitmap().unwrap(),
        150,
        75
    )));

    context.clear_rect(0.0, 0.0, 300.0, 150.0);
    assert!(!is_green(pixel(
        &document.render_to_bitmap().unwrap(),
        150,
        75
    )));
}

#[test]
fn drawing_in_an_animation_frame_callback_shows_in_that_frame() {
    let document = document();
    let canvas = canvas_in(&document);
    let context = Rc::new(RefCell::new(Some(context(&canvas))));
    let drawn = context.clone();
    document.request_animation_frame(move |_| {
        let context = drawn.borrow_mut().take().unwrap();
        context.set_fill_style("#00ff00");
        context.fill_rect(0.0, 0.0, 300.0, 150.0);
    });
    document.begin_frame(16.0).unwrap();
    assert!(context.borrow().is_none(), "the callback ran");
    assert!(is_green(pixel(
        &document.render_to_bitmap().unwrap(),
        150,
        75
    )));
}

#[test]
fn a_detached_canvas_draws_and_reads_back() {
    let document = document();
    let canvas = HtmlCanvasElement::create(&document).unwrap();
    canvas.set_width(4).unwrap();
    canvas.set_height(4).unwrap();
    let context = context(&canvas);
    context.set_fill_style("#00ff00");
    context.fill_rect(1.0, 1.0, 2.0, 2.0);
    assert_eq!(
        context.get_image_data(1, 1, 1, 1).unwrap().data(),
        &[0, 255, 0, 255]
    );
    assert_eq!(context.get_image_data(0, 0, 1, 1).unwrap().data(), &[0; 4]);
}

#[cfg(feature = "testing")]
#[test]
fn a_canvas_from_view_redraws_on_every_frame_until_stopped() {
    use div::testing::TestApp;
    use div::FrameLoop;

    let frame_loop: Rc<RefCell<Option<FrameLoop>>> = Rc::default();
    let frames = Rc::new(RefCell::new(0_u32));
    let started = frame_loop.clone();
    let counted = frames.clone();
    let mut app = TestApp::new(LogicalSize::new(400.0, 200.0)).mount(move || {
        let canvas = HtmlCanvasElement::create(&current_document()).unwrap();
        let running = canvas
            .draw_every_frame(
                CanvasRenderingContext2dSettings::default(),
                move |context, _| {
                    *counted.borrow_mut() += 1;
                    let color = if *counted.borrow() % 2 == 1 {
                        "#00ff00"
                    } else {
                        "#0000ff"
                    };
                    context.set_fill_style(color);
                    context.fill_rect(0.0, 0.0, 300.0, 150.0);
                },
            )
            .unwrap();
        *started.borrow_mut() = Some(running);
        view! { <div id="host">{canvas}</div> }
    });
    let canvas =
        HtmlCanvasElement::from_element(&app.by_id("host").first_child().unwrap().unwrap())
            .expect("the view's child is the canvas");
    assert_eq!(canvas.width().unwrap(), 300);

    app.advance_frame(16.0);
    assert_eq!(*frames.borrow(), 1);
    let first = pixel(&app.document().render_to_bitmap().unwrap(), 150, 75);
    assert!(is_green(first));

    app.advance_frame(16.0);
    assert_eq!(*frames.borrow(), 2);
    let second = pixel(&app.document().render_to_bitmap().unwrap(), 150, 75);
    assert!(!is_green(second) && second != [0; 4], "blue: {second:?}");

    let running = frame_loop.borrow_mut().take().unwrap();
    assert!(running.is_running());
    running.stop();
    assert!(!running.is_running());
    app.advance_frame(16.0);
    assert_eq!(*frames.borrow(), 2, "a stopped loop draws no more");
}

#[test]
fn context_attributes_are_the_first_call_s_settings() {
    let document = document();
    let canvas = canvas_in(&document);
    let settings = CanvasRenderingContext2dSettings {
        alpha: false,
        will_read_frequently: true,
        ..CanvasRenderingContext2dSettings::default()
    };
    let first = canvas.get_context_2d(settings).unwrap().unwrap();
    let later = context(&canvas);
    assert_eq!(first.get_context_attributes(), settings);
    assert_eq!(later.get_context_attributes(), settings);
}

#[test]
fn an_undrawn_opaque_canvas_is_black() {
    let document = document();
    let canvas = canvas_in(&document);
    canvas
        .get_context_2d(CanvasRenderingContext2dSettings {
            alpha: false,
            ..CanvasRenderingContext2dSettings::default()
        })
        .unwrap();
    let bitmap = document.render_to_bitmap().unwrap();
    let at = pixel(&bitmap, 150, 75);
    assert_eq!((at[0], at[1], at[2], at[3]), (0, 0, 0, 255));
}

#[test]
fn shadows_are_context_members() {
    let document = document();
    let context = context(&canvas_in(&document));
    assert_eq!(context.shadow_color(), "rgba(0, 0, 0, 0)");
    context.set_shadow_color("#00ff00");
    context.set_shadow_blur(4.0);
    context.set_shadow_offset_x(2.0);
    context.set_shadow_offset_y(-3.0);
    assert_eq!(context.shadow_color(), "#00ff00");
    assert_eq!(
        (
            context.shadow_blur(),
            context.shadow_offset_x(),
            context.shadow_offset_y()
        ),
        (4.0, 2.0, -3.0)
    );
    context.set_fill_style("#0000ff");
    context.fill_rect(10.0, 10.0, 10.0, 10.0);
    // The shadow lands 2px right and 3px up from the square.
    let shadow = context.get_image_data(25, 12, 1, 1).unwrap();
    assert!(
        shadow.data()[1] > 0 && shadow.data()[2] == 0,
        "{:?}",
        shadow.data()
    );
}

#[test]
fn relative_font_sizes_resolve_against_the_canvas_element_s_font() {
    let document = document();
    let canvas = canvas_in(&document);
    canvas
        .element()
        .set_attribute("style", "font-size: 20px")
        .unwrap();
    let context = context(&canvas);
    context.set_font("bold 2em serif");
    assert_eq!(context.font(), "bold 40px serif");
    context.set_font("50% serif");
    assert_eq!(context.font(), "10px serif");

    // A canvas outside the document resolves against 10px.
    let detached = HtmlCanvasElement::create(&document).unwrap();
    let detached = self::context(&detached);
    detached.set_font("2em serif");
    assert_eq!(detached.font(), "20px serif");
}

const OPAQUE_PNG: &[u8] =
    include_bytes!("../../../tests/fidelity/fixtures/canvas-traces-v1/images/opaque-8x6.png");

fn small_canvas(document: &Document, width: u32, height: u32) -> HtmlCanvasElement {
    let canvas = HtmlCanvasElement::create(document).unwrap();
    canvas.set_width(width).unwrap();
    canvas.set_height(height).unwrap();
    canvas
}

#[test]
fn an_img_element_draws_as_its_decoded_image() {
    let document = document();
    let resource = document
        .register_image_resource(
            "opaque-8x6.png",
            "image/png",
            "opaque-8x6",
            OPAQUE_PNG.to_vec(),
        )
        .unwrap();
    let img = Element::create(&document, "img").unwrap();
    img.set_image_resource(resource, Some((8.0, 6.0))).unwrap();

    let from_element = small_canvas(&document, 8, 6);
    let element_context = context(&from_element);
    element_context.draw_image(&img, 0.0, 0.0).unwrap();

    let decoded = div::canvas::CanvasImage::decode(OPAQUE_PNG).unwrap();
    let from_bytes = small_canvas(&document, 8, 6);
    let bytes_context = context(&from_bytes);
    bytes_context.draw_image(&decoded, 0.0, 0.0).unwrap();

    let drawn = element_context.get_image_data(0, 0, 8, 6).unwrap();
    assert_eq!(
        drawn.data(),
        bytes_context.get_image_data(0, 0, 8, 6).unwrap().data()
    );
    assert!(drawn.data().chunks(4).all(|pixel| pixel[3] == 255));
}

#[test]
fn a_canvas_element_draws_and_patterns_as_its_bitmap() {
    let document = document();
    let source = small_canvas(&document, 2, 2);
    let source_context = context(&source);
    source_context.set_fill_style("#00ff00");
    source_context.fill_rect(0.0, 0.0, 2.0, 2.0);

    let target = small_canvas(&document, 4, 4);
    let target_context = context(&target);
    target_context
        .draw_image_scaled(&source, 0.0, 0.0, 2.0, 2.0)
        .unwrap();
    assert_eq!(
        target_context.get_image_data(1, 1, 1, 1).unwrap().data(),
        &[0, 255, 0, 255]
    );
    assert_eq!(
        target_context.get_image_data(3, 3, 1, 1).unwrap().data(),
        &[0; 4]
    );

    let pattern = target_context
        .create_pattern(&source, "repeat")
        .unwrap()
        .expect("a drawn canvas makes a pattern");
    target_context.set_fill_pattern(&pattern);
    target_context.fill_rect(0.0, 0.0, 4.0, 4.0);
    assert_eq!(
        target_context.get_image_data(3, 3, 1, 1).unwrap().data(),
        &[0, 255, 0, 255]
    );

    assert_eq!(
        target_context.create_pattern(&source, "diagonal").err(),
        Some(DomException::SYNTAX)
    );
    let empty = small_canvas(&document, 0, 2);
    assert_eq!(
        target_context.draw_image(&empty, 0.0, 0.0).err(),
        Some(DomException::INVALID_STATE)
    );
    assert_eq!(
        target_context.draw_image(&document.body(), 0.0, 0.0).err(),
        Some(DomException::TYPE)
    );
    assert!(target_context.image_smoothing_enabled());
    target_context.set_image_smoothing_quality("high");
    assert_eq!(target_context.image_smoothing_quality(), "high");
}

#[test]
fn a_canvas_exports_its_pixels_as_png() {
    let document = document();
    let canvas = small_canvas(&document, 4, 3);
    assert!(canvas
        .to_data_url("image/png", None)
        .unwrap()
        .starts_with("data:image/png;base64,"));
    let context = context(&canvas);
    context.set_fill_style("#00ff00");
    context.fill_rect(0.0, 0.0, 2.0, 3.0);
    let png = canvas.to_png().unwrap().expect("a canvas with pixels");
    let decoded = div::canvas::CanvasImage::decode(&png).unwrap();
    let copy = small_canvas(&document, 4, 3);
    let copy_context = context_of(&copy);
    copy_context.draw_image(&decoded, 0.0, 0.0).unwrap();
    assert_eq!(
        copy_context.get_image_data(1, 1, 1, 1).unwrap().data(),
        &[0, 255, 0, 255]
    );
    assert_eq!(
        copy_context.get_image_data(3, 1, 1, 1).unwrap().data(),
        &[0; 4]
    );

    let empty = small_canvas(&document, 0, 3);
    assert_eq!(empty.to_data_url("image/png", None).unwrap(), "data:,");
}

#[cfg(feature = "testing")]
#[test]
fn to_blob_calls_back_in_a_later_task() {
    use div::testing::TestApp;

    let app = TestApp::new(LogicalSize::new(100.0, 100.0)).mount(|| view! { <div></div> });
    let canvas = small_canvas(app.document(), 2, 2);
    context(&canvas).fill_rect(0.0, 0.0, 2.0, 2.0);
    let got: Rc<RefCell<Option<Option<div::canvas::Blob>>>> = Rc::default();
    let sink = got.clone();
    canvas
        .to_blob(
            move |blob| *sink.borrow_mut() = Some(blob),
            "image/jpeg",
            Some(0.5),
        )
        .unwrap();
    assert!(got.borrow().is_none(), "the callback waits for a task");
    let mut app = app;
    app.advance_frame(16.0);
    let blob = got
        .borrow_mut()
        .take()
        .expect("called back")
        .expect("pixels");
    // JPEG is a named gap; the Blob says what its bytes are.
    assert_eq!(blob.mime_type(), "image/png");
    assert_eq!(&blob.bytes()[1..4], b"PNG");
}

fn context_of(canvas: &HtmlCanvasElement) -> CanvasRenderingContext2d {
    context(canvas)
}
