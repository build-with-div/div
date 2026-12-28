//! TRIAL ONLY, never to land: which faces this system gives a text control.

use div_style::FontFamilyList;
use div_text::{Font, FontDescription};

#[test]
fn face_report() {
    for name in [
        "initial",
        "Arial",
        "Helvetica",
        "Times New Roman",
        "Courier New",
        "serif",
        "sans-serif",
        "monospace",
        "system-ui",
        "cursive",
        "fantasy",
        "Liberation Sans",
        "Nimbus Sans",
        "Nimbus Mono PS",
        "DejaVu Sans",
        "DejaVu Sans Mono",
    ] {
        for size in [13.333, 16.0] {
            let family = match name {
                "initial" => FontDescription::new().family,
                name => FontFamilyList::single(name),
            };
            let started = std::time::Instant::now();
            let font = Font::new(FontDescription::with_family_and_size(family, size));
            let found = font.primary_font().is_some();
            println!(
                "{name} {size}: lookup {:?}, found {found}",
                started.elapsed()
            );
            let Some(face) = font.primary_font() else {
                println!("{name} {size}: no face, {} faces", font.fallback_count());
                continue;
            };
            let typeface = face.typeface();
            let table = |tag: &[u8; 4]| {
                typeface
                    .copy_table_data(u32::from_be_bytes(*tag))
                    .map(|data| data.as_bytes().len())
            };
            println!(
                "{name} {size}: {} / {:?}, face size {}, em {:?}, tables {:?}, head {:?}, hhea {:?}, \
                 hmtx {:?}, cmap {:?}, OS/2 {:?}, 0 is {}, x is {}, metrics {:?}",
                typeface.family_name(),
                typeface.post_script_name(),
                face.size(),
                typeface.units_per_em(),
                typeface.count_tables(),
                table(b"head"),
                table(b"hhea"),
                table(b"hmtx"),
                table(b"cmap"),
                table(b"OS/2"),
                font.width("0"),
                font.width("x"),
                font.font_metrics(),
            );
        }
    }
}
