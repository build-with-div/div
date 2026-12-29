//! Progress: shadcn/ui `progress.tsx`, a progress bar on
//! [`crate::primitives::ProgressState`].
//!
//! Root (`data-slot="progress"`): `relative h-2 w-full overflow-hidden
//! rounded-full bg-primary/20`. Indicator (`data-slot="progress-indicator"`):
//! `h-full w-full flex-1 bg-primary transition-all`, moved with
//! `transform: translateX(-${100 - (value || 0)}%)`. As in shadcn, the
//! transform reads the value as a percentage whatever the maximum, and an
//! indeterminate progress shows an empty bar. A value above 100 moves the
//! indicator right (`translateX(50%)` for 150), where shadcn's template
//! writes `translateX(--50%)`, which the browser rejects, keeping the
//! previous transform.

use div::prelude::*;

use crate::css::{set, set_color, set_transition, styled, with_opacity};
use crate::primitives::{ProgressOptions, ProgressState};
use crate::theme::look;

/// A shadcn/ui progress bar showing `value` out of `max` (default 100).
/// An omitted value or a signal holding `None` makes it indeterminate.
/// `css` adds declarations, as shadcn's `className` adds
/// classes (`w-[60%]` is `&[("width", "60%")]`).
#[allow(non_snake_case)]
#[component]
pub fn Progress(
    #[prop(builder_default = create_signal(None))] value: Signal<Option<f64>>,
    #[prop(builder_default = crate::primitives::progress::DEFAULT_MAX)] max: f64,
    #[prop(builder_default = &[])] css: &'static [(&'static str, &'static str)],
) -> ViewNode {
    let theme = look();
    let state = ProgressState::new(ProgressOptions { value, max });
    let root = state.root();
    styled(
        &root,
        "progress",
        &[
            ("position", "relative"),
            ("height", "8px"),
            ("width", "100%"),
            ("overflow", "hidden"),
            // `rounded-full` is calc(infinity * 1px); any radius of at least
            // half the height draws the same.
            ("border-radius", "9999px"),
        ],
    );
    set_color(&root, "background-color", with_opacity(theme.primary, 20));
    set(&root, css);

    let indicator = state.indicator();
    styled(
        &indicator,
        "progress-indicator",
        &[
            ("height", "100%"),
            ("width", "100%"),
            ("flex-grow", "1"),
            ("flex-shrink", "1"),
            ("flex-basis", "0%"),
        ],
    );
    set_color(&indicator, "background-color", theme.primary);
    set_transition(&indicator, "all");
    let weak = indicator.downgrade();
    create_effect(move || {
        // `value || 0`: no value, and NaN, show an empty bar. An infinity
        // makes shadcn's `translateX(-${100 - value}%)` read `--Infinity%`
        // or `-Infinity%`, which Chrome drops as invalid: no transform, so
        // a full bar.
        let shown = state
            .raw_value()
            .filter(|value| !value.is_nan())
            .unwrap_or(0.0);
        let transform = if shown.is_finite() {
            format!("translateX({}%)", shown - 100.0)
        } else {
            "none".to_owned()
        };
        if let Some(indicator) = weak.upgrade() {
            set(&indicator, &[("transform", &transform)]);
        }
    });
    root.append_child(&indicator).expect("append the indicator");
    ViewNode::Element(root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::states::settle;
    use crate::{with_theme, Theme};

    fn progress(value: Signal<Option<f64>>) -> (Document, Element) {
        let document = Document::new(800, 600).unwrap();
        with_document(&document, || {
            let view = with_theme(Theme::LIGHT, || {
                view! { <Progress value={value} max={100.0} css={&[("width", "200px")]} /> }
            });
            mount_view(&document.body(), view);
        });
        document.update_all().unwrap();
        let root = document.body().first_child().unwrap().unwrap();
        (document, root)
    }

    fn attribute(element: &Element, name: &str) -> Option<String> {
        element.get_attribute(name).unwrap()
    }

    /// The indicator's left edge relative to the root's, in CSS pixels.
    fn offset(root: &Element) -> f32 {
        let indicator = root.first_child().unwrap().unwrap();
        let rects = indicator.client_rects().unwrap();
        rects[0].x - root.bounding_rect().unwrap().unwrap().x
    }

    #[test]
    fn the_root_is_a_progressbar_with_its_values() {
        let value = create_signal(Some(33.0));
        let (_document, root) = progress(value);
        for (name, expected) in [
            ("role", Some("progressbar")),
            ("aria-valuemin", Some("0")),
            ("aria-valuemax", Some("100")),
            ("aria-valuenow", Some("33")),
            ("data-state", Some("loading")),
            ("data-value", Some("33")),
            ("data-max", Some("100")),
            ("data-slot", Some("progress")),
        ] {
            assert_eq!(attribute(&root, name).as_deref(), expected, "{name}");
        }
        let indicator = root.first_child().unwrap().unwrap();
        assert_eq!(
            attribute(&indicator, "data-slot").as_deref(),
            Some("progress-indicator")
        );
        assert_eq!(
            attribute(&indicator, "data-state").as_deref(),
            Some("loading")
        );
        assert_eq!(attribute(&indicator, "aria-valuenow"), None);
    }

    #[test]
    fn the_indicator_moves_left_by_what_is_left() {
        // translateX(-(100 - value)%) of the 200px-wide indicator.
        for (value, expected) in [(0.0, -200.0), (33.0, -134.0), (100.0, 0.0)] {
            let (_document, root) = progress(create_signal(Some(value)));
            let moved = offset(&root);
            assert!((moved - expected).abs() < 0.01, "{value}: {moved}");
        }
    }

    #[test]
    fn changing_the_value_updates_the_attributes_and_the_indicator() {
        let value = create_signal(Some(33.0));
        let (document, root) = progress(value);
        value.set(Some(100.0));
        settle(&document);
        assert_eq!(attribute(&root, "aria-valuenow").as_deref(), Some("100"));
        assert_eq!(attribute(&root, "data-state").as_deref(), Some("complete"));
        assert!(offset(&root).abs() < 0.01);

        value.set(None);
        settle(&document);
        assert_eq!(attribute(&root, "aria-valuenow"), None);
        assert_eq!(attribute(&root, "data-value"), None);
        assert_eq!(
            attribute(&root, "data-state").as_deref(),
            Some("indeterminate")
        );
        assert!((offset(&root) + 200.0).abs() < 0.01);

        // Out of range: indeterminate for ARIA; the bar reads it as shadcn
        // does.
        value.set(Some(150.0));
        settle(&document);
        assert_eq!(attribute(&root, "aria-valuenow"), None);
        assert_eq!(
            attribute(&root, "data-state").as_deref(),
            Some("indeterminate")
        );
        assert!((offset(&root) - 100.0).abs() < 0.01);
    }

    /// An infinite value (say 5 of 0 done) doesn't panic: shadcn's
    /// transform is invalid then, so the bar shows full, as in Chrome; ARIA
    /// reads it as indeterminate.
    #[test]
    fn an_infinite_value_shows_a_full_bar() {
        let value = create_signal(Some(f64::INFINITY));
        let (document, root) = progress(value);
        assert!(offset(&root).abs() < 0.01);
        assert_eq!(attribute(&root, "aria-valuenow"), None);
        value.set(Some(f64::NEG_INFINITY));
        settle(&document);
        assert!(offset(&root).abs() < 0.01);
        value.set(Some(f64::NAN));
        settle(&document);
        assert!((offset(&root) + 200.0).abs() < 0.01);
    }

    #[test]
    fn the_root_and_indicator_take_the_primary_colors() {
        let (_document, root) = progress(create_signal(Some(50.0)));
        let indicator = root.first_child().unwrap().unwrap();
        let primary = Theme::LIGHT.primary.color();
        assert_eq!(
            indicator.computed_style().unwrap().background_color,
            primary
        );
        // `bg-primary/20`: the primary color at 20% alpha (the oklab mix
        // rounds the alpha in the last float bit).
        let track = root.computed_style().unwrap().background_color;
        let expected = crate::states::translucent(Theme::LIGHT.primary, 0.2);
        assert_eq!(
            (track.r, track.g, track.b),
            (expected.r, expected.g, expected.b)
        );
        assert!((track.a - expected.a).abs() < 1e-6, "{track:?}");
        let rect = root.bounding_rect().unwrap().unwrap();
        assert_eq!((rect.width, rect.height), (200.0, 8.0));
    }
}
