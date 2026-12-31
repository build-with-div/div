//! Long texts and texts in several faces. The work on a long text has to grow
//! with its length; the tests count steps (`steps`) at two lengths.

use std::sync::Arc;

use div_style::{FontFamily, FontFamilyList};

use super::{steps, ShapeResult, TextDirection, TextShaper};
use crate::font::{Font, FontCollection, FontDescription, FontFaceDescriptor, FontUnicodeRange};

const LATIN: &[u8] = include_bytes!("../../fonts/DejaVuSans.ttf");
const SERIF: &[u8] = include_bytes!("../../fonts/DejaVuSerif.ttf");
/// Has only some of the ideographs.
const HAN: &[u8] = include_bytes!("../../fonts/DroidSansFallback-reduced.ttf");
const NAGARI: &[u8] = include_bytes!("../../fonts/NotoSansDevanagari-Regular.ttf");
#[cfg(div_emoji_fixture)]
const PICTURES: &[u8] = include_bytes!("../../fonts/NotoColorEmoji.ttf");
#[cfg(not(div_emoji_fixture))]
const PICTURES: &[u8] = &[];

/// A font whose list is the first `listed` of the faces "Latin", "Han",
/// "Nagari" and "Pictures", and no other family.
fn listed_font(listed: usize) -> Font {
    listed_font_in(listed, FontCollection::system())
}

fn listed_font_in(listed: usize, collection: Arc<FontCollection>) -> Font {
    let faces = [
        ("Latin", LATIN),
        ("Han", HAN),
        ("Nagari", NAGARI),
        (
            if cfg!(target_os = "macos") {
                "Apple Color Emoji"
            } else {
                "Pictures"
            },
            PICTURES,
        ),
    ];
    // CoreText supports the installed emoji face, not Noto's CBDT-only data.
    let embedded = if cfg!(any(target_os = "macos", not(div_emoji_fixture))) {
        listed.min(3)
    } else {
        listed
    };
    for (family, bytes) in &faces[..embedded] {
        collection
            .register(Arc::from(*bytes), FontFaceDescriptor::new(*family))
            .expect("register a test face");
    }
    let families: Vec<&str> = faces[..listed].iter().map(|(family, _)| *family).collect();
    Font::new_in_collection(description(&families), collection)
}

fn description(families: &[&str]) -> FontDescription {
    let mut description = FontDescription::default();
    description.family = FontFamilyList {
        families: families
            .iter()
            .map(|family| FontFamily::Named(family.to_string()))
            .collect(),
    };
    description
}

/// `pattern` repeated until the text has `length` characters.
fn long_text(pattern: &str, length: usize) -> String {
    pattern.chars().cycle().take(length).collect()
}

/// Checks that four times the text takes about four times the steps. A sort
/// or a binary search may add a little; a square would give sixteen.
fn assert_grows_with_length(what: &str, mut work: impl FnMut(usize) -> u64) {
    let (short, long) = (work(300), work(1200));
    assert!(short > 0, "{what}: no steps counted");
    assert!(
        long <= short * 6,
        "{what}: 300 characters take {short} steps, 1200 take {long}"
    );
}

/// Shapes `text` and takes a line of 50 characters after the other from it.
fn steps_of_all_lines(shape: &ShapeResult) -> u64 {
    steps::of(|| {
        for start in (0..shape.num_characters).step_by(50) {
            shape.sub_range(start, start + 50);
        }
    })
}

#[test]
fn the_lines_of_a_long_text_take_steps_in_proportion_to_it() {
    let font = listed_font(1);
    for (pattern, direction) in [
        ("A line of a log. ", TextDirection::Ltr),
        // One glyph for two characters.
        ("ne\u{301}e ", TextDirection::Ltr),
        ("שלום עולם ", TextDirection::Rtl),
    ] {
        assert_grows_with_length(pattern, |length| {
            let shape = TextShaper::new().shape(&long_text(pattern, length), &font, direction);
            steps_of_all_lines(&shape)
        });
    }
}

#[test]
fn every_line_of_fifty_thousand_characters_has_its_own_glyphs() {
    const LENGTH: usize = 50_000;
    const LINE: usize = 80;
    let font = listed_font(1);
    for (pattern, direction) in [
        ("The quick brown fox. ", TextDirection::Ltr),
        ("שלום עולם ", TextDirection::Rtl),
    ] {
        let text = long_text(pattern, LENGTH);
        let shape = TextShaper::new().shape(&text, &font, direction);
        for start in (0..LENGTH).step_by(LINE) {
            let line = shape.sub_range(start, start + LINE);
            let glyphs: Vec<u16> = line
                .runs
                .iter()
                .flat_map(|run| {
                    // Glyphs in the order of their characters.
                    let mut glyphs: Vec<_> = run.clusters.iter().zip(&run.glyphs).collect();
                    glyphs.sort_unstable();
                    glyphs.into_iter().map(|(_, &glyph)| glyph)
                })
                .collect();
            let characters: Vec<u16> = text
                .chars()
                .skip(start)
                .take(LINE)
                .map(|character| {
                    let face = font.primary_font().expect("a face");
                    face.sk_font().unichar_to_glyph(character as i32)
                })
                .collect();
            assert_eq!(glyphs, characters, "line at {start}");
        }
    }
}

#[test]
fn letter_spacing_on_a_long_text_takes_steps_in_proportion_to_it() {
    for pattern in ["A line of a log. ", "ne\u{301}e ", "ab سلام "] {
        let mut font = listed_font(1);
        let mut spaced = font.description().clone();
        spaced.letter_spacing = 1.0;
        font = Font::new_in_collection(spaced, Arc::clone(font.collection()));
        assert_grows_with_length(pattern, |length| {
            let text = long_text(pattern, length);
            steps::of(|| TextShaper::new().shape(&text, &font, TextDirection::Ltr))
        });
    }
}

#[test]
fn justifying_a_long_line_takes_steps_in_proportion_to_it() {
    let font = listed_font(2);
    for pattern in ["A line of a log. ", "ne\u{301}e ", "你好世界"] {
        assert_grows_with_length(pattern, |length| {
            let text = long_text(pattern, length);
            let mut shape = TextShaper::new().shape(&text, &font, TextDirection::Ltr);
            steps::of(|| {
                shape.apply_inter_character_justification(0.5);
                shape.apply_justification(0.5, &text, 0);
            })
        });
    }
}

#[test]
fn font_fallback_in_a_long_text_takes_steps_in_proportion_to_it() {
    // The first list has only Latin letters, so an installed font, if there
    // is one, draws the others.
    for listed in [1, 4] {
        let font = listed_font(listed);
        for pattern in [
            "你好世界",
            "你好 世界 ",
            "你好👍",
            "log 你好\n",
            "안녕 하세요 ",
            "नमस्ते",
        ] {
            assert_grows_with_length(&format!("{listed} faces, {pattern}"), |length| {
                let text = long_text(pattern, length);
                steps::of(|| TextShaper::new().shape(&text, &font, TextDirection::Ltr))
            });
        }
    }
}

/// The family that draws each character, "" where a glyph is missing.
fn families(shape: &ShapeResult) -> Vec<String> {
    let mut families = vec![String::new(); shape.num_characters];
    for run in &shape.runs {
        let missing = run.glyphs.contains(&0);
        for character in run.start_index..run.start_index + run.num_characters {
            if !missing {
                families[character] = run.font_data.typeface().family_name();
            }
        }
    }
    families
}

/// CSS Fonts 4, section 5.3 "Cluster matching": each grapheme cluster is
/// drawn by the first face of the list that supports it, whatever is next to
/// it.
#[test]
#[cfg_attr(
    not(any(div_emoji_fixture, target_os = "macos")),
    ignore = "requires the checkout's Noto Color Emoji fixture"
)]
fn neighbours_without_a_space_take_their_own_faces_from_the_list() {
    const D: &str = "DejaVu Sans";
    const H: &str = "Droid Sans Fallback";
    const N: &str = "Noto Sans Devanagari";
    const P: &str = if cfg!(target_os = "macos") {
        "Apple Color Emoji"
    } else {
        "Noto Color Emoji"
    };
    let font = listed_font(4);
    let cases: [(&str, &[&str]); 6] = [
        ("你世👍", &[H, H, P]),
        ("👍你世", &[P, H, H]),
        ("नमस्ते🙏", &[N, N, N, N, N, N, P]),
        ("你नमस्ते", &[H, N, N, N, N, N, N]),
        ("a你👍b", &[D, H, P, D]),
        ("你👩🏽\u{200d}💻世", &[H, P, P, P, P, H]),
    ];
    for (text, faces) in cases {
        for direction in [TextDirection::Ltr, TextDirection::Rtl] {
            let shape = TextShaper::new().shape(text, &font, direction);
            assert_eq!(families(&shape), faces, "{text}");
        }
    }
}

/// A face does not draw characters outside its `unicode-range` (CSS Fonts 4,
/// section 4.5), also when the first face has no glyph for them.
#[test]
fn a_listed_face_keeps_to_its_unicode_range() {
    let collection = FontCollection::system();
    let mut ranged = FontFaceDescriptor::new("Ranged");
    ranged.unicode_ranges = vec![FontUnicodeRange {
        start: 0x416,
        end: 0x416,
    }];
    for (bytes, descriptor) in [
        (NAGARI, FontFaceDescriptor::new("Nagari")),
        (LATIN, ranged),
        (SERIF, FontFaceDescriptor::new("Serif")),
    ] {
        collection
            .register(Arc::from(bytes), descriptor)
            .expect("register a test face");
    }
    let font = Font::new_in_collection(
        description(&["Nagari", "Ranged", "Serif"]),
        Arc::clone(&collection),
    );
    let shape = TextShaper::new().shape("ЖДЖ", &font, TextDirection::Ltr);
    assert_eq!(
        families(&shape),
        ["DejaVu Sans", "DejaVu Serif", "DejaVu Sans"]
    );
}

/// What installed fonts draw alone they also draw next to each other. Which
/// fonts are installed differs, so a text with a cluster that none of them has
/// says nothing.
#[test]
fn installed_fonts_draw_neighbours_without_a_space() {
    let font = listed_font(1);
    let shaper = TextShaper::new();
    let drawn = |text: &str| {
        let shape = shaper.shape(text, &font, TextDirection::Ltr);
        shape.runs.iter().all(|run| !run.glyphs.contains(&0))
    };
    for parts in [
        &["你好", "👍"][..],
        &["すごい", "🎉"],
        &["สวัสดี", "😀"],
        &["नमस्ते", "🙏"],
        &["안녕", "😀"],
        &["👍", "你好", "🎉", "안녕", "नमस्ते"],
    ] {
        if parts.iter().all(|part| drawn(part)) {
            assert!(drawn(&parts.concat()), "{}", parts.concat());
        } else {
            eprintln!("no installed font for a part of {}", parts.concat());
        }
    }
}

/// A character that no font has leaves its neighbours alone.
#[test]
#[cfg_attr(
    not(any(div_emoji_fixture, target_os = "macos")),
    ignore = "requires the checkout's Noto Color Emoji fixture"
)]
fn an_unknown_character_is_the_only_missing_one() {
    // CoreText can supply a glyph even for private-use U+F0000. The
    // missing-glyph case needs a closed list, including the named emoji
    // face. Adjacent tests still exercise installed fallback.
    let font = listed_font_in(4, FontCollection::named_faces_only());
    assert!(font.fallback_index_for_text("\u{f0000}").is_none());
    for text in ["你\u{f0000}世", "👍\u{f0000}你", "\u{f0000}世"] {
        let shape = TextShaper::new().shape(text, &font, TextDirection::Ltr);
        assert_eq!(shape.num_characters, text.chars().count(), "{text}");
        let missing: Vec<char> = text
            .chars()
            .zip(families(&shape))
            .filter(|(_, family)| family.is_empty())
            .map(|(character, _)| character)
            .collect();
        assert_eq!(missing, ['\u{f0000}'], "{text}");
    }
}

/// CSS Fonts 4, section 5.3: one face draws a whole grapheme cluster. A
/// sequence of emoji that a font joins to one picture is drawn once.
#[test]
fn an_installed_font_draws_whole_clusters() {
    let font = listed_font(1);
    for text in ["👩🏽\u{200d}💻", "👨\u{200d}👩\u{200d}👧", "你👩🏽\u{200d}💻"]
    {
        let shape = TextShaper::new().shape(text, &font, TextDirection::Ltr);
        if shape.runs.iter().any(|run| run.glyphs.contains(&0)) {
            eprintln!("no installed font for {text}");
            continue;
        }
        let picture = text.trim_start_matches('你');
        let start = text.chars().count() - picture.chars().count();
        let of_picture: Vec<_> = shape
            .runs
            .iter()
            .filter(|run| run.start_index >= start)
            .collect();
        assert_eq!(of_picture.len(), 1, "{text}");
        assert_eq!(of_picture[0].num_characters, picture.chars().count());
    }
}
