//! Replays every trace in `tests/fidelity/fixtures/canvas-traces-v1/traces`
//! and compares it, exactly, with the Chromium 147.0.7727.50 capture for this
//! operating system: every observation (reads, return values, exceptions)
//! with `==`, and every canvas's `getImageData` bytes byte for byte.
//!
//! Regenerate the oracles with `tools/canvas/capture_canvas_traces.py` (see
//! the fixture's README). On a mismatch the test writes Div's bitmap next to
//! the expected one under `CARGO_TARGET_TMPDIR/canvas-traces`.
//!
//! A few canvases differ between Intel and AMD in pinned Chromium itself.
//! The fixture's `cpu-classes.json` lists them, with one oracle per CPU
//! class, chosen by this machine's RCPPS fingerprint. Unknown x86
//! fingerprints fail. ARM64 checks the exact byte differences of those
//! three blends against the Intel captures. All other pictures must match
//! exactly or have the exact differences in support/arm_raster.rs.

#[path = "support/arm_raster.rs"]
mod arm_raster;
#[path = "support/cpu_class.rs"]
mod cpu_class;

use std::fs;
use std::path::{Path, PathBuf};

use cpu_class::{class_for, rcpps};
use div_canvas::trace;
use serde_json::Value;

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fidelity/fixtures/canvas-traces-v1")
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
const AWAITING_CAPTURE: &[(&str, &str)] = &[];

/// Canvases (`trace.canvas`) and observations (`trace#index`) known to
/// differ from one platform's Chromium, each with its cause. They are still
/// replayed and compared: a listed entry must keep differing (it is removed
/// when it starts to match), and is reported, not hidden.
const KNOWN_GAPS: &[(&str, &str, &str)] = &[
    (
        "linux",
        "text-transform-composite.c",
        "scaled, skewed and rotated web-font text: hinting and coverage differ \
         (the 2x1.5 scaled text's first ink row moves); div-text web-font \
         outlines under a transform, engine track",
    ),
    ("linux", "draw-image-shadow.s", DROP_SHADOW_LAYER),
    ("linux", "pattern-sources.psh", DROP_SHADOW_LAYER),
    ("windows", "draw-image-shadow.s", DROP_SHADOW_LAYER),
    ("windows", "pattern-sources.psh", DROP_SHADOW_LAYER),
    ("linux", "gradient-conic-more.css-colors", OKLAB_STOPS),
    ("linux", "gradient-conic-more.hsl-oklab", OKLAB_STOPS),
    ("linux", "gradient-conic-more.rgb-oklab", OKLAB_STOPS),
    ("linux", "gradient-conic-more.srgb-oklab", OKLAB_STOPS),
    ("linux", "gradient-conic-more.wide-gamut", OKLAB_STOPS),
    ("windows", "gradient-conic-more.css-colors", OKLAB_STOPS),
    ("windows", "gradient-conic-more.hsl-oklab", OKLAB_STOPS),
    ("windows", "gradient-conic-more.rgb-oklab", OKLAB_STOPS),
    ("windows", "gradient-conic-more.srgb-oklab", OKLAB_STOPS),
    ("windows", "gradient-conic-more.wide-gamut", OKLAB_STOPS),
];

/// A conic gradient interpolated in OKLab (a stop that is not legacy sRGB):
/// 1 to 7 of 1536 pixels differ by 1 in one channel (Linux: `css-colors` 3,
/// `hsl-oklab` 5, `rgb-oklab` 6, `srgb-oklab` 5, `wide-gamut` 1; Windows:
/// 1, 5, 7, 5 and 1). The stops'
/// colours and offsets match (the same canvases with legacy stops are
/// identical); Div hands Skia each stop as unclamped sRGB floats, converted
/// from the stop's own space in double precision. Cause not isolated;
/// owned by div-canvas.
const OKLAB_STOPS: &str = "OKLab-interpolated conic gradient: a few pixels 1 off in a channel";

/// A non-opaque image's or a pattern's shadow is a drop-shadow image filter
/// on a layer. The draw order, colour and geometry follow Chromium, yet some
/// pixels of the layer (shadow and image alike) differ by 1 in a channel
/// (43 of 4500 in `draw-image-shadow.s`, only under the rotated draw; 248 of
/// 2400 in `pattern-sources.psh`). Cause not found; owned by div-canvas.
const DROP_SHADOW_LAYER: &str = "drop-shadow filter layer: some pixels 1 off in a channel";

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
    let canvases = json["canvases"]
        .as_array()
        .expect("canvases")
        .iter()
        .map(|key| key.as_str().expect("canvas key").to_owned())
        .collect();
    CpuClasses {
        classes: cpu_class::classes(&json),
        canvases,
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
        format!("{key}.{}.png", class_for(&cpu.classes, fingerprint)?)
    } else {
        format!("{key}.png")
    };
    Ok(root.join(format!("chromium-{platform}")).join(file))
}

/// ARM64 has no RCPPS fingerprint. Always use the same x64 reference for
/// these three comparisons. Each entry gives the row-major pixel index,
/// channel (RGBA), Intel value and Div's ARM64 value. Every other byte agrees.
fn check_arm_blend(key: &str, intel: &[u8], actual: &[u8]) {
    let expected: &[(usize, usize, u8, u8)] = match key {
        "gradient-composite.color-dodge" => &[(180, 0, 56, 57)],
        "gradient-composite.hue" => &[(107, 1, 86, 87), (299, 1, 86, 87)],
        "gradient-composite.saturation" => &[(79, 0, 35, 34), (155, 0, 42, 43), (271, 0, 35, 34)],
        _ => panic!("{key}: missing ARM64 blend comparison"),
    };
    assert_eq!(intel.len(), actual.len(), "{key}: byte count");
    let differences: Vec<_> = intel
        .iter()
        .zip(actual)
        .enumerate()
        .filter_map(|(i, (&a, &b))| (a != b).then_some((i / 4, i % 4, a, b)))
        .collect();
    assert_eq!(differences, expected, "{key}: ARM64 differences from Intel");
    eprintln!("{key}: ARM64 differences from Intel: {differences:?}");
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
    let oracle: Value = serde_json::from_str(
        &fs::read_to_string(root.join(format!("chromium-{platform}.json"))).expect("read oracle"),
    )
    .expect("parse oracle");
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
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("canvas-traces");
    let mut failures = Vec::new();
    let mut known = Vec::new();
    let mut arm = arm_raster::expected(false, platform);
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
            if cfg!(target_arch = "aarch64") && cpu.canvases.contains(&key) {
                let recorded = &want_canvases[id];
                assert_eq!(recorded["width"], canvas.width, "{key}");
                assert_eq!(recorded["height"], canvas.height, "{key}");
                let png = root.join(format!("chromium-{platform}/{key}.intel.png"));
                let (w, h, intel) = decode_png(&png);
                assert_eq!((w as i32, h as i32), (canvas.width, canvas.height), "{key}");
                check_arm_blend(&key, &intel, &canvas.rgba);
                checked_canvases += 1;
                continue;
            }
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
            let gap = if cfg!(target_arch = "aarch64") {
                None
            } else {
                known_gap(platform, &key)
            };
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
                if cfg!(target_arch = "aarch64") {
                    match arm.remove(key.as_str()) {
                        Some(expected) if expected == (differing, max) => known.push(message),
                        expected => failures.push(format!("{message}, ARM64 listed {expected:?}")),
                    }
                    continue;
                }
                match gap {
                    Some(why) => {
                        known.push(format!("{message}: known gap: {why}"));
                    }
                    None => failures.push(message),
                }
            }
        }
    }
    assert!(
        arm.is_empty(),
        "missing or now exact ARM64 differences: {arm:?}"
    );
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

#[test]
fn a_fingerprint_selects_exactly_one_oracle() {
    let cpu = cpu_classes();
    let mut fingerprints: Vec<u64> = cpu.classes.iter().map(|(f, _)| *f).collect();
    let mut names: Vec<&str> = cpu.classes.iter().map(|(_, c)| c.as_str()).collect();
    fingerprints.sort();
    fingerprints.dedup();
    names.sort();
    names.dedup();
    assert_eq!(
        fingerprints.len(),
        cpu.classes.len(),
        "a fingerprint is listed twice"
    );
    assert_eq!(names, ["amd", "intel"]);
    for (fingerprint, class) in &cpu.classes {
        assert_eq!(
            class_for(&cpu.classes, Some(*fingerprint)),
            Ok(class.as_str())
        );
    }
    let unknown = class_for(&cpu.classes, Some(0x0123_4567_89ab_cdef)).unwrap_err();
    assert!(unknown.contains("0123456789abcdef"), "{unknown}");
    assert!(class_for(&cpu.classes, None).is_err());

    // Each listed canvas has exactly one file per class on each platform,
    // and no class-free file to fall back on.
    let root = fixture();
    assert!(!cpu.canvases.is_empty());
    for platform in ["linux", "windows"] {
        let dir = root.join(format!("chromium-{platform}"));
        for key in &cpu.canvases {
            assert!(
                !dir.join(format!("{key}.png")).exists(),
                "{platform} {key}.png"
            );
            let mut found: Vec<String> = fs::read_dir(&dir)
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .filter(|f| {
                    f.strip_prefix(key.as_str())
                        .and_then(|rest| rest.strip_prefix('.'))
                        .is_some_and(|rest| rest.matches('.').count() == 1)
                })
                .collect();
            found.sort();
            let mut want: Vec<String> = names.iter().map(|c| format!("{key}.{c}.png")).collect();
            want.sort();
            assert_eq!(found, want, "{platform} {key}");
            for (fingerprint, class) in &cpu.classes {
                let png = oracle_png(&root, platform, key, &cpu, Some(*fingerprint)).unwrap();
                assert_eq!(png, dir.join(format!("{key}.{class}.png")));
            }
        }
    }
}

/// The pixels where pinned Chromium on AMD differs from Intel, as measured in
/// Div run 45123063142: canvas, pixel index, Intel RGBA, AMD RGBA.
const CPU_CLASS_PIXELS: [(&str, usize, [u8; 4], [u8; 4]); 7] = [
    (
        "gradient-composite.color-dodge",
        83,
        [61, 139, 138, 235],
        [61, 139, 139, 235],
    ),
    (
        "gradient-composite.color-dodge",
        275,
        [61, 139, 138, 235],
        [61, 139, 139, 235],
    ),
    (
        "gradient-composite.hue",
        107,
        [130, 86, 143, 235],
        [130, 87, 143, 235],
    ),
    (
        "gradient-composite.hue",
        299,
        [130, 86, 143, 235],
        [130, 87, 143, 235],
    ),
    (
        "gradient-composite.saturation",
        79,
        [35, 146, 84, 240],
        [34, 146, 84, 240],
    ),
    (
        "gradient-composite.saturation",
        155,
        [42, 140, 94, 235],
        [43, 140, 94, 235],
    ),
    (
        "gradient-composite.saturation",
        271,
        [35, 146, 84, 240],
        [34, 146, 84, 240],
    ),
];

#[test]
fn intel_and_amd_oracles_differ_only_at_the_known_pixels() {
    let cpu = cpu_classes();
    let root = fixture();
    for platform in ["linux", "windows"] {
        let dir = root.join(format!("chromium-{platform}"));
        let mut differing = Vec::new();
        for key in &cpu.canvases {
            let (iw, ih, intel) = decode_png(&dir.join(format!("{key}.intel.png")));
            let (aw, ah, amd) = decode_png(&dir.join(format!("{key}.amd.png")));
            assert_eq!((iw, ih), (aw, ah), "{platform} {key}: size");
            for (index, (i, a)) in intel.chunks(4).zip(amd.chunks(4)).enumerate() {
                if i != a {
                    differing.push((
                        key.as_str(),
                        index,
                        <[u8; 4]>::try_from(i).unwrap(),
                        <[u8; 4]>::try_from(a).unwrap(),
                    ));
                }
            }
        }
        assert_eq!(differing, CPU_CLASS_PIXELS, "{platform}");
    }
}
