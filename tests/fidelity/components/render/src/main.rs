//! Render the components reference fixtures with Div.
//!
//!     div-components-render list
//!     div-components-render render <fixture-id> <out.png> [--viewport WxH] [--scale S]
//!     div-components-render geometry <fixture-id> [--viewport WxH] [--scale S]
//!     div-components-render trace <traces.json> <trace-id>
//!
//! `geometry` prints, as JSON, the border box of the fixture's root (the
//! page's `<main>`) and of every element inside it, depth first, in CSS
//! pixels. The harness compares it with Chromium's `getBoundingClientRect`
//! to tell layout differences from paint differences.
//!
//! `trace` runs one input script of `tests/fidelity/components/traces.json`
//! on a trace fixture at 800x600 and prints, as JSON, the state of every
//! element with a data-slot before the first step and after each one. The
//! harness compares it with Radix running in Chromium.
//!
//! Each fixture ID matches a page built by `tests/fidelity/components/reference/build.mjs`
//! from the pinned shadcn/ui sources. A page is `<body>` with shadcn's
//! `bg-background text-foreground`, holding `<main class="p-4">` with the
//! fixture inside; this binary builds the same tree with the public `divui`
//! crate and renders it with Chromium's Linux LCD raster configuration.

mod fixtures;
mod trace;

use div::prelude::*;
use div_components::{register_fonts, with_theme, Theme};

use crate::fixtures::{fixtures, Fixture};
use crate::trace::trace;

const THEMES: [(&str, Theme); 2] = [("light", Theme::LIGHT), ("dark", Theme::DARK)];

/// Mounts a fixture's view; `view!` embeds child views through components.
#[allow(non_snake_case)]
#[component]
fn FixtureView(build: Fixture) -> ViewNode {
    build()
}

fn fixture_ids() -> Vec<String> {
    fixtures()
        .flat_map(|(id, _, _)| THEMES.iter().map(move |(theme, _)| format!("{id}-{theme}")))
        .collect()
}

fn find_fixture(id: &str) -> Option<(Fixture, bool, Theme)> {
    fixtures().find_map(|(base, fixture, text)| {
        THEMES.iter().find_map(|(name, theme)| {
            (id.strip_prefix(base)? == format!("-{name}")).then_some((*fixture, *text, *theme))
        })
    })
}

fn render(
    id: &str,
    output: &str,
    width: f64,
    height: f64,
    scale: f64,
) -> Result<(), Box<dyn std::error::Error>> {
    let app = mount_fixture(id, width, height, scale)?;
    app.render_png_to(0.0, output)?;
    Ok(())
}

/// The border boxes of the fixture root and its descendant elements.
fn geometry(
    id: &str,
    width: f64,
    height: f64,
    scale: f64,
) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let app = mount_fixture(id, width, height, scale)?;
    app.document().update_all()?;
    let root = app
        .document()
        .body()
        .first_child()?
        .ok_or("the fixture root is missing")?;
    let mut boxes = Vec::new();
    let mut stack = vec![(root, 0usize)];
    while let Some((element, depth)) = stack.pop() {
        let rect = element.bounding_rect()?;
        boxes.push(serde_json::json!({
            "depth": depth,
            "slot": element.get_attribute("data-slot")?,
            "rect": rect.map(|r| [r.x, r.y, r.width, r.height]),
        }));
        let mut children = Vec::new();
        let mut child = element.first_child()?;
        while let Some(next) = child {
            child = next.next_sibling()?;
            children.push((next, depth + 1));
        }
        stack.extend(children.into_iter().rev());
    }
    Ok(serde_json::json!({ "fixture": id, "boxes": boxes }))
}

fn mount_fixture(
    id: &str,
    width: f64,
    height: f64,
    scale: f64,
) -> Result<HeadlessApp, Box<dyn std::error::Error>> {
    let (fixture, text, theme) = find_fixture(id).ok_or_else(|| format!("unknown fixture {id}"))?;
    mount_page(id, fixture, text, theme, width, height, scale)
}

/// A page with `fixture` in its `<main>`, as `build.mjs` writes it.
fn mount_page(
    id: &str,
    fixture: Fixture,
    text: bool,
    theme: Theme,
    width: f64,
    height: f64,
    scale: f64,
) -> Result<HeadlessApp, Box<dyn std::error::Error>> {
    let mut app = HeadlessApp::with_options(
        ViewportMetrics::from_logical_size(width, height, scale)?,
        EngineOptions {
            raster_configuration: RasterConfiguration::chromium_linux_lcd(),
        },
    )?;
    if text {
        register_fonts(app.document())?;
    }
    // `body { @apply bg-background text-foreground }` from shadcn's base layer;
    // Tailwind's preflight removes the body margin.
    let body = app.document().body();
    body.set_background_color(theme.background.color())?;
    body.set_color(theme.foreground.color())?;
    let fixture_id = id.to_owned();
    // Preflight gives `html` the `--font-sans` family (Geist) and
    // `line-height: 1.5`; the page has no text outside `<main>`, so setting
    // them on `<main>` instead inherits the same values.
    app.mount(move || {
        with_theme(theme, || {
            view! {
                <div
                    data-fixture={fixture_id}
                    style:padding="16px"
                    style:font-family="Geist"
                    style:line-height="1.5"
                >
                    <FixtureView build=fixture />
                </div>
            }
        })
    })?;
    Ok(app)
}

/// `[--viewport WxH] [--scale S]`, defaulting to the 800x600 profile at 1x.
fn parse_surface(args: &[String]) -> Result<(f64, f64, f64), Box<dyn std::error::Error>> {
    let (mut width, mut height, mut scale) = (800.0, 600.0, 1.0);
    let mut rest = args.iter();
    while let Some(flag) = rest.next() {
        let value = rest.next().ok_or_else(|| format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--viewport" => (width, height) = parse_viewport(value)?,
            "--scale" => scale = value.parse()?,
            other => return Err(format!("unknown option {other}").into()),
        }
    }
    Ok((width, height, scale))
}

fn parse_viewport(value: &str) -> Result<(f64, f64), Box<dyn std::error::Error>> {
    let (width, height) = value
        .split_once('x')
        .ok_or("--viewport expects WIDTHxHEIGHT")?;
    Ok((width.parse()?, height.parse()?))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("list") => {
            for id in fixture_ids() {
                println!("{id}");
            }
            Ok(())
        }
        Some("render") => {
            let id = args.get(1).ok_or("missing fixture id")?;
            let output = args.get(2).ok_or("missing output path")?;
            let (width, height, scale) = parse_surface(&args[3..])?;
            render(id, output, width, height, scale)
        }
        Some("geometry") => {
            let id = args.get(1).ok_or("missing fixture id")?;
            let (width, height, scale) = parse_surface(&args[2..])?;
            println!("{}", geometry(id, width, height, scale)?);
            Ok(())
        }
        Some("trace") => {
            let path = args.get(1).ok_or("missing traces file")?;
            let id = args.get(2).ok_or("missing trace id")?;
            println!("{}", trace(path, id)?);
            Ok(())
        }
        _ => Err("usage: div-components-render list | render <id> <out.png> \
                  [--viewport WxH] [--scale S] | geometry <id> [--viewport WxH] [--scale S] \
                  | trace <traces.json> <trace-id>"
            .into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::trace_fixtures;
    use crate::trace::Json;

    #[test]
    fn every_fixture_id_resolves_to_its_theme() {
        let ids = fixture_ids();
        assert_eq!(ids.len(), fixtures().count() * THEMES.len());
        for id in &ids {
            let (_, _, theme) = find_fixture(id).expect(id);
            let expected = if id.ends_with("-dark") {
                Theme::DARK
            } else {
                Theme::LIGHT
            };
            assert_eq!(theme, expected);
        }
        assert!(find_fixture("separator-horizontal").is_none());
        assert!(find_fixture("separator-horizontal-dim").is_none());
    }

    #[test]
    fn fixture_ids_match_the_reference_manifest() {
        let manifest: serde_json::Value =
            serde_json::from_str(include_str!("../../reference/pages/manifest.json")).unwrap();
        let mut reference: Vec<String> = manifest["fixtures"]
            .as_array()
            .unwrap()
            .iter()
            .map(|fixture| fixture["id"].as_str().unwrap().to_owned())
            .collect();
        let mut ours = fixture_ids();
        reference.sort();
        ours.sort();
        assert_eq!(ours, reference);
    }

    #[test]
    fn trace_fixture_ids_match_the_reference_manifest() {
        let manifest: Json =
            serde_json::from_str(include_str!("../../reference/pages/manifest.json")).unwrap();
        let mut reference: Vec<&str> = manifest["traces"]
            .as_array()
            .unwrap()
            .iter()
            .map(|trace| trace["id"].as_str().unwrap())
            .collect();
        let mut ours: Vec<&str> = trace_fixtures().map(|(id, _)| *id).collect();
        reference.sort();
        ours.sort();
        assert_eq!(ours, reference);
    }

    #[test]
    fn every_trace_records_a_snapshot_per_step() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../traces.json");
        let traces: Json = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        for script in traces["traces"].as_array().unwrap() {
            let id = script["id"].as_str().unwrap();
            let result = trace(path, id).unwrap();
            assert_eq!(
                result["snapshots"].as_array().unwrap().len(),
                script["steps"].as_array().unwrap().len() + 1,
                "{id}"
            );
        }
    }

    #[test]
    fn geometry_lists_the_fixture_tree_depth_first() {
        let value = geometry("card-action-light", 800.0, 600.0, 1.0).unwrap();
        let slots: Vec<(u64, Option<&str>)> = value["boxes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| (b["depth"].as_u64().unwrap(), b["slot"].as_str()))
            .collect();
        assert_eq!(
            slots,
            [
                (0, None),
                (1, Some("card")),
                (2, Some("card-header")),
                (3, Some("card-title")),
                (3, Some("card-description")),
                (3, Some("card-action")),
                (2, Some("card-content")),
                (3, None),
                (2, Some("card-footer")),
                (3, None),
            ]
        );
    }

    #[test]
    fn renders_every_fixture_at_the_requested_surface_size() {
        let directory = std::env::temp_dir().join("div-components-render-test");
        std::fs::create_dir_all(&directory).unwrap();
        for id in fixture_ids() {
            let path = directory.join(format!("{id}.png"));
            render(&id, path.to_str().unwrap(), 375.0, 667.0, 2.0).unwrap();
            let png = std::fs::read(&path).unwrap();
            // PNG IHDR: width and height are big-endian u32 at bytes 16..24.
            let width = u32::from_be_bytes(png[16..20].try_into().unwrap());
            let height = u32::from_be_bytes(png[20..24].try_into().unwrap());
            assert_eq!((width, height), (750, 1334), "{id}");
        }
    }
}
