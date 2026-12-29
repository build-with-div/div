//! Styled one- or many-thumb sliders.

use div::prelude::*;

use crate::bool_prop::BoolProp;
use crate::css::{black_shadow, set, set_border, set_color, set_transition, styled, with_opacity};
use crate::primitives::slider::SliderState;
use crate::states::{ring_of, theme_name, StateRules, When};
use crate::theme::look;
use crate::Orientation;

/// A slider. Supply accessible `labels` in thumb order. The default is
/// "Value" for a single thumb or "Value 1", "Value 2", etc. The number of values in `state`
/// at construction determines the number of thumbs. `disabled` disables it, as the state's
/// option does.
#[allow(non_snake_case)]
#[component]
pub fn Slider(
    #[prop(builder_default = SliderState::new(Default::default()))] state: SliderState,
    #[prop(builder_default = Vec::new())] labels: Vec<String>,
    #[prop(optional, into)] disabled: BoolProp,
) -> ViewNode {
    state.disable_while(disabled.or(crate::form::field_disabled()));
    let theme = look();
    let root = state.root();
    let track = state.track();
    let range = state.range();
    let vertical = state.orientation() == Orientation::Vertical;
    styled(
        &root,
        "slider",
        &[
            ("display", "flex"),
            ("align-items", "center"),
            ("user-select", "none"),
            ("touch-action", "none"),
        ],
    );
    styled(
        &track,
        "slider-track",
        &[("flex-grow", "1"), ("border-radius", "9999px")],
    );
    styled(&range, "slider-range", &[]);
    set_color(&track, "background-color", theme.muted);
    set_color(&range, "background-color", theme.primary);
    if vertical {
        set(
            &root,
            &[
                ("flex-direction", "column"),
                ("min-height", "176px"),
                ("height", "100%"),
                ("width", "auto"),
            ],
        );
        set(&track, &[("width", "6px"), ("height", "100%")]);
        set(&range, &[("width", "100%"), ("left", "0px")]);
    } else {
        set(&root, &[("width", "100%")]);
        set(&track, &[("height", "6px"), ("width", "100%")]);
        set(&range, &[("height", "100%"), ("top", "0px")]);
    }
    StateRules::default()
        .rule(&[When::Present("data-disabled")], |r| {
            r.set("opacity", "0.5")
        })
        .apply(&root, "div-slider");
    track.append_child(&range).expect("attach range");
    root.append_child(&track).expect("attach track");
    let values = state.value();
    for index in 0..values.len() {
        let thumb = state.thumb(index);
        let label = labels
            .get(index)
            .filter(|label| !label.is_empty())
            .cloned()
            .unwrap_or_else(|| {
                if values.len() == 1 {
                    "Value".into()
                } else {
                    format!("Value {}", index + 1)
                }
            });
        thumb
            .set_attribute("aria-label", &label)
            .expect("name thumb");
        styled(
            &thumb,
            "slider-thumb",
            &[
                ("width", "16px"),
                ("height", "16px"),
                ("border-radius", "9999px"),
                ("background-color", "white"),
                ("outline-style", "none"),
                ("box-sizing", "border-box"),
            ],
        );
        set_border(&thumb, "1");
        // `transition-[color,box-shadow]`.
        set_transition(&thumb, "color, box-shadow");
        // `shadow-sm`.
        let shadow = [
            black_shadow(0.0, 1.0, 3.0, 0.0, 0.1),
            black_shadow(0.0, 1.0, 2.0, -1.0, 0.1),
        ];
        let focus = ring_of(with_opacity(theme.ring, 50), 4.0);
        StateRules::default()
            .rule(&[], |r| {
                r.border_color(theme.primary).shadow(shadow.to_vec())
            })
            .rule(&[When::Hover], |r| {
                r.shadow([&[focus.clone()], &shadow[..]].concat())
            })
            .rule(&[When::FocusVisible], |r| {
                r.shadow([&[focus.clone()], &shadow[..]].concat())
            })
            .apply(&thumb, &format!("div-slider-thumb-{}", theme_name(theme)));
        root.append_child(&thumb).expect("attach thumb");
    }
    ViewNode::Element(root)
}
