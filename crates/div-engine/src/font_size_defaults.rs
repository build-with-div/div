//! Font keywords and the browser's monospace default size.
//!
//! `larger`, `smaller`, `bolder` and `lighter` are resolved against the
//! parent. Under the browser style, text whose only family is the generic
//! `monospace` has a `medium` of 13px instead of 16px, and a size that no
//! absolute length fixed changes when the family changes to or from it.

use std::borrow::Cow;

use div_style::{
    font_keyword, is_only_monospace, AuthoredStyleContribution, CanonicalStyleField, ComputedStyle,
    CssWideKeyword, FontKeyword, FontSizeBasis, FontWeight, LengthValue, StyleValue,
};

/// How an element's font size follows from its family.
pub(crate) struct FontSizeRule {
    /// The element's computed basis, which its children inherit.
    pub basis: FontSizeBasis,
    /// `Some(monospace)` when the family changed to or from only `monospace`.
    family_change: Option<bool>,
    /// Whether small text is raised ([`FontSizeBasis::raise`]).
    raises: bool,
}

impl FontSizeRule {
    /// The size that `em` stands for, from the size the declarations gave.
    pub fn em_size(&self, size: f32) -> f32 {
        match self.family_change {
            Some(monospace) => self.basis.after_family_change(size, monospace),
            None => size,
        }
    }

    /// The computed size and its basis, from the size that `em` stands for.
    pub fn computed(&self, em: f32) -> (f32, FontSizeBasis) {
        let mut basis = self.basis;
        let size = if self.raises { basis.raise(em) } else { em };
        (size, basis)
    }
}

/// Replace the font keywords in `declarations` by typed values, and find how
/// the element's font size follows from its family.
pub(crate) fn resolve<'a>(
    declarations: Cow<'a, [AuthoredStyleContribution]>,
    parent: &ComputedStyle,
    browser_defaults: bool,
) -> (Cow<'a, [AuthoredStyleContribution]>, FontSizeRule) {
    let owner = |field| {
        declarations
            .iter()
            .rev()
            .find(|contribution| contribution.fields().contains(field))
    };
    let parent_monospace = browser_defaults && is_only_monospace(&parent.font_family);
    let monospace = browser_defaults
        && owner(CanonicalStyleField::FontFamily)
            .map_or(parent_monospace, |owner| monospace_family(owner, parent));
    let basis = owner(CanonicalStyleField::FontSize)
        .map_or(parent.font_size_basis, |owner| basis(owner.value(), parent));
    let rule = FontSizeRule {
        basis,
        family_change: (monospace != parent_monospace).then_some(monospace),
        raises: browser_defaults && cfg!(target_os = "macos"),
    };
    if !declarations
        .iter()
        .any(|contribution| font_keyword(contribution.value()).is_some())
    {
        return (declarations, rule);
    }
    let resolved = declarations
        .iter()
        .map(|contribution| match font_keyword(contribution.value()) {
            Some(keyword) => contribution.with_value(typed(keyword, parent, monospace)),
            None => contribution.clone(),
        })
        .collect();
    (Cow::Owned(resolved), rule)
}

/// The value `keyword` stands for under `parent`.
fn typed(keyword: FontKeyword, parent: &ComputedStyle, monospace: bool) -> StyleValue {
    if let Some(weight) = keyword.weight(parent.font_weight.0) {
        return StyleValue::FontWeight(FontWeight(weight));
    }
    let size = keyword
        .size(parent.em_size(), monospace)
        .unwrap_or(parent.em_size());
    StyleValue::Length(LengthValue::px(size))
}

fn basis(value: &StyleValue, parent: &ComputedStyle) -> FontSizeBasis {
    let relative = FontSizeBasis::relative(parent.font_size_basis.absolute);
    match value {
        StyleValue::Wide(CssWideKeyword::Initial) => FontSizeBasis::INITIAL,
        StyleValue::Wide(_) => parent.font_size_basis,
        StyleValue::FontKeyword(FontKeyword::Size(keyword)) => FontSizeBasis::of_keyword(*keyword),
        StyleValue::FontKeyword(_) => relative,
        StyleValue::Length(
            LengthValue::Em(_) | LengthValue::Ch(_) | LengthValue::Ex(_) | LengthValue::Lh(_),
        ) => relative,
        // A `calc()` of percentages alone is a percentage. With a length in
        // it, even with one in `em`, Chromium counts the size as absolute.
        StyleValue::Length(LengthValue::Computed(length)) if length.is_percent() => relative,
        _ => FontSizeBasis::relative(true),
    }
}

fn monospace_family(owner: &AuthoredStyleContribution, parent: &ComputedStyle) -> bool {
    match owner.value() {
        StyleValue::FontFamily(family) => is_only_monospace(family),
        StyleValue::Wide(CssWideKeyword::Initial) => false,
        StyleValue::Wide(_) => is_only_monospace(&parent.font_family),
        value => {
            let mut style = ComputedStyle::initial();
            owner
                .project_resolved(&mut style, value, (0.0, 0.0))
                .is_ok_and(|()| is_only_monospace(&style.font_family))
        }
    }
}

impl crate::Engine {
    pub(crate) fn font_defaults<'a>(
        &self,
        declarations: Cow<'a, [AuthoredStyleContribution]>,
        parent: &ComputedStyle,
    ) -> (Cow<'a, [AuthoredStyleContribution]>, FontSizeRule) {
        resolve(declarations, parent, self.browser_defaults())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_style::StyleProperty;

    /// `mac-text-v1/sizes.json`: the size of the text and that of `em` in
    /// Chromium 147 on macOS. A width is in whole 64ths of a pixel.
    #[cfg(target_os = "macos")]
    #[test]
    fn small_text_is_raised_as_in_chromium() {
        let record: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fidelity/fixtures/mac-text-v1/sizes.json"
        ))
        .unwrap();
        let mut wrong = Vec::new();
        for case in record["sizes"].as_array().unwrap() {
            let styles = case[0].as_array().unwrap();
            let [size, em] = [&case[1], &case[2]].map(|value| value.as_f64().unwrap() as f32);
            let viewport = crate::ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap();
            let mut engine = crate::Engine::new(viewport).unwrap();
            engine.set_base_style(&[], true).unwrap();
            let mut parent = engine.root();
            for style in styles {
                let node = engine.create_element(div_dom::ElementTag::Div).unwrap();
                engine.append_child(parent, node).unwrap();
                engine
                    .set_attribute(node, "style", style.as_str().unwrap())
                    .unwrap();
                parent = node;
            }
            let box_ = engine.create_element(div_dom::ElementTag::Div).unwrap();
            engine.append_child(parent, box_).unwrap();
            engine.set_attribute(box_, "style", "width: 1em").unwrap();
            engine.update().unwrap();
            let style = engine.computed_style(parent).unwrap();
            let width = engine.computed_style(box_).unwrap().width.value();
            let close = |a: f32, b: f32| (a - b).abs() < 1.0 / 64.0 + 0.001;
            if !close(style.font_size, size) || !close(style.em_size(), em) || !close(width, em) {
                wrong.push((styles, style.font_size, style.em_size(), width));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn keywords_parse_only_for_their_property() {
        assert_eq!(
            FontKeyword::parse(StyleProperty::FontSize, "Larger"),
            Some(FontKeyword::Larger)
        );
        assert_eq!(
            FontKeyword::parse(StyleProperty::FontWeight, "larger"),
            None
        );
        assert_eq!(FontKeyword::parse(StyleProperty::FontSize, "bolder"), None);
    }
}
