//! The choice among installed families, with a Fontconfig configuration and
//! fonts of the test's own.
//!
//! Fontconfig reads its configuration once per process, so the test body runs
//! in a child copy of this binary.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use div_style::{FontFamily, FontFamilyList, FontVariantEmoji, FontWeight};
use skia_safe::{font_style, FontMgr, FontStyle};

use super::{distance, has_tables};
use crate::font::{
    Font, FontCollection, FontDescription, FontFaceDescriptor, FontUnicodeRange, SheetFaceLimits,
};

const TYPE_1: &str = "Div Test Type One";
const SERIF: &str = "DejaVu Serif";
const MONO: &str = "DejaVu Sans Mono";

/// Names with a rule of their own. The families are listed in the order of
/// preference, which isn't the order of the files. Only strong families count
/// more than the language, which the Type 1 font has too few letters for.
const RULES: &[(&str, &str, &[&str])] = &[
    ("Div Test Ranked", "weak", &[MONO, SERIF, TYPE_1]),
    ("Div Test Type One First", "weak", &[TYPE_1, MONO, SERIF]),
    ("Div Test Only Type One", "weak", &[TYPE_1]),
    ("sans-serif", "strong", &[TYPE_1, MONO, SERIF]),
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
fn type_1_font(family: &str, glyphs: &[&str]) -> Vec<u8> {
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
    for glyph in [".notdef"].iter().chain(glyphs) {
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

/// Installs the test's fonts in `folder`, and returns its configuration file.
/// Fontconfig lists the files of a folder by name.
fn install(folder: &Path) -> PathBuf {
    let fonts = folder.join("fonts");
    std::fs::create_dir_all(&fonts).unwrap();
    let glyphs = ["A", "B", "a", "b", "zero", "x", "space"];
    std::fs::write(fonts.join("1.pfa"), type_1_font(TYPE_1, &glyphs)).unwrap();
    for (file, bytes) in [
        (
            "2.ttf",
            include_bytes!("../../fonts/DejaVuSerif.ttf").as_slice(),
        ),
        (
            "3.ttf",
            include_bytes!("../../fonts/DejaVuSerif-Bold.ttf").as_slice(),
        ),
        (
            "4.ttf",
            include_bytes!("../../fonts/DejaVuSansMono.ttf").as_slice(),
        ),
    ] {
        std::fs::write(fonts.join(file), bytes).unwrap();
    }
    let rules: String = RULES
        .iter()
        .map(|(name, binding, families)| {
            let families: String = families
                .iter()
                .map(|family| format!("<family>{family}</family>"))
                .collect();
            format!(
                "<alias binding=\"{binding}\"><family>{name}</family>\
                 <prefer>{families}</prefer></alias>\n"
            )
        })
        .collect();
    let configuration = folder.join("fonts.conf");
    std::fs::write(
        &configuration,
        format!(
            "<?xml version=\"1.0\"?>\n<fontconfig>\n<dir>{}</dir>\n<cachedir>{}</cachedir>\n\
             {rules}</fontconfig>\n",
            fonts.display(),
            folder.join("cache").display()
        ),
    )
    .unwrap();
    configuration
}

/// Runs `body` in a child process that has only the test's fonts.
fn with_own_fonts(test: &str, body: impl FnOnce()) {
    const CHILD: &str = "DIV_TEXT_LINUX_FACES_CHILD";
    if std::env::var_os(CHILD).is_some() {
        body();
        return;
    }
    let folder = std::env::temp_dir().join(format!("div-linux-faces-{}", std::process::id()));
    let configuration = install(&folder);
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env(CHILD, "1")
        .env("FONTCONFIG_FILE", configuration)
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
        || {
            the_font_manager_lists_type_1_first();
            families();
            local_faces();
            unicode_ranges();
            fallback_faces();
        },
    );
}

/// What the rest of the test rests on.
fn the_font_manager_lists_type_1_first() {
    for name in ["Div Test Ranked", "Div Test Type One First"] {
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
            ("Div Test Type One First", &regular, Some((MONO, 400))),
            ("Div Test Only Type One", &regular, None),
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
    assert!(register("Div Test Type One First").as_deref() == Some(mono));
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
    let style = FontStyle::normal();
    let of_manager = FontMgr::default()
        .match_family_style_character("sans-serif", style, &["und"], 'A' as i32)
        .unwrap();
    assert_eq!(of_manager.family_name(), TYPE_1);

    let description = FontDescription {
        variant_emoji: FontVariantEmoji::Text,
        ..FontDescription::default()
    };
    let face = FontCollection::system()
        .fallback_for_character('A', &description)
        .unwrap();
    assert_eq!(face.typeface().family_name(), MONO);
}

#[test]
fn styles_are_compared_by_slant_then_weight_then_width() {
    use font_style::{Slant, Width};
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
