//! Textarea: shadcn/ui `textarea.tsx` (a `<textarea>` with
//! `data-slot="textarea"`).
//!
//! Classes: `flex field-sizing-content min-h-16 w-full rounded-md border
//! border-input bg-transparent px-3 py-2 text-base shadow-xs
//! transition-[color,box-shadow] outline-none
//! placeholder:text-muted-foreground disabled:cursor-not-allowed
//! disabled:opacity-50 md:text-sm dark:bg-input/30`, `focus-visible:border-ring
//! focus-visible:ring-[3px] focus-visible:ring-ring/50`, and
//! `aria-invalid:border-destructive aria-invalid:ring-destructive/20
//! dark:aria-invalid:ring-destructive/40`, over Tailwind's preflight for
//! form controls (`font: inherit; color: inherit; border-radius: 0;
//! background-color: transparent`). Div's literals have no `inherit`; the
//! text color is set from the theme, which is what `inherit` gives on a
//! page whose text is `--foreground`.
//!
//! As for [`crate::Input`], `md:text-sm` is always applied (Div has no
//! media queries for inline styles) and `aria-invalid` is a prop. The
//! border color and shadow, which `:focus-visible` and `aria-invalid`
//! change, are style rules on a state class ([`crate::states`]).
//!
//! Not built:
//!
//! - `field-sizing-content`: Div has no `field-sizing` property, so the
//!   textarea keeps the height of its `rows` (two by default) and does not
//!   grow with its text. With `min-h-16` the two agree until the text needs
//!   more than two lines.
//! - The default value is given as the `value` attribute, which is where
//!   Div reads a textarea's default value; HTML takes it from the element's
//!   text content.

use div::prelude::*;
use div::typed_style::{Declaration, PseudoStyleTarget, Style, StyleProperty, StyleValue};

use crate::css::{black_shadow, element, set, set_border, set_color, set_transition, with_opacity};
use crate::current_theme;
use crate::states::{ring, theme_name, translucent, StateRules, When};

/// A shadcn/ui textarea. `placeholder` is shown while it is empty;
/// `default_value` is its initial text; `rows` sets the `rows` attribute
/// (HTML's default is 2). `invalid` sets `aria-invalid="true"`, which
/// shadcn styles with the destructive color.
///
/// For a form: `name` is the name the value is sent under, or the name of the
/// [`Field`](crate::Field) around it; `required` and `min_length` are
/// checked when the form is submitted; `id` lets a `<label for>` name it.
#[allow(non_snake_case)]
#[component]
pub fn Textarea(
    #[prop(optional, into)] placeholder: Option<&'static str>,
    #[prop(optional, into)] default_value: Option<&'static str>,
    #[prop(optional, into)] rows: Option<u32>,
    #[prop(optional)] disabled: bool,
    #[prop(optional)] invalid: bool,
    #[prop(optional, into)] id: String,
    #[prop(optional, into)] name: String,
    #[prop(optional)] required: bool,
    #[prop(optional, into)] min_length: Option<u32>,
) -> ViewNode {
    let theme = current_theme();
    // `rounded-md`: calc(var(--radius) * 0.8).
    let radius = format!("{}px", theme.radius * 0.8);
    let textarea = element(
        "textarea",
        "textarea",
        &[
            ("display", "flex"),
            // `min-h-16`
            ("min-height", "64px"),
            ("width", "100%"),
            ("border-radius", &radius),
            ("padding", "8px 12px"),
            // `md:text-sm`: 0.875rem with line-height calc(1.25 / 0.875).
            ("font-size", "14px"),
            ("line-height", "calc(1.25 / 0.875)"),
            ("outline-style", "none"),
        ],
    );
    // Chromium drops a textarea's native look once the author styles its
    // background or border; Div is told explicitly.
    textarea
        .set_native_appearance(false)
        .expect("authored textarea appearance");
    let name = Some(name)
        .filter(|name| !name.is_empty())
        .or_else(crate::form::field_name);
    let min_length = min_length.map(|length| length.to_string());
    let rows = rows.map(|rows| rows.to_string());
    for (name, value) in [
        ("placeholder", placeholder),
        ("value", default_value),
        ("rows", rows.as_deref()),
        ("disabled", disabled.then_some("")),
        ("id", Some(id.as_str()).filter(|id| !id.is_empty())),
        ("name", name.as_deref()),
        ("required", required.then_some("")),
        ("minlength", min_length.as_deref()),
    ] {
        if let Some(value) = value {
            textarea
                .set_attribute(name, value)
                .unwrap_or_else(|error| panic!("set {name}: {error}"));
        }
    }
    set_color(&textarea, "color", theme.foreground);
    // `bg-transparent`, and `dark:bg-input/30`.
    let background = if theme.dark {
        with_opacity(theme.input, 30)
    } else {
        "transparent".to_owned()
    };
    set_color(&textarea, "background-color", background);
    set_border(&textarea, "1");
    if disabled {
        // `disabled:cursor-not-allowed disabled:opacity-50`: the prop is
        // the only source of `disabled`, so the values are set with it.
        set(&textarea, &[("cursor", "not-allowed"), ("opacity", "0.5")]);
    }

    // `placeholder:text-muted-foreground`
    let placeholder_style: Style = [Declaration {
        property: StyleProperty::Color,
        value: StyleValue::Color(theme.muted_foreground.color()),
    }]
    .into_iter()
    .collect();
    textarea
        .set_pseudo_style(PseudoStyleTarget::Placeholder, &placeholder_style)
        .expect("set the placeholder style");

    // `border-input` and `shadow-xs`, then the `focus-visible:` border and
    // ring, then `aria-invalid:border-destructive
    // aria-invalid:ring-destructive/20` (`dark:` /40), in Tailwind's order:
    // an invalid textarea keeps its destructive border and ring color while
    // focused. A textarea matches `:focus-visible` whenever it has focus.
    let shadow = black_shadow(0.0, 1.0, 2.0, 0.0, 0.05);
    let invalid_ring = translucent(theme.destructive, if theme.dark { 0.4 } else { 0.2 });
    let invalid_state = When::Attribute("aria-invalid", "true");
    StateRules::default()
        .rule(&[], |rule| {
            rule.border_color(theme.input).shadow(vec![shadow.clone()])
        })
        .rule(&[When::FocusVisible], |rule| {
            rule.border_color(theme.ring)
                .shadow(vec![ring(translucent(theme.ring, 0.5)), shadow.clone()])
        })
        .rule(&[invalid_state], |rule| {
            rule.border_color(theme.destructive)
        })
        .rule(&[invalid_state, When::FocusVisible], |rule| {
            rule.shadow(vec![ring(invalid_ring), shadow.clone()])
        })
        .apply(&textarea, &format!("div-textarea-{}", theme_name(theme)));
    set_transition(&textarea, "color, box-shadow");

    crate::form::connect(&textarea, None, invalid);
    ViewNode::Element(textarea)
}

#[cfg(test)]
mod tests {
    use div::prelude::*;
    use div::typed_style::StyleColor;
    use div::{KeyEventType, Modifiers};

    use crate::primitives::Key;
    use crate::states::{settle, translucent};
    use crate::{with_theme, Textarea, TextareaProps, Theme};

    fn page(theme: Theme, disabled: bool, invalid: bool) -> (Document, Element) {
        let document = Document::new(800, 600).unwrap();
        with_document(&document, || {
            let view = with_theme(theme, || {
                view! {
                    <div style:font-family="Geist">
                        <Textarea
                            placeholder={Some("Type your message here.")}
                            default_value={Some("Hello")}
                            rows={None}
                            disabled={disabled}
                            invalid={invalid}
                        />
                    </div>
                }
            });
            mount_view(&document.body(), view);
        });
        document.update_all().unwrap();
        let textarea = document
            .body()
            .first_child()
            .unwrap()
            .and_then(|wrapper| wrapper.first_child().unwrap())
            .expect("the textarea");
        (document, textarea)
    }

    fn press_tab(document: &Document) {
        let key = Key::from_text("Tab").unwrap();
        let (code, text) = (key.code(), key.text());
        document
            .dispatch_key_input(KeyEventType::Down, code, text, text, Modifiers::NONE)
            .unwrap();
        document
            .dispatch_key_input(KeyEventType::Up, code, text, None, Modifiers::NONE)
            .unwrap();
        settle(document);
    }

    fn is_focused(document: &Document, element: &Element) -> bool {
        document
            .focused_element()
            .unwrap()
            .is_some_and(|focused| focused.is_same_node(element).unwrap())
    }

    #[test]
    fn a_textarea_rests_with_its_value_and_min_height() {
        let (_document, textarea) = page(Theme::LIGHT, false, false);
        assert_eq!(textarea.control_value().unwrap().as_deref(), Some("Hello"));
        let style = textarea.computed_style().unwrap();
        assert_eq!(
            style.border_top_color,
            StyleColor::Resolved(Theme::LIGHT.input.color())
        );
        assert_eq!(style.box_shadow.len(), 1, "shadow-xs only");
        let rect = textarea.bounding_rect().unwrap().expect("a box");
        // `min-h-16` over two rows of 20px, 8px padding and 1px borders.
        assert_eq!(rect.height, 64.0);
        // Preflight's `font: inherit`: the page's family, not a UA default.
        let parent = textarea.parent().unwrap().expect("the wrapper");
        assert_eq!(
            style.font_family,
            parent.computed_style().unwrap().font_family
        );
    }

    #[test]
    fn keyboard_focus_rings_a_textarea() {
        let (document, textarea) = page(Theme::LIGHT, false, false);
        press_tab(&document);
        assert!(is_focused(&document, &textarea));
        let style = textarea.computed_style().unwrap();
        assert_eq!(
            style.border_top_color,
            StyleColor::Resolved(Theme::LIGHT.ring.color())
        );
        assert_eq!(style.box_shadow.len(), 2);
        assert_eq!(
            style.box_shadow[0].color,
            translucent(Theme::LIGHT.ring, 0.5)
        );
        textarea.blur().unwrap();
        settle(&document);
        assert_eq!(textarea.computed_style().unwrap().box_shadow.len(), 1);
    }

    #[test]
    fn an_invalid_textarea_has_the_destructive_border_and_ring() {
        let (document, textarea) = page(Theme::DARK, false, true);
        let destructive = StyleColor::Resolved(Theme::DARK.destructive.color());
        assert_eq!(
            textarea.computed_style().unwrap().border_top_color,
            destructive
        );
        press_tab(&document);
        assert!(is_focused(&document, &textarea));
        let style = textarea.computed_style().unwrap();
        assert_eq!(style.border_top_color, destructive);
        assert_eq!(
            style.box_shadow[0].color,
            translucent(Theme::DARK.destructive, 0.4)
        );
    }

    #[test]
    fn a_disabled_textarea_is_faded_and_skipped_by_tab() {
        let (document, textarea) = page(Theme::LIGHT, true, false);
        let style = textarea.computed_style().unwrap();
        assert_eq!(style.opacity, 0.5);
        press_tab(&document);
        assert!(!is_focused(&document, &textarea));
    }
}
