//! Interactive states: shadcn's `hover:`, `focus-visible:` and
//! `data-[state=active]:` classes as real style rules.
//!
//! Components set most declarations inline (see [`crate::css`]), but an
//! inline declaration outranks every style rule, so a `:hover` rule could
//! never change it. A component therefore gives the properties its states
//! change to a class instead: [`StateRules`] holds the class's base
//! declarations and one rule per state, in the order Tailwind emits them,
//! and [`StateRules::apply`] adds the class to the element and adopts the
//! rules into the element's document, once per document. The class name
//! names everything that changes the rules (component, variant, and the
//! theme of a component built with [`with_theme`](crate::with_theme)), so
//! two elements with the same class always share the same rules.
//!
//! The selectors are the ones the browser matches for shadcn's classes:
//! `:hover`, `:focus-visible` and attribute selectors, which Div evaluates
//! as Chromium does; nothing here tracks pointers or focus itself.

use std::cell::RefCell;
use std::collections::HashSet;

use div::typed_style::selector::{
    AttributeMatcher, AttributeSelector, Combinator, Compound, PseudoClass, PseudoElement,
    RelativeSelector, Selector, SelectorList, SimpleSelector,
};
use div::typed_style::stylesheet::{CascadeOrigin, StyleRule, StyleSheet};
use div::typed_style::{expand_declaration, parse_literal, Declaration, StyleProperty};
use div::{current_document, Element, Style, WeakElement};

use crate::theme::Look;

/// One condition of a state rule, beyond the element's class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum When {
    /// `:hover`
    Hover,
    /// `:focus-visible`
    FocusVisible,
    /// `:focus`
    Focus,
    /// `:disabled`: the control's own `disabled`, or a disabled fieldset's.
    Disabled,
    /// `[name="value"]`
    Attribute(&'static str, &'static str),
    /// `[name]`
    Present(&'static str),
    /// `:last-child`
    LastChild,
    /// `:has([name="value"])`: a descendant has the attribute.
    HasAttribute(&'static str, &'static str),
    /// `:has(> tag)`: a child has the tag.
    HasChild(&'static str),
    /// Tailwind's `dark:` variant as shadcn defines it: `:is(.dark *)`, the
    /// element is inside one with the class `dark`. In a component built
    /// with [`with_theme`](crate::with_theme), whether that theme is dark.
    Dark,
}

/// The element a rule styles, relative to the element with the class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    /// The element itself: `.class`.
    Itself,
    /// Its descendants with a tag (`"*"` for any): `.class tag`, Tailwind's
    /// `[&_tag]:` variant.
    Descendant(&'static str),
    /// Its children with a tag (`"*"` for any): `.class > tag`, Tailwind's
    /// `[&>tag]:` variant.
    Child(&'static str),
    /// Its descendants with a tag while the element itself meets the
    /// rule's conditions: `.class[state] tag`, as Tailwind's `group-data-*`
    /// variants. (With the other targets the conditions are the target's.)
    DescendantWhile(&'static str),
    /// Its descendant icons that have no size class of their own:
    /// `.class svg:not([class*="size-"])`.
    UnsizedIcon,
    /// Its `::placeholder`.
    Placeholder,
    /// Its `::selection`.
    Selection,
}

/// The declarations of one rule.
#[derive(Debug, Clone, Default)]
pub(crate) struct Rule(Vec<Declaration>);

impl Rule {
    /// `name: value`, as CSS text.
    pub(crate) fn set(mut self, name: &str, value: impl AsRef<str>) -> Self {
        self.0.extend(declarations(name, value.as_ref()));
        self
    }

    /// `border-color: color` on all four sides.
    pub(crate) fn border_color(self, color: impl AsRef<str>) -> Self {
        ["top", "right", "bottom", "left"]
            .iter()
            .fold(self, |rule, side| {
                rule.set(&format!("border-{side}-color"), color.as_ref())
            })
    }

    /// `box-shadow` with `layers`, the first drawn on top.
    pub(crate) fn shadow(self, layers: Vec<String>) -> Self {
        self.set("box-shadow", crate::css::box_shadow(&layers))
    }
}

/// A class's base declarations and its state rules.
#[derive(Debug, Clone, Default)]
pub(crate) struct StateRules {
    rules: Vec<(Target, Vec<When>, Rule)>,
}

impl StateRules {
    /// A rule that applies while every condition in `conditions` holds;
    /// with none, the base values of the properties the states change.
    /// Rules apply in the order they are added, as Tailwind's variants do
    /// in its generated sheet; a rule with more conditions is more
    /// specific and wins over one with fewer.
    pub(crate) fn rule(self, conditions: &[When], build: impl FnOnce(Rule) -> Rule) -> Self {
        self.rule_on(Target::Itself, conditions, build)
    }

    /// A rule for `target`, the element itself or its descendants or
    /// children, that applies while every condition in `conditions` holds
    /// for the target. Ordered as [`StateRules::rule`] is.
    pub(crate) fn rule_on(
        mut self,
        target: Target,
        conditions: &[When],
        build: impl FnOnce(Rule) -> Rule,
    ) -> Self {
        self.rules
            .push((target, conditions.to_vec(), build(Rule::default())));
        self
    }

    /// Give `element` the class `class`, and adopt this class's rules into
    /// the element's document unless it already has them.
    ///
    /// # Panics
    ///
    /// If the class name is not a single class token, or the document
    /// refuses the sheet.
    pub(crate) fn apply(&self, element: &Element, class: &str) {
        assert!(
            !class.is_empty()
                && class
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-'),
            "state class `{class}` is not a plain class token"
        );
        element.add_class(class).expect("add the state class");
        // Components build in the current document (`crate::css::element`).
        let document = current_document();
        if !ADOPTED.with(|adopted| {
            adopted
                .borrow_mut()
                .insert(&document.document_element(), class)
        }) {
            return;
        }
        let mut sheet = StyleSheet::new(CascadeOrigin::Author);
        let pinned = Look::current().is_dark();
        for (target, conditions, Rule(declarations)) in &self.rules {
            let dark = conditions.contains(&When::Dark);
            if dark && pinned == Some(false) {
                continue;
            }
            let class_selector = SimpleSelector::Class(class.to_owned());
            let (mut simple, mut ancestors) = match *target {
                Target::Itself | Target::Placeholder | Target::Selection => {
                    (vec![class_selector], Vec::new())
                }
                Target::UnsizedIcon => (
                    vec![tag_selector("svg"), without_size_class()],
                    vec![(
                        Combinator::Descendant,
                        Compound {
                            simple: vec![class_selector],
                        },
                    )],
                ),
                Target::Descendant(tag) => (
                    vec![tag_selector(tag)],
                    vec![(
                        Combinator::Descendant,
                        Compound {
                            simple: vec![class_selector],
                        },
                    )],
                ),
                Target::Child(tag) => (
                    vec![tag_selector(tag)],
                    vec![(
                        Combinator::Child,
                        Compound {
                            simple: vec![class_selector],
                        },
                    )],
                ),
                Target::DescendantWhile(tag) => (
                    vec![tag_selector(tag)],
                    vec![(
                        Combinator::Descendant,
                        Compound {
                            simple: vec![class_selector],
                        },
                    )],
                ),
            };
            if dark && pinned == Some(true) {
                // Always met; the class once more keeps the specificity that
                // `:is(.dark *)` gives the rule.
                let class_compound = match ancestors.first_mut() {
                    Some((_, ancestor)) => &mut ancestor.simple,
                    None => &mut simple,
                };
                class_compound.push(SimpleSelector::Class(class.to_owned()));
            }
            let conditions = conditions
                .iter()
                .filter(|condition| pinned.is_none() || **condition != When::Dark);
            let conditions = conditions.map(|condition| match *condition {
                When::Dark => inside_dark(),
                When::Hover => SimpleSelector::PseudoClass(PseudoClass::Hover),
                When::FocusVisible => SimpleSelector::PseudoClass(PseudoClass::FocusVisible),
                When::Focus => SimpleSelector::PseudoClass(PseudoClass::Focus),
                When::Disabled => SimpleSelector::PseudoClass(PseudoClass::Disabled),
                When::Present(name) => SimpleSelector::Attribute(AttributeSelector {
                    name: name.to_owned(),
                    matcher: AttributeMatcher::Present,
                    case_insensitive: false,
                }),
                When::Attribute(name, value) => attribute(name, value),
                When::LastChild => SimpleSelector::PseudoClass(PseudoClass::LastChild),
                When::HasAttribute(name, value) => {
                    has(Combinator::Descendant, attribute(name, value))
                }
                When::HasChild(tag) => has(Combinator::Child, tag_selector(tag)),
            });
            match *target {
                Target::DescendantWhile(_) => ancestors[0].1.simple.extend(conditions),
                _ => simple.extend(conditions),
            }
            let selector = Selector {
                subject: Compound { simple },
                ancestors,
                pseudo_element: match *target {
                    Target::Placeholder => Some(PseudoElement::Placeholder),
                    Target::Selection => Some(PseudoElement::Selection),
                    _ => None,
                },
            };
            let style = declarations
                .iter()
                .cloned()
                .fold(Style::default(), Style::with_declaration);
            sheet.push(StyleRule::new(vec![selector], style));
        }
        document
            .adopt_stylesheet(&sheet)
            .unwrap_or_else(|error| panic!("adopt the `{class}` state rules: {error}"));
    }
}

/// A type selector, or `*` for the universal selector.
fn tag_selector(tag: &str) -> SimpleSelector {
    if tag == "*" {
        SimpleSelector::Universal
    } else {
        SimpleSelector::Tag(tag.to_owned())
    }
}

/// `:has(<combinator> <simple>)`.
fn has(combinator: Combinator, simple: SimpleSelector) -> SimpleSelector {
    SimpleSelector::PseudoClass(PseudoClass::Has(vec![RelativeSelector {
        combinator,
        selector: alone(simple),
    }]))
}

/// `:is(.dark *)`.
fn inside_dark() -> SimpleSelector {
    SimpleSelector::PseudoClass(PseudoClass::Is(SelectorList::new(vec![Selector {
        ancestors: vec![(
            Combinator::Descendant,
            Compound {
                simple: vec![SimpleSelector::Class("dark".to_owned())],
            },
        )],
        ..alone(SimpleSelector::Universal)
    }])))
}

/// `:not([class*="size-"])`.
fn without_size_class() -> SimpleSelector {
    let sized = alone(SimpleSelector::Attribute(AttributeSelector {
        name: "class".to_owned(),
        matcher: AttributeMatcher::Substring("size-".to_owned()),
        case_insensitive: false,
    }));
    SimpleSelector::PseudoClass(PseudoClass::Not(SelectorList::new(vec![sized])))
}

/// A selector of one simple selector.
fn alone(simple: SimpleSelector) -> Selector {
    Selector {
        subject: Compound {
            simple: vec![simple],
        },
        ancestors: Vec::new(),
        pseudo_element: None,
    }
}

/// `[name="value"]`, matched case-sensitively.
fn attribute(name: &str, value: &str) -> SimpleSelector {
    SimpleSelector::Attribute(AttributeSelector {
        name: name.to_owned(),
        matcher: AttributeMatcher::Exact(value.to_owned()),
        case_insensitive: false,
    })
}

/// The class-name part for a look: `page` for components that take their
/// colors from the page. For one built with [`with_theme`](crate::with_theme)
/// `light` or `dark` for the built-in themes, and for any other theme that
/// word and a hash of all its tokens, because a class's rules are adopted
/// once and hold the theme's colors.
pub(crate) fn theme_name(look: Look) -> String {
    use std::hash::{Hash, Hasher};
    let Some(theme) = look.theme() else {
        return "page".to_owned();
    };
    let base = if theme.dark { "dark" } else { "light" };
    if theme == crate::Theme::LIGHT || theme == crate::Theme::DARK {
        return base.to_owned();
    }
    // `DefaultHasher::new` has fixed keys, so a theme names the same class
    // every time.
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    format!("{theme:?}").hash(&mut hasher);
    format!("{base}-{:016x}", hasher.finish())
}

/// `ring-[3px]` in `color`: `0 0 0 3px`, drawn over the element's own
/// shadow (Tailwind's `box-shadow` puts the ring before `--tw-shadow`).
pub(crate) fn ring(color: impl AsRef<str>) -> String {
    ring_of(color, 3.0)
}

/// `ring-<spread>` in `color`: `0 0 0 <spread>px`. With
/// `ring-offset-<width>`, the offset is a ring of the offset color drawn
/// first: `ring-2 ring-offset-2` is a 2px offset ring under a 4px one.
pub(crate) fn ring_of(color: impl AsRef<str>, spread: f32) -> String {
    format!("0px 0px 0px {spread}px {}", color.as_ref())
}

/// Whether a value has a `var()`: only the document can resolve it.
pub(crate) fn refers_to_variables(value: &str) -> bool {
    value.contains("var(")
}

/// `name: value` as typed declarations: one, or for a shorthand whose value
/// has a `var()` one for each of its longhands.
///
/// # Panics
///
/// If Div has no such property or the value does not parse.
pub(crate) fn declarations(name: &str, value: &str) -> Vec<Declaration> {
    if !refers_to_variables(value) {
        return vec![declaration(name, value)];
    }
    expand_declaration(name, value)
        .unwrap_or_else(|| panic!("Div has no CSS property `{name}`"))
        .unwrap_or_else(|error| panic!("`{name}: {value}` does not parse: {error}"))
        .into_iter()
        .map(|(property, value)| Declaration { property, value })
        .collect()
}

/// `name: value` as a typed declaration.
///
/// # Panics
///
/// If Div has no such property or the value does not parse.
pub(crate) fn declaration(name: &str, value: &str) -> Declaration {
    let property = StyleProperty::from_css_name(name)
        .unwrap_or_else(|| panic!("Div has no CSS property `{name}`"));
    let value = parse_literal(property, value)
        .unwrap_or_else(|error| panic!("`{name}: {value}` does not parse: {error}"));
    Declaration { property, value }
}

/// The classes whose rules each document has adopted, keyed by the
/// document's root element (a document has no identity of its own here).
#[derive(Default)]
struct Adopted(Vec<(WeakElement, HashSet<String>)>);

impl Adopted {
    /// Record that `root`'s document adopts `class`; false if it already
    /// had.
    fn insert(&mut self, root: &Element, class: &str) -> bool {
        self.0.retain(|(known, _)| known.upgrade().is_some());
        let entry = self.0.iter_mut().find(|(known, _)| {
            known
                .upgrade()
                .is_some_and(|known| known.is_same_node(root).unwrap_or(false))
        });
        match entry {
            Some((_, classes)) => classes.insert(class.to_owned()),
            None => {
                self.0
                    .push((root.downgrade(), HashSet::from([class.to_owned()])));
                true
            }
        }
    }
}

/// Adopt `sheet` into the current document unless it already has it. `name`
/// stands for the sheet, as a state class does for its rules.
pub(crate) fn adopt_once(name: &str, sheet: &StyleSheet) {
    let document = current_document();
    let root = document.document_element();
    if ADOPTED.with(|adopted| adopted.borrow_mut().insert(&root, name)) {
        document
            .adopt_stylesheet(sheet)
            .expect("adopt the component's sheet");
    }
}

/// Update `document` and let the transitions this starts end, so that a test
/// reads the styles a change leads to.
#[cfg(test)]
pub(crate) fn settle(document: &div::Document) {
    document.update_all().unwrap();
    // Every transition of shadcn's takes 150 ms.
    document.advance_time_by(150.0).unwrap();
    document.update_all().unwrap();
}

/// The color Tailwind's opacity modifier gives a token, for tests: what
/// `color-mix(in oklab, <token> <fraction>, transparent)` computes to.
#[cfg(test)]
pub(crate) fn translucent(token: crate::Token, fraction: f32) -> div::prelude::Color {
    let mixed = crate::css::with_opacity(token, (fraction * 100.0).round() as u8);
    match parse_literal(StyleProperty::Color, &mixed) {
        Ok(div::StyleValue::Color(color)) => color,
        other => panic!("`{mixed}` is not a color: {other:?}"),
    }
}

thread_local! {
    static ADOPTED: RefCell<Adopted> = RefCell::default();
}

#[cfg(test)]
mod tests {
    use div::prelude::*;
    use div::typed_style::StyleColor;
    use div::{KeyEventType, Modifiers, MouseButton, MouseEventType};

    use super::*;
    use crate::primitives::{Key, TabsOptions, TabsState};
    use crate::{
        with_theme, Button, ButtonProps, ButtonSize, ButtonVariant, Input, InputProps, Tabs,
        TabsList, TabsListProps, TabsProps, TabsTrigger, TabsTriggerProps, Theme,
    };

    /// A document holding `build`'s view directly in its body, built with
    /// `theme`.
    fn page(theme: Theme, build: impl FnOnce() -> ViewNode) -> Document {
        let document = Document::new(800, 600).unwrap();
        with_document(&document, || {
            let view = with_theme(theme, build);
            mount_view(&document.body(), view);
        });
        document.update_all().unwrap();
        document
    }

    fn first(document: &Document) -> Element {
        document
            .body()
            .first_child()
            .unwrap()
            .expect("a first child")
    }

    fn press_tab(document: &Document) {
        let key = Key::from_text("Tab").unwrap();
        let (code, text) = (key.code(), key.text());
        let none = Modifiers::NONE;
        document
            .dispatch_key_input(KeyEventType::Down, code, text, text, none)
            .unwrap();
        document
            .dispatch_key_input(KeyEventType::Up, code, text, None, none)
            .unwrap();
        settle(document);
    }

    fn mouse(document: &Document, kinds: &[MouseEventType], x: f32, y: f32) {
        for kind in kinds {
            document
                .dispatch_mouse_event(*kind, x, y, MouseButton::Main, Modifiers::NONE)
                .unwrap();
        }
        settle(document);
    }

    fn center(element: &Element) -> (f32, f32) {
        let rect = element.bounding_rect().unwrap().expect("a box");
        (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
    }

    fn button(theme: Theme, variant: ButtonVariant) -> Document {
        page(theme, || {
            view! {
                <Button variant={variant} size={ButtonSize::Default} disabled={false}>
                    "Button"
                </Button>
            }
        })
    }

    fn background(element: &Element) -> Color {
        element.computed_style().unwrap().background_color
    }

    #[test]
    fn hovering_a_button_changes_its_background_until_the_pointer_leaves() {
        let document = button(Theme::LIGHT, ButtonVariant::Default);
        let button = first(&document);
        let resting = background(&button);
        assert_eq!(resting, Theme::LIGHT.primary.color());
        let (x, y) = center(&button);
        mouse(&document, &[MouseEventType::Move], x, y);
        let hovered = background(&button);
        // `hover:bg-primary/90`: the same color, 90% opaque.
        assert_ne!(hovered, resting);
        assert!((hovered.a - resting.a * 0.9).abs() < 1e-3, "{hovered:?}");
        mouse(&document, &[MouseEventType::Move], 790.0, 590.0);
        assert_eq!(background(&button), resting);
    }

    #[test]
    fn a_dark_destructive_button_keeps_its_background_on_hover() {
        // `dark:bg-destructive/60` follows `hover:bg-destructive/90` in
        // shadcn's sheet with the same specificity.
        let document = button(Theme::DARK, ButtonVariant::Destructive);
        let button = first(&document);
        let resting = background(&button);
        let (x, y) = center(&button);
        mouse(&document, &[MouseEventType::Move], x, y);
        assert_eq!(background(&button), resting);
    }

    #[test]
    fn hovering_a_link_button_underlines_it() {
        let document = button(Theme::LIGHT, ButtonVariant::Link);
        let button = first(&document);
        let underline = |button: &Element| button.computed_style().unwrap().text_decoration_line;
        let resting = underline(&button);
        let (x, y) = center(&button);
        mouse(&document, &[MouseEventType::Move], x, y);
        assert_ne!(underline(&button), resting);
    }

    #[test]
    fn keyboard_focus_rings_a_button_and_a_click_does_not() {
        let document = button(Theme::LIGHT, ButtonVariant::Outline);
        let button = first(&document);
        let style = |button: &Element| {
            let style = button.computed_style().unwrap();
            (style.box_shadow.len(), style.border_top_color)
        };
        let resting = style(&button);
        assert_eq!(resting.0, 1, "shadow-xs only");

        press_tab(&document);
        assert!(button
            .is_same_node(&document.focused_element().unwrap().unwrap())
            .unwrap());
        assert_eq!(
            style(&button),
            (2, StyleColor::Resolved(Theme::LIGHT.ring.color())),
            "the 3px ring over shadow-xs, and the ring border"
        );

        button.blur().unwrap();
        settle(&document);
        assert_eq!(style(&button), resting);
        let (x, y) = center(&button);
        mouse(
            &document,
            &[
                MouseEventType::Move,
                MouseEventType::Down,
                MouseEventType::Up,
            ],
            x,
            y,
        );
        assert!(button
            .is_same_node(&document.focused_element().unwrap().unwrap())
            .unwrap());
        assert_eq!(style(&button).0, 1, "a click does not match :focus-visible");
    }

    #[test]
    fn a_focused_invalid_input_keeps_the_destructive_border_and_ring() {
        let document = page(Theme::LIGHT, || {
            view! {
                <Input
                    input_type={"email"}
                    placeholder={None}
                    default_value={None}
                    disabled={false}
                    invalid={true}
                />
            }
        });
        let input = first(&document);
        let destructive = StyleColor::Resolved(Theme::LIGHT.destructive.color());
        assert_eq!(
            input.computed_style().unwrap().border_top_color,
            destructive
        );
        // A text field matches `:focus-visible` however it gets focus.
        let (x, y) = center(&input);
        mouse(
            &document,
            &[
                MouseEventType::Move,
                MouseEventType::Down,
                MouseEventType::Up,
            ],
            x,
            y,
        );
        let style = input.computed_style().unwrap();
        assert_eq!(style.border_top_color, destructive);
        assert_eq!(style.box_shadow.len(), 2);
        assert_eq!(
            style.box_shadow[0].color,
            translucent(Theme::LIGHT.destructive, 0.2)
        );
    }

    #[test]
    fn tabs_triggers_take_the_active_and_hover_styles() {
        let document = page(Theme::LIGHT, || {
            let state = TabsState::new(TabsOptions {
                default_value: Some("one".into()),
                ..TabsOptions::default()
            });
            view! {
                <Tabs state={state}>
                    <TabsList>
                        <TabsTrigger value={"one"} disabled={false}>"One"</TabsTrigger>
                        <TabsTrigger value={"two"} disabled={false}>"Two"</TabsTrigger>
                    </TabsList>
                </Tabs>
            }
        });
        let list = first(&document).first_child().unwrap().unwrap();
        let active = list.first_child().unwrap().unwrap();
        let inactive = active.next_sibling().unwrap().unwrap();
        let foreground = Theme::LIGHT.foreground.color();
        assert_eq!(background(&active), Theme::LIGHT.background.color());
        assert_eq!(active.computed_style().unwrap().color, foreground);
        assert_eq!(active.computed_style().unwrap().box_shadow.len(), 2);
        assert_eq!(background(&inactive).a, 0.0);
        assert_ne!(inactive.computed_style().unwrap().color, foreground);

        let (x, y) = center(&inactive);
        mouse(&document, &[MouseEventType::Move], x, y);
        assert_eq!(inactive.computed_style().unwrap().color, foreground);

        // Selecting the other tab moves the active styles with `data-state`.
        mouse(&document, &[MouseEventType::Down, MouseEventType::Up], x, y);
        assert_eq!(background(&inactive), Theme::LIGHT.background.color());
        assert_eq!(background(&active).a, 0.0);
    }

    #[test]
    fn each_document_adopts_a_class_once() {
        let first_document = Document::new(64, 64).unwrap();
        let second_document = Document::new(64, 64).unwrap();
        let mut adopted = Adopted::default();
        let root = first_document.document_element();
        assert!(adopted.insert(&root, "div-a"));
        assert!(!adopted.insert(&root, "div-a"));
        assert!(adopted.insert(&root, "div-b"));
        assert!(adopted.insert(&second_document.document_element(), "div-a"));
    }

    /// Two themes with the same `dark` flag keep their own colors: a blue
    /// primary paints a default Button blue in a document that already has
    /// a Theme::LIGHT button.
    #[test]
    fn a_custom_theme_gets_its_own_rules() {
        let blue = Theme {
            primary: crate::Token("rgb(37, 99, 235)"),
            ..Theme::LIGHT
        };
        let document = Document::new(800, 600).unwrap();
        let button = |theme: Theme| {
            with_document(&document, || {
                let view = with_theme(theme, || {
                    view! {
                        <Button variant={ButtonVariant::Default} size={ButtonSize::Default} disabled={false}>
                            "Save"
                        </Button>
                    }
                });
                let ViewNode::Element(element) = view else {
                    panic!("a button");
                };
                document.body().append_child(&element).unwrap();
                element
            })
        };
        let plain = button(Theme::LIGHT);
        let custom = button(blue);
        document.update_all().unwrap();
        assert_eq!(
            plain.computed_style().unwrap().background_color,
            Theme::LIGHT.primary.color()
        );
        assert_eq!(
            custom.computed_style().unwrap().background_color,
            Color::from_rgba8(37, 99, 235, 255)
        );
        assert_eq!(theme_name(Look::pinned(Theme::LIGHT)), "light");
        assert_eq!(theme_name(Look::pinned(Theme::DARK)), "dark");
        assert!(theme_name(Look::pinned(blue)).starts_with("light-"));
    }
}
