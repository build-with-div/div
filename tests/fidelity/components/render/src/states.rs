//! State pictures: a fixture with the pointer or the keyboard on it, as
//! listed in `tests/fidelity/components/states.json`. The harness's
//! `state_pictures.py` puts the reference page in Chromium into the same
//! state with the same steps and compares the two pictures.

use std::path::Path;

use crate::fixtures::trace_fixtures;
use crate::trace::{perform, Json};
use crate::{mount_fixture, mount_page, settle_popup, THEMES};

/// The picture files of one run: `<picture id>-<theme>.png`, and
/// `<fixture>-<theme>.png` in `rest/<page>/` for the fixture at rest.
pub(crate) fn state_pictures(
    states: &str,
    directory: &str,
    only: &[String],
    (width, height, scale): (f64, f64, f64),
) -> Result<Json, Box<dyn std::error::Error>> {
    let states: Json = serde_json::from_str(&std::fs::read_to_string(states)?)?;
    let settle_ms = states["settle_ms"]
        .as_f64()
        .ok_or("settle_ms is missing")?;
    let directory = Path::new(directory);
    let mut pictures = Vec::new();
    for picture in states["pictures"].as_array().ok_or("no pictures")? {
        let field = |name: &str| picture[name].as_str().ok_or(format!("no {name}"));
        let (id, fixture, page) = (field("id")?, field("fixture")?, field("page")?);
        if !only.is_empty() && !only.iter().any(|wanted| wanted == id) {
            continue;
        }
        let rest_steps = states["rest_steps"][fixture]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let mut steps = rest_steps.clone();
        steps.extend_from_slice(picture["steps"].as_array().ok_or("no steps")?);
        for (theme, _) in THEMES {
            let rest = format!("rest/{page}/{fixture}-{theme}.png");
            if !pictures.contains(&rest) {
                pictures.push(rest);
                draw(
                    directory,
                    pictures.last().unwrap(),
                    (fixture, page, theme),
                    &rest_steps,
                    settle_ms,
                    (width, height, scale),
                )
                .map_err(|error| format!("{fixture}-{theme} at rest: {error}"))?;
            }
            pictures.push(format!("{id}-{theme}.png"));
            draw(
                directory,
                pictures.last().unwrap(),
                (fixture, page, theme),
                &steps,
                settle_ms,
                (width, height, scale),
            )
            .map_err(|error| format!("{id}-{theme}: {error}"))?;
        }
    }
    Ok(serde_json::json!({ "pictures": pictures }))
}

/// Mount a fixture, do `steps`, let the transitions they start run out and
/// write the picture.
fn draw(
    directory: &Path,
    name: &str,
    (fixture, page, theme): (&str, &str, &str),
    steps: &[Json],
    settle_ms: f64,
    (width, height, scale): (f64, f64, f64),
) -> Result<(), Box<dyn std::error::Error>> {
    let app = if page == "live" {
        let build = trace_fixtures()
            .find_map(|(id, build)| (*id == fixture).then_some(*build))
            .ok_or_else(|| format!("no trace fixture {fixture}"))?;
        let theme = THEMES
            .iter()
            .find_map(|(id, colors)| (*id == theme).then_some(*colors))
            .ok_or("unknown theme")?;
        mount_page(fixture, build, true, theme, width, height, scale)?
    } else {
        mount_fixture(&format!("{fixture}-{theme}"), width, height, scale)?
    };
    let mut time = settle_popup(&app, fixture)?;
    let document = app.document();
    document.update_all()?;
    document.begin_frame(time)?;
    for step in steps {
        perform(document, true, step)?;
        document.update_all()?;
    }
    let end = time + settle_ms;
    while time < end {
        time += 16.0;
        document.begin_frame(time)?;
    }
    let output = directory.join(name);
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent)?;
    }
    app.render_png_to(time + 16.0, output.to_str().ok_or("the path is not UTF-8")?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A panel has no look of its own when it is focused. Chromium's picture
    /// still differs from the one at rest, by at most 6 pixels one level
    /// off: the edge of the trigger's ring, which the second Tab removed.
    const REPAINTED: &str = "tabs-default-focus-visible-panel";

    /// Chromium's verdict from the recorded comparison: whether a state
    /// changes the picture of the fixture at rest. Div must agree.
    #[test]
    fn a_state_changes_the_picture_exactly_where_chromium_changes_it() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
        let evidence: Json = serde_json::from_str(
            &std::fs::read_to_string(format!("{root}/evidence/states-v1.json")).unwrap(),
        )
        .unwrap();
        let directory = std::env::temp_dir().join(format!("div-states-{}", std::process::id()));
        state_pictures(
            &format!("{root}/states.json"),
            directory.to_str().unwrap(),
            &[],
            (800.0, 600.0, 1.0),
        )
        .unwrap();
        let mut seen = 0;
        let mut wrong = Vec::new();
        for row in evidence["results"].as_array().unwrap() {
            let (Some(picture), Some(changes)) =
                (row["picture"].as_str(), row["chromium_changes"].as_bool())
            else {
                continue;
            };
            if row["profile"] != "legacy-800x600@1" {
                continue;
            }
            seen += 1;
            if picture == REPAINTED {
                assert!(changes, "{REPAINTED} is no exception any more");
                continue;
            }
            let theme = row["theme"].as_str().unwrap();
            let read = |name: String| std::fs::read(directory.join(name)).unwrap();
            let state = read(format!("{picture}-{theme}.png"));
            let rest = read(format!(
                "rest/{}/{}-{theme}.png",
                row["page"].as_str().unwrap(),
                row["fixture"].as_str().unwrap()
            ));
            if (state != rest) != changes {
                wrong.push(format!("{picture}-{theme}: Chromium changes it: {changes}"));
            }
        }
        let states: Json = serde_json::from_str(include_str!("../../states.json")).unwrap();
        assert_eq!(
            seen,
            states["pictures"].as_array().unwrap().len() * THEMES.len()
        );
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
}
