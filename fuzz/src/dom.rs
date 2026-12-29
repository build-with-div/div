//! A small document under a random sequence of changes, with layout, hit
//! testing and paint in between.

use crate::input::Input;
use div::{Document, Element, Modifiers, PointerInput, PointerInputKind, ViewportMetrics};
use div_style::stylesheet::StyleSheet;

const LIVE: usize = 40;
const OPERATIONS: usize = 160;
/// Painting costs far more than any other operation.
const PAINTS: usize = 3;

const NAMES: &[&str] = &[
    "div",
    "span",
    "p",
    "a",
    "ul",
    "ol",
    "li",
    "table",
    "caption",
    "colgroup",
    "col",
    "thead",
    "tbody",
    "tr",
    "td",
    "th",
    "button",
    "input",
    "textarea",
    "select",
    "optgroup",
    "option",
    "fieldset",
    "legend",
    "details",
    "summary",
    "dialog",
    "label",
    "progress",
    "meter",
    "img",
    "canvas",
    "ruby",
    "rt",
    "br",
    "wbr",
    "hr",
    "pre",
    "q",
    "bdo",
    "foreignObject",
];

const DECLARATIONS: &[&str] = &[
    "display: block",
    "display: inline",
    "display: inline-block",
    "display: flex",
    "display: inline-flex",
    "display: grid",
    "display: table",
    "display: table-row",
    "display: table-cell",
    "display: flow-root",
    "display: contents",
    "display: list-item",
    "display: none",
    "position: static",
    "position: relative; top: 3px",
    "position: absolute; inset: 1px auto auto 2px",
    "position: fixed; right: 0",
    "position: sticky; top: 0",
    "float: left",
    "float: right",
    "float: inline-start; clear: both",
    "width: 20px",
    "width: 50%",
    "width: auto",
    "width: min-content",
    "width: max-content",
    "width: fit-content",
    "width: calc(100% - 7px)",
    "height: 12px",
    "height: 100%",
    "min-width: 0; min-height: 30%",
    "max-width: 10px; max-height: 1em",
    "aspect-ratio: 16 / 9",
    "margin: auto",
    "margin: -5px 3px 10%",
    "padding: 2px 5%",
    "border: 1px solid red",
    "border: 3px dashed; border-radius: 50%",
    "box-sizing: border-box",
    "flex: 1 1 0",
    "flex: none",
    "flex-flow: column wrap",
    "flex-flow: row-reverse wrap-reverse",
    "align-items: baseline",
    "align-items: center; justify-content: space-between",
    "align-self: end; justify-self: stretch",
    "order: -1",
    "gap: 3px 10%",
    "grid-template-columns: repeat(auto-fill, minmax(10px, 1fr))",
    "grid-template-columns: 1fr auto minmax(0, 2fr)",
    "grid-template-areas: 'a b' 'c c'",
    "grid-area: 2 / -1 / span 3 / auto",
    "grid-area: c",
    "grid-auto-flow: column dense",
    "columns: 2; column-gap: 4px",
    "break-inside: avoid",
    "column-span: all",
    "table-layout: fixed",
    "border-collapse: collapse",
    "overflow: auto",
    "overflow: hidden; text-overflow: ellipsis",
    "overflow: visible clip",
    "white-space: pre-wrap",
    "white-space: nowrap",
    "word-break: break-all",
    "overflow-wrap: anywhere; hyphens: auto",
    "font-size: 7px",
    "font: italic bold 14px/1.5 serif",
    "line-height: 0",
    "vertical-align: middle",
    "vertical-align: super",
    "text-align: justify; text-indent: 2em",
    "text-align: end",
    "text-decoration: underline wavy red",
    "letter-spacing: -2px; word-spacing: 1em",
    "direction: rtl",
    "unicode-bidi: bidi-override; direction: rtl",
    "writing-mode: vertical-rl",
    "writing-mode: sideways-lr",
    "text-orientation: upright",
    "transform: rotate(30deg) scale(0)",
    "transform: translate(50%, -1px) skewX(10deg)",
    "perspective: 40px; transform-style: preserve-3d",
    "opacity: 0.5",
    "filter: blur(1px)",
    "mix-blend-mode: multiply; isolation: isolate",
    "clip-path: circle(40%)",
    "z-index: -1; position: relative",
    "contain: strict",
    "content-visibility: hidden",
    "container-type: inline-size",
    "visibility: hidden",
    "visibility: collapse",
    "zoom: 1.5",
    "background: linear-gradient(red, blue 30%) 0 0 / 5px 5px",
    "box-shadow: 1px 2px 3px 4px inset",
    "transition: all 50ms",
    "animation: spin 80ms infinite",
    "scroll-snap-type: both mandatory",
    "scroll-snap-align: center",
    "initial-letter: 2",
    "line-clamp: 2",
    "shape-outside: circle()",
    "resize: both",
    "all: initial",
    "all: unset",
];

const ATTRIBUTES: &[(&str, &str)] = &[
    ("class", "x"),
    ("class", "x y"),
    ("id", "a"),
    ("hidden", ""),
    ("hidden", "until-found"),
    ("dir", "rtl"),
    ("dir", "auto"),
    ("lang", "de"),
    ("open", ""),
    ("colspan", "2"),
    ("colspan", "1000"),
    ("rowspan", "0"),
    ("rowspan", "3"),
    ("span", "4"),
    ("width", "30"),
    ("width", "50%"),
    ("height", "9"),
    ("type", "text"),
    ("type", "checkbox"),
    ("type", "range"),
    ("type", "date"),
    ("type", "color"),
    ("type", "hidden"),
    ("value", "7"),
    ("value", "long enough to scroll"),
    ("placeholder", "type"),
    ("size", "3"),
    ("rows", "2"),
    ("cols", "4"),
    ("multiple", ""),
    ("selected", ""),
    ("checked", ""),
    ("disabled", ""),
    ("inert", ""),
    ("start", "-3"),
    ("reversed", ""),
    ("contenteditable", ""),
    ("tabindex", "0"),
    ("popover", "auto"),
];

const TEXTS: &[&str] = &[
    "",
    " ",
    "a",
    "Some words to wrap",
    "one\ntwo\t three",
    "\u{5d0}\u{5d1}\u{5d2} abc 123",
    "\u{65e5}\u{672c}\u{8a9e}",
    "e\u{301}\u{200d}\u{1f469}\u{200d}\u{1f467}",
    "soft\u{ad}hyphen\u{200b}zero",
    "\u{202e}\u{2066}x\u{2069}",
];

const SHEETS: &[&str] = &[
    ".x { display: flex; gap: 2px } .x > * { flex: 1 } .y::before { content: 'b' counter(c) }",
    "@keyframes spin { to { transform: rotate(1turn); width: 40px } } * { counter-increment: c }",
    ".x:nth-child(2n + 1), :has(> .y) { border: 2px solid; margin: 3px }",
    "@media (min-width: 80px) { div { padding: 1px } } @container (width > 20px) { p { color: red } }",
    "p::first-letter { font-size: 2em; float: left } p::first-line { color: blue }",
    "@layer a, b; @layer b { div { width: 50% } } @layer a { div { width: 10px !important } }",
    ":focus { outline: 2px solid } :hover { display: inline-block } :empty { height: 5px }",
];

struct Page {
    document: Document,
    live: Vec<Element>,
    sheets: Vec<div::StyleSheetId>,
    time: f64,
    paints: usize,
}

impl Page {
    fn element(&self, input: &mut Input<'_>) -> Element {
        self.live[input.index(self.live.len())].clone()
    }

    fn create(&mut self, input: &mut Input<'_>) -> Option<Element> {
        if self.live.len() >= LIVE {
            return None;
        }
        let element = Element::create(&self.document, input.pick(NAMES)).unwrap();
        self.live.push(element.clone());
        Some(element)
    }

    fn frame(&mut self) {
        self.time += 16.0;
        self.document.begin_frame(self.time).unwrap();
    }

    /// Paint, and paint again from nothing: what the document keeps between
    /// frames must not show.
    fn paint(&mut self) {
        self.frame();
        let kept = self.document.render_to_bitmap().unwrap();
        let fresh = self.document.render_fresh_to_bitmap().unwrap();
        assert!(kept == fresh, "a kept frame differs from a fresh one");
    }

    /// One operation. A refusal, such as an element put inside itself, is an
    /// ordinary outcome.
    fn step(&mut self, input: &mut Input<'_>) {
        match input.byte() % 20 {
            0 | 1 => {
                let parent = self.element(input);
                if let Some(child) = self.create(input) {
                    let _ = parent.append_child(&child);
                }
            }
            2 => {
                let before = self.element(input);
                if let Some(child) = self.create(input) {
                    if let Ok(Some(parent)) = before.parent() {
                        let _ = parent.insert_before(&child, &before);
                    }
                }
            }
            3 => {
                let _ = self.element(input).append_text_node(input.pick(TEXTS));
            }
            4 => {
                let _ = self.element(input).append_child(&self.element(input));
            }
            5 if self.live.len() > 1 => {
                let index = 1 + input.index(self.live.len() - 1);
                if input.flag() {
                    let _ = self.live[index].detach();
                } else {
                    let _ = self.live.swap_remove(index).remove();
                    // What was in it cannot be used again either.
                    self.live.retain(|element| element.is_connected().is_ok());
                }
            }
            6..=8 => {
                let element = self.element(input);
                let style: Vec<_> = (0..=input.index(3))
                    .map(|_| input.pick(DECLARATIONS))
                    .collect();
                let _ = element.set_attribute("style", &style.join(";"));
            }
            9 | 10 => {
                let element = self.element(input);
                let (name, value) = input.pick(ATTRIBUTES);
                let _ = element.set_attribute(name, value);
            }
            11 => {
                let element = self.element(input);
                let name = if input.flag() {
                    "style"
                } else {
                    input.pick(ATTRIBUTES).0
                };
                let _ = element.remove_attribute(name);
            }
            12 => {
                let _ = self.element(input).set_text(input.pick(TEXTS));
            }
            13 => {
                if self.sheets.len() < 4 && input.flag() {
                    let (sheet, _) = StyleSheet::from_css(input.pick(SHEETS));
                    self.sheets
                        .extend(self.document.adopt_stylesheet(&sheet).ok());
                } else if !self.sheets.is_empty() {
                    let sheet = self.sheets.remove(input.index(self.sheets.len()));
                    self.document.remove_stylesheet(sheet).unwrap();
                }
            }
            14 => {
                let width = 1.0 + f64::from(input.byte());
                let height = 1.0 + f64::from(input.byte() % 128);
                let scale = input.pick(&[1.0, 1.25, 2.0]);
                let viewport = ViewportMetrics::from_logical_size(width, height, scale).unwrap();
                self.document.set_viewport(viewport).unwrap();
            }
            15 => {
                let (x, y) = (input.coordinate(), input.coordinate());
                let kind = input.pick(&[
                    PointerInputKind::Move,
                    PointerInputKind::Down,
                    PointerInputKind::Up,
                ]);
                let _ = self
                    .document
                    .dispatch_pointer_input(PointerInput::mouse(kind, x, y));
            }
            16 => {
                let element = self.element(input);
                let (x, y) = (input.coordinate(), input.coordinate());
                if input.flag() {
                    let _ = element.scroll_by(f64::from(x), f64::from(y));
                } else {
                    let _ = self
                        .document
                        .dispatch_wheel_event(x, y, 0.0, 40.0, Modifiers::NONE);
                }
            }
            17 => {
                let element = self.element(input);
                let _ = element.bounding_rect();
                let _ = element.client_rects();
                let _ = element.focus();
                let _ = self
                    .document
                    .hit_test(input.coordinate(), input.coordinate());
            }
            18 if self.paints < PAINTS => {
                self.paints += 1;
                self.paint();
            }
            19 if self.live.len() < LIVE => {
                let source = self.element(input);
                if let Ok(copy) = source.clone_subtree() {
                    let _ = self.element(input).append_child(&copy);
                    self.live.push(copy);
                }
            }
            _ => self.frame(),
        }
    }
}

pub fn dom_layout(data: &[u8]) {
    let mut input = Input::new(data);
    let document = Document::new(96, 64).unwrap();
    let mut page = Page {
        live: vec![document.body()],
        document,
        sheets: Vec::new(),
        time: 0.0,
        paints: 0,
    };
    for _ in 0..OPERATIONS {
        if input.is_empty() {
            break;
        }
        page.step(&mut input);
    }
    page.paint();
}
