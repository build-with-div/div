//! Text is painted in its element's new style after a change that moves
//! nothing: the frame is that of a page that had the style from the start
//! (CSS Color 4, section 3; CSS Text Decoration 4, sections 2 to 4).

#![cfg(feature = "testing")]

use div::prelude::*;
use div::testing::TestApp;
use div::{StylePreset, StyleSheet};

/// What `.on` sets.
const CHANGES: &[&str] = &[
    "color: rgb(255, 0, 0)",
    "-webkit-text-fill-color: rgb(255, 0, 0)",
    "text-decoration-color: rgb(255, 0, 0)",
    "text-shadow: 2px 2px 0 rgb(255, 0, 0)",
    "text-emphasis-color: rgb(255, 0, 0)",
    "-webkit-text-stroke: 1px rgb(255, 0, 0)",
    "text-decoration-thickness: 4px",
    "visibility: hidden",
];
const BOXES: &[&str] = &["block", "flex", "grid", "inline-block"];

fn page(preset: StylePreset, display: &str, change: &str, on: Option<&'static str>) -> TestApp {
    // The two that color the text itself are tried on plain text.
    let extras = if change.contains("text-decoration")
        || change.contains("text-shadow")
        || change.contains("text-emphasis")
    {
        "p { text-decoration: overline } \
         main { text-decoration: underline; text-shadow: 1px 1px 0 rgb(0, 0, 255); text-emphasis: dot }"
    } else {
        ""
    };
    let css = format!(
        "body, p {{ margin: 0 }} p {{ display: {display} }} main {{ font-size: 24px }} {extras} \
         .on {{ {change} }}"
    );
    let (sheet, report) = StyleSheet::from_css(&css);
    assert!(report.is_empty(), "{report}");
    let ui = TestApp::new(LogicalSize::new(200.0, 80.0)).style_preset(preset);
    ui.document().adopt_stylesheet(&sheet).unwrap();
    ui.mount(move || {
        let class = move |id| if on == Some(id) { "on" } else { "" };
        view! { <main id="main" class={class("main")}><p id="p" class={class("p")}>"Text"</p></main> }
    })
}

#[test]
fn a_new_text_paint_shows_in_the_next_frame() {
    let mut stale = Vec::new();
    for (name, preset) in [
        ("browser", StylePreset::BROWSER),
        ("none", StylePreset::NONE),
    ] {
        for display in BOXES {
            for change in CHANGES {
                for id in ["p", "main"] {
                    // A line doesn't reach into an atomic inline box.
                    if *display == "inline-block" && id == "main" && change.contains("decoration") {
                        continue;
                    }
                    let ui = page(preset, display, change, None);
                    let before = ui.render_png();
                    let element = ui.by_id(id);
                    element.add_class("on").unwrap();
                    let after = ui.render_png();
                    let fresh = page(preset, display, change, Some(id)).render_png();
                    assert_ne!(before, fresh, "{change} on {id} changes nothing");
                    if after != fresh {
                        stale.push(format!("{name}, {display}: {change} on {id}"));
                    }
                    element.remove_class("on").unwrap();
                    if ui.render_png() != before {
                        stale.push(format!("{name}, {display}: no {change} on {id} again"));
                    }
                }
            }
        }
    }
    assert!(stale.is_empty(), "{}", stale.join("\n"));
}

/// Texts that layout gives a style of its own or that no node holds: what the
/// sheet adds, and the content of `<main id="main">`.
type Place = (
    &'static str,
    &'static str,
    fn(&'static str, &'static str) -> ViewNode,
);

fn plain(main: &'static str, inner: &'static str) -> ViewNode {
    view! { <main id="main" class={main}><p id="p" class={inner}>"Some text in here"</p></main> }
        .into_view()
}

fn nested(main: &'static str, inner: &'static str) -> ViewNode {
    view! {
        <main id="main" class={main}>
            <p>"Some " <span id="p" class={inner}>"text in"</span> " here"</p>
        </main>
    }
    .into_view()
}

fn fieldset(main: &'static str, inner: &'static str) -> ViewNode {
    view! {
        <fieldset id="main" class={main}>
            <legend>"Name"</legend>
            <p id="p" class={inner}>"Some text in here that is long"</p>
        </fieldset>
    }
    .into_view()
}

fn image(main: &'static str, inner: &'static str) -> ViewNode {
    view! {
        <main id="main" class={main}>
            <p id="p" class={inner}>
                <i></i>
                <br />
                "Text"
            </p>
        </main>
    }
    .into_view()
}

/// HTML in SVG has a layout of its own (SVG 2, section 12.3).
fn in_svg(main: &'static str, inner: &'static str) -> ViewNode {
    view! {
        <main id="main" class={main}>
            <svg width="180" height="80">
                <foreignObject width="180" height="80">
                    <p id="p" class={inner}>"Some text in here"</p>
                </foreignObject>
            </svg>
        </main>
    }
    .into_view()
}

const PLACES: &[Place] = &[
    ("first line", "p::first-line { font-weight: bold }", plain),
    (
        "first line with a color",
        "p::first-line { background-color: rgb(0, 255, 255) } span { color: rgb(0, 128, 0) }",
        nested,
    ),
    (
        "first line around a span",
        "p::first-line { font-style: italic }",
        nested,
    ),
    ("first letter", "p::first-letter { font-size: 32px }", plain),
    (
        "ellipsis",
        "p { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; width: 60px }",
        plain,
    ),
    (
        "line clamp",
        "p { overflow: hidden; display: -webkit-box; -webkit-box-orient: vertical; \
         -webkit-line-clamp: 1; width: 70px }",
        plain,
    ),
    (
        "line clamp without text",
        "p { overflow: hidden; display: -webkit-box; -webkit-box-orient: vertical; \
         -webkit-line-clamp: 1; width: 70px } i { display: inline-block; width: 9px; height: 9px }",
        image,
    ),
    (
        "hyphen",
        "p { width: 40px; hyphens: manual }",
        |main, inner| {
            view! { <main id="main" class={main}><p id="p" class={inner}>"Some\u{ad}text"</p></main> }
            .into_view()
        },
    ),
    (
        "list marker",
        "p { display: list-item; margin-left: 40px }",
        plain,
    ),
    (
        "generated text",
        "p::before { content: 'A' } p::after { content: 'Z' }",
        plain,
    ),
    (
        "scrolling fieldset",
        "fieldset { overflow: scroll; height: 40px; width: 120px; margin: 0; padding: 0 }",
        fieldset,
    ),
    ("columns", "main { columns: 2 }", plain),
    ("vertical text", "p { writing-mode: vertical-rl }", plain),
    ("HTML in SVG", "", in_svg),
    (
        "first line of HTML in SVG",
        "p::first-line { font-weight: bold }",
        in_svg,
    ),
];

#[test]
fn a_text_with_a_style_from_layout_takes_its_new_paint() {
    let mut stale = Vec::new();
    let changes = CHANGES.iter().copied().chain([
        "scrollbar-color: rgb(255, 0, 0) rgb(0, 0, 255)",
        "text-overflow: ellipsis",
        "text-overflow: clip",
    ]);
    for change in changes {
        for &(name, css, view) in PLACES {
            for on in ["main", "p"] {
                let (sheet, report) = StyleSheet::from_css(&format!(
                    "body, p {{ margin: 0 }} main {{ font-size: 18px }} {css} \
                     p {{ text-decoration: overline }} .on {{ {change} }}"
                ));
                assert!(report.is_empty(), "{report}");
                let mounted = |on: Option<&'static str>| {
                    let ui = TestApp::new(LogicalSize::new(200.0, 100.0));
                    ui.document().adopt_stylesheet(&sheet).unwrap();
                    let class = move |id| if on == Some(id) { "on" } else { "" };
                    ui.mount(move || view(class("main"), class("p")))
                };
                let ui = mounted(None);
                let before = ui.render_png();
                ui.by_id(on).add_class("on").unwrap();
                let after = ui.render_png();
                if change == CHANGES[0] {
                    assert_ne!(before, after, "{name}: a color on {on} shows nothing");
                }
                if after != mounted(Some(on)).render_png() {
                    stale.push(format!(
                        "{name}: {change} on {on} (changed: {})",
                        after != before
                    ));
                }
            }
        }
    }
    assert!(stale.is_empty(), "{}", stale.join("\n"));
}
