//! Inline `<svg>` in `view!`: it draws, follows the cascade, changes at run
//! time and takes pointer events. The pixels of whole pictures are compared
//! with Chromium's in `inline_svg_corpus.rs`; here the expected values come
//! from the sections of SVG 2 each test names.

#![cfg(feature = "testing")]

use std::cell::RefCell;
use std::rc::Rc;

use div::prelude::*;
use div::testing::TestApp;
use div::{stylesheet, Namespace};

fn app<V: IntoView>(view: impl FnOnce() -> V) -> TestApp {
    TestApp::new(LogicalSize::new(200.0, 100.0)).mount(view)
}

/// The colour at a CSS pixel, at scale 1.
fn pixel(app: &TestApp, x: usize, y: usize) -> [u8; 3] {
    let bitmap = app.document().render_to_bitmap().unwrap();
    let at = y * bitmap.stride() + x * 4;
    bitmap.pixels()[at..at + 3].try_into().unwrap()
}

const WHITE: [u8; 3] = [255, 255, 255];
const BLACK: [u8; 3] = [0, 0, 0];
const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 128, 0];
const BLUE: [u8; 3] = [0, 0, 255];

/// Elements inside `<svg>` are SVG elements, and those inside
/// `<foreignObject>` are HTML (HTML Standard, 13.2.6.5). A component's own
/// `<path>` is one too, whatever it is mounted in.
#[test]
fn a_view_creates_svg_elements() {
    let app = app(|| {
        view! {
            <div>
                <svg id="svg" viewBox="0 0 24 24">
                    <linearGradient id="gradient"></linearGradient>
                    <foreignObject id="foreign"><p id="paragraph">"text"</p></foreignObject>
                </svg>
                <a id="link">"text"</a>
            </div>
        }
    });
    for (id, namespace, name) in [
        ("svg", Namespace::Svg, "svg"),
        ("gradient", Namespace::Svg, "linearGradient"),
        ("foreign", Namespace::Svg, "foreignObject"),
        ("paragraph", Namespace::Html, "p"),
        ("link", Namespace::Html, "a"),
    ] {
        let element = app.by_id(id);
        assert_eq!(element.namespace().unwrap(), Some(namespace), "{id}");
        assert_eq!(element.local_name().unwrap().as_deref(), Some(name), "{id}");
    }
}

/// `currentColor` is the element's own `color`, so an icon follows the text
/// around it (CSS Color 4, section 9.2).
#[test]
fn an_icon_takes_the_text_color_and_follows_it() {
    let color = create_signal(Color::from_rgba8(255, 0, 0, 255));
    let mut app = app(move || {
        view! {
            <div style:color={color.get()}>
                <svg width="24" height="24" viewBox="0 0 24 24" fill="none"
                     stroke="currentColor" stroke-width="4" style:display="block">
                    <path d="M4 12h16"/>
                </svg>
            </div>
        }
    });
    assert_eq!(pixel(&app, 12, 12), RED);
    assert_eq!(pixel(&app, 12, 6), WHITE);
    color.set(Color::from_rgba8(0, 0, 255, 255));
    app.run_ready_tasks();
    assert_eq!(pixel(&app, 12, 12), BLUE);
}

stylesheet!(sheet {
    .from-rule { fill: green; }
    .group { --series: green; }
    .hovered:hover { fill: green; }
});

/// Presentation attributes are author declarations of specificity 0 that come
/// first (SVG 2, section 6.6): rules and inline style win over them, and they
/// win over inheritance. They may hold `var()`.
#[test]
fn presentation_attributes_are_below_every_rule() {
    let app = app(|| {
        current_document().adopt_stylesheet(&sheet::SHEET).unwrap();
        view! {
            <svg width="100" height="20" style:display="block">
                <g fill="blue" class="group">
                    <rect width="20" height="20"/>
                    <rect x="20" width="20" height="20" fill="red"/>
                    <rect x="40" width="20" height="20" fill="red" class="from-rule"/>
                    <rect x="60" width="20" height="20" fill="red" style:fill="green"/>
                    <rect x="80" width="20" height="20" fill="var(--series)"/>
                </g>
            </svg>
        }
    });
    let colors = [10, 30, 50, 70, 90].map(|x| pixel(&app, x, 10));
    assert_eq!(colors, [BLUE, RED, GREEN, GREEN, GREEN]);
}

/// Every attribute may change after the first frame, and so may the tree.
#[test]
fn attributes_and_children_change_at_run_time() {
    let app = app(|| {
        view! {
            <svg id="svg" width="100" height="100" style:display="block">
                <rect id="bar" y="50" width="20" height="50"/>
                <path id="line" d="M40,10H60" stroke="red" stroke-width="10"/>
            </svg>
        }
    });
    assert_eq!(pixel(&app, 10, 30), WHITE);
    assert_eq!(pixel(&app, 10, 60), BLACK);

    let bar = app.by_id("bar");
    bar.set_attribute("y", "20").unwrap();
    bar.set_attribute("height", "80").unwrap();
    bar.set_attribute("fill", "blue").unwrap();
    assert_eq!(pixel(&app, 10, 30), BLUE);
    bar.remove_attribute("fill").unwrap();
    assert_eq!(pixel(&app, 10, 30), BLACK);
    bar.set_attribute("transform", "translate(70)").unwrap();
    assert_eq!(pixel(&app, 10, 30), WHITE);
    assert_eq!(pixel(&app, 80, 30), BLACK);

    let line = app.by_id("line");
    assert_eq!(pixel(&app, 50, 10), RED);
    line.set_attribute("d", "M40,40H60").unwrap();
    assert_eq!(pixel(&app, 50, 10), WHITE);
    assert_eq!(pixel(&app, 50, 40), RED);
    line.remove().unwrap();
    assert_eq!(pixel(&app, 50, 40), WHITE);

    app.by_id("svg")
        .set_attribute("viewBox", "0 0 200 200")
        .unwrap();
    assert_eq!(pixel(&app, 40, 12), BLACK);
}

/// The natural size of an outer `svg` (SVG 2, section 8.12; CSS Images 3,
/// section 4.2): its `width` and `height`, the default object size of 300 by
/// 150 without them, and the `viewBox`'s ratio, which a CSS size keeps.
#[test]
fn an_outer_svg_has_its_natural_size() {
    let app = TestApp::new(LogicalSize::new(800.0, 400.0)).mount(|| {
        view! {
            <div style:width="400px">
                <svg id="attributes" width="40" height="30"></svg>
                <svg id="default"></svg>
                <svg id="ratio" viewBox="0 0 20 10" style:width="60px"></svg>
                <svg id="style" width="40" height="30" style:width="50px"></svg>
                <svg id="fill" viewBox="0 0 20 10" width="100%"></svg>
            </div>
        }
    });
    for (id, size) in [
        ("attributes", (40.0, 30.0)),
        ("default", (300.0, 150.0)),
        ("ratio", (60.0, 30.0)),
        ("style", (50.0, 30.0)),
        ("fill", (400.0, 200.0)),
    ] {
        let rect = app.by_id(id).bounding_rect().unwrap().unwrap();
        assert_eq!((rect.width, rect.height), size, "{id}");
    }
}

/// A minimum height passes through the ratio of an `svg` without a size of its
/// own (CSS Sizing 4, section 5.1; the WPT tests
/// replaced-aspect-ratio-stretch-fit-001 and -002).
#[test]
fn a_minimum_height_widens_an_svg_that_fills_its_line() {
    let app = app(|| {
        view! {
            <div style="width: 50px">
                <svg id="wide" viewBox="0 0 2 1" style="max-width: 100px; min-height: 100px"></svg>
                <svg id="square" viewBox="0 0 1 1" style="min-height: 100px"></svg>
            </div>
        }
    });
    for id in ["wide", "square"] {
        let svg = app.by_id(id);
        let rect = svg.bounding_rect().unwrap().unwrap();
        assert_eq!((rect.width, rect.height), (100.0, 100.0), "{id}");
    }
}

/// A pointer hits the topmost painted shape (SVG 2, section 15.6: `auto` is
/// `visiblePainted`), and the event bubbles through the `svg`.
#[test]
fn shapes_take_pointer_events() {
    let clicked: Rc<RefCell<Vec<&str>>> = Rc::default();
    let log = |name: &'static str| {
        let clicked = clicked.clone();
        move |_: &div::Event| clicked.borrow_mut().push(name)
    };
    let (bar, ring, svg) = (log("bar"), log("ring"), log("svg"));
    let mut app = app(move || {
        current_document().adopt_stylesheet(&sheet::SHEET).unwrap();
        view! {
            <svg width="100" height="100" viewBox="0 0 50 50" style:display="block" on:click={svg}>
                <rect id="bar" class="hovered" width="10" height="50" on:click={bar}/>
                <circle cx="30" cy="25" r="10" fill="none" stroke="red" stroke-width="4"
                        on:click={ring}/>
                <rect width="10" height="10" fill="red" style:pointer-events="none"/>
            </svg>
        }
    });
    let mut click = |x, y| {
        let at = Point::new(x, y);
        app.pointer_down(at, MouseButton::Main, Modifiers::NONE);
        app.pointer_up(at, MouseButton::Main, Modifiers::NONE);
        std::mem::take(&mut *clicked.borrow_mut())
    };
    assert_eq!(click(10.0, 90.0), ["bar", "svg"]);
    // Under the square that takes no pointer events.
    assert_eq!(click(10.0, 10.0), ["bar", "svg"]);
    assert_eq!(click(40.0, 50.0), ["ring", "svg"]);
    // The circle has no fill.
    assert_eq!(click(60.0, 50.0), ["svg"]);

    app.pointer_move(Point::new(10.0, 60.0), Modifiers::NONE);
    assert_eq!(pixel(&app, 10, 60), GREEN);
    app.pointer_move(Point::new(90.0, 60.0), Modifiers::NONE);
    assert_eq!(pixel(&app, 10, 60), BLACK);
}

/// A `clip-path` on the outer `svg` keeps pointers from the shapes in the part
/// it cuts away (CSS Masking 1, section 5), also where only a shape takes
/// them because the `svg` has `pointer-events: none`.
#[test]
fn a_clipped_outer_svg_keeps_pointers_from_its_shapes() {
    let app = app(|| {
        view! {
            <svg width="100" height="100" style:display="block" style:clip-path="url(#left)"
                 style:pointer-events="none">
                <clipPath id="left"><rect width="50" height="100"/></clipPath>
                <rect id="shape" width="100" height="100" style:pointer-events="auto"/>
            </svg>
        }
    });
    let hits_shape = |x, y| {
        let target = app.document().hit_test(x, y).unwrap();
        target.is_some_and(|target| target.get_attribute("id").unwrap().as_deref() == Some("shape"))
    };
    assert!(hits_shape(25.0, 50.0));
    assert!(!hits_shape(75.0, 50.0));
}

stylesheet!(moving {
    .bar { fill: rgb(0, 0, 0); transition: fill 100ms linear }
    .bar.on { fill: rgb(200, 100, 0) }
    .line {
        fill: none;
        stroke: red;
        stroke-width: 10px;
        stroke-dasharray: 100;
        animation: draw 100ms linear forwards;
    }
    .dot { r: 5px; transition: r 100ms linear }
    @keyframes draw {
        from { stroke-dashoffset: 100 }
        to { stroke-dashoffset: 0 }
    }
});

/// CSS Transitions and CSS Animations act on SVG's properties. Halfway
/// through a linear effect each value is halfway (CSS Values 4, section 3),
/// so half of the line is drawn.
#[test]
fn shapes_follow_transitions_and_keyframes() {
    let document = Document::new(200, 100).unwrap();
    document.adopt_stylesheet(&moving::SHEET).unwrap();
    let create = |name: &str, attributes: &[(&str, &str)]| {
        let element = Element::create_ns(&document, Namespace::Svg, name).unwrap();
        for (name, value) in attributes {
            element.set_attribute(name, value).unwrap();
        }
        element
    };
    let svg = create(
        "svg",
        &[
            ("width", "200"),
            ("height", "100"),
            ("style", "position:absolute;left:0;top:0"),
        ],
    );
    let bar = create(
        "rect",
        &[("class", "bar"), ("width", "20"), ("height", "20")],
    );
    let dot = create("circle", &[("class", "dot"), ("cx", "150"), ("cy", "25")]);
    let line = create("path", &[("class", "line"), ("d", "M50 75H150")]);
    for shape in [&bar, &dot, &line] {
        svg.append_child(shape).unwrap();
    }
    document.body().append_child(&svg).unwrap();
    let pixel = |x: usize, y: usize| -> [u8; 3] {
        let bitmap = document.render_to_bitmap().unwrap();
        let at = y * bitmap.stride() + x * 4;
        bitmap.pixels()[at..at + 3].try_into().unwrap()
    };
    document.begin_frame(0.0).unwrap();
    assert_eq!(pixel(10, 10), BLACK);
    assert_eq!(pixel(55, 75), WHITE);
    bar.set_attribute("class", "bar on").unwrap();
    dot.set_attribute("style", "r: 15px").unwrap();
    document.begin_frame(50.0).unwrap();
    assert_eq!(pixel(10, 10), BLACK);
    assert_eq!([pixel(95, 75), pixel(105, 75)], [RED, WHITE]);
    document.begin_frame(100.0).unwrap();
    assert_eq!(pixel(10, 10), [100, 50, 0]);
    // The radius is 10 now.
    assert_eq!([pixel(158, 25), pixel(161, 25)], [BLACK, WHITE]);
    assert_eq!(pixel(145, 75), RED);
    document.begin_frame(150.0).unwrap();
    assert_eq!(pixel(10, 10), [200, 100, 0]);
    assert_eq!(pixel(163, 25), BLACK);
    assert!(!document.is_animating().unwrap());
}

/// The `transform` attribute is a presentation attribute (CSS Transforms 1,
/// section 8): a declaration for the property wins while it is there, and
/// painting and hit testing follow each change.
#[test]
fn a_transform_property_wins_over_the_attribute_at_run_time() {
    let app = app(|| {
        view! {
            <svg width="100" height="20" style:display="block">
                <rect id="rect" width="20" height="20" fill="red" transform="translate(40 0)"/>
            </svg>
        }
    });
    let rect = app.by_id("rect");
    let place = |app: &TestApp| {
        let painted = [10, 30, 50, 70].map(|x| pixel(app, x, 10) == RED);
        let hit = [10.0, 30.0, 50.0, 70.0].map(|x| {
            app.document()
                .hit_test(x, 10.0)
                .unwrap()
                .is_some_and(|hit| hit.is_same_node(&rect).unwrap())
        });
        assert_eq!(painted, hit);
        painted.iter().position(|painted| *painted)
    };
    assert_eq!(place(&app), Some(2));
    rect.set_attribute("style", "transform: none").unwrap();
    assert_eq!(place(&app), Some(0));
    rect.set_attribute("style", "transform: translate(60px, 0)")
        .unwrap();
    assert_eq!(place(&app), Some(3));
    rect.set_attribute("transform", "translate(20 0)").unwrap();
    assert_eq!(place(&app), Some(3));
    rect.remove_attribute("style").unwrap();
    assert_eq!(place(&app), Some(1));
    rect.remove_attribute("transform").unwrap();
    assert_eq!(place(&app), Some(0));
}

/// `For`, `Show` and `DynChild` inside an `<svg>` put their shapes straight
/// into the parent: an HTML element around them would not be drawn (SVG 2,
/// 5.1.1). Inside `<foreignObject>` their content is HTML.
#[test]
fn control_flow_inside_svg_draws_its_shapes() {
    let squares = create_signal(vec![0usize, 1]);
    let shown = create_signal(true);
    let mut app = app(move || {
        view! {
            <svg width="200" height="100">
                <g id="list">
                    {For(move || squares.get(), |index| *index, |index| view! {
                        <rect x={format!("{}", 10 + 40 * index)} y="10" width="20" height="20"
                              fill="green"/>
                    })}
                </g>
                {Show(move || shown.get(), || ViewNode::Empty, || view! {
                    <rect id="shown" x="10" y="50" width="20" height="20" fill="blue"/>
                })}
                {DynChild(|| view! { <circle cx="140" cy="60" r="10" fill="red"/> })}
                <foreignObject id="foreign" x="160" y="0" width="40" height="40">
                    {For(|| vec![0], |index| *index, |_| view! { <p>"x"</p> })}
                </foreignObject>
            </svg>
        }
    });
    let first = |id: &str| app.by_id(id).first_child().unwrap().unwrap();
    assert_eq!(first("list").namespace().unwrap(), Some(Namespace::Svg));
    assert_eq!(first("list").local_name().unwrap().as_deref(), Some("rect"));
    assert_eq!(first("foreign").namespace().unwrap(), Some(Namespace::Html));
    assert_eq!(first("foreign").local_name().unwrap().as_deref(), Some("p"));
    assert_eq!(pixel(&app, 20, 20), GREEN);
    assert_eq!(pixel(&app, 60, 20), GREEN);
    assert_eq!(pixel(&app, 20, 60), BLUE);
    assert_eq!(pixel(&app, 140, 60), RED);
    // Items that come later are SVG too.
    squares.set(vec![0, 1, 2]);
    shown.set(false);
    app.run_ready_tasks();
    assert_eq!(pixel(&app, 100, 20), GREEN);
    assert_eq!(pixel(&app, 20, 60), WHITE);
}
