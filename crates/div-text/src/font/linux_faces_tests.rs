//! The choice among installed families, with a Fontconfig configuration and
//! fonts of the test's own.
//!
//! Fontconfig reads its configuration once per process, so the test body runs
//! in a child copy of this binary.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use div_style::{FontFamily, FontFamilyList, FontVariantEmoji, FontWeight};
use skia_safe::font_style::{Slant, Width};
use skia_safe::{FontMgr, FontStyle};

use super::fontconfig_rank::families_for_name;
use super::{distance, has_tables};
use crate::font::{
    Font, FontCollection, FontDescription, FontFaceDescriptor, FontUnicodeRange, SheetFaceLimits,
};

const TYPE_1: &str = "Div Test Type One";
const SERIF: &str = "DejaVu Serif";
const MONO: &str = "DejaVu Sans Mono";
const DEVANAGARI: &str = "Noto Sans Devanagari";
/// Has U+0639 in its regular face, but not in the bold one.
const TEXT: &str = "Div Test Text";
/// Has four faces. Two are of the narrower family too, and have its name in
/// second place.
const WIDE: &str = "Div Test Wide";
const NARROW: &str = "Div Test Wide Narrow";
/// Installed only while the test runs.
const LATE: &str = "DejaVu Sans";

thread_local! {
    /// How often this thread had the families of a name ranked.
    pub(super) static RANKINGS: Cell<u32> = const { Cell::new(0) };
}

/// Names with a rule of their own. The families are listed in the order of
/// preference, which isn't the order of the files. With these fonts and rules
/// Chrome 147 takes the faces that `families` expects. For the names of its
/// own, `serif` and `monospace`, it skips the Type 1 font in the same way.
const RULES: &[(&str, &[&str])] = &[
    ("Div Test Ranked", &[MONO, SERIF, TYPE_1]),
    ("serif", &[TYPE_1, MONO, SERIF]),
    ("Div Test Only Type One", &[TYPE_1]),
    ("monospace", &[TYPE_1, DEVANAGARI, MONO]),
    ("Div Test Late", &[LATE, SERIF]),
    ("Div Test Bilingual", &[TEXT, SERIF]),
    ("sans-serif", &[TYPE_1, TEXT, MONO, SERIF]),
];

/// The two ciphers of a Type 1 font differ in the key (Adobe Type 1 Font
/// Format, chapter 7). Four bytes that are thrown away come first.
fn encrypt(plain: &[u8], key: u16) -> Vec<u8> {
    let mut key = key;
    [0_u8; 4]
        .iter()
        .chain(plain)
        .map(|byte| {
            let cipher = byte ^ (key >> 8) as u8;
            key = u16::from(cipher)
                .wrapping_add(key)
                .wrapping_mul(52845)
                .wrapping_add(22719);
            cipher
        })
        .collect()
}

/// A glyph program that draws a box of 400 by 500 units (chapter 6).
fn box_glyph() -> Vec<u8> {
    fn number(value: i32) -> Vec<u8> {
        match value {
            -107..=107 => vec![(value + 139) as u8],
            108..=1131 => vec![
                ((value - 108) / 256 + 247) as u8,
                ((value - 108) % 256) as u8,
            ],
            _ => vec![
                ((-value - 108) / 256 + 251) as u8,
                ((-value - 108) % 256) as u8,
            ],
        }
    }
    const HSBW: u8 = 13;
    const HMOVETO: u8 = 22;
    const VLINETO: u8 = 7;
    const HLINETO: u8 = 6;
    const CLOSEPATH: u8 = 9;
    const ENDCHAR: u8 = 14;
    [
        number(0),
        number(600),
        vec![HSBW],
        number(100),
        vec![HMOVETO],
        number(500),
        vec![VLINETO],
        number(400),
        vec![HLINETO],
        number(-500),
        vec![VLINETO, CLOSEPATH, ENDCHAR],
    ]
    .concat()
}

/// A Type 1 font of the regular style with a box for each glyph name.
fn type_1_font(family: &str, glyphs: &[String]) -> Vec<u8> {
    let name = family.replace(' ', "");
    let mut font = format!(
        "%!PS-AdobeFont-1.0: {name} 001.000\n\
         11 dict begin\n\
         /FontInfo 6 dict dup begin\n\
         /version (001.000) readonly def\n\
         /FullName ({family}) readonly def\n\
         /FamilyName ({family}) readonly def\n\
         /Weight (Regular) readonly def\n\
         /ItalicAngle 0 def\n\
         /isFixedPitch false def\n\
         end readonly def\n\
         /FontName /{name} def\n\
         /PaintType 0 def\n\
         /FontType 1 def\n\
         /FontMatrix [0.001 0 0 0.001 0 0] readonly def\n\
         /Encoding StandardEncoding def\n\
         /FontBBox {{0 0 600 700}} readonly def\n\
         currentdict end\n\
         currentfile eexec\n"
    )
    .into_bytes();
    let mut private = format!(
        "dup /Private 8 dict dup begin\n\
         /RD {{string currentfile exch readstring pop}} executeonly def\n\
         /ND {{def}} executeonly def\n\
         /NP {{put}} executeonly def\n\
         /BlueValues [] def\n\
         /MinFeature {{16 16}} def\n\
         /password 5839 def\n\
         2 index /CharStrings {} dict dup begin\n",
        glyphs.len() + 1
    )
    .into_bytes();
    let program = encrypt(&box_glyph(), 4330);
    for glyph in [".notdef"]
        .into_iter()
        .chain(glyphs.iter().map(String::as_str))
    {
        private.extend(format!("/{glyph} {} RD ", program.len()).bytes());
        private.extend(&program);
        private.extend(b" ND\n");
    }
    private.extend(
        b"end\nend\nreadonly put\nnoaccess put\n\
          dup /FontName get exch definefont pop\nmark currentfile closefile\n",
    );
    for line in encrypt(&private, 55665).chunks(32) {
        font.extend(
            line.iter()
                .flat_map(|byte| format!("{byte:02x}").into_bytes()),
        );
        font.push(b'\n');
    }
    for _ in 0..8 {
        font.extend([b'0'; 64]);
        font.push(b'\n');
    }
    font.extend(b"cleartomark\n");
    font
}

/// `font` with other family names, each with its Windows language and its name
/// ID (OpenType, "name"), and with another weight and width.
fn renamed(font: &[u8], names: &[(u16, u16, &str)], weight: u16, width: u16) -> Vec<u8> {
    let short = |at: usize| usize::from(u16::from_be_bytes([font[at], font[at + 1]]));
    let long = |at: usize| (short(at) << 16) | short(at + 2);
    let mut tables: Vec<([u8; 4], Vec<u8>)> = (0..short(4))
        .map(|index| {
            let entry = 12 + 16 * index;
            let tag = font[entry..entry + 4].try_into().unwrap();
            let start = long(entry + 8);
            (tag, font[start..start + long(entry + 12)].to_vec())
        })
        .collect();
    for (tag, table) in &mut tables {
        match &*tag {
            b"name" => {
                let mut names = names.to_vec();
                names.sort_by_key(|&(language, id, _)| (language, id));
                let mut strings = Vec::new();
                *table = [0, names.len() as u16, 6 + 12 * names.len() as u16]
                    .iter()
                    .flat_map(|field| field.to_be_bytes())
                    .collect();
                for (language, id, name) in names {
                    let name: Vec<u8> = name.encode_utf16().flat_map(u16::to_be_bytes).collect();
                    let place = strings.len() as u16;
                    for field in [3, 1, language, id, name.len() as u16, place] {
                        table.extend(field.to_be_bytes());
                    }
                    strings.extend(name);
                }
                table.extend(strings);
            }
            b"OS/2" => {
                table[4..6].copy_from_slice(&weight.to_be_bytes());
                table[6..8].copy_from_slice(&width.to_be_bytes());
            }
            _ => {}
        }
    }
    let mut start = 12 + 16 * tables.len();
    let mut directory = font[..12].to_vec();
    let mut body = Vec::new();
    for (tag, table) in tables {
        directory.extend(tag);
        for field in [0, start, table.len()] {
            directory.extend((field as u32).to_be_bytes());
        }
        body.extend(&table);
        body.resize(body.len().next_multiple_of(4), 0);
        start = 12 + 16 * short(4) + body.len();
    }
    directory.extend(body);
    directory
}

/// Installs the test's fonts in `folder`, and returns its configuration file.
/// Fontconfig lists the files of a folder by name.
fn install(folder: &Path) -> PathBuf {
    let fonts = folder.join("fonts");
    std::fs::create_dir_all(&fonts).unwrap();
    // Enough letters for English, so that the language doesn't tell the Type 1
    // font from the others. U+0639 is an Arabic letter.
    let glyphs: Vec<String> = (0x20..0x180)
        .chain([0x639])
        .map(|character| format!("uni{character:04X}"))
        .collect();
    let serif = include_bytes!("../../fonts/DejaVuSerif.ttf").as_slice();
    let serif_bold = include_bytes!("../../fonts/DejaVuSerif-Bold.ttf").as_slice();
    let mono = include_bytes!("../../fonts/DejaVuSansMono.ttf").as_slice();
    let sans = include_bytes!("../../fonts/DejaVuSans.ttf").as_slice();
    let devanagari = include_bytes!("../../fonts/NotoSansDevanagari-Regular.ttf").as_slice();
    // Name IDs: 1 and 2 are the family and style in the old scheme of four
    // styles, 16 and 17 in the newer one, and 6 is the PostScript name.
    const ENGLISH: u16 = 0x409;
    const JAPANESE: u16 = 0x411;
    let wide = |narrow: bool, style: &str| {
        let family = if narrow { NARROW } else { WIDE };
        let postscript = format!("{}-{style}", family.replace(' ', ""));
        let mut names = vec![
            (ENGLISH, 1, family),
            (ENGLISH, 2, style),
            (ENGLISH, 6, postscript.as_str()),
        ];
        let both = format!("Narrow {style}");
        if narrow {
            names.extend([(ENGLISH, 16, WIDE), (ENGLISH, 17, both.as_str())]);
        }
        let weight = if style == "Bold" { 700 } else { 400 };
        renamed(serif, &names, weight, if narrow { 3 } else { 5 })
    };
    for (file, bytes) in [
        ("1.pfa", type_1_font(TYPE_1, &glyphs)),
        ("2.ttf", serif.to_vec()),
        ("3.ttf", serif_bold.to_vec()),
        ("4.ttf", mono.to_vec()),
        ("5.ttf", devanagari.to_vec()),
        (
            "6.ttf",
            renamed(
                sans,
                &[
                    (ENGLISH, 1, TEXT),
                    (ENGLISH, 2, "Regular"),
                    (JAPANESE, 1, "\u{66f8}\u{4f53}"),
                ],
                400,
                5,
            ),
        ),
        (
            "7.ttf",
            renamed(
                serif_bold,
                &[(ENGLISH, 1, TEXT), (ENGLISH, 2, "Bold")],
                700,
                5,
            ),
        ),
        ("8.ttf", wide(false, "Regular")),
        ("9.ttf", wide(false, "Bold")),
        ("a.ttf", wide(true, "Regular")),
        ("b.ttf", wide(true, "Bold")),
    ] {
        std::fs::write(fonts.join(file), bytes).unwrap();
    }
    let rules: String = RULES
        .iter()
        .map(|(name, families)| {
            let families: String = families
                .iter()
                .map(|family| format!("<family>{family}</family>"))
                .collect();
            format!("<alias><family>{name}</family><prefer>{families}</prefer></alias>\n")
        })
        .collect();
    // The usual form of a rule for a replacement with the same widths.
    let same = format!(
        "<alias binding=\"same\"><family>{NARROW}</family>\
         <accept><family>{MONO}</family></accept></alias>\n"
    );
    let configuration = folder.join("fonts.conf");
    std::fs::write(
        &configuration,
        format!(
            "<?xml version=\"1.0\"?>\n<fontconfig>\n<dir>{}</dir>\n<cachedir>{}</cachedir>\n\
             {rules}{same}</fontconfig>\n",
            fonts.display(),
            folder.join("cache").display()
        ),
    )
    .unwrap();
    configuration
}

/// Runs `body` in a child process that has only the test's fonts, with this
/// locale. The body gets the folder with the fonts.
fn with_own_fonts(test: &str, locale: &str, body: impl FnOnce(&Path)) {
    const CHILD: &str = "DIV_TEXT_LINUX_FACES_CHILD";
    if let Some(fonts) = std::env::var_os(CHILD) {
        body(Path::new(&fonts));
        return;
    }
    let folder =
        std::env::temp_dir().join(format!("div-linux-faces-{}-{locale}", std::process::id()));
    let configuration = install(&folder);
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env(CHILD, folder.join("fonts"))
        .env("FONTCONFIG_FILE", configuration)
        .env("LC_ALL", locale)
        .env_remove("FC_LANG")
        .env_remove("FONTCONFIG_PATH")
        .env_remove("FONTCONFIG_SYSROOT")
        .output()
        .unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && stdout.contains("test result: ok. 1 passed;"),
        "the child run failed ({}):\n{stdout}\n{stderr}",
        output.status
    );
}

#[test]
fn a_name_stands_for_the_first_ranked_family_with_an_sfnt_face() {
    with_own_fonts(
        "font::collection::installed_faces::linux_faces::tests::\
         a_name_stands_for_the_first_ranked_family_with_an_sfnt_face",
        "C",
        |fonts| {
            the_font_manager_lists_type_1_first();
            families_of_a_name();
            families();
            names_of_a_part_of_a_family();
            choices_are_kept();
            local_faces();
            unicode_ranges();
            fallback_faces();
            a_family_installed_later(fonts);
        },
    );
}

/// What the rest of the test rests on.
fn the_font_manager_lists_type_1_first() {
    for name in ["Div Test Ranked", "serif"] {
        let mut styles = FontMgr::default().match_family(name);
        let families: Vec<(String, bool)> = (0..styles.count())
            .map(|index| {
                let face = styles.new_typeface(index).unwrap();
                (face.family_name(), has_tables(&face))
            })
            .collect();
        let expected = [(TYPE_1, false), (SERIF, true), (SERIF, true), (MONO, true)];
        assert_eq!(
            families,
            expected.map(|(family, tables)| (family.to_owned(), tables)),
            "{name}"
        );
    }
}

/// Fontconfig is asked for the same families as the font manager.
fn families_of_a_name() {
    let names = RULES.iter().map(|(name, ..)| *name);
    let own = [
        TYPE_1,
        SERIF,
        "dejavu serif",
        WIDE,
        NARROW,
        "Div Test Absent",
        "",
    ];
    for name in names.chain(own) {
        let mut styles = FontMgr::default().match_family(name);
        let of_manager: Vec<String> = (0..styles.count())
            .map(|index| styles.new_typeface(index).unwrap().family_name())
            .collect();
        assert_eq!(families_for_name(name), of_manager, "{name}");
    }
}

fn choices_are_kept() {
    let collection = FontCollection::system();
    let sized = |size| FontDescription::with_family_and_size(FontFamilyList::single(SERIF), size);
    for name in ["serif", "Div Test Only Type One", SERIF] {
        collection.resolve_family(name, &sized(10.0));
        let before = RANKINGS.get();
        for size in 11..20 {
            collection.resolve_family(name, &sized(size as f32));
        }
        assert_eq!(RANKINGS.get(), before, "{name}");
    }
}

fn list(first: &str, second: &str) -> FontFamilyList {
    FontFamilyList {
        families: [first, second]
            .map(|name| FontFamily::Named(name.into()))
            .into(),
    }
}

fn families() {
    let collection = FontCollection::system();
    let regular = FontDescription::default();
    let bold = FontDescription {
        weight: FontWeight(700.0),
        ..FontDescription::default()
    };
    // Twice, since the second lookup uses the choice of the first.
    for _ in 0..2 {
        for (name, description, expected) in [
            ("Div Test Ranked", &regular, Some((MONO, 400))),
            // The serif family has a bold face, but the name stands for the
            // other one.
            ("Div Test Ranked", &bold, Some((MONO, 400))),
            ("serif", &regular, Some((MONO, 400))),
            ("Div Test Only Type One", &regular, None),
            // Chrome takes the family with the letters of the page's language.
            ("monospace", &regular, Some((MONO, 400))),
            ("Div Test Bilingual", &regular, Some((TEXT, 400))),
            ("Div Test Bilingual", &bold, Some((TEXT, 700))),
            (TYPE_1, &regular, None),
            (SERIF, &regular, Some((SERIF, 400))),
            (SERIF, &bold, Some((SERIF, 700))),
            (MONO, &regular, Some((MONO, 400))),
            ("Div Test Absent", &regular, None),
        ] {
            let found = collection.resolve_family(name, description).map(|data| {
                let face = data.typeface();
                (face.family_name(), *face.font_style().weight())
            });
            let expected = expected.map(|(family, weight)| (family.to_owned(), weight));
            assert_eq!(found, expected, "{name} {:?}", description.weight);
        }
        collection.clear_instances();
    }

    // The next family of the list has its turn.
    let font = Font::new(FontDescription::with_family_and_size(
        list(TYPE_1, SERIF),
        16.0,
    ));
    assert_eq!(font.primary_font().unwrap().typeface().family_name(), SERIF);
}

/// The PostScript name of the face that `name` has with this weight.
fn postscript_name(collection: &FontCollection, name: &str, weight: f32) -> Option<String> {
    let description = FontDescription {
        weight: FontWeight(weight),
        ..FontDescription::default()
    };
    let data = collection.resolve_family(name, &description)?;
    data.typeface().post_script_name()
}

fn names_of_a_part_of_a_family() {
    let collection = FontCollection::system();
    for (name, weight, expected) in [
        (WIDE, 400.0, "DivTestWide-Regular"),
        (WIDE, 700.0, "DivTestWide-Bold"),
        (NARROW, 400.0, "DivTestWideNarrow-Regular"),
        (NARROW, 700.0, "DivTestWideNarrow-Bold"),
    ] {
        let found = postscript_name(&collection, name, weight);
        assert_eq!(found.as_deref(), Some(expected), "{name} {weight}");
    }
}

/// In Japanese, the name that only the regular face has comes first.
#[test]
fn a_family_keeps_its_faces_that_lack_a_translated_name() {
    with_own_fonts(
        "font::collection::installed_faces::linux_faces::tests::\
         a_family_keeps_its_faces_that_lack_a_translated_name",
        "ja_JP.UTF-8",
        |_| {
            let collection = FontCollection::system();
            let face = |weight| {
                let description = FontDescription {
                    weight: FontWeight(weight),
                    ..FontDescription::default()
                };
                let data = collection
                    .resolve_family("Div Test Bilingual", &description)
                    .unwrap();
                let style = data.typeface().font_style();
                (data.typeface().family_name(), *style.weight())
            };
            assert_eq!(face(400.0), ("\u{66f8}\u{4f53}".to_owned(), 400));
            assert_eq!(face(700.0), (TEXT.to_owned(), 700));
        },
    );
}

fn local_faces() {
    let collection = FontCollection::system();
    let register = |name: &str| {
        let handle = collection
            .register_local_sheet_face(
                name,
                FontFaceDescriptor::new("Div Test Local"),
                SheetFaceLimits::default(),
            )?
            .unwrap();
        let bytes = Arc::clone(collection.retained_face_bytes().last()?);
        collection.unregister(handle).unwrap();
        Some(bytes)
    };
    let mono = include_bytes!("../../fonts/DejaVuSansMono.ttf").as_slice();
    assert!(register("serif").as_deref() == Some(mono));
    assert!(register(TYPE_1).is_none());
}

fn unicode_ranges() {
    let collection = FontCollection::system();
    let mut ranged = FontFaceDescriptor::new("Div Test Ranged");
    ranged.unicode_ranges = vec![FontUnicodeRange {
        start: 0x41,
        end: 0x5A,
    }];
    collection
        .register(
            Arc::from(include_bytes!("../../fonts/DejaVuSans.ttf").as_slice()),
            ranged,
        )
        .unwrap();
    // The Type 1 font has an A too. It would come first if it were used.
    for (first, segments) in [(TYPE_1, 1), (SERIF, 0)] {
        let description =
            FontDescription::with_family_and_size(list(first, "Div Test Ranged"), 16.0);
        assert_eq!(
            collection.unicode_range_segments("A", &description).len(),
            segments,
            "{first}"
        );
    }
}

fn fallback_faces() {
    let collection = FontCollection::system();
    // The Arabic letter is only in the regular face of the preferred family.
    for (character, weight, expected) in [
        ('A', 400.0, 400),
        ('A', 700.0, 700),
        ('\u{639}', 700.0, 400),
    ] {
        let style = FontStyle::new((weight as i32).into(), Width::NORMAL, Slant::Upright);
        let of_manager = FontMgr::default()
            .match_family_style_character("sans-serif", style, &["und"], character as i32)
            .unwrap();
        assert_eq!(of_manager.family_name(), TYPE_1);

        let description = FontDescription {
            variant_emoji: FontVariantEmoji::Text,
            weight: FontWeight(weight),
            ..FontDescription::default()
        };
        let data = collection
            .fallback_for_character(character, &description)
            .unwrap();
        let face = data.typeface();
        assert_ne!(face.unichar_to_glyph(character as i32), 0);
        assert_eq!(face.family_name(), TEXT);
        assert_eq!(*face.font_style().weight(), expected);
    }
}

/// Each font manager keeps the fonts it found when it was made, and the
/// ranking keeps those of its first use. A family that only one of them knows
/// does no harm.
fn a_family_installed_later(fonts: &Path) {
    let before = FontCollection::system();
    // Fontconfig's cache can compare whole seconds.
    std::thread::sleep(Duration::from_millis(1100));
    std::fs::write(
        fonts.join("c.ttf"),
        include_bytes!("../../fonts/DejaVuSans.ttf").as_slice(),
    )
    .unwrap();
    let after = FontCollection::system();
    let description = FontDescription::default();
    let family = |collection: &FontCollection, name: &str| {
        let data = collection.resolve_family(name, &description)?;
        Some(data.typeface().family_name())
    };
    assert_eq!(family(&before, LATE), None);
    assert_eq!(family(&after, LATE).as_deref(), Some(LATE));
    for collection in [&before, &after] {
        assert_eq!(family(collection, "Div Test Late").as_deref(), Some(SERIF));
    }
}

#[test]
fn styles_are_compared_by_slant_then_weight_then_width() {
    let style = |weight: i32, width: Width, slant| FontStyle::new(weight.into(), width, slant);
    let closest = |wanted: FontStyle, faces: &[FontStyle]| {
        *faces
            .iter()
            .min_by_key(|face| distance(wanted, **face))
            .unwrap()
    };
    let upright = |weight| style(weight, Width::NORMAL, Slant::Upright);
    let italic = |weight| style(weight, Width::NORMAL, Slant::Italic);
    assert_eq!(
        closest(italic(400), &[upright(400), italic(900)]),
        italic(900)
    );
    // 600 is much closer to 700 than to 400 on Fontconfig's scale of weights.
    assert_eq!(
        closest(upright(600), &[upright(400), upright(700)]),
        upright(700)
    );
    assert_eq!(
        closest(upright(500), &[upright(400), upright(600)]),
        upright(400)
    );
    let condensed = style(400, Width::CONDENSED, Slant::Upright);
    assert_eq!(closest(condensed, &[upright(400), condensed]), condensed);
    assert_eq!(
        closest(
            condensed,
            &[style(700, Width::CONDENSED, Slant::Upright), upright(400)]
        ),
        upright(400)
    );
}
