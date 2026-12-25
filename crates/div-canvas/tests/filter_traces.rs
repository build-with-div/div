//! Replays every trace in `tests/fidelity/fixtures/canvas-filter-v1/traces`
//! (the 2D context's `filter` attribute) and compares it, exactly, with the
//! Chromium 147.0.7727.50 capture for this operating system: every
//! observation with `==`, and every canvas's `getImageData` bytes byte for
//! byte. The harness is the one of `chromium_traces.rs`, on another fixture.
//!
//! Regenerate the traces with `tools/canvas/generate_filter_traces.py` and
//! the oracles with `tools/canvas/capture_canvas_traces.py`. On a mismatch
//! the test writes Div's bitmap next to the expected one under
//! `CARGO_TARGET_TMPDIR/canvas-filter-traces`.
//!
//! An unknown RCPPS fingerprint fails: no skip, no nearest class, no
//! tolerance.

#[path = "support/rcpps.rs"]
mod rcpps;

use std::fs;
use std::path::{Path, PathBuf};

use div_canvas::trace;
use serde_json::Value;

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fidelity/fixtures/canvas-filter-v1")
}

fn platform() -> Option<&'static str> {
    if cfg!(target_os = "windows") {
        Some("windows")
    } else if cfg!(target_os = "linux") {
        Some("linux")
    } else {
        None
    }
}

/// JSON equality where numbers compare as `f64` bit patterns, so `1` and
/// `1.0` are equal and `0.1` must round-trip exactly.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            x.as_f64().map(f64::to_bits) == y.as_f64().map(f64::to_bits)
        }
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w)))
        }
        _ => a == b,
    }
}

fn decode_png(path: &Path) -> (u32, u32, Vec<u8>) {
    let decoder = png::Decoder::new(fs::File::open(path).expect("open oracle PNG"));
    let mut reader = decoder.read_info().expect("read PNG header");
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).expect("decode PNG");
    assert_eq!(info.color_type, png::ColorType::Rgba, "{}", path.display());
    assert_eq!(info.bit_depth, png::BitDepth::Eight, "{}", path.display());
    buf.truncate(info.buffer_size());
    (info.width, info.height, buf)
}

fn write_png(path: &Path, width: u32, height: u32, rgba: &[u8]) {
    let file = fs::File::create(path).expect("create PNG");
    let mut encoder = png::Encoder::new(file, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut w| w.write_image_data(rgba))
        .expect("write PNG");
}

/// A `fontFace` line's file: one of div-text's bundled fonts, which the
/// capture embeds from the same directory.
fn bundled_font(file: &str) -> Option<Vec<u8>> {
    if file.contains(['/', '\\']) || file.starts_with('.') {
        return None;
    }
    fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../div-text/fonts")
            .join(file),
    )
    .ok()
}

/// An `image` line's file: one of the fixture's `images`, which the capture
/// embeds from the same directory.
fn fixture_image(file: &str) -> Option<Vec<u8>> {
    if file.contains(['/', '\\']) || file.starts_with('.') {
        return None;
    }
    fs::read(fixture().join("images").join(file)).ok()
}

/// Traces with no capture yet on one platform: named gaps, reported and not
/// compared there. An entry fails once that capture exists.
const AWAITING_CAPTURE: &[(&str, &str)] = &[
    ("windows", "filter-composite"),
    ("windows", "filter-functions"),
    ("windows", "filter-images"),
    ("windows", "filter-sources"),
    ("windows", "filter-state"),
    ("windows", "filter-values"),
];

/// Canvases (`trace.canvas`) and observations (`trace#index`) known to
/// differ from one platform's Chromium, each with its cause. They are still
/// replayed and compared: a listed entry must keep differing (it is removed
/// when it starts to match), and is reported, not hidden.
const KNOWN_GAPS: &[(&str, &str, &str)] = &[
    (
        "linux",
        "filter-composite.source-over-shadow",
        FILTER_SHADOW,
    ),
    ("linux", "filter-state.shadow", FILTER_SHADOW),
    ("linux", "filter-state.shadow-alpha", FILTER_SHADOW),
    ("linux", "filter-functions.chain", COLOR_AFTER_BLUR),
    ("linux", "filter-images.chain", COLOR_AFTER_BLUR),
];

/// A canvas shadow under a filter is cast from the filtered drawing, in a
/// layer of its own (the shadow is the right colour and place), yet some
/// pixels differ by 1 to 3 in a channel: 42 of 3000 in
/// `filter-composite.source-over-shadow` (max 1), 246 in
/// `filter-state.shadow` (max 3), 78 in `filter-state.shadow-alpha` (max 1).
/// Twelve of the thirteen other composite modes with a shadow match. Drawing
/// shadow and shape in one layer made all three worse. Cause not found, as
/// for the drop-shadow layer gap of `chromium_traces.rs`; div-canvas,
/// canvas lane.
const FILTER_SHADOW: &str = "shadow under a filter: some pixels 1 to 3 off in a channel";

/// A colour function after a blur in one list (`grayscale(0.5) blur(1px)
/// brightness(1.4) drop-shadow(...)`): semi-transparent edge pixels differ,
/// 36 of 3000 on shapes (max 9, at alpha 30) and 168 of 3000 on an image
/// (max 4). Each function alone matches, so the rounding of the blurred
/// intermediate before the lookup table differs. div-canvas, canvas lane.
const COLOR_AFTER_BLUR: &str = "colour function after a blur: edge pixels differ";

/// `cpu-classes.json`: each class's fingerprint, and the canvases that have
/// one oracle per class.
struct CpuClasses {
    classes: Vec<(u64, String)>,
    canvases: Vec<String>,
}

fn cpu_classes() -> CpuClasses {
    let json: Value = serde_json::from_str(
        &fs::read_to_string(fixture().join("cpu-classes.json")).expect("read cpu-classes.json"),
    )
    .expect("parse cpu-classes.json");
    let classes = json["classes"]
        .as_object()
        .expect("classes")
        .iter()
        .map(|(fingerprint, class)| {
            (
                u64::from_str_radix(fingerprint, 16).expect("hex fingerprint"),
                class.as_str().expect("class name").to_owned(),
            )
        })
        .collect();
    let canvases = json["canvases"]
        .as_array()
        .expect("canvases")
        .iter()
        .map(|key| key.as_str().expect("canvas key").to_owned())
        .collect();
    CpuClasses { classes, canvases }
}

/// The one class `fingerprint` selects, or why there is none.
fn class_for(cpu: &CpuClasses, fingerprint: Option<u64>) -> Result<&str, String> {
    let Some(fingerprint) = fingerprint else {
        return Err("no RCPPS fingerprint on this CPU (no AVX)".to_owned());
    };
    let mut matching = cpu.classes.iter().filter(|(f, _)| *f == fingerprint);
    match (matching.next(), matching.next()) {
        (Some((_, class)), None) => Ok(class),
        (None, _) => Err(format!(
            "unknown RCPPS fingerprint {fingerprint:016x}: no Chromium oracle for this CPU class"
        )),
        (Some(_), Some(_)) => Err(format!(
            "RCPPS fingerprint {fingerprint:016x} names more than one class"
        )),
    }
}

/// The oracle PNG for `key` (`trace.canvas`) on `platform` and this CPU.
fn oracle_png(
    root: &Path,
    platform: &str,
    key: &str,
    cpu: &CpuClasses,
    fingerprint: Option<u64>,
) -> Result<PathBuf, String> {
    let file = if cpu.canvases.iter().any(|k| k == key) {
        format!("{key}.{}.png", class_for(cpu, fingerprint)?)
    } else {
        format!("{key}.png")
    };
    Ok(root.join(format!("chromium-{platform}")).join(file))
}

/// The cause of a known gap for `key` on `platform`.
fn known_gap(platform: &str, key: &str) -> Option<&'static str> {
    KNOWN_GAPS
        .iter()
        .find(|(p, k, _)| *p == platform && *k == key)
        .map(|(_, _, why)| *why)
}

#[test]
fn traces_match_chromium() {
    let Some(platform) = platform() else {
        eprintln!("no Chromium canvas oracle for this operating system");
        return;
    };
    let root = fixture();
    // Without a capture for this platform every trace must be listed in
    // AWAITING_CAPTURE; any other trace then fails below.
    let oracle_path = root.join(format!("chromium-{platform}.json"));
    let oracle: Value = if oracle_path.exists() {
        serde_json::from_str(&fs::read_to_string(&oracle_path).expect("read oracle"))
            .expect("parse oracle")
    } else {
        serde_json::json!({"chromium": "147.0.7727.50", "traces": {}})
    };
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    let mut traces: Vec<PathBuf> = fs::read_dir(root.join("traces"))
        .expect("list traces")
        .map(|e| e.expect("trace entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
        .collect();
    traces.sort();
    assert!(!traces.is_empty());

    let cpu = cpu_classes();
    let fingerprint = rcpps::fingerprint();
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("canvas-filter-traces");
    let mut failures = Vec::new();
    let mut known = Vec::new();
    let mut checked_canvases = 0;
    let mut checked_observations = 0;
    for path in &traces {
        let name = path.file_stem().unwrap().to_str().unwrap();
        let expected = &oracle["traces"][name];
        if AWAITING_CAPTURE.contains(&(platform, name)) {
            assert!(
                !expected.is_object(),
                "{name}: now has a {platform} capture; remove it from AWAITING_CAPTURE"
            );
            known.push(format!("{name}: not compared; no {platform} capture yet"));
            continue;
        }
        assert!(
            expected.is_object(),
            "{name}: no Chromium capture; rerun capture_canvas_traces.py"
        );
        let replay = trace::replay_with_files(
            &fs::read_to_string(path).unwrap(),
            &bundled_font,
            &fixture_image,
        )
        .unwrap_or_else(|e| panic!("{name}: {e}"));

        let want = expected["observations"].as_array().expect("observations");
        if want.len() != replay.observations.len() {
            failures.push(format!(
                "{name}: {} observations, Chromium has {}",
                replay.observations.len(),
                want.len()
            ));
        }
        for (i, (got, want)) in replay.observations.iter().zip(want).enumerate() {
            checked_observations += 1;
            let key = format!("{name}#{i}");
            let gap = known_gap(platform, &key);
            if same(got, want) {
                if gap.is_some() {
                    failures.push(format!(
                        "{key}: now matches Chromium; remove it from KNOWN_GAPS"
                    ));
                }
            } else {
                let message = format!("{key}: Div {got}, Chromium {want}");
                match gap {
                    Some(why) => known.push(format!("{message}: known gap: {why}")),
                    None => failures.push(message),
                }
            }
        }

        let want_canvases = expected["canvases"].as_object().expect("canvases");
        assert_eq!(
            want_canvases.len(),
            replay.canvases.len(),
            "{name}: canvas count"
        );
        for (id, canvas) in &replay.canvases {
            let key = format!("{name}.{id}");
            let png = match oracle_png(&root, platform, &key, &cpu, fingerprint) {
                Ok(png) => png,
                Err(why) => {
                    failures.push(format!("{key}: {why}"));
                    continue;
                }
            };
            checked_canvases += 1;
            let (w, h, rgba) = decode_png(&png);
            assert_eq!(
                (w as i32, h as i32),
                (canvas.width, canvas.height),
                "{name}.{id}: size"
            );
            let gap = known_gap(platform, &key);
            if rgba == canvas.rgba {
                if gap.is_some() {
                    failures.push(format!(
                        "{key}: now matches Chromium; remove it from KNOWN_GAPS"
                    ));
                }
            } else {
                let differing = rgba
                    .chunks(4)
                    .zip(canvas.rgba.chunks(4))
                    .filter(|(a, b)| a != b)
                    .count();
                let max = rgba
                    .iter()
                    .zip(&canvas.rgba)
                    .map(|(a, b)| a.abs_diff(*b))
                    .max()
                    .unwrap_or(0);
                fs::create_dir_all(&out).unwrap();
                write_png(
                    &out.join(format!("{name}.{id}.div.png")),
                    w,
                    h,
                    &canvas.rgba,
                );
                fs::copy(&png, out.join(format!("{name}.{id}.chromium.png"))).unwrap();
                let message = format!(
                    "{key}: {differing} of {} pixels differ (max channel delta {max})",
                    w * h
                );
                match gap {
                    Some(why) => {
                        known.push(format!("{message}: known gap: {why}"));
                    }
                    None => failures.push(message),
                }
            }
        }
    }
    eprintln!(
        "{} traces, {checked_canvases} canvases, {checked_observations} observations checked against Chromium ({platform})",
        traces.len()
    );
    for line in &known {
        eprintln!("{line}");
    }
    assert!(
        failures.is_empty(),
        "{} mismatch(es) with Chromium ({platform}); bitmaps in {}:\n{}",
        failures.len(),
        out.display(),
        failures.join("\n")
    );
}
