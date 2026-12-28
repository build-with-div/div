//! The forced-colors-v1 oracle: what elements look like in the user's own
//! colours, against pinned Chromium 147.
//!
//! `tools/qualification/capture_forced_colors_oracle.py` records the system
//! colours Chromium emulates, the media queries that match and the computed
//! colours of small elements. Div gets the recorded palette.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use std::collections::{BTreeMap, BTreeSet};

use div::prelude::*;
use div::typed_style::{Color, StyleColor};
use div::{ColorScheme, FocusOptions, ForcedColors, Namespace, StylePreset, StyleSheet};
use serde_json::Value;

const CASES: &str = include_str!("../../../tests/fidelity/fixtures/forced-colors-v1/cases.json");
const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/forced-colors-v1/chromium-linux.json");

const MEDIA: &str =
    "Chromium's emulation of `forced-colors` leaves `prefers-contrast` alone, which \
    CSS Color Adjustment 1, section 3.1, ties to the colours";

/// Environment, element, property and why Div differs.
const KNOWN: &[(&str, &str, &str, &str)] = &[
    ("forced, light", "(prefers-contrast)", "matches", MEDIA),
    (
        "forced, light",
        "(prefers-contrast: more)",
        "matches",
        MEDIA,
    ),
    (
        "forced, light",
        "(prefers-contrast: no-preference)",
        "matches",
        MEDIA,
    ),
    ("forced, dark", "(prefers-contrast)", "matches", MEDIA),
    ("forced, dark", "(prefers-contrast: more)", "matches", MEDIA),
    (
        "forced, dark",
        "(prefers-contrast: no-preference)",
        "matches",
        MEDIA,
    ),
];

const GRIP: &str = "the scroll bars of a text area are painted over its resize grip, \
    and the line Chromium draws around their corner is missing";
const FLOAT: &str =
    "the ground of text beside a float is 1/64 of a pixel narrower than in Chromium";

/// These hold Div's own pixels, so that another difference is a failure.
const KNOWN_PICTURES: &[(&str, &str, &str, &str)] = &[
    (
        "own colours",
        "disabled scroll bars",
        "pixels, in Div [252, 252, 252] 2195",
        GRIP,
    ),
    (
        "forced, light",
        "disabled scroll bars",
        "pixels, in Div [255, 255, 255] 23236",
        GRIP,
    ),
    (
        "forced, dark",
        "disabled scroll bars",
        "pixels, in Div [0, 0, 0] 23236",
        GRIP,
    ),
    (
        "forced, light",
        "ground beside a float",
        "pixels, in Div [108, 255, 108] 24, [112, 255, 112] 24",
        FLOAT,
    ),
    (
        "forced, dark",
        "ground beside a float",
        "pixels, in Div [0, 143, 0] 24, [0, 147, 0] 24",
        FLOAT,
    ),
];
const KNOWN_TEXTS: &[(&str, &str, &str, &str)] = &[];

/// Controls with round corners, or drawn through an opacity. Div's raster gives
/// some pixels of their edges another coverage and rounds some colours to the
/// next level, in the page's own colours as well as in the user's. Their
/// colours of [`EDGE`] pixels and more are compared, with one level and
/// [`CORNERS`] pixels of play; all the other pictures are compared exactly.
const ROUND: &[&str] = &[
    "button",
    "button that keeps its colours",
    "colour field",
    "disabled button",
    "low meter",
    "meter",
];
const EDGE: usize = 30;
const CORNERS: usize = 8;

/// Whether two pictures of a control in [`ROUND`] have the same colours.
fn alike(ours: &BTreeMap<[u8; 3], usize>, theirs: &BTreeMap<[u8; 3], usize>) -> bool {
    let near = |a: &[u8; 3], b: &[u8; 3]| a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) <= 1);
    let around = |colors: &BTreeMap<[u8; 3], usize>, at: &[u8; 3]| -> usize {
        let near = colors.iter().filter(|(color, _)| near(color, at));
        near.map(|(_, count)| count).sum()
    };
    ours.iter()
        .chain(theirs)
        .filter(|(_, count)| **count >= EDGE)
        .all(|(color, _)| around(ours, color).abs_diff(around(theirs, color)) <= CORNERS)
}

/// The size of a picture's cell, and how many pixels of a colour in a cell with
/// text can't be the edges of its glyphs, as in the capture tool.
const CELL: (usize, usize) = (200, 120);
const SOLID: usize = 150;

fn append(document: &Document, parent: &Element, node: &Value, in_svg: bool) {
    if let Some(text) = node.as_str() {
        parent.append_text_node(text).unwrap();
        return;
    }
    let parts = node.as_array().unwrap();
    let tag = parts[0].as_str().unwrap();
    let svg = in_svg || tag == "svg";
    let element = if svg {
        Element::create_ns(document, Namespace::Svg, tag).unwrap()
    } else {
        Element::create(document, tag).unwrap()
    };
    for (name, value) in parts[1].as_object().unwrap() {
        element
            .set_attribute(name, value.as_str().unwrap())
            .unwrap();
    }
    for child in &parts[2..] {
        append(document, &element, child, svg);
    }
    parent.append_child(&element).unwrap();
}

/// `rgb(1, 2, 3)`, `rgba(1, 2, 3, 0.5)` or `color(srgb 0.1 0.2 0.3 / 0.5)` in
/// bytes.
fn bytes(css: &str) -> Option<[u8; 4]> {
    if let Some(numbers) = css.strip_prefix("color(srgb ") {
        let mut channels: Vec<f32> = numbers
            .trim_end_matches(')')
            .split(' ')
            .filter(|number| *number != "/")
            .map(|number| number.parse().unwrap())
            .collect();
        channels.resize(4, 1.0);
        let channels = <[f32; 4]>::try_from(channels).ok()?;
        return Some(channels.map(|channel| (channel * 255.0).round() as u8));
    }
    let numbers = css.strip_prefix("rgba(").or(css.strip_prefix("rgb("))?;
    let mut channels = numbers
        .trim_end_matches(')')
        .split(',')
        .map(|number| number.trim().parse::<f32>().unwrap());
    let mut channel = || channels.next();
    let (red, green, blue) = (channel()?, channel()?, channel()?);
    let alpha = channel().unwrap_or(1.0);
    Some([
        red as u8,
        green as u8,
        blue as u8,
        (alpha * 255.0).round() as u8,
    ])
}

fn color(color: Color) -> [u8; 4] {
    [color.r, color.g, color.b, color.a].map(|channel| (channel * 255.0).round() as u8)
}

/// Give the document an environment's settings. Chromium gives `Highlight` as
/// it is over nothing; the theme's colour is the one of a checked box, which
/// has 114 pixels of it.
fn enter(document: &Document, environment: &Value) {
    let system = |name: &str| {
        let [red, green, blue, _] = bytes(environment["system"][name].as_str().unwrap()).unwrap();
        [red, green, blue]
    };
    let accent = || {
        let colors = environment["pictures"]["checked checkbox"]
            .as_object()
            .unwrap();
        let (color, _) = colors.iter().find(|(_, count)| **count == 114).unwrap();
        let [red, green, blue, _] = bytes(color).unwrap();
        [red, green, blue]
    };
    let dark = environment["prefers-color-scheme"] == "dark";
    document
        .set_color_scheme(if dark {
            ColorScheme::Dark
        } else {
            ColorScheme::Light
        })
        .unwrap();
    let forced = environment["forced-colors"] == "active";
    document
        .set_forced_colors(forced.then(|| ForcedColors {
            canvas: system("Canvas"),
            canvas_text: system("CanvasText"),
            link_text: system("LinkText"),
            gray_text: system("GrayText"),
            highlight: accent(),
            highlight_text: system("HighlightText"),
            button_face: system("ButtonFace"),
            button_text: system("ButtonText"),
        }))
        .unwrap();
}

/// The differences found, less those that are known.
struct Report {
    known: &'static [(&'static str, &'static str, &'static str, &'static str)],
    used: Vec<bool>,
    compared: usize,
    failures: Vec<String>,
}

impl Report {
    fn new(known: &'static [(&'static str, &'static str, &'static str, &'static str)]) -> Self {
        Self {
            known,
            used: vec![false; known.len()],
            compared: 0,
            failures: Vec::new(),
        }
    }

    fn check(&mut self, at: &str, id: &str, what: &str, ours: &str, theirs: &str) {
        self.compared += 1;
        if ours == theirs {
            return;
        }
        let known = self
            .known
            .iter()
            .position(|known| (known.0, known.1, known.2) == (at, id, what));
        match known {
            Some(index) => self.used[index] = true,
            None => self
                .failures
                .push(format!("{at}: {id} {what}: Chromium {theirs}, Div {ours}")),
        }
    }

    fn finish(mut self, least: usize) {
        for (index, used) in self.used.iter().enumerate() {
            if !used {
                self.failures
                    .push(format!("{:?} no longer differs", self.known[index]));
            }
        }
        assert!(self.compared >= least, "{} compared", self.compared);
        assert!(self.failures.is_empty(), "{}", self.failures.join("\n"));
    }
}

fn load() -> (Value, Value) {
    let cases: Value = serde_json::from_str(CASES).unwrap();
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    (cases, oracle)
}

/// Chromium answers `text-decoration-color` and `column-rule-color` with the
/// colour the page gives, though it draws them in the user's; the pictures
/// have those two.
#[test]
fn elements_take_the_users_colours_where_chromium_does() {
    let (cases, oracle) = load();
    let document = Document::new(800, 600).unwrap();
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    let sheet = StyleSheet::parse(cases["style"].as_str().unwrap()).unwrap();
    document.adopt_stylesheet(&sheet).unwrap();
    for node in cases["body"].as_array().unwrap() {
        append(&document, &document.body(), node, false);
    }
    let mut report = Report::new(KNOWN);
    for environment in oracle["environments"].as_array().unwrap() {
        let name = environment["name"].as_str().unwrap();
        // Chromium for Windows has some colours of its own in controls, which
        // the user's take the place of.
        if name == "own colours" && cfg!(target_os = "windows") {
            continue;
        }
        enter(&document, environment);
        let matching = environment["matches"].as_array().unwrap();
        for query in cases["queries"].as_array().unwrap() {
            let text = query.as_str().unwrap();
            let ours = document.match_media(text).unwrap().matches().unwrap();
            let theirs = matching.contains(query);
            report.check(
                name,
                text,
                "matches",
                &ours.to_string(),
                &theirs.to_string(),
            );
        }
        for (id, expected) in environment["elements"].as_object().unwrap() {
            let element = document.element_by_id(id).unwrap().unwrap();
            let style = element.computed_style().unwrap();
            let own = *style.color();
            let resolved = |value: &StyleColor| color(value.resolve(&own));
            for (property, ours) in [
                ("color", color(own)),
                ("background-color", color(*style.background_color())),
                ("border-top-color", resolved(style.border_top_color())),
                ("border-left-color", resolved(style.border_left_color())),
            ] {
                let theirs = bytes(expected[property].as_str().unwrap()).unwrap();
                // Nothing has no colour.
                let shown = |color: [u8; 4]| match color {
                    [_, _, _, 0] => "transparent".to_owned(),
                    color => format!("{color:?}"),
                };
                report.check(name, id, property, &shown(ours), &shown(theirs));
            }
            for (property, ours) in [
                ("box-shadow", style.box_shadow().is_empty()),
                ("text-shadow", style.text_shadow().is_empty()),
                (
                    "background-image",
                    style.background_images().iter().all(Option::is_none),
                ),
            ] {
                let theirs = expected[property] == "none";
                report.check(name, id, property, &ours.to_string(), &theirs.to_string());
            }
        }
    }
    report.finish(1500);
}

/// A document with each of the pictures in a cell of its own.
fn cells(pictures: &serde_json::Map<String, Value>, style: &str, font: &str) -> Document {
    let (width, height) = CELL;
    let size = (400, (height * pictures.len()) as i32);
    let document = Document::new(size.0, size.1).unwrap();
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    document
        .adopt_stylesheet(&StyleSheet::parse(style).unwrap())
        .unwrap();
    document.body().set_attribute("style", "margin: 0").unwrap();
    for (index, node) in pictures.values().enumerate() {
        let cell = Element::create(&document, "div").unwrap();
        let place = format!(
            "position: absolute; left: 0; top: {}px; width: {width}px; height: {height}px; overflow: hidden; {font}",
            index * height
        );
        cell.set_attribute("style", &place).unwrap();
        document.body().append_child(&cell).unwrap();
        append(&document, &cell, node, false);
    }
    document
}

/// The ID in a picture that says what is done to it before it is painted.
fn marked(node: &Value) -> Option<&str> {
    let parts = node.as_array()?;
    let own = parts[1]["id"].as_str();
    own.filter(|id| id.starts_with("focus") || id.starts_with("select"))
        .or_else(|| parts[2..].iter().find_map(marked))
}

/// How many pixels of each picture, alone in a document, have which colour. An
/// element whose ID starts with `focus` has the focus, and one whose ID starts
/// with `select` has its text selected.
fn paint(
    environment: &Value,
    pictures: &serde_json::Map<String, Value>,
    style: &str,
    font: &str,
) -> Vec<BTreeMap<[u8; 3], usize>> {
    let (width, height) = CELL;
    let mut counts = Vec::new();
    for (name, node) in pictures {
        let alone = serde_json::Map::from_iter([(name.clone(), node.clone())]);
        let document = cells(&alone, style, font);
        enter(&document, environment);
        if let Some(id) = marked(node) {
            let element = document.element_by_id(id).unwrap().unwrap();
            if id.starts_with("focus") {
                let visible = FocusOptions {
                    focus_visible: Some(true),
                    ..FocusOptions::default()
                };
                element.focus_with(visible).unwrap();
            } else {
                document.selection().select_all_children(&element).unwrap();
            }
        }
        let bitmap = document.render_to_bitmap().unwrap();
        let mut colors = BTreeMap::new();
        for y in 0..height {
            for x in 0..width {
                let at = y * bitmap.stride() + x * 4;
                let color = <[u8; 3]>::try_from(&bitmap.pixels()[at..at + 3]).unwrap();
                *colors.entry(color).or_default() += 1;
            }
        }
        counts.push(colors);
    }
    counts
}

fn listed<'a>(colors: impl Iterator<Item = (&'a [u8; 3], &'a usize)>) -> String {
    let mut colors: Vec<_> = colors.collect();
    colors.sort_by_key(|(color, count)| (std::cmp::Reverse(**count), **color));
    colors
        .iter()
        .take(8)
        .map(|(color, count)| format!("{color:?} {count}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Each control, scroll bar, border and picture has as many pixels of each
/// colour as in Chromium.
#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "linux-oracle: the controls of Linux"
)]
fn controls_and_boxes_are_drawn_in_the_users_colours() {
    let (cases, oracle) = load();
    let pictures = cases["pictures"].as_object().unwrap();
    let sheet = cases["style"].as_str().unwrap();
    let mut report = Report::new(KNOWN_PICTURES);
    let mut played = BTreeSet::new();
    for environment in oracle["environments"].as_array().unwrap() {
        let name = environment["name"].as_str().unwrap();
        for (picture, ours) in pictures.keys().zip(paint(environment, pictures, sheet, "")) {
            let theirs: BTreeMap<[u8; 3], usize> = environment["pictures"][picture]
                .as_object()
                .unwrap()
                .iter()
                .map(|(color, count)| {
                    let [red, green, blue, _] = bytes(color).unwrap();
                    ([red, green, blue], count.as_u64().unwrap() as usize)
                })
                .collect();
            let changed = |mine: &BTreeMap<[u8; 3], usize>, other: &BTreeMap<[u8; 3], usize>| {
                listed(
                    mine.iter()
                        .filter(|(color, count)| other.get(*color) != Some(count)),
                )
            };
            if ROUND.contains(&picture.as_str()) && ours != theirs && alike(&ours, &theirs) {
                played.insert(picture.as_str());
                continue;
            }
            let (left, right) = (changed(&ours, &theirs), changed(&theirs, &ours));
            report.check(
                name,
                picture,
                &format!("pixels, in Div {left}"),
                &left,
                &right,
            );
        }
    }
    // One that is the same after all belongs with the pictures compared exactly.
    assert_eq!(played, ROUND.iter().copied().collect());
    report.finish(200);
}

/// Text, its lines and its selection have the colours they have in Chromium.
#[test]
#[cfg_attr(not(target_os = "linux"), ignore = "linux-oracle: the fonts of Linux")]
fn text_is_drawn_in_the_users_colours() {
    let (cases, oracle) = load();
    let texts = cases["texts"].as_object().unwrap();
    let sheet = cases["style"].as_str().unwrap();
    let font = "font: bold 60px Arial; line-height: 80px";
    let mut report = Report::new(KNOWN_TEXTS);
    for environment in oracle["environments"].as_array().unwrap() {
        let name = environment["name"].as_str().unwrap();
        for (text, ours) in texts.keys().zip(paint(environment, texts, sheet, font)) {
            let ours: BTreeSet<_> = ours
                .into_iter()
                .filter(|(_, count)| *count >= SOLID)
                .map(|(color, _)| color)
                .collect();
            let theirs: BTreeSet<_> = environment["texts"][text]
                .as_array()
                .unwrap()
                .iter()
                .map(|color| {
                    let [red, green, blue, _] = bytes(color.as_str().unwrap()).unwrap();
                    [red, green, blue]
                })
                .collect();
            report.check(
                name,
                text,
                "colours",
                &format!("{ours:?}"),
                &format!("{theirs:?}"),
            );
        }
    }
    report.finish(40);
}

/// A theme that goes on, changes and goes off again leaves nothing behind: the
/// document looks as a new one in the same colours does.
#[test]
fn a_living_document_follows_the_theme() {
    let (cases, _) = load();
    let pictures = cases["pictures"].as_object().unwrap();
    let sheet = cases["style"].as_str().unwrap();
    let living = cells(pictures, sheet, "");
    let mut looks = Vec::new();
    for theme in [
        None,
        Some(ForcedColors::DARK),
        Some(ForcedColors::LIGHT),
        None,
    ] {
        living.set_forced_colors(theme).unwrap();
        let ours = living.render_to_bitmap().unwrap();
        let fresh = cells(pictures, sheet, "");
        fresh.set_forced_colors(theme).unwrap();
        let theirs = fresh.render_to_bitmap().unwrap();
        for (index, name) in pictures.keys().enumerate() {
            let cell = index * CELL.1 * ours.stride()..(index + 1) * CELL.1 * ours.stride();
            assert!(
                ours.pixels()[cell.clone()] == theirs.pixels()[cell],
                "{name} in {theme:?}"
            );
        }
        looks.push(ours.pixels().to_vec());
    }
    assert!(looks[0] == looks[3]);
    assert!(looks[0] != looks[1] && looks[1] != looks[2]);
}
