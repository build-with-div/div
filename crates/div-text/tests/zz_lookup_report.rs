//! TRIAL ONLY, never to land: what a lookup of an installed family costs.

use div_style::FontFamilyList;
use div_text::{Font, FontDescription};

/// What the font manager has for each name, and what one lookup costs: the
/// font manager's own (all of the lookup before the repair), and Div's for a
/// size it has not seen, for the first one and for later ones.
#[test]
fn lookup_report() {
    use skia_safe::{FontMgr, FontStyle};
    use std::time::Instant;
    const ROUNDS: u32 = 30;
    let manager = FontMgr::default();
    for name in [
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
        "DejaVu Sans",
        "DejaVu Sans Mono",
        "Not Installed At All",
    ] {
        let mut styles = manager.match_family(name);
        let mut families: Vec<(String, bool, usize)> = Vec::new();
        for index in 0..styles.count() {
            let Some(face) = styles.new_typeface(index) else {
                continue;
            };
            let (family, tables) = (face.family_name(), face.count_tables() != 0);
            match families
                .iter_mut()
                .find(|known| known.0 == family && known.1 == tables)
            {
                Some(known) => known.2 += 1,
                None => families.push((family, tables, 1)),
            }
        }
        let started = Instant::now();
        for _ in 0..ROUNDS {
            let mut styles = manager.match_family(name);
            let exact =
                (0..styles.count()).find(|&index| styles.style(index).0 == FontStyle::normal());
            let _ = exact.and_then(|index| styles.new_typeface(index));
        }
        let old = started.elapsed() / ROUNDS;
        let mut size = 20.0;
        let mut lookup = |rounds: u32| {
            let started = Instant::now();
            for _ in 0..rounds {
                size += 0.5;
                let font = Font::new(FontDescription::with_family_and_size(
                    FontFamilyList::single(name),
                    size,
                ));
                let _ = font.primary_font();
            }
            started.elapsed() / rounds
        };
        let (first, later) = (lookup(1), lookup(ROUNDS));
        println!(
            "LOOKUP {name}: font manager {old:?}, Div first {first:?}, later {later:?}, \
             {} faces of (family, tables, faces) {families:?}",
            styles.count()
        );
    }
}
