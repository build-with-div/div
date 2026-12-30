//! Div's middle button neither jumps as on X11 nor starts the Windows
//! thumb pan on macOS. The M1 run had the idle sequence at both scales.
//! The Windows capture contains that sequence at 1.5x. There is no Mac
//! Chrome capture. Keep the actual viewport and input at the requested scale.
use serde_json::Value;

pub(super) const WINDOWS: &str =
    include_str!("../../../../tests/fidelity/fixtures/scroll-bar-v1/pointer-gaps-windows.json");

pub(super) fn expectations<'a>(oracle: &'a Value, scale: &str, name: &str) -> &'a Value {
    let recorded = match (scale, name) {
        ("1", "middle-thumb" | "middle-off-bar") => "1.5",
        _ => scale,
    };
    &oracle["scales"][recorded]["scenarios"][name]["steps"]
}

#[test]
fn idle_thumb_results_cover_the_same_inputs_at_both_scales() {
    let oracle: Value = serde_json::from_str(WINDOWS).unwrap();
    for name in ["middle-thumb", "middle-off-bar"] {
        let native = &oracle["scales"]["1"]["scenarios"][name];
        let zoomed = &oracle["scales"]["1.5"]["scenarios"][name];
        assert_eq!(native["page"], zoomed["page"]);
        assert_eq!(native["steps"][3]["offsets"]["box"][1], 600);
        for scale in ["1", "1.5"] {
            let steps = expectations(&oracle, scale, name).as_array().unwrap();
            assert_eq!(steps.len(), 4);
            assert_eq!(native["steps"].as_array().unwrap().len(), steps.len());
            for (i, step) in steps.iter().enumerate() {
                assert_eq!(step["input"], native["steps"][i]["input"]);
                assert_eq!(step["offsets"]["box"], serde_json::json!([0, 0]));
                assert_eq!(step["scrolled"], serde_json::json!([]));
            }
            assert_eq!(steps[3]["active"], "box");
            assert_eq!(steps[3]["hover"], "box");
        }
    }
}
