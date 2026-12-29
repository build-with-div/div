//! Inline SVG under random changes: shapes, text, and what refers to other
//! elements by `id`, to itself and in circles too.

use crate::input::Input;
use div::{Document, Element, Namespace, PointerInput, PointerInputKind};
use div_style::stylesheet::StyleSheet;

const LIVE: usize = 32;
const OPERATIONS: usize = 160;
const PAINTS: usize = 3;

const NAMES: &[&str] = &[
    "g",
    "rect",
    "circle",
    "ellipse",
    "line",
    "polyline",
    "polygon",
    "path",
    "text",
    "tspan",
    "textPath",
    "use",
    "symbol",
    "defs",
    "svg",
    "a",
    "switch",
    "image",
    "linearGradient",
    "radialGradient",
    "stop",
    "pattern",
    "marker",
    "clipPath",
    "mask",
    "filter",
    "feGaussianBlur",
    "foreignObject",
    "title",
];

const ATTRIBUTES: &[(&str, &str)] = &[
    ("id", "a"),
    ("id", "b"),
    ("id", "c"),
    ("href", "#a"),
    ("href", "#b"),
    ("href", "#missing"),
    ("fill", "url(#a)"),
    ("fill", "url(#b) red"),
    ("fill", "none"),
    ("fill", "currentColor"),
    ("stroke", "url(#a)"),
    ("stroke", "blue"),
    ("stroke-width", "20%"),
    ("stroke-width", "3"),
    ("stroke-dasharray", "1 2 0"),
    ("stroke-dashoffset", "-1e6"),
    ("stroke-linejoin", "miter-clip"),
    ("clip-path", "url(#a)"),
    ("clip-path", "url(#c)"),
    ("mask", "url(#a)"),
    ("mask", "url(#b)"),
    ("filter", "url(#a)"),
    ("filter", "blur(2px)"),
    ("marker", "url(#b)"),
    ("marker-start", "url(#a)"),
    ("marker-mid", "url(#c)"),
    ("viewBox", "0 0 20 20"),
    ("viewBox", "-5 0 1e-3 1e7"),
    ("viewBox", "0 0 0 9"),
    ("preserveAspectRatio", "xMaxYMin slice"),
    ("preserveAspectRatio", "none"),
    ("x", "10%"),
    ("y", "3"),
    ("x", "1 2 3em"),
    ("dy", "0.35em"),
    ("rotate", "10 20"),
    ("width", "15"),
    ("width", "auto"),
    ("height", "60%"),
    ("height", "-4"),
    ("cx", "8"),
    ("cy", "1e30"),
    ("r", "6"),
    ("r", "50%"),
    ("rx", "4"),
    ("x2", "20"),
    ("y2", "1e-30"),
    ("points", "0,0 9 3 5"),
    ("points", "1 1 18 2 9 17"),
    ("d", "M2 2h12v9A5 3 20 1 0 2 2z"),
    ("d", "M0 0C9 9 9 0 0 9S4 4 20 20 z m1 1 l"),
    ("d", "M5 5"),
    ("d", "M1e9 0L-1e9 7"),
    ("transform", "rotate(30 5 5) scale(0.5, 2)"),
    ("transform", "scale(0)"),
    ("transform", "matrix(1e9 0 0 1e-9 0 0)"),
    ("gradientTransform", "skewX(80)"),
    ("gradientUnits", "userSpaceOnUse"),
    ("spreadMethod", "repeat"),
    ("offset", "40%"),
    ("stop-color", "lime"),
    ("patternUnits", "userSpaceOnUse"),
    ("patternContentUnits", "objectBoundingBox"),
    ("clipPathUnits", "objectBoundingBox"),
    ("clip-rule", "evenodd"),
    ("maskUnits", "userSpaceOnUse"),
    ("markerUnits", "userSpaceOnUse"),
    ("markerWidth", "0.5"),
    ("orient", "auto-start-reverse"),
    ("stdDeviation", "2 0"),
    ("text-anchor", "end"),
    ("dominant-baseline", "central"),
    ("textLength", "30"),
    ("startOffset", "-20%"),
    ("font-size", "0"),
    ("opacity", ".3"),
    ("display", "none"),
    ("visibility", "hidden"),
    ("pointer-events", "all"),
    ("overflow", "visible"),
    (
        "style",
        "transform: rotate(1turn) translate(20%); transform-box: fill-box",
    ),
    ("style", "fill: red; mix-blend-mode: screen; opacity: 0.5"),
    ("style", "animation: move 80ms infinite alternate"),
    ("style", "transition: all 50ms; stroke: green"),
    ("style", "writing-mode: vertical-rl; letter-spacing: 3px"),
    ("class", "x"),
];

const TEXTS: &[&str] = &[
    "a",
    "Some words",
    " \n ",
    "\u{5d0}\u{5d1} 12",
    "e\u{301}\u{1f469}\u{200d}\u{1f467}",
];

const SHEET: &str =
    "@keyframes move { to { transform: translate(9px) rotate(90deg); fill: blue } } \
                     .x { stroke: red; stroke-width: 2px } .x > * { clip-path: circle(40%) } \
                     :hover { fill: lime }";

struct Page {
    document: Document,
    live: Vec<Element>,
    time: f64,
    paints: usize,
}

impl Page {
    fn element(&self, input: &mut Input<'_>) -> Element {
        self.live[input.index(self.live.len())].clone()
    }

    fn frame(&mut self) {
        self.time += 16.0;
        self.document.begin_frame(self.time).unwrap();
    }

    fn paint(&mut self) {
        self.frame();
        let kept = self.document.render_to_bitmap().unwrap();
        let fresh = self.document.render_fresh_to_bitmap().unwrap();
        assert!(kept == fresh, "a kept frame differs from a fresh one");
    }

    fn step(&mut self, input: &mut Input<'_>) {
        match input.byte() % 14 {
            0..=2 if self.live.len() < LIVE => {
                let name = input.pick(NAMES);
                let element = Element::create_ns(&self.document, Namespace::Svg, name).unwrap();
                let _ = self.element(input).append_child(&element);
                self.live.push(element);
            }
            3..=6 => {
                let element = self.element(input);
                for _ in 0..=input.index(3) {
                    let (name, value) = input.pick(ATTRIBUTES);
                    let _ = element.set_attribute(name, value);
                }
            }
            7 => {
                let _ = self
                    .element(input)
                    .remove_attribute(input.pick(ATTRIBUTES).0);
            }
            8 => {
                let _ = self.element(input).append_text_node(input.pick(TEXTS));
            }
            // The outer `svg` stays where it is.
            9 if self.live.len() > 1 => {
                let moved = &self.live[1 + input.index(self.live.len() - 1)];
                let _ = self.element(input).append_child(moved);
            }
            10 if self.live.len() > 1 => {
                let index = 1 + input.index(self.live.len() - 1);
                if input.flag() {
                    let _ = self.live[index].detach();
                } else {
                    let _ = self.live.swap_remove(index).remove();
                    self.live.retain(|element| element.is_connected().is_ok());
                }
            }
            11 => {
                let element = self.element(input);
                let _ = element.bounding_rect();
                let _ = element.client_rects();
                let (x, y) = (input.coordinate(), input.coordinate());
                let _ = self.document.hit_test(x, y);
                let _ = self.document.dispatch_pointer_input(PointerInput::mouse(
                    PointerInputKind::Move,
                    x,
                    y,
                ));
            }
            12 if self.paints < PAINTS => {
                self.paints += 1;
                self.paint();
            }
            _ => self.frame(),
        }
    }
}

pub fn svg_tree(data: &[u8]) {
    let mut input = Input::new(data);
    let document = Document::new(64, 48).unwrap();
    let (sheet, _) = StyleSheet::from_css(SHEET);
    document.adopt_stylesheet(&sheet).unwrap();
    let outer = Element::create_ns(&document, Namespace::Svg, "svg").unwrap();
    outer
        .set_attribute("style", "width: 60px; height: 40px")
        .unwrap();
    document.body().append_child(&outer).unwrap();
    let mut page = Page {
        document,
        live: vec![outer],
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
