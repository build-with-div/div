//! Set DIV_STYLE_DUMP to a file on each revision and compare byte for byte.
//! ComputedStyle's derived Debug includes every field, including pseudo styles.
use super::*;
use std::io::{BufWriter, Write};

pub(super) fn dump(path: std::ffi::OsString) {
    let mut out = BufWriter::new(std::fs::File::create(path).unwrap());
    for page in 0..300 {
        let preset = [None, Some(StylePreset::BROWSER), Some(PRESET)][page % 3];
        let app = app(preset);
        let doc = app.document();
        adopt(doc);
        let size = 10 + page % 21;
        let color = GROUNDS[page / 3 % GROUNDS.len()];
        let css = format!(
            "body {{ font-size: {size}px; --tone: {color} }}
            .row > div {{ padding: {}em; color: var(--tone) }}
            .row > :nth-child(3n) {{ width: {}rem }}
            .name::before {{ content: 'item'; color: currentColor }}
            .row.alt {{ --tone: navy; font-size: {}px }}
            @media (min-width: {}px) {{ .amount {{ margin: 3vw }} }}",
            page % 4,
            page % 13,
            size + 2,
            800 + page
        );
        doc.adopt_stylesheet(&StyleSheet::parse(&css).unwrap())
            .unwrap();
        let parent = Element::create(doc, "div").unwrap();
        parent.set_attribute("class", "row").unwrap();
        doc.body().append_child(&parent).unwrap();
        let mut nodes = vec![parent.clone()];
        for at in 0..9 {
            let child = Element::create(doc, "div").unwrap();
            let class = ["name", "amount", "plain", "detail"][(page + at) % 4];
            child.set_attribute("class", class).unwrap();
            if at % 3 == 1 {
                child
                    .set_attribute("style", "line-height: 2; width: 4ch")
                    .unwrap();
            }
            child.set_text("sample").unwrap();
            parent.append_child(&child).unwrap();
            nodes.push(child);
        }
        for (step, class) in ["row", "row alt", "row"].into_iter().enumerate() {
            parent.set_attribute("class", class).unwrap();
            snapshot(doc, &format!("fixture-{page}-{step}"), &nodes);
            for (at, node) in nodes.iter().enumerate() {
                writeln!(
                    out,
                    "{page} {class} {at} {:?}",
                    node.computed_style().unwrap()
                )
                .unwrap();
            }
        }
    }
    out.flush().unwrap();
}
