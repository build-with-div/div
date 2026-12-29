//! The `<img>` element against pinned Chromium 147: when `load` and `error`
//! fire and what the element says meanwhile, how `decode()` settles, where
//! images without a picture are laid out, and how they are painted.
//!
//! `tests/fidelity/fixtures/image-element-v1` comes from
//! `tools/qualification/capture_image_element_oracle.py`, whose server this
//! file repeats on loopback.
#![cfg(all(feature = "http", feature = "testing"))]

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::prelude::*;
use div::task::spawn_local;
use div::{
    AttributeValue, EngineOptions, FontFaceDescriptor, HtmlCanvasElement, Image,
    RasterConfiguration,
};
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const EVENTS: &str =
    include_str!("../../../tests/fidelity/fixtures/image-element-v1/events-linux.json");
const CANVAS_SOURCE: &str =
    include_str!("../../../tests/fidelity/fixtures/image-element-v1/canvas-source-linux.json");
const LAYOUT: &str =
    include_str!("../../../tests/fidelity/fixtures/image-element-v1/layout-linux.json");

fn crc(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0_u32, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
            (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg())
        })
    })
}

/// A PNG file of one color, with its pixels stored and not compressed.
fn png(width: u32, height: u32, color: [u8; 3]) -> Vec<u8> {
    let mut rows = Vec::new();
    for _ in 0..height {
        rows.push(0);
        rows.extend(std::iter::repeat_n(color, width as usize).flatten());
    }
    let (mut a, mut b) = (1_u32, 0_u32);
    for byte in &rows {
        a = (a + u32::from(*byte)) % 65521;
        b = (b + a) % 65521;
    }
    let length = u16::try_from(rows.len()).unwrap();
    let mut data = vec![0x78, 0x01, 1];
    data.extend(length.to_le_bytes());
    data.extend((!length).to_le_bytes());
    data.extend(rows);
    data.extend((b << 16 | a).to_be_bytes());
    let mut header = Vec::new();
    header.extend(width.to_be_bytes());
    header.extend(height.to_be_bytes());
    header.extend([8, 2, 0, 0, 0]);
    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    for (kind, data) in [(b"IHDR", header), (b"IDAT", data), (b"IEND", Vec::new())] {
        file.extend((data.len() as u32).to_be_bytes());
        let body = [&kind[..], &data].concat();
        file.extend(&body);
        file.extend(crc(&body).to_be_bytes());
    }
    file
}

fn green() -> Vec<u8> {
    png(40, 20, [0, 128, 0])
}

/// The files of the capture's server: a status, and a body.
fn file(name: &str) -> (u16, Vec<u8>) {
    let svg = |size: &str| {
        format!(
            "<svg xmlns='http://www.w3.org/2000/svg' {size}>\
             <rect width='100%' height='100%' fill='red'/></svg>"
        )
        .into_bytes()
    };
    match name {
        "green.png" | "no-type.png" => (200, green()),
        "not-found-image.png" => (404, green()),
        "blue.png" => (200, png(30, 60, [0, 0, 255])),
        "yellow.png" => (200, png(20, 20, [255, 255, 0])),
        "red.png" => (200, png(20, 20, [255, 0, 0])),
        "text.png" => (200, b"hello".to_vec()),
        "empty.png" => (200, Vec::new()),
        "header-only.png" => (200, green()[..33].to_vec()),
        "truncated.png" => (200, green()[..green().len() - 20].to_vec()),
        "sized.svg" => (200, svg("width='50' height='25'")),
        "view-box.svg" => (200, svg("viewBox='0 0 40 10'")),
        "width-only.svg" => (200, svg("width='50'")),
        "width-view-box.svg" => (200, svg("width='50' viewBox='0 0 40 10'")),
        "bare.svg" => (200, svg("")),
        _ => (404, b"no".to_vec()),
    }
}

/// Serves [`file`] on loopback. A name that starts with `slow-` waits until
/// the gate is open.
#[derive(Clone)]
struct Server {
    address: String,
    gate: Arc<(Mutex<bool>, Condvar)>,
}

impl Server {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = Self {
            address: format!("http://{}", listener.local_addr().unwrap()),
            gate: Arc::default(),
        };
        let gate = server.gate.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let gate = gate.clone();
                std::thread::spawn(move || {
                    let mut stream = stream.unwrap();
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let mut request = String::new();
                    reader.read_line(&mut request).unwrap();
                    let mut line = String::new();
                    while reader.read_line(&mut line).unwrap() > 2 {
                        line.clear();
                    }
                    let path = request.split(' ').nth(1).unwrap();
                    let name = path[1..].split('?').next().unwrap();
                    if name.starts_with("slow-") {
                        let open = gate.0.lock().unwrap();
                        drop(gate.1.wait_while(open, |open| !*open).unwrap());
                    }
                    let (status, body) = file(name.trim_start_matches("slow-"));
                    let head = format!(
                        "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    // The client may have gone.
                    let _ = stream.write_all(&[head.into_bytes(), body].concat());
                });
            }
        });
        server
    }

    fn open(&self, open: bool) {
        *self.gate.0.lock().unwrap() = open;
        self.gate.1.notify_all();
    }
}

fn app(width: f64, height: f64) -> HeadlessApp {
    HeadlessApp::new(ViewportMetrics::from_logical_size(width, height, 1.0).unwrap()).unwrap()
}

/// Run tasks and event turns, as a window's loop does, until `done` says so.
fn run_until(app: &mut HeadlessApp, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        app.run_ready_tasks().unwrap();
        let document = app.document();
        document.dispatch_pending_events().unwrap();
        if done() && !document.has_pending_events().unwrap() {
            app.run_ready_tasks().unwrap();
            return;
        }
        assert!(Instant::now() < deadline, "the images did not settle");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn short(source: &str) -> String {
    if source.starts_with("data:") {
        return "data:".into();
    }
    let name = source.rsplit('/').next().unwrap();
    name.split('?').next().unwrap().into()
}

fn state(image: &Element) -> Map<String, Value> {
    let state = json!({
        "complete": image.complete().unwrap(),
        "naturalWidth": image.natural_width().unwrap(),
        "naturalHeight": image.natural_height().unwrap(),
        "currentSrc": short(&image.current_src().unwrap()),
    });
    state.as_object().unwrap().clone()
}

/// The two images of one scenario and what they reported.
struct Scenario {
    images: Vec<(&'static str, Element)>,
    log: Rc<RefCell<Vec<Value>>>,
}

impl Scenario {
    fn new(document: &Document) -> Self {
        let log = Rc::new(RefCell::new(Vec::new()));
        let images = ["a", "b"].map(|id| {
            let image = Element::create(document, "img").unwrap();
            for kind in ["load", "error", "loadstart", "loadend", "progress", "abort"] {
                let log = log.clone();
                image
                    .on(kind, move |event| {
                        let mut entry = state(&event.target().unwrap());
                        entry.insert("type".into(), kind.into());
                        entry.insert("image".into(), id.into());
                        entry.insert("bubbles".into(), event.bubbles().into());
                        entry.insert("cancelable".into(), event.cancelable().into());
                        log.borrow_mut().push(entry.into());
                    })
                    .unwrap();
            }
            (id, image)
        });
        Self {
            images: images.into(),
            log,
        }
    }

    fn image(&self, id: &Value) -> &Element {
        let found = self.images.iter().find(|(name, _)| *id == **name);
        &found.unwrap().1
    }

    fn record(&self) -> Value {
        let states: Map<_, _> = self
            .images
            .iter()
            .map(|(id, image)| ((*id).to_owned(), state(image).into()))
            .collect();
        json!({ "events": std::mem::take(&mut *self.log.borrow_mut()), "states": states })
    }
}

#[test]
fn events_and_states_follow_chromium() {
    let oracle: Value = serde_json::from_str(EVENTS).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    let server = Server::start();
    let mut app = app(400.0, 300.0);
    let document = app.document().clone();
    let mut round = 0;
    let mut kept = Vec::new();
    let mut failures = Vec::new();
    // In the order of the capture: the page had the data URL's image in
    // memory from its first use on, so an element here keeps showing it.
    let scenarios = oracle["scenarios"].as_object().unwrap();
    let mut names: Vec<_> = scenarios.keys().collect();
    names.sort_by_key(|name| **name != "data");
    for name in names {
        let scenario = &scenarios[name];
        round += 1;
        server.open(false);
        let mut released = false;
        let images = Scenario::new(&document);
        let steps = scenario["steps"].as_array().unwrap();
        for (index, step) in steps.iter().enumerate() {
            let action = step[0].as_str().unwrap();
            match action {
                "src" => {
                    let source = step[2].as_str().unwrap();
                    let source = if source.is_empty() || source.starts_with("data:") {
                        source.to_owned()
                    } else {
                        format!("{}/{source}?{round}", server.address)
                    };
                    images
                        .image(&step[1])
                        .set_attribute("src", &source)
                        .unwrap();
                }
                "remove" => assert!(images.image(&step[1]).remove_attribute("src").unwrap()),
                "append" => document
                    .body()
                    .append_child(images.image(&step[1]))
                    .unwrap(),
                "detach" => images.image(&step[1]).detach().unwrap(),
                "decode" => {
                    let decode = images.image(&step[1]).decode().unwrap();
                    let (log, id) = (images.log.clone(), step[1].clone());
                    spawn_local(async move {
                        let entry = match decode.await {
                            Ok(()) => json!({ "type": "decoded", "image": id }),
                            Err(error) => json!({
                                "type": "decode failed", "image": id, "name": error.name(),
                            }),
                        };
                        log.borrow_mut().push(entry);
                    })
                    .detach();
                }
                "release" => {
                    server.open(true);
                    released = true;
                }
                "task" => run_until(&mut app, || {
                    images.images.iter().all(|(_, image)| {
                        let source = image.get_attribute("src").unwrap().unwrap_or_default();
                        image.complete().unwrap() || (!released && source.contains("/slow-"))
                    })
                }),
                other => panic!("{other}"),
            }
            let mut expected = scenario["records"][index].clone();
            if name == "decode_removed" && action == "task" && index == 4 {
                // Named gap: Chromium never settles the promise of an image
                // whose `src` goes away; the HTML Standard and Div reject it.
                assert_eq!(expected["events"], json!([]));
                expected["events"] =
                    json!([{ "type": "decode failed", "image": "a", "name": "EncodingError" }]);
            }
            let actual = images.record();
            if actual != expected {
                failures.push(format!(
                    "{name}, step {index} {action}\n  chromium {expected}\n  div      {actual}"
                ));
            }
        }
        server.open(true);
        if name == "data" {
            kept.push(images);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The capture's page: every box, with its image in one state.
fn layout_page(app: &mut HeadlessApp, state: &str, server: &Server) -> Vec<(String, Element)> {
    let oracle: Value = serde_json::from_str(LAYOUT).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    let document = app.document().clone();
    document
        .register_font_face(
            include_bytes!("../../div-text/fonts/Ahem.ttf").as_slice(),
            FontFaceDescriptor::new("Ahem"),
        )
        .unwrap();
    let body = document.body();
    body.set_attribute(
        "style",
        "margin:0;font-family:Ahem;font-size:10px;line-height:12px;color:#00f;background:#fff",
    )
    .unwrap();
    let source = match state {
        "loaded" => Some(format!("{}/green.png", server.address)),
        "loading" => Some(format!("{}/slow-green.png", server.address)),
        "broken" => Some(format!("{}/none.png", server.address)),
        "empty" => Some(String::new()),
        "absent" => None,
        other => panic!("{other}"),
    };
    // The capture placed the boxes in the order of its table, which a JSON
    // object read here has lost.
    let order = LAYOUT.split("\"states\"").next().unwrap();
    let mut boxes: Vec<_> = oracle["boxes"].as_object().unwrap().iter().collect();
    boxes.sort_by_key(|(name, _)| order.find(&format!("\"{name}\":{{")).unwrap());
    let mut images = Vec::new();
    for (index, (name, case)) in boxes.into_iter().enumerate() {
        let place = Element::create(&document, "div").unwrap();
        let (left, top) = (index / 14 * 215 + 5, index % 14 * 72 + 5);
        let more = case["box_style"].as_str().unwrap();
        place
            .set_attribute(
                "style",
                &format!(
                    "position:absolute;left:{left}px;top:{top}px;width:{}px;{more}",
                    case["width"]
                ),
            )
            .unwrap();
        body.append_child(&place).unwrap();
        place.create_text_child("X").unwrap();
        let image = Element::create(&document, "img").unwrap();
        if let Some(source) = &source {
            image.set_attribute("src", source).unwrap();
        }
        let mut rest = case["attributes"].as_str().unwrap();
        while let Some((attribute, after)) = rest.trim_start().split_once('=') {
            let (value, after) = match after.strip_prefix('\'') {
                Some(after) => after.split_once('\'').unwrap(),
                None => after.split_once(' ').unwrap_or((after, "")),
            };
            image.set_attribute(attribute, value).unwrap();
            rest = after;
        }
        image
            .set_attribute("style", case["style"].as_str().unwrap())
            .unwrap();
        place.append_child(&image).unwrap();
        place.create_text_child("X").unwrap();
        images.push((name.clone(), image));
    }
    let waiting = images.clone();
    run_until(app, || {
        state == "loading" || waiting.iter().all(|(_, image)| image.complete().unwrap())
    });
    images
}

#[test]
fn images_without_a_picture_are_laid_out_as_in_chromium() {
    let oracle: Value = serde_json::from_str(LAYOUT).unwrap();
    let server = Server::start();
    let mut failures = Vec::new();
    let mut checked = 0;
    for state in ["loaded", "loading", "broken", "empty", "absent"] {
        let mut app = app(400.0, 300.0);
        for (name, image) in layout_page(&mut app, state, &server) {
            let expected = &oracle["states"][state][&name];
            let outer = image.parent().unwrap().unwrap();
            let outer = outer.bounding_rect().unwrap().unwrap();
            let inner = image.bounding_rect().unwrap().unwrap();
            let actual = [
                inner.x - outer.x,
                inner.y - outer.y,
                inner.width,
                inner.height,
                outer.height,
            ]
            .map(f64::from);
            let mut wanted: Vec<Value> = expected["image"].as_array().unwrap().to_vec();
            wanted.push(expected["box_height"].clone());
            let wanted: Vec<f64> = wanted.iter().map(|value| value.as_f64().unwrap()).collect();
            checked += 1;
            let differs = actual
                .iter()
                .zip(&wanted)
                .any(|(a, b)| (a - b).abs() > 1.0 / 128.0);
            if differs {
                failures.push(format!(
                    "{state} {name}: chromium {wanted:?}, div {actual:?}"
                ));
            }
        }
        server.open(false);
    }
    server.open(true);
    assert!(
        failures.is_empty(),
        "{} of {checked}\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "linux-oracle: FreeType coverage of loaded Ahem"
)]
fn images_without_a_picture_are_painted_as_in_chromium() {
    const WIDTH: usize = 1180;
    const HEIGHT: usize = 1020;
    let signs: Value = serde_json::from_str(include_str!(
        "../../../tests/fidelity/fixtures/image-element-v1/sign-boxes-linux.json"
    ))
    .unwrap();
    assert_eq!(signs["chromium"], "147.0.7727.50");
    let server = Server::start();
    let mut failures = Vec::new();
    // Counts are exact differences against Chrome with its artwork hidden,
    // not counts against the browser's original drawing.
    for (state, sign_pixels) in [
        ("broken", 9854),
        ("empty", 8342),
        ("absent", 5654),
        ("loading", 0),
    ] {
        let suffix = if state == "loading" {
            ""
        } else {
            "-without-sign"
        };
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../../tests/fidelity/fixtures/image-element-v1/{state}{suffix}-linux.png"
        ));
        let viewport =
            ViewportMetrics::from_logical_size(WIDTH as f64, HEIGHT as f64, 1.0).unwrap();
        let options = EngineOptions {
            raster_configuration: RasterConfiguration::chromium_linux_lcd(),
        };
        let mut app = HeadlessApp::with_options(viewport, options).unwrap();
        layout_page(&mut app, state, &server);
        let frame = app.render(RenderOptions::default()).unwrap();
        let expected = pixels(&std::fs::read(&path).unwrap());
        assert_eq!(expected.0, (WIDTH as u32, HEIGHT as u32), "{state}");
        assert_eq!(
            (frame.width() as usize, frame.height() as usize),
            (WIDTH, HEIGHT),
            "{state}"
        );
        let actual: Vec<_> = frame
            .pixels()
            .chunks_exact(4)
            .flat_map(|pixel| pixel[..3].iter().copied())
            .collect();
        let mut sign_slots = vec![false; WIDTH * HEIGHT];
        for bounds in signs["states"][state].as_array().unwrap() {
            let [left, top, right, bottom] = std::array::from_fn(|i| bounds[i].as_i64().unwrap());
            for y in top.max(0)..bottom.min(HEIGHT as i64) {
                for x in left.max(0)..right.min(WIDTH as i64) {
                    sign_slots[y as usize * WIDTH + x as usize] = true;
                }
            }
        }

        // Named gap: own drawing of the broken image sign. The Chrome
        // reference hides only the artwork, and the exact sign slots come
        // from that capture.
        let mut sign_differences = 0;
        let mut unexpected = 0;
        let mut first = Vec::new();
        for (index, (div, chrome)) in actual
            .chunks_exact(3)
            .zip(expected.1.chunks_exact(3))
            .enumerate()
        {
            if div == chrome {
                continue;
            }
            let (x, y) = (index % WIDTH, index / WIDTH);
            if sign_slots[index] {
                sign_differences += 1;
            } else if !recorded_rounded_corner_pixel(state, x, y, div, chrome) {
                unexpected += 1;
                if first.len() < 10 {
                    first.push((x, y));
                }
            }
        }
        if sign_differences != sign_pixels {
            failures.push(format!(
                "{state}: own drawing of the broken image sign: {sign_differences} pixels, expected {sign_pixels}"
            ));
        }
        if unexpected != 0 {
            failures.push(format!(
                "{state}: {unexpected} pixels outside sign slots, first at {first:?}"
            ));
        }
        if let Some(folder) = std::env::var_os("DIV_IMAGE_ELEMENT_OUT") {
            let file = PathBuf::from(folder).join(format!("{state}-div.png"));
            let file = std::fs::File::create(file).unwrap();
            let mut encoder = png::Encoder::new(file, 1180, 1020);
            encoder.set_color(png::ColorType::Rgb);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&actual).unwrap();
        }
    }
    server.open(true);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The existing rounded background edge gap, narrowed to its 12 exact
/// positions and color pairs. Chrome's blue channel is one higher at these
/// positions on the `frame_rounded` box in the absent and loading states.
fn recorded_rounded_corner_pixel(
    state: &str,
    x: usize,
    y: usize,
    div: &[u8],
    chrome: &[u8],
) -> bool {
    if !matches!(state, "absent" | "loading") {
        return false;
    }
    let blue = match (x, y) {
        (880 | 929, 366) | (876, 370) => 57,
        (877 | 932, 369) => 10,
        (933, 370) => 58,
        (876, 399) => 44,
        (933, 399) => 42,
        (877 | 932, 400) => 5,
        (880 | 929, 403) => 63,
        _ => return false,
    };
    div == [255, 255, blue] && chrome == [255, 255, blue + 1]
}

/// The size and the RGB rows of a PNG file.
fn pixels(file: &[u8]) -> ((u32, u32), Vec<u8>) {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(file));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut data).unwrap();
    let step = info.color_type.samples();
    let rgb = data[..info.buffer_size()]
        .chunks(step)
        .flat_map(|pixel| pixel[..3].to_vec())
        .collect();
    ((info.width, info.height), rgb)
}

/// `tools/qualification/capture_image_canvas_source_oracle.py` runs the same
/// steps in Chromium.
#[test]
fn a_canvas_draws_from_an_image_as_in_chromium() {
    let server = Server::start();
    let url = |name: &str| format!("{}/{name}", server.address);
    let mut app = app(100.0, 100.0);
    let document = app.document().clone();
    let element = |tag: &str| {
        let element = Element::create(&document, tag).unwrap();
        document.body().append_child(&element).unwrap();
        element
    };
    let canvas = HtmlCanvasElement::from_element(&element("canvas")).unwrap();
    canvas.set_width(20).unwrap();
    canvas.set_height(20).unwrap();
    let context = canvas.get_context_2d(Default::default()).unwrap().unwrap();
    let image = element("img");
    let record = |step: String| {
        context.set_fill_style("#0f0");
        context.fill_rect(0.0, 0.0, 20.0, 20.0);
        let draw = match context.draw_image(&image, 0.0, 0.0) {
            Ok(()) => json!(context.get_image_data(10, 10, 1, 1).unwrap().data()),
            Err(error) => json!(error.name()),
        };
        let pattern = match context.create_pattern(&image, "repeat") {
            Ok(pattern) => json!(pattern.map(|_| "pattern")),
            Err(error) => json!(error.name()),
        };
        json!({"step": step, "complete": image.complete().unwrap(), "draw": draw, "pattern": pattern})
    };
    // Chromium keeps a loaded file in its memory cache; here an element does.
    let keep = |name: &str| element("img").set_attribute("src", &url(name)).unwrap();

    image.set_attribute("src", &url("yellow.png")).unwrap();
    run_until(&mut app, || image.complete().unwrap());
    keep("yellow.png");
    let mut records = vec![record("loaded".to_owned())];
    for name in ["red.png", "yellow.png", "missing.png", "red.png"] {
        image.set_attribute("src", &url(name)).unwrap();
        records.push(record(format!("src = {name}")));
        run_until(&mut app, || image.complete().unwrap());
        if name != "missing.png" {
            keep(name);
        }
        records.push(record(format!("{name} settled")));
    }
    let chromium: Value = serde_json::from_str(CANVAS_SOURCE).unwrap();
    assert_eq!(json!(records), chromium["records"]);
}

#[test]
fn a_path_loads_in_the_background() {
    let folder = std::env::temp_dir().join(format!("div images {}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("a photo.png");
    std::fs::write(&path, green()).unwrap();
    let mut app = app(200.0, 100.0);
    let heard = create_signal(Vec::new());
    let (good, bad) = (path.clone(), folder.join("none.png"));
    app.mount(move || {
        view! {
            <div>
                <img id="good" src={good} alt="Good"
                    on:load={move |_: &Event| heard.update(|heard| heard.push("load"))} />
                <img id="bad" src={bad} alt="Bad"
                    on:error={move |_: &Event| heard.update(|heard| heard.push("error"))} />
            </div>
        }
    })
    .unwrap();
    let image = app.document().element_by_id("good").unwrap().unwrap();
    assert!(!image.complete().unwrap());
    assert_eq!(image.natural_width().unwrap(), 0);
    run_until(&mut app, || heard.get().len() == 2);
    let mut heard = heard.get();
    heard.sort_unstable();
    assert_eq!(heard, ["error", "load"]);
    assert_eq!(image.natural_width().unwrap(), 40);
    let bounds = image.bounding_rect().unwrap().unwrap();
    assert_eq!((bounds.width, bounds.height), (40.0, 20.0));

    let opened = Rc::new(RefCell::new(None));
    let result = opened.clone();
    spawn_local(async move {
        *result.borrow_mut() = Some(Image::open(path).await);
    })
    .detach();
    app.run_until_idle().unwrap();
    let opened = opened.take().unwrap().unwrap();
    assert_eq!(opened.size(), Some((40.0, 20.0)));
}

#[test]
fn an_image_value_shows_at_once_and_still_reports() {
    let mut app = app(200.0, 100.0);
    let picture = Image::from_bytes(green()).unwrap();
    let image = Element::create(app.document(), "img").unwrap();
    app.document().body().append_child(&image).unwrap();
    let loads = Rc::new(std::cell::Cell::new(0));
    let count = loads.clone();
    image
        .on("load", move |_| count.set(count.get() + 1))
        .unwrap();
    image.set_image(&picture).unwrap();
    assert!(image.complete().unwrap());
    assert_eq!(image.natural_height().unwrap(), 20);
    assert_eq!(loads.get(), 0);
    run_until(&mut app, || loads.get() == 1);
    // What it generated for its text is not part of the tree.
    image.set_attribute("alt", "Text").unwrap();
    image.set_attribute("src", "none").unwrap();
    run_until(&mut app, || image.complete().unwrap());
    assert!(image.first_child().unwrap().is_none());
    assert_eq!(image.text_content().unwrap(), "");
    assert!(image.bounding_rect().unwrap().unwrap().width > 16.0);
    let block = Element::create(app.document(), "div").unwrap();
    assert!(block.complete().is_err());
}

/// A float and the text beside it are there however short their block is
/// (CSS 2.1, section 9.5: content of a float overflows a shorter block).
#[test]
fn a_float_shows_in_a_block_shorter_than_its_line() {
    let app = app(200.0, 100.0);
    register_ahem(app.document());
    let block = Element::create(app.document(), "div").unwrap();
    block
        .set_attribute(
            "style",
            "display:flow-root;width:60px;height:8px;color:#00f;font:10px/12px Ahem",
        )
        .unwrap();
    let float = Element::create(app.document(), "span").unwrap();
    float
        .set_attribute(
            "style",
            "float:left;width:16px;height:16px;background:#008000",
        )
        .unwrap();
    app.document().body().append_child(&block).unwrap();
    block.append_child(&float).unwrap();
    block.create_text_child("X").unwrap();
    app.document().update_all().unwrap();
    let frame = app.render(RenderOptions::default()).unwrap();
    let count = |color: [u8; 3]| frame.pixels().chunks(4).filter(|p| p[..3] == color).count();
    // CoreText smooths the adjacent X into the last column of green.
    // Check the unoccluded float separately at its full size.
    if cfg!(target_os = "macos") {
        assert_eq!(count([0, 128, 0]), 245);
        block
            .set_attribute(
                "style",
                "display:flow-root;width:60px;height:8px;color:transparent;font:10px/12px Ahem",
            )
            .unwrap();
        app.document().update_all().unwrap();
        let bare = app.render(RenderOptions::default()).unwrap();
        assert_eq!(
            bare.pixels()
                .chunks_exact(4)
                .filter(|p| p[..3] == [0, 128, 0])
                .count(),
            16 * 16
        );
    } else {
        assert_eq!(count([0, 128, 0]), 16 * 16);
    }
    assert!(count([0, 0, 255]) >= 80);
}

/// An absolutely positioned element without offsets stays where its static
/// box would be: in the line for an inline one, below it for a block (CSS
/// 2.1, sections 10.3.7 and 10.6.4).
#[test]
fn an_absolute_element_keeps_its_place_in_the_line() {
    let app = app(200.0, 100.0);
    register_ahem(app.document());
    let block = Element::create(app.document(), "div").unwrap();
    block.set_attribute("style", "font:10px/12px Ahem").unwrap();
    app.document().body().append_child(&block).unwrap();
    block.create_text_child("X").unwrap();
    let inner = Element::create(app.document(), "span").unwrap();
    block.append_child(&inner).unwrap();
    block.create_text_child("X").unwrap();
    for (display, place) in [
        ("inline", (10.0, 0.0)),
        ("inline-block", (10.0, 0.0)),
        ("block", (0.0, 12.0)),
    ] {
        let style = format!("position:absolute;display:{display};width:10px;height:10px");
        inner.set_attribute("style", &style).unwrap();
        app.document().update_all().unwrap();
        let rect = inner.bounding_rect().unwrap().unwrap();
        assert_eq!((rect.x, rect.y), place, "{display}");
    }
}

/// `object-fit`, `object-position` and `aspect-ratio` set before the picture
/// is there: the box keeps its size, and the picture goes where CSS Images 3,
/// section 4.5, puts it.
#[test]
fn object_fit_and_ratio_hold_before_and_after_the_load() {
    // The picture is 40 by 20, the box 100 by 100.
    for (style, place) in [
        ("", [0, 0, 100, 100]),
        ("object-fit:contain", [0, 25, 100, 50]),
        ("object-fit:cover", [0, 0, 100, 100]),
        ("object-fit:none", [30, 40, 40, 20]),
        ("object-fit:none;object-position:0 100%", [0, 80, 40, 20]),
        (
            "object-fit:scale-down;object-position:right 10px top 5px",
            [50, 5, 40, 20],
        ),
    ] {
        let mut app = app(200.0, 200.0);
        let image = Element::create(app.document(), "img").unwrap();
        let style = format!("display:block;width:100px;aspect-ratio:1;{style}");
        image.set_attribute("style", &style).unwrap();
        app.document().body().append_child(&image).unwrap();
        let below = Element::create(app.document(), "div").unwrap();
        below.set_attribute("style", "height:10px").unwrap();
        app.document().body().append_child(&below).unwrap();
        let folder = std::env::temp_dir().join(format!("div fit {}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("green.png");
        std::fs::write(&path, green()).unwrap();
        let src = path.attribute_value("src").unwrap();
        image.set_attribute("src", &src).unwrap();
        app.document().update_all().unwrap();
        assert!(!image.complete().unwrap());
        assert_eq!(below.bounding_rect().unwrap().unwrap().y, 100.0, "{style}");
        run_until(&mut app, || image.complete().unwrap());
        assert_eq!(image.natural_width().unwrap(), 40);
        let frame = app.render(RenderOptions::default()).unwrap();
        assert_eq!(below.bounding_rect().unwrap().unwrap().y, 100.0, "{style}");
        let green: Vec<_> = (0..200 * 200)
            .filter(|index| frame.pixels()[index * 4..index * 4 + 3] == [0, 128, 0])
            .map(|index| (index % 200, index / 200))
            .collect();
        let left = green.iter().map(|at| at.0).min().unwrap();
        let top = green.iter().map(|at| at.1).min().unwrap();
        let right = green.iter().map(|at| at.0).max().unwrap() + 1;
        let bottom = green.iter().map(|at| at.1).max().unwrap() + 1;
        assert_eq!([left, top, right - left, bottom - top], place, "{style}");
    }
}

fn register_ahem(document: &div::Document) {
    document
        .register_font_face(
            include_bytes!("../../div-text/fonts/Ahem.ttf").as_slice(),
            FontFaceDescriptor::new("Ahem"),
        )
        .unwrap();
}
