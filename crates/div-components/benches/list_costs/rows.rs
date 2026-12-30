use div::prelude::*;
use div::{StylePreset, StyleSheet};
use std::io::{BufWriter, Write};

const ROWS_CSS: &str = "
body { margin: 0; font-family: sans-serif; color: #1f2937 }
div { box-sizing: border-box }
.port { height: 100vh; overflow: auto; scrollbar-width: none }
.all { position: relative }
.all .row { position: absolute; left: 0; width: 100% }
.row { display: flex; align-items: center; gap: 12px; height: 56px; padding: 0 16px;
    border-bottom: 1px solid #e5e7eb }
.avatar { display: flex; align-items: center; justify-content: center; flex: none; width: 36px;
    height: 36px; border-radius: 18px; color: white; font-size: 13px; line-height: 18px }
.words { flex: 1; min-width: 0 }
.name { font-size: 14px; line-height: 20px; font-weight: 600 }
.detail { font-size: 12px; line-height: 16px; color: #6b7280 }
.amount { font-size: 14px; line-height: 20px }
.board { display: grid; grid-template-columns: repeat(40, 22px); grid-auto-rows: 28px; gap: 2px;
    padding: 26px 21px; height: 100vh }
.cell { display: flex; align-items: center; justify-content: center; border-radius: 4px;
    color: white; font-size: 10px; line-height: 14px }
.plain { color: red }
.variable { color: var(--muted-foreground) }
";

pub(super) const NAMES: [&str; 7] = [
    "Ada Berg",
    "Bo Chen",
    "Cleo Diaz",
    "Dan Ek",
    "Eva Falk",
    "Finn Gray",
    "Gus Holm",
];
pub(super) const DETAILS: [&str; 5] = [
    "Sent the invoice for March",
    "Asked about the delivery on Monday",
    "Paid by card",
    "Moved the meeting to the second floor",
    "Left a comment",
];
pub(super) const GROUNDS: [&str; 5] = ["#2563eb", "#16a34a", "#dc2626", "#9333ea", "#ea580c"];

pub(super) fn app(preset: Option<StylePreset>) -> HeadlessApp {
    let viewport = ViewportMetrics::from_logical_size(1000.0, 800.0, 1.0).unwrap();
    let app = HeadlessApp::new(viewport).unwrap();
    if let Some(preset) = preset {
        app.document().set_style_preset(preset).unwrap();
    }
    app.document().set_phase_timing(true).unwrap();
    app
}

/// The page's sheet, in the document's care.
pub(super) fn adopt(document: &Document) {
    let sheet = StyleSheet::parse(ROWS_CSS).expect("the sheet is valid");
    document
        .adopt_stylesheet(&sheet)
        .expect("the sheet is adopted");
}

pub(super) fn row(at: usize, top: Option<String>) -> ViewNode {
    let name = NAMES[at % NAMES.len()];
    let ground = GROUNDS[at % GROUNDS.len()];
    let avatar = view! { <div class="avatar" style:background-color={ground}>{&name[..1]}</div> };
    let rest = view! {
        <div class="words">
            <div class="name">{format!("{name} {at}")}</div>
            <div class="detail">{DETAILS[at % DETAILS.len()]}</div>
        </div>
    };
    let amount = view! { <div class="amount">{format!("{}.{:02}", at * 7 % 900, at % 100)}</div> };
    match top {
        Some(top) => view! { <div class="row" style:top={top}>{avatar}{rest}{amount}</div> },
        None => view! { <div class="row">{avatar}{rest}{amount}</div> },
    }
}

pub(super) fn snapshot(doc: &Document, label: &str, nodes: &[Element]) {
    let Some(dir) = std::env::var_os("DIV_FRAME_DUMP") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    doc.render_to_png(dir.join(format!("{label}.png"))).unwrap();
    let mut boxes =
        BufWriter::new(std::fs::File::create(dir.join(format!("{label}.txt"))).unwrap());
    for node in nodes {
        writeln!(boxes, "{:?}", node.client_rects().unwrap()).unwrap();
    }
    boxes.flush().unwrap();
}
