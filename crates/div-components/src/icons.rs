//! Lucide icons: the shapes of the icons shadcn/ui's components import,
//! copied unmodified from `lucide-static` 1.70.0 (ISC; ledger row M0012,
//! licence text in `tests/fidelity/components/assets/icons/lucide/LICENSE`
//! and in `NOTICE`).
//!
//! Each icon is an inline `svg` 24 units square, stroked in `currentColor`
//! at width 2 with round caps and joins, as `lucide-react` draws it, with
//! Tailwind's preflight for `svg` (`display: block; vertical-align:
//! middle`) and a `size-*` class.

use div::prelude::*;

use crate::css::{set, set_border, styled};
use crate::states::{StateRules, Target, When};

/// A Lucide icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// `check`
    Check,
    /// `chevron-down`
    ChevronDown,
    /// `chevron-left`
    ChevronLeft,
    /// `chevron-right`
    ChevronRight,
    /// `chevron-up`
    ChevronUp,
    /// `chevrons-up-down`
    ChevronsUpDown,
    /// `circle`
    Circle,
    /// `circle-check`
    CircleCheck,
    /// `grip-vertical`
    GripVertical,
    /// `info`
    Info,
    /// `loader-2`
    Loader2,
    /// `more-horizontal`
    MoreHorizontal,
    /// `octagon-x`
    OctagonX,
    /// `panel-left`
    PanelLeft,
    /// `search`
    Search,
    /// `triangle-alert`
    TriangleAlert,
    /// `x`
    X,
}

/// One element of an icon.
enum Shape {
    /// `<path d="…">`
    Path(&'static str),
    /// `<circle cx="12" cy="12" r="10">`, the circle most of these icons
    /// use.
    Circle,
    /// `<circle cx="…" cy="…" r="…">` elsewhere.
    CircleAt(&'static str, &'static str, &'static str),
    /// `<rect width="…" height="…" x="…" y="…" rx="…">`.
    Rect([&'static str; 5]),
}

use Shape::{Circle, CircleAt, Path, Rect};

impl Icon {
    /// The icon's Lucide name.
    pub fn name(self) -> &'static str {
        match self {
            Icon::Check => "check",
            Icon::ChevronDown => "chevron-down",
            Icon::ChevronLeft => "chevron-left",
            Icon::ChevronRight => "chevron-right",
            Icon::ChevronUp => "chevron-up",
            Icon::ChevronsUpDown => "chevrons-up-down",
            Icon::Circle => "circle",
            Icon::CircleCheck => "circle-check",
            Icon::GripVertical => "grip-vertical",
            Icon::Info => "info",
            Icon::Loader2 => "loader-2",
            Icon::MoreHorizontal => "more-horizontal",
            Icon::OctagonX => "octagon-x",
            Icon::PanelLeft => "panel-left",
            Icon::Search => "search",
            Icon::TriangleAlert => "triangle-alert",
            Icon::X => "x",
        }
    }

    fn shapes(self) -> &'static [Shape] {
        match self {
            Icon::Check => &[Path("M20 6 9 17l-5-5")],
            Icon::ChevronDown => &[Path("m6 9 6 6 6-6")],
            Icon::ChevronLeft => &[Path("m15 18-6-6 6-6")],
            Icon::ChevronRight => &[Path("m9 18 6-6-6-6")],
            Icon::ChevronUp => &[Path("m18 15-6-6-6 6")],
            Icon::ChevronsUpDown => &[Path("m7 15 5 5 5-5"), Path("m7 9 5-5 5 5")],
            Icon::Circle => &[Circle],
            Icon::CircleCheck => &[Circle, Path("m16 9-5.5 5.5L8 12")],
            Icon::GripVertical => &[
                CircleAt("9", "12", "1"),
                CircleAt("9", "5", "1"),
                CircleAt("9", "19", "1"),
                CircleAt("15", "12", "1"),
                CircleAt("15", "5", "1"),
                CircleAt("15", "19", "1"),
            ],
            Icon::Info => &[Circle, Path("M12 16v-4"), Path("M12 8h.01")],
            Icon::Loader2 => &[Path("M21 12a9 9 0 1 1-6.219-8.56")],
            Icon::MoreHorizontal => &[
                CircleAt("12", "12", "1"),
                CircleAt("19", "12", "1"),
                CircleAt("5", "12", "1"),
            ],
            Icon::OctagonX => &[
                Path("m15 9-6 6"),
                Path(
                    "M2.586 16.726A2 2 0 0 1 2 15.312V8.688a2 2 0 0 1 .586-1.414l4.688-4.688A2 2 0 0 1 8.688 2h6.624a2 2 0 0 1 1.414.586l4.688 4.688A2 2 0 0 1 22 8.688v6.624a2 2 0 0 1-.586 1.414l-4.688 4.688a2 2 0 0 1-1.414.586H8.688a2 2 0 0 1-1.414-.586z",
                ),
                Path("m9 9 6 6"),
            ],
            Icon::PanelLeft => &[Rect(["18", "18", "3", "3", "2"]), Path("M9 3v18")],
            Icon::Search => &[Path("m21 21-4.34-4.34"), CircleAt("11", "11", "8")],
            Icon::TriangleAlert => &[
                Path("m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3"),
                Path("M12 9v4"),
                Path("M12 17h.01"),
            ],
            Icon::X => &[Path("M18 6 6 18"), Path("m6 6 12 12")],
        }
    }
}

/// `icon` as an element `size` CSS pixels square, hidden from assistive
/// technology.
pub(crate) fn icon_element(icon: Icon, size: f32) -> Element {
    let svg = unsized_icon(icon);
    let size = format!("{size}px");
    set(&svg, &[("width", &size), ("height", &size)]);
    svg
}

/// `icon` as Lucide renders it, with its size in the `width` and `height`
/// attributes, which any style rule outranks.
pub(crate) fn unsized_icon(icon: Icon) -> Element {
    let shapes = icon
        .shapes()
        .iter()
        .map(|shape| match shape {
            Path(d) => view! { <path d={*d}/> },
            Circle => view! { <circle cx="12" cy="12" r="10"/> },
            CircleAt(cx, cy, r) => view! { <circle cx={*cx} cy={*cy} r={*r}/> },
            Rect([width, height, x, y, rx]) => {
                view! { <rect width={*width} height={*height} x={*x} y={*y} rx={*rx}/> }
            }
        })
        .collect::<Vec<_>>();
    let view = view! {
        <svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"
             fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"
             stroke-linejoin="round" class={format!("lucide lucide-{}", icon.name())}
             aria-hidden="true">
            {shapes}
        </svg>
    };
    let ViewNode::Element(svg) = view else {
        unreachable!("an svg view is an element")
    };
    set(
        &svg,
        &[
            ("box-sizing", "border-box"),
            ("margin", "0"),
            ("padding", "0"),
            ("display", "block"),
            ("vertical-align", "middle"),
            ("flex-shrink", "0"),
        ],
    );
    set_border(&svg, "0");
    svg
}

/// shadcn's item indicator, appended to `item`: `pointer-events-none
/// absolute left-2 flex size-3.5 items-center justify-center` (`right-2`
/// with `right`) holding `icon` `size` pixels square, shown while `item`'s
/// `attribute` is `"true"`, as Radix's `ItemIndicator` renders only then.
/// `fill` is `fill-current`. Rules hide it by `visibility`, because the
/// icon's inline `display` would outrank them.
pub(crate) fn item_indicator(
    item: &Element,
    right: bool,
    icon: Icon,
    size: f32,
    fill: bool,
    attribute: &'static str,
) {
    // The select's indicator is `data-slot="select-item-indicator"`; the
    // menus' has no slot and adds `pointer-events-none`.
    let indicator = Element::create(&current_document(), "span").expect("create a span");
    styled(
        &indicator,
        "select-item-indicator",
        &[
            ("position", "absolute"),
            (if right { "right" } else { "left" }, "8px"),
            ("display", "flex"),
            ("width", "14px"),
            ("height", "14px"),
            ("align-items", "center"),
            ("justify-content", "center"),
        ],
    );
    if !right {
        let _ = indicator.remove_attribute("data-slot");
        set(&indicator, &[("pointer-events", "none")]);
    }
    let svg = icon_element(icon, size);
    if fill {
        set(&svg, &[("fill", "currentColor")]);
    }
    indicator.append_child(&svg).expect("attach the icon");
    item.append_child(&indicator).expect("attach the indicator");
    StateRules::default()
        .rule_on(
            Target::DescendantWhile("svg"),
            &[When::Attribute(attribute, "false")],
            |rule| rule.set("visibility", "hidden"),
        )
        .apply(item, &format!("div-indicator-{attribute}"));
}

/// A Lucide icon in the text color, `size` CSS pixels square: pass one to
/// [`crate::Alert`] or a button. Without `size` it is 16 pixels square
/// (shadcn's usual `size-4`), or as large as the [`Button`](crate::Button)
/// around it makes it.
#[allow(non_snake_case)]
#[component]
pub fn LucideIcon(icon: Icon, #[prop(optional, into)] size: Option<f32>) -> ViewNode {
    let svg = unsized_icon(icon);
    if let Some(size) = size {
        // A size of its own, as a `size-*` class is in shadcn's selectors.
        svg.add_class(&format!("size-[{size}px]"))
            .expect("add the size class");
    }
    let pixels = size.unwrap_or(16.0).to_string();
    for name in ["width", "height"] {
        svg.set_attribute(name, &pixels)
            .unwrap_or_else(|error| panic!("set {name}: {error}"));
    }
    ViewNode::Element(svg)
}

#[cfg(test)]
mod tests {
    use div::{with_document, Document, Namespace};

    use super::*;

    #[test]
    fn an_icon_is_an_svg_with_its_shapes() {
        let document = Document::new(100, 100).unwrap();
        with_document(&document, || {
            let svg = icon_element(Icon::Info, 16.0);
            document.body().append_child(&svg).unwrap();
            document.update_all().unwrap();
            assert_eq!(svg.namespace().unwrap(), Some(Namespace::Svg));
            let mut names = Vec::new();
            let mut child = svg.first_child().unwrap();
            while let Some(node) = child {
                assert_eq!(node.namespace().unwrap(), Some(Namespace::Svg));
                names.push(node.local_name().unwrap().unwrap());
                child = node.next_sibling().unwrap();
            }
            assert_eq!(names, ["circle", "path", "path"]);
            let rect = svg.bounding_rect().unwrap().expect("a box");
            assert_eq!((rect.width, rect.height), (16.0, 16.0));
        });
    }

    /// The tick draws: pixels under its stroke take the text color.
    #[test]
    fn the_check_icon_draws_in_the_text_color() {
        let document = Document::new(40, 40).unwrap();
        with_document(&document, || {
            let svg = icon_element(Icon::Check, 24.0);
            set(&svg, &[("color", "rgb(255, 0, 0)")]);
            document.body().append_child(&svg).unwrap();
            document.update_all().unwrap();
            let rect = svg.bounding_rect().unwrap().expect("a box");
            let bitmap = document.render_to_bitmap().unwrap();
            // (9, 17) is the tick's corner, in icon units.
            let (x, y) = ((rect.x + 9.0) as usize, (rect.y + 17.0 - 0.5) as usize);
            let at = y * bitmap.stride() + x * 4;
            let pixel = &bitmap.pixels()[at..at + 3];
            assert!(pixel[0] > 200 && pixel[1] < 80, "{pixel:?}");
        });
    }

    /// Every icon draws exactly the shapes of its file in the vendored
    /// `lucide-static` 1.70.0 set, in order.
    #[test]
    fn every_icon_matches_its_vendored_lucide_file() {
        const ALL: [Icon; 17] = [
            Icon::Check,
            Icon::ChevronDown,
            Icon::ChevronLeft,
            Icon::ChevronRight,
            Icon::ChevronUp,
            Icon::ChevronsUpDown,
            Icon::Circle,
            Icon::CircleCheck,
            Icon::GripVertical,
            Icon::Info,
            Icon::Loader2,
            Icon::MoreHorizontal,
            Icon::OctagonX,
            Icon::PanelLeft,
            Icon::Search,
            Icon::TriangleAlert,
            Icon::X,
        ];
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fidelity/components/assets/icons/lucide");
        let document = Document::new(100, 100).unwrap();
        with_document(&document, || {
            for icon in ALL {
                let file = std::fs::read_to_string(folder.join(format!("{}.svg", icon.name())))
                    .unwrap_or_else(|error| panic!("{}: {error}", icon.name()));
                // `<path d="…" />`, `<circle cx="…" cy="…" r="…" />` and
                // `<rect width="…" height="…" x="…" y="…" rx="…" />`.
                const RECT: [&str; 5] = ["width", "height", "x", "y", "rx"];
                let mut expected = Vec::new();
                for part in file.split('<').skip(1) {
                    let attribute = |name: &str| {
                        let start = part
                            .find(&format!(" {name}=\""))
                            .map(|at| at + name.len() + 3)?;
                        let end = part[start..].find('"')? + start;
                        Some(part[start..end].to_owned())
                    };
                    if part.starts_with("path") {
                        expected.push(format!("path {}", attribute("d").unwrap()));
                    } else if part.starts_with("circle") {
                        expected.push(format!(
                            "circle {} {} {}",
                            attribute("cx").unwrap(),
                            attribute("cy").unwrap(),
                            attribute("r").unwrap()
                        ));
                    } else if part.starts_with("rect") {
                        let values = RECT.map(|name| attribute(name).unwrap());
                        expected.push(format!("rect {}", values.join(" ")));
                    }
                }
                let svg = icon_element(icon, 16.0);
                let mut drawn = Vec::new();
                let mut child = svg.first_child().unwrap();
                while let Some(node) = child {
                    let get = |name: &str| node.get_attribute(name).unwrap().unwrap();
                    match node.local_name().unwrap().unwrap().as_str() {
                        "path" => drawn.push(format!("path {}", get("d"))),
                        "circle" => {
                            drawn.push(format!("circle {} {} {}", get("cx"), get("cy"), get("r")))
                        }
                        "rect" => drawn.push(format!("rect {}", RECT.map(get).join(" "))),
                        other => panic!("{}: unexpected <{other}>", icon.name()),
                    }
                    child = node.next_sibling().unwrap();
                }
                assert_eq!(drawn, expected, "{}", icon.name());
            }
        });
    }
}
