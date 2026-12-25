//! Skeleton: shadcn/ui `skeleton.tsx`, a placeholder `div`.
//!
//! Classes: `animate-pulse rounded-md bg-accent`. Tailwind's
//! `animate-pulse` is `animation: pulse 2s cubic-bezier(0.4, 0, 0.6, 1)
//! infinite` with `@keyframes pulse { 50% { opacity: 0.5 } }`. Div has no
//! `animation` property or `@keyframes` rules yet, so the same animation
//! is started through the element's Web Animations API: opacity keyframes
//! 1, 0.5 and 1 at 0, 50% and 100%, each interval eased by the curve (a
//! CSS animation's timing function applies per keyframe interval), two
//! seconds per iteration, repeating forever.
//!
//! Differences from a CSS animation: the end keyframes are opacity 1
//! where CSS takes the element's own opacity, and the animation starts
//! when the skeleton is built rather than when its style is first computed.

use div::prelude::*;
use div::typed_style::{
    AnimationOptions, Easing, IterationCount, Keyframe, Keyframes, StyleProperty,
};

use crate::css::{element, set, set_color};
use crate::current_theme;

/// `animate-pulse`'s duration in milliseconds.
const PULSE_MS: f64 = 2000.0;

/// `cubic-bezier(0.4, 0, 0.6, 1)`.
const PULSE_EASING: Easing = Easing::CubicBezier {
    x1: 0.4,
    y1: 0.0,
    x2: 0.6,
    y2: 1.0,
};

/// A shadcn/ui skeleton. `css` adds declarations, as shadcn's `className`
/// adds classes (`h-[20px] w-[100px] rounded-full` is
/// `&[("height", "20px"), ("width", "100px"), ("border-radius", "9999px")]`).
#[allow(non_snake_case)]
#[component]
pub fn Skeleton(css: &'static [(&'static str, &'static str)]) -> ViewNode {
    let theme = current_theme();
    // `rounded-md`: calc(var(--radius) * 0.8).
    let radius = format!("{}px", theme.radius * 0.8);
    let skeleton = element("div", "skeleton", &[("border-radius", &radius)]);
    set_color(&skeleton, "background-color", theme.accent);
    set(&skeleton, css);
    pulse(&skeleton);
    ViewNode::Element(skeleton)
}

/// Start `animate-pulse` on `element`.
fn pulse(element: &Element) {
    let keyframes = Keyframes::new(vec![
        Keyframe::new(0.0, 1.0_f32).easing(PULSE_EASING),
        Keyframe::new(0.5, 0.5_f32).easing(PULSE_EASING),
        Keyframe::new(1.0, 1.0_f32),
    ])
    .expect("the pulse keyframes are ordered from 0 to 1");
    element
        .animate(
            StyleProperty::Opacity,
            keyframes,
            AnimationOptions {
                duration_ms: PULSE_MS,
                iterations: IterationCount::Infinite,
                ..AnimationOptions::default()
            },
        )
        .expect("start animate-pulse");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{with_theme, Theme};

    fn skeleton(theme: Theme) -> (Document, Element) {
        let document = Document::new(400, 300).unwrap();
        with_document(&document, || {
            let view = with_theme(theme, || {
                view! { <Skeleton css={&[("height", "16px"), ("width", "250px")]} /> }
            });
            mount_view(&document.body(), view);
        });
        document.update_all().unwrap();
        let element = document.body().first_child().unwrap().unwrap();
        (document, element)
    }

    #[test]
    fn a_skeleton_is_an_accent_box_with_rounded_corners() {
        for theme in [Theme::LIGHT, Theme::DARK] {
            let (_document, element) = skeleton(theme);
            assert_eq!(
                element.get_attribute("data-slot").unwrap().as_deref(),
                Some("skeleton")
            );
            let style = element.computed_style().unwrap();
            assert_eq!(style.background_color, theme.accent.color());
            let rect = element.bounding_rect().unwrap().unwrap();
            assert_eq!((rect.width, rect.height), (250.0, 16.0));
            let radius = theme.radius * 0.8;
            assert_eq!(style.border_top_left_radius, (radius, radius));
        }
    }

    #[test]
    fn the_pulse_fades_to_half_opacity_and_back_every_two_seconds() {
        let (document, element) = skeleton(Theme::LIGHT);
        let start = document.get_time().unwrap();
        let opacity_at = |ms: f64| {
            document.advance_time(start + ms).unwrap();
            document.update_all().unwrap();
            element.computed_style().unwrap().opacity
        };
        // At 500ms the first interval is half done; the curve is symmetric
        // about its midpoint, so the eased progress is 0.5 and the opacity
        // 0.75. Easing the whole iteration instead would give about 0.87.
        for (ms, expected) in [
            (0.0, 1.0),
            (500.0, 0.75),
            (1000.0, 0.5),
            (1500.0, 0.75),
            (2500.0, 0.75),
            (3000.0, 0.5),
        ] {
            let opacity = opacity_at(ms);
            assert!((opacity - expected).abs() < 1e-4, "{ms}ms: {opacity}");
        }
    }
}
