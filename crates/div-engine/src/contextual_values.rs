//! Values that take the element's colours, font weight or the root element's
//! font metrics: the parts of a contextual value that are the same for every
//! property of an element.

use super::*;

impl Engine {
    /// `declarations` with those parts written in, or `None` when no value
    /// has any. `style` holds what the element inherits.
    pub(super) fn bind_contextual_values(
        &self,
        declarations: &[AuthoredStyleContribution],
        style: &ComputedStyle,
        parent: &ComputedStyle,
        root_font: f32,
        is_root: bool,
    ) -> Option<Vec<AuthoredStyleContribution>> {
        let needs = |test: fn(&div_style::ContextualValue) -> bool| {
            declarations.iter().any(|contribution| {
                matches!(contribution.value(), StyleValue::Contextual(value) if test(value))
            })
        };
        let colors = needs(div_style::ContextualValue::depends_on_colors);
        let weight = needs(div_style::ContextualValue::depends_on_font_weight);
        let root_metrics = needs(div_style::ContextualValue::depends_on_root_metrics);
        let containers = needs(div_style::ContextualValue::depends_on_container);
        if !colors && !weight && !root_metrics && !containers {
            return None;
        }
        // The last contribution that still owns a field is the winning one.
        let winner = |field| {
            declarations
                .iter()
                .rev()
                .find(|contribution| contribution.fields().contains(field))
                .map(AuthoredStyleContribution::value)
        };
        let dark = self.declares_dark(declarations, style.color_scheme);
        let used = self.used_colors();
        let current = match winner(CanonicalStyleField::Color) {
            Some(StyleValue::Color(color)) => *color,
            Some(StyleValue::Contextual(value)) => {
                let context = div_style::LengthContext::without_font(
                    parent.em_size(),
                    parent.em_size(),
                    self.css_viewport(),
                );
                // In `color` itself, `currentcolor` is the inherited colour.
                match value
                    .bind_colors(parent.color, dark, used)
                    .resolve(StyleProperty::Color, &context)
                {
                    Some(StyleValue::Color(color)) => color,
                    _ => parent.color,
                }
            }
            Some(StyleValue::Renderer(_)) => parent.color,
            _ => style.color,
        };
        let root = root_metrics.then(|| {
            // On the root element these units are the initial font's.
            if is_root {
                return self.native_font_length_metrics(parent);
            }
            // The cascade that is under way may have a newer font size than
            // the published style.
            let mut root = self.document.node(self.rem_root()).computed_style().clone();
            if root.em_size() != root_font {
                root.update_derived(|root| root.font_size = root_font);
            }
            self.native_font_length_metrics(&root)
        });
        let sizes = containers.then(|| {
            self.rule_set.containers.note_lengths();
            let viewport = self.css_viewport();
            let [width, height] = parent.container_axes;
            let writing_mode = match winner(CanonicalStyleField::WritingMode) {
                Some(value) => {
                    let mut own = style.clone();
                    let _ = div_style::apply_to_computed(
                        &mut own,
                        StyleProperty::WritingMode,
                        value,
                        viewport,
                    );
                    own.writing_mode
                }
                None => style.writing_mode,
            };
            (
                (width.unwrap_or(viewport.0), height.unwrap_or(viewport.1)),
                !writing_mode.is_horizontal(),
            )
        });
        Some(
            declarations
                .iter()
                .map(|contribution| {
                    let StyleValue::Contextual(value) = contribution.value() else {
                        return contribution.clone();
                    };
                    let own = if contribution.property() == StyleProperty::Color {
                        parent.color
                    } else {
                        current
                    };
                    let mut value = value
                        .bind_colors(own, dark, used)
                        .bind_font_weight(parent.font_weight.0);
                    if let Some(root) = root {
                        value = value.bind_root_metrics(root);
                    }
                    if let Some((sizes, vertical)) = sizes {
                        value = value.bind_container(sizes, vertical);
                    }
                    contribution.with_value(StyleValue::Contextual(value))
                })
                .collect(),
        )
    }
}

/// The typed value of a contextual one for an element's font. One that fits
/// its property for no element was refused when it was declared, so one that
/// does not fit this element's lengths is the initial value.
pub(super) fn resolve(
    property: StyleProperty,
    value: &div_style::ContextualValue,
    font_size: f32,
    root_font_size: f32,
    viewport: (f32, f32),
    metrics: Option<div_style::FontRelativeLengthMetrics>,
) -> StyleValue {
    let mut context = div_style::LengthContext::without_font(font_size, root_font_size, viewport);
    if let Some(metrics) = metrics {
        context.metrics = metrics;
    }
    let typed = value
        .resolve(property, &context)
        .unwrap_or_else(|| div_style::value_from_computed(&ComputedStyle::initial(), property));
    // A percentage or calculation of a font size is of the parent's.
    match typed {
        StyleValue::Length(div_style::LengthValue::Computed(length))
            if property == StyleProperty::FontSize && !length.is_fixed() =>
        {
            StyleValue::Length(div_style::LengthValue::px(
                length.calculated(font_size).max(0.0),
            ))
        }
        value => value,
    }
}
