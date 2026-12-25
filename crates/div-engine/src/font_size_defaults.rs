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
}

impl FontSizeRule {
    /// The computed size, from the size the declarations gave.
    pub fn size(&self, size: f32) -> f32 {
        match self.family_change {
            Some(monospace) => self.basis.after_family_change(size, monospace),
            None => size,
        }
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
        .size(parent.font_size, monospace)
        .unwrap_or(parent.font_size);
    StyleValue::Length(LengthValue::px(size))
}

fn basis(value: &StyleValue, parent: &ComputedStyle) -> FontSizeBasis {
    let relative = FontSizeBasis {
        keyword: None,
        absolute: parent.font_size_basis.absolute,
    };
    match value {
        StyleValue::Wide(CssWideKeyword::Initial) => FontSizeBasis::INITIAL,
        StyleValue::Wide(_) => parent.font_size_basis,
        StyleValue::FontKeyword(FontKeyword::Size(keyword)) => FontSizeBasis {
            keyword: Some(*keyword),
            absolute: false,
        },
        StyleValue::FontKeyword(_) => relative,
        StyleValue::Length(
            LengthValue::Em(_) | LengthValue::Ch(_) | LengthValue::Ex(_) | LengthValue::Lh(_),
        ) => relative,
        StyleValue::Length(LengthValue::Computed(length))
            if length.is_percent() || length.is_calculated() =>
        {
            relative
        }
        _ => FontSizeBasis {
            keyword: None,
            absolute: true,
        },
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
