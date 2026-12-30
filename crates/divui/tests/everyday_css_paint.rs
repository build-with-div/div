//! The everyday-css-paint-v1 oracle: gradients, background layers, borders,
//! shadows, transforms, filters, blending, clips and colours written as CSS
//! text draw what pinned Chromium 147 draws.
//!
//! `tools/qualification/capture_everyday_css_paint_oracle.py` recorded the
//! frames. Every tree is built from `style` attributes through the public
//! API and compared pixel for pixel. A frame that differs is listed in
//! `div-gaps.json` with its number of pixels, its largest channel difference
//! and the reason; the test fails when that list is out of date in either
//! direction. The entry `cpu` has the numbers that only one class of CPU has.
#![cfg(feature = "testing")]

#[path = "../../div-canvas/tests/support/cpu_class.rs"]
mod cpu_class;
#[path = "support/paint_cpu.rs"]
mod paint_cpu;

use std::collections::BTreeMap;

use div::{Document, Element};

const FIXTURE: &str = "../../tests/fidelity/fixtures/everyday-css-paint-v1";
const CPU_CLASSES: &str = "../../tests/fidelity/fixtures/canvas-traces-v1/cpu-classes.json";
const WIDTH: usize = 160;
const HEIGHT: usize = 120;

fn build(document: &Document, parent: &Element, node: &serde_json::Value) {
    let element = Element::create(document, "div").unwrap();
    let style = node[0].as_str().unwrap();
    element.set_attribute("style", style).unwrap();
    parent.append_child(&element).unwrap();
    for child in node[1].as_array().unwrap() {
        build(document, &element, child);
    }
}

fn frame(tree: &serde_json::Value) -> Vec<u8> {
    let document = Document::new(640, 360).unwrap();
    let body = document.body();
    body.set_attribute("style", "margin: 0").unwrap();
    document
        .document_element()
        .set_attribute("style", "background: white")
        .unwrap();
    for node in tree.as_array().unwrap() {
        build(&document, &body, node);
    }
    let bitmap = document.render_to_bitmap().unwrap();
    let mut pixels = Vec::with_capacity(WIDTH * HEIGHT * 4);
    for row in 0..HEIGHT {
        let start = row * 640 * 4;
        pixels.extend_from_slice(&bitmap.pixels()[start..start + WIDTH * 4]);
    }
    pixels
}

fn decode(path: &std::path::Path) -> Vec<u8> {
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size().expect("a small frame")];
    let info = reader.next_frame(&mut data).unwrap();
    assert_eq!((info.width, info.height), (WIDTH as u32, HEIGHT as u32));
    match info.color_type {
        png::ColorType::Rgba => data,
        png::ColorType::Rgb => data
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        other => panic!("{other:?}"),
    }
}

fn encode(path: &std::path::Path, pixels: &[u8]) {
    let file = std::fs::File::create(path).unwrap();
    let mut encoder = png::Encoder::new(file, WIDTH as u32, HEIGHT as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(pixels).unwrap();
}

fn read(path: &std::path::Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// The frames that `gaps` lists for a CPU of `class` on this platform.
fn listed(gaps: &serde_json::Value, class: &str) -> BTreeMap<String, (u64, u64)> {
    let mut listed = BTreeMap::new();
    for gap in gaps.as_array().unwrap() {
        assert!(!gap["reason"].as_str().unwrap().is_empty());
        // `windows` has the numbers that are others on Windows.
        let windows = gap["windows"].as_object().filter(|_| cfg!(windows));
        let cpu = gap["cpu"][class].as_object();
        let frames = gap["frames"].as_object().unwrap();
        for (name, numbers) in frames
            .iter()
            .chain(windows.into_iter().flatten())
            .chain(cpu.into_iter().flatten())
        {
            let numbers = (numbers[0].as_u64().unwrap(), numbers[1].as_u64().unwrap());
            listed.insert(name.clone(), numbers);
        }
    }
    listed
}

#[test]
fn everyday_effects_draw_what_chromium_draws() {
    let root = std::path::Path::new(FIXTURE);
    let cases = read(&root.join("cases.json"));
    let gaps = read(&root.join("div-gaps.json"));
    let classes = cpu_class::classes(&read(CPU_CLASSES.as_ref()));
    let (class, missing) = if cfg!(target_arch = "aarch64") {
        let missing = if cfg!(any(windows, target_os = "linux")) {
            Default::default()
        } else {
            paint_cpu::rcpps_blends(&gaps)
        };
        ("aarch64", missing)
    } else {
        (
            cpu_class::class_for(&classes, cpu_class::rcpps::fingerprint()).unwrap(),
            Default::default(),
        )
    };
    let keep = std::env::var_os("DIV_KEEP_FRAMES").map(std::path::PathBuf::from);
    let mut found = BTreeMap::new();
    for (name, tree) in cases.as_object().unwrap() {
        if missing.contains(name.as_str()) {
            eprintln!("{name}: no ARM64 recording for this RCPPS-dependent picture");
            continue;
        }
        let ours = frame(tree);
        let theirs = decode(&root.join("chromium-linux").join(format!("{name}.png")));
        paint_cpu::check_arm_blend(name, &theirs, &ours);
        let (mut count, mut largest) = (0u64, 0u8);
        for (a, b) in ours.chunks_exact(4).zip(theirs.chunks_exact(4)) {
            let difference = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            count += u64::from(difference > 0);
            largest = largest.max(difference);
        }
        if count > 0 {
            println!("frame\t{name}\t{count}\t{largest}");
            found.insert(name.clone(), (count, u64::from(largest)));
        }
        if let Some(keep) = &keep {
            encode(&keep.join(format!("{name}.png")), &ours);
        }
    }
    let mut expected = listed(&gaps, class);
    paint_cpu::arm_samples(&mut expected);
    expected.retain(|name, _| !missing.contains(name.as_str()));
    assert_eq!(found, expected, "on a CPU of the class {class}");
}

/// The recordings are Intel's: only another class has numbers of its own, and
/// every class that has some is one the fingerprint can name.
#[test]
fn only_a_known_class_of_cpu_has_its_own_numbers() {
    let gaps = read(&std::path::Path::new(FIXTURE).join("div-gaps.json"));
    let classes = cpu_class::classes(&read(CPU_CLASSES.as_ref()));
    let mut named = 0;
    for class in gaps
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|gap| gap["cpu"].as_object())
        .flat_map(|cpu| cpu.keys())
    {
        assert_ne!(class, "intel");
        assert!(classes.iter().any(|(_, name)| name == class), "{class}");
        named += 1;
    }
    assert_eq!(named, 1);
    let (intel, mut amd) = (listed(&gaps, "intel"), listed(&gaps, "amd"));
    amd.retain(|name, numbers| intel.get(name) != Some(numbers));
    let blends = [("blend-color", (25, 1)), ("blend-color-burn", (63, 1))];
    assert_eq!(
        amd,
        blends
            .map(|(name, numbers)| (name.to_owned(), numbers))
            .into()
    );
}
