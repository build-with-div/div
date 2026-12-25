use super::*;
use crate::declaration_block::parse_declaration_block;
use crate::{parse_substituted, LengthValue};

fn expanded(text: &str) -> Vec<(StyleProperty, StyleValue)> {
    parse_declaration_block(text)
        .unwrap_or_else(|errors| panic!("`{text}`: {errors:?}"))
        .into_iter()
        .map(|declaration| match declaration.target {
            crate::declaration_block::BlockTarget::Property(property, value) => (property, value),
            crate::declaration_block::BlockTarget::Custom(_) => panic!("custom property"),
        })
        .collect()
}

#[test]
fn names_and_longhands_are_unique() {
    for shorthand in Shorthand::ALL {
        assert_eq!(
            Shorthand::from_css_name(shorthand.css_name()),
            Some(*shorthand)
        );
        let longhands = shorthand.longhands();
        for (index, property) in longhands.iter().enumerate() {
            assert!(!longhands[..index].contains(property), "{shorthand:?}");
        }
    }
}

#[test]
fn a_wide_keyword_goes_to_every_longhand() {
    for shorthand in Shorthand::ALL {
        let name = shorthand.css_name();
        let expected: Vec<_> = shorthand
            .longhands()
            .iter()
            .map(|property| (*property, StyleValue::Wide(CssWideKeyword::RevertLayer)))
            .collect();
        assert_eq!(expanded(&format!("{name}: Revert-Layer")), expected);
    }
}

#[test]
fn var_pends_on_every_longhand_with_its_shorthand() {
    let declarations = expanded("margin: var(--a) 2px");
    assert_eq!(declarations.len(), 4);
    for (_, value) in &declarations {
        let StyleValue::Unparsed(value) = value else {
            panic!("{value:?}");
        };
        assert_eq!(value.shorthand(), Some(Shorthand::Margin));
        assert_eq!(value.as_str(), "var(--a) 2px");
    }
    let part = |property, text| parse_substituted(property, Some(Shorthand::Margin), text);
    assert_eq!(
        part(StyleProperty::MarginLeft, "1px 2px"),
        Ok(LengthValue::px(2.0).into())
    );
    assert_eq!(
        part(StyleProperty::MarginLeft, "inherit"),
        Ok(StyleValue::Wide(CssWideKeyword::Inherit))
    );
    // One invalid part leaves no longhand with a value.
    assert!(part(StyleProperty::MarginTop, "1px 2px nonsense").is_err());
    assert!(part(StyleProperty::PaddingTop, "1px").is_err());
}

#[test]
fn parts_are_component_values() {
    let texts: Vec<_> = parts("1px solid#0f0 rgb(1, 2 ,3)/'a b',[x]")
        .iter()
        .map(|part| part.text)
        .collect();
    assert_eq!(
        texts,
        [
            "1px",
            "solid",
            "#0f0",
            "rgb(1, 2 ,3)",
            "/",
            "'a b'",
            ",",
            "[x]"
        ]
    );
    assert!(parts(" ").is_empty());
}

#[test]
fn list_style_type_is_the_longhand_of_list_style() {
    assert_eq!(
        expanded("list-style-type: none"),
        [(
            StyleProperty::ListStyleType,
            crate::ListStyleType::None.into()
        )]
    );
    assert_eq!(expanded("list-style: none").len(), 2);
}

#[test]
fn line_widths_snap_down_and_never_vanish() {
    for (width, computed) in [(0.0, 0), (0.01, 1), (0.99, 1), (1.99, 1), (2.5, 2)] {
        assert_eq!(border_literal::snap_line_width(width), computed, "{width}");
    }
}
