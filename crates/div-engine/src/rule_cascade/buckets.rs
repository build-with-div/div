//! Separate pseudo-element selectors from ordinary ones. A rule may have
//! both kinds. Keep each selector in the bucket for its own subject.
use super::{bucket_key, PseudoElement, RuleRef, Selector};
use div_style::AuthoredStyleDeclarations;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Index {
    elements: Buckets,
    pseudos: HashMap<PseudoElement, Buckets>,
}

#[derive(Default)]
pub(super) struct Buckets {
    pub(super) by_id: HashMap<String, Vec<RuleRef>>,
    pub(super) by_class: HashMap<String, Vec<RuleRef>>,
    pub(super) by_tag: HashMap<String, Vec<RuleRef>>,
    pub(super) universal: Vec<RuleRef>,
}

impl Index {
    pub(super) fn get(&self, pseudo: Option<PseudoElement>) -> Option<&Buckets> {
        match pseudo {
            None => Some(&self.elements),
            Some(pseudo) => self.pseudos.get(&pseudo),
        }
    }

    pub(super) fn add(&mut self, selector: &Selector, reference: RuleRef) {
        let buckets = match selector.pseudo_element {
            None => &mut self.elements,
            Some(pseudo) => self.pseudos.entry(pseudo).or_default(),
        };
        match bucket_key(selector) {
            Some((0, key)) => buckets.by_id.entry(key.to_owned()).or_default(),
            Some((1, key)) => buckets.by_class.entry(key.to_owned()).or_default(),
            Some((_, key)) => buckets.by_tag.entry(key.to_owned()).or_default(),
            None => &mut buckets.universal,
        }
        .push(reference);
    }
}

impl super::CompiledRule {
    // CSS Content 3, section 2. A box-model reset alone cannot generate
    // ::before or ::after. When another matching rule supplies content,
    // include every reset in the cascade of the resulting box.
    pub(super) fn box_reset(&self) -> bool {
        use div_style::StyleProperty::*;
        let reset = |block: &AuthoredStyleDeclarations| {
            block.custom().is_empty()
                && block.contributions().iter().all(|one| {
                    // The border shorthand also clears border-image.
                    if one.property() == BorderImage {
                        return matches!(
                            one.value(),
                            div_style::StyleValue::Renderer(
                                div_style::RendererStyleValue::BorderImage(None)
                            )
                        );
                    }
                    matches!(
                        one.property(),
                        BoxSizing
                            | Margin
                            | MarginTop
                            | MarginRight
                            | MarginBottom
                            | MarginLeft
                            | Padding
                            | PaddingTop
                            | PaddingRight
                            | PaddingBottom
                            | PaddingLeft
                            | Border
                            | BorderTop
                            | BorderRight
                            | BorderBottom
                            | BorderLeft
                            | BorderTopWidth
                            | BorderRightWidth
                            | BorderBottomWidth
                            | BorderLeftWidth
                            | BorderTopStyle
                            | BorderRightStyle
                            | BorderBottomStyle
                            | BorderLeftStyle
                            | BorderTopColor
                            | BorderRightColor
                            | BorderBottomColor
                            | BorderLeftColor
                    )
                })
        };
        reset(&self.normal) && reset(&self.important)
    }
}
