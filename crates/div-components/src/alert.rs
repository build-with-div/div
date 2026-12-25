//! Alert: shadcn/ui `alert.tsx`, a `role="alert"` grid with a title and a
//! description.
//!
//! `Alert`: `relative grid w-full grid-cols-[0_1fr] items-start gap-y-0.5
//! rounded-lg border px-4 py-3 text-sm`, plus `bg-card
//! text-card-foreground` (default) or `bg-card text-destructive
//! *:data-[slot=alert-description]:text-destructive/90` (destructive).
//! `AlertTitle`: `col-start-2 line-clamp-1 min-h-4 font-medium
//! tracking-tight`. `AlertDescription`: `col-start-2 grid
//! justify-items-start gap-1 text-sm text-muted-foreground
//! [&_p]:leading-relaxed`.
//!
//! The `*:` and `[&_p]` classes depend only on the parts, so the parent
//! sets the values on them after mounting them instead of matching
//! selectors; children added later are not restyled.
//!
//! An `svg` child (a [`crate::LucideIcon`]) gets shadcn's icon column:
//! `16px 1fr` with a 12px gap, the icon 16px square, 2px down, in the
//! alert's color. Not built: the title's `line-clamp-1` clamp (Div's typed styles have no
//! `-webkit-line-clamp`), so a long title wraps instead of ending in an
//! ellipsis, though it keeps `overflow: hidden`; `tracking-tight` is set as
//! the pixels it computes to at the alert's 14px, so a title given another
//! font size keeps -0.35px.

use div::prelude::*;

use crate::css::{element, set, set_border, set_border_color, set_color, with_opacity};
use crate::current_theme;

/// `variant` in shadcn's `alertVariants`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AlertVariant {
    /// `bg-card text-card-foreground`
    #[default]
    Default,
    /// `bg-card text-destructive`, with the description in
    /// `text-destructive/90`.
    Destructive,
}

/// The `data-slot` of an alert's description.
const DESCRIPTION_SLOT: &str = "alert-description";

/// `text-sm`: 0.875rem with line-height calc(1.25 / 0.875).
const TEXT_SM: &[(&str, &str)] = &[("font-size", "14px"), ("line-height", "calc(1.25 / 0.875)")];

fn mount(parent: &Element, children: Vec<ViewNode>) {
    for child in children {
        mount_view(parent, child);
    }
}

/// The element children of `parent`, in order.
fn element_children(parent: &Element) -> Vec<Element> {
    let mut children = Vec::new();
    let mut child = parent.first_child().expect("first child");
    while let Some(node) = child {
        if node.local_name().expect("local name").is_some() {
            children.push(node.clone());
        }
        child = node.next_sibling().expect("next sibling");
    }
    children
}

/// The `<p>` descendants of `root`, in tree order.
fn paragraphs(root: &Element) -> Vec<Element> {
    let mut found = Vec::new();
    for child in element_children(root) {
        if child.local_name().expect("local name").as_deref() == Some("p") {
            found.push(child.clone());
        }
        found.extend(paragraphs(&child));
    }
    found
}

/// A callout holding an [`AlertTitle`] and an [`AlertDescription`],
/// announced to assistive technology as an alert.
#[allow(non_snake_case)]
#[component]
pub fn Alert(
    #[prop(default = AlertVariant::Default)] variant: AlertVariant,
    children: Vec<ViewNode>,
) -> ViewNode {
    let theme = current_theme();
    let radius = format!("{}px", theme.radius);
    let alert = element(
        "div",
        "alert",
        &[
            ("position", "relative"),
            ("display", "grid"),
            ("width", "100%"),
            ("grid-template-columns", "0 1fr"),
            ("align-items", "start"),
            ("row-gap", "2px"),
            ("border-radius", &radius),
            ("padding", "12px 16px"),
        ],
    );
    set(&alert, TEXT_SM);
    alert.set_attribute("role", "alert").expect("set role");
    set_border(&alert, "1");
    set_border_color(&alert, theme.border);
    set_color(&alert, "background-color", theme.card);
    match variant {
        AlertVariant::Default => set_color(&alert, "color", theme.card_foreground),
        AlertVariant::Destructive => set_color(&alert, "color", theme.destructive),
    }
    mount(&alert, children);
    // `has-[>svg]:grid-cols-[calc(var(--spacing)*4)_1fr] has-[>svg]:gap-x-3
    // [&>svg]:size-4 [&>svg]:translate-y-0.5 [&>svg]:text-current`, set on
    // the parts as the `*:` class below is.
    let icons = element_children(&alert)
        .into_iter()
        .filter(|child| child.local_name().expect("local name").as_deref() == Some("svg"))
        .collect::<Vec<_>>();
    if !icons.is_empty() {
        set(
            &alert,
            &[
                ("grid-template-columns", "16px 1fr"),
                ("column-gap", "12px"),
            ],
        );
        for icon in icons {
            set(
                &icon,
                &[
                    ("width", "16px"),
                    ("height", "16px"),
                    ("transform", "translateY(2px)"),
                    ("color", "currentcolor"),
                ],
            );
        }
    }
    if variant == AlertVariant::Destructive {
        // `*:data-[slot=alert-description]:text-destructive/90` outranks the
        // description's own `text-muted-foreground`.
        for child in element_children(&alert) {
            if child
                .get_attribute("data-slot")
                .expect("data-slot")
                .as_deref()
                == Some(DESCRIPTION_SLOT)
            {
                set_color(&child, "color", with_opacity(theme.destructive, 90));
            }
        }
    }
    ViewNode::Element(alert)
}

/// The alert's one-line heading.
#[allow(non_snake_case)]
#[component]
pub fn AlertTitle(children: Vec<ViewNode>) -> ViewNode {
    let title = element(
        "div",
        "alert-title",
        &[
            ("grid-column", "2"),
            ("overflow", "hidden"),
            ("min-height", "16px"),
            ("font-weight", "500"),
        ],
    );
    // `tracking-tight`: --tracking-tight, -0.025em, which computes to
    // -0.35px at the alert's 14px. Div's `letter-spacing` takes pixels as
    // a typed value and has no literal for it.
    title
        .set_letter_spacing(-0.025 * 14.0)
        .expect("set letter-spacing");
    mount(&title, children);
    ViewNode::Element(title)
}

/// The alert's body text; its paragraphs get `leading-relaxed`.
#[allow(non_snake_case)]
#[component]
pub fn AlertDescription(children: Vec<ViewNode>) -> ViewNode {
    let theme = current_theme();
    let description = element(
        "div",
        DESCRIPTION_SLOT,
        &[
            ("grid-column", "2"),
            ("display", "grid"),
            ("justify-items", "start"),
            ("gap", "4px"),
        ],
    );
    set(&description, TEXT_SM);
    set_color(&description, "color", theme.muted_foreground);
    mount(&description, children);
    // `[&_p]:leading-relaxed`: --leading-relaxed, 1.625.
    for paragraph in paragraphs(&description) {
        set(&paragraph, &[("line-height", "1.625")]);
    }
    ViewNode::Element(description)
}

#[cfg(test)]
mod tests {
    use div::{with_document, Document};

    use super::*;
    use crate::{with_theme, Theme};

    fn page(theme: Theme, variant: AlertVariant) -> Document {
        let document = Document::new(500, 300).unwrap();
        with_document(&document, || {
            let view = with_theme(theme, || {
                view! {
                    <div style:width="400px">
                        <Alert variant={variant}>
                            <AlertTitle>"Heads up!"</AlertTitle>
                            <AlertDescription>
                                <p>"Use the cli."</p>
                            </AlertDescription>
                        </Alert>
                    </div>
                }
            });
            mount_view(&document.body(), view);
        });
        document.update_all().unwrap();
        document
    }

    fn parts(document: &Document) -> (Element, Element, Element) {
        let alert = element_children(&element_children(&document.body())[0])[0].clone();
        let children = element_children(&alert);
        (alert, children[0].clone(), children[1].clone())
    }

    fn rect(element: &Element) -> (f32, f32, f32, f32) {
        let rect = element.bounding_rect().unwrap().expect("a box");
        (rect.x, rect.y, rect.width, rect.height)
    }

    #[test]
    fn an_alert_has_the_alert_role_and_slots() {
        let document = page(Theme::LIGHT, AlertVariant::Default);
        let (alert, title, description) = parts(&document);
        let attribute = |element: &Element, name: &str| element.get_attribute(name).unwrap();
        assert_eq!(attribute(&alert, "role").as_deref(), Some("alert"));
        assert_eq!(attribute(&alert, "data-slot").as_deref(), Some("alert"));
        assert_eq!(
            attribute(&title, "data-slot").as_deref(),
            Some("alert-title")
        );
        assert_eq!(
            attribute(&description, "data-slot").as_deref(),
            Some("alert-description")
        );
    }

    #[test]
    fn title_and_description_fill_the_second_column_of_a_0_1fr_grid() {
        let document = page(Theme::LIGHT, AlertVariant::Default);
        let (alert, title, description) = parts(&document);
        let (x, y, width, _) = rect(&alert);
        assert_eq!(width, 400.0, "w-full");
        // The first column is 0 wide and there is no column gap, so the
        // second starts at the content edge: 1px border and px-4.
        let (title_x, title_y, title_width, title_height) = rect(&title);
        assert_eq!(title_x, x + 17.0);
        assert_eq!(title_width, width - 34.0);
        // py-3 above the title; one 20px line, over min-h-4.
        assert_eq!(title_y, y + 13.0);
        assert_eq!(title_height, 20.0);
        // `gap-y-0.5` between the rows.
        let (description_x, description_y, description_width, _) = rect(&description);
        assert_eq!(description_x, x + 17.0);
        assert_eq!(description_width, width - 34.0);
        assert_eq!(description_y, title_y + title_height + 2.0);

        let style = title.computed_style().unwrap();
        assert_eq!(style.font_weight.0, 500.0);
        assert!(
            (style.letter_spacing + 0.025 * 14.0).abs() < 1e-4,
            "tracking-tight"
        );
    }

    #[test]
    fn the_default_alert_uses_card_colors_and_a_muted_description() {
        for theme in [Theme::LIGHT, Theme::DARK] {
            let document = page(theme, AlertVariant::Default);
            let (alert, title, description) = parts(&document);
            let style = alert.computed_style().unwrap();
            assert_eq!(style.background_color, theme.card.color());
            assert_eq!(style.color, theme.card_foreground.color());
            assert_eq!(
                title.computed_style().unwrap().color,
                theme.card_foreground.color()
            );
            assert_eq!(
                description.computed_style().unwrap().color,
                theme.muted_foreground.color()
            );
        }
    }

    #[test]
    fn a_destructive_alert_colors_the_title_and_a_90_percent_description() {
        for theme in [Theme::LIGHT, Theme::DARK] {
            let document = page(theme, AlertVariant::Destructive);
            let (alert, title, description) = parts(&document);
            let destructive = theme.destructive.color();
            let style = alert.computed_style().unwrap();
            assert_eq!(style.background_color, theme.card.color());
            assert_eq!(style.color, destructive);
            assert_eq!(title.computed_style().unwrap().color, destructive);
            // `text-destructive/90`: color-mix(in oklab, destructive 90%,
            // transparent) keeps the color and scales its alpha.
            let color = description.computed_style().unwrap().color;
            assert!((color.a - destructive.a * 0.9).abs() < 1e-3, "{color:?}");
            for (mixed, token) in [
                (color.r, destructive.r),
                (color.g, destructive.g),
                (color.b, destructive.b),
            ] {
                assert!((mixed - token).abs() < 2e-3, "{color:?} vs {destructive:?}");
            }
        }
    }

    #[test]
    fn description_paragraphs_are_leading_relaxed() {
        let document = page(Theme::LIGHT, AlertVariant::Default);
        let (_, _, description) = parts(&document);
        let paragraph = element_children(&description)[0].clone();
        // 14px text at line-height 1.625: one 22.75px line.
        assert_eq!(rect(&paragraph).3, 22.75);
    }
}
