//! An inline offset can follow a common declaration on every row.
//! Include all the cheap values in the lookup, then compare the complete
//! declaration blocks on a hit, including values that are expensive to hash.
use super::super::StyleAttribute;
use div_style::{AuthoredStyleDeclarations, LengthValue, StyleValue};
use std::hash::{DefaultHasher, Hash, Hasher};

pub(super) fn bucket(
    authored: &AuthoredStyleDeclarations,
    attribute: Option<&StyleAttribute>,
) -> Option<u64> {
    if authored.is_empty() && attribute.is_none() {
        return None;
    }
    let mut hash = DefaultHasher::new();
    let mut add = |declarations: &AuthoredStyleDeclarations| {
        for one in declarations.contributions() {
            (one.property() as u32).hash(&mut hash);
            match one.value() {
                StyleValue::Color(c) => [c.r, c.g, c.b, c.a].map(f32::to_bits).hash(&mut hash),
                StyleValue::Length(LengthValue::Computed(length)) => {
                    length.value().to_bits().hash(&mut hash);
                    length.calc_offset().to_bits().hash(&mut hash);
                }
                StyleValue::Number(n) => n.to_bits().hash(&mut hash),
                _ => {}
            }
        }
    };
    add(authored);
    if let Some(style) = attribute {
        add(&style.normal);
        add(&style.important);
    }
    Some(hash.finish())
}

#[test]
fn offsets_after_a_shared_first_declaration_have_distinct_buckets() {
    let row = |offset| {
        let mut style = StyleAttribute::default();
        let css = format!("top: auto; bottom: {offset}px");
        for declaration in div_style::parse_style_attribute(&css).declarations {
            style
                .normal
                .try_set_validated(declaration.property, declaration.value)
                .unwrap();
        }
        style
    };
    let (a, b) = (row(20), row(40));
    assert_ne!(bucket(&a.normal, None), bucket(&b.normal, None));
    let empty = AuthoredStyleDeclarations::default();
    assert_ne!(bucket(&empty, Some(&a)), bucket(&empty, Some(&b)));
}
