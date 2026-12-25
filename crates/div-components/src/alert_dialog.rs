//! Alert Dialog: shadcn/ui's `AlertDialog` (new-york-v4) on the headless
//! dialog's [`crate::primitives::DialogState::alert_content`], a modal
//! `<dialog>` with the `alertdialog` role that a backdrop press does not
//! close (the WAI-ARIA APG's "Alert and Message Dialogs" pattern, as
//! Radix's AlertDialog behaves). The user answers with the action, the
//! cancel button or Escape. Opening focuses the cancel button, as Radix
//! does, through its `autofocus` attribute.
//!
//! The class lists are shadcn's `alert-dialog.tsx` from the public registry
//! (`ui.shadcn.com/r/styles/new-york-v4/alert-dialog.json`, read
//! 24 December 2026). Not built: the open and close animations, and
//! `AlertDialogMedia` with the header and title rules that depend on it.

use div::prelude::*;

use crate::button::style_button;
use crate::css::{set, set_border, set_border_color, styled};
use crate::dialog::{
    at_sm, black_backdrop, display_when_open, holding, part_button, part_state_in, shadow_lg,
};
use crate::primitives::{DialogOptions, DialogState};
use crate::{current_theme, ButtonSize, ButtonVariant};

/// The size of an alert dialog's content: `data-size`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AlertDialogSize {
    /// At most `calc(100% - 2rem)` wide (`sm:` 32rem), its header left
    /// aligned from the `sm` breakpoint.
    #[default]
    Default,
    /// At most 20rem wide, centred, its two buttons side by side.
    Sm,
}

impl AlertDialogSize {
    fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Sm => "sm",
        }
    }
}

/// The content's size, provided to the parts built inside it (shadcn's
/// `group-data-[size=…]/alert-dialog-content` variants).
#[derive(Clone, Copy)]
struct ContentSize(AlertDialogSize);

fn content_size() -> AlertDialogSize {
    use_context::<ContentSize>().map_or(AlertDialogSize::Default, |size| size.0)
}

fn state_of(state: Option<DialogState>, part: &str) -> DialogState {
    part_state_in(state, part, "AlertDialog")
}

/// The alert dialog root: holds the open state (`state`, or a new
/// uncontrolled one) and provides it to the parts in `children`.
#[allow(non_snake_case)]
#[component]
pub fn AlertDialog(
    #[prop(optional, into)] state: Option<DialogState>,
    children: Children,
) -> ViewNode {
    provide_context(state.unwrap_or_else(|| DialogState::new(DialogOptions::default())));
    ViewNode::Fragment(children.build())
}

/// The button that opens the alert dialog; given `variant` (and `size`) it
/// looks like that [`crate::Button`], as shadcn's `asChild` trigger does.
#[allow(non_snake_case)]
#[component]
pub fn AlertDialogTrigger(
    #[prop(optional, into)] state: Option<DialogState>,
    #[prop(optional, into)] variant: Option<ButtonVariant>,
    #[prop(optional, into)] size: Option<ButtonSize>,
    children: Vec<ViewNode>,
) -> ViewNode {
    let trigger = state_of(state, "AlertDialogTrigger").trigger();
    part_button(&trigger, "alert-dialog-trigger", variant, size);
    holding(trigger, children)
}

/// The modal content: `grid gap-4 rounded-lg border bg-background p-6
/// shadow-lg`, centred, at most `calc(100% - 2rem)` wide (`sm:` 32rem), or
/// 20rem for [`AlertDialogSize::Sm`].
#[allow(non_snake_case)]
#[component]
pub fn AlertDialogContent(
    #[prop(optional, into)] state: Option<DialogState>,
    #[prop(optional, into)] size: Option<AlertDialogSize>,
    children: Children,
) -> ViewNode {
    let state = state_of(state, "AlertDialogContent");
    let size = size.unwrap_or_default();
    let theme = current_theme();
    let content = state.alert_content();
    content
        .set_attribute("data-size", size.name())
        .expect("set data-size");
    let radius = format!("{}px", theme.radius);
    styled(
        &content,
        "alert-dialog-content",
        &[
            ("position", "fixed"),
            ("top", "50%"),
            ("left", "50%"),
            ("right", "auto"),
            ("bottom", "auto"),
            ("transform", "translate(-50%, -50%)"),
            ("z-index", "50"),
            ("width", "100%"),
            ("max-height", "none"),
            ("overflow", "visible"),
            ("gap", "16px"),
            ("border-radius", &radius),
            ("background-color", theme.background.css()),
            ("color", theme.foreground.css()),
            ("padding", "24px"),
        ],
    );
    set_border(&content, "1");
    set_border_color(&content, theme.border.css());
    crate::css::set_box_shadow(&content, shadow_lg());
    at_sm(&content, move |content, sm| {
        let max_width = match (size, sm) {
            (AlertDialogSize::Sm, _) => "20rem",
            (AlertDialogSize::Default, true) => "32rem",
            (AlertDialogSize::Default, false) => "calc(100% - 2rem)",
        };
        set(content, &[("max-width", max_width)]);
    });
    display_when_open(&content, "div-alert-dialog-content", "grid");
    black_backdrop(&content);
    provide_context(ContentSize(size));
    for child in children.build() {
        mount_view(&content, child);
    }
    ViewNode::Element(content)
}

/// The title and description: `grid grid-rows-[auto_1fr]
/// place-items-center gap-1.5 text-center`, left aligned from the `sm`
/// breakpoint in the default size.
#[allow(non_snake_case)]
#[component]
pub fn AlertDialogHeader(children: Vec<ViewNode>) -> ViewNode {
    let size = content_size();
    let header = crate::css::element(
        "div",
        "alert-dialog-header",
        &[
            ("display", "grid"),
            ("grid-template-rows", "auto 1fr"),
            ("gap", "6px"),
        ],
    );
    at_sm(&header, move |header, sm| {
        let start = sm && size == AlertDialogSize::Default;
        let place = if start { "start" } else { "center" };
        set(
            header,
            &[
                ("align-items", place),
                ("justify-items", place),
                ("text-align", if start { "left" } else { "center" }),
            ],
        );
    });
    holding(header, children)
}

/// The buttons: `flex flex-col-reverse gap-2 sm:flex-row sm:justify-end`,
/// or two equal columns in the small size.
#[allow(non_snake_case)]
#[component]
pub fn AlertDialogFooter(children: Vec<ViewNode>) -> ViewNode {
    let size = content_size();
    let footer = crate::css::element("div", "alert-dialog-footer", &[("gap", "8px")]);
    if size == AlertDialogSize::Sm {
        set(
            &footer,
            &[
                ("display", "grid"),
                // `grid-cols-2`: `repeat(2, minmax(0, 1fr))`, written out
                // because Div's literals take no `repeat()`.
                ("grid-template-columns", "minmax(0, 1fr) minmax(0, 1fr)"),
            ],
        );
    } else {
        set(&footer, &[("display", "flex")]);
    }
    at_sm(&footer, |footer, sm| {
        set(
            footer,
            &[
                ("flex-direction", if sm { "row" } else { "column-reverse" }),
                ("justify-content", if sm { "flex-end" } else { "normal" }),
            ],
        );
    });
    holding(footer, children)
}

/// The `h2` that labels the alert dialog: `text-lg font-semibold`.
#[allow(non_snake_case)]
#[component]
pub fn AlertDialogTitle(
    #[prop(optional, into)] state: Option<DialogState>,
    children: Vec<ViewNode>,
) -> ViewNode {
    let title = state_of(state, "AlertDialogTitle").title();
    styled(
        &title,
        "alert-dialog-title",
        &[
            // `text-lg`: 1.125rem with line-height calc(1.75 / 1.125).
            ("font-size", "18px"),
            ("line-height", "calc(1.75 / 1.125)"),
            ("font-weight", "600"),
        ],
    );
    holding(title, children)
}

/// The `p` that describes the alert dialog: `text-sm
/// text-muted-foreground`.
#[allow(non_snake_case)]
#[component]
pub fn AlertDialogDescription(
    #[prop(optional, into)] state: Option<DialogState>,
    children: Vec<ViewNode>,
) -> ViewNode {
    let theme = current_theme();
    let description = state_of(state, "AlertDialogDescription").description();
    styled(
        &description,
        "alert-dialog-description",
        &[
            ("font-size", "14px"),
            ("line-height", "calc(1.25 / 0.875)"),
            ("color", theme.muted_foreground.css()),
        ],
    );
    holding(description, children)
}

/// A button that answers and closes the alert dialog.
fn answer(
    state: Option<DialogState>,
    part: &str,
    slot: &str,
    variant: ButtonVariant,
    size: ButtonSize,
    children: Vec<ViewNode>,
) -> Element {
    let button = state_of(state, part).close_button();
    style_button(&button, slot, variant, size, false);
    for child in children {
        mount_view(&button, child);
    }
    button
}

/// The action: a [`crate::Button`] (default variant unless `variant` is
/// given) that closes the alert dialog. Attach what it does with
/// `on:click` on an element around it, or watch the state.
#[allow(non_snake_case)]
#[component]
pub fn AlertDialogAction(
    #[prop(optional, into)] state: Option<DialogState>,
    #[prop(optional, into)] variant: Option<ButtonVariant>,
    #[prop(optional, into)] size: Option<ButtonSize>,
    children: Vec<ViewNode>,
) -> ViewNode {
    ViewNode::Element(answer(
        state,
        "AlertDialogAction",
        "alert-dialog-action",
        variant.unwrap_or(ButtonVariant::Default),
        size.unwrap_or(ButtonSize::Default),
        children,
    ))
}

/// The cancel button: an outline [`crate::Button`] unless `variant` is
/// given, which closes the alert dialog and takes the focus when it opens.
#[allow(non_snake_case)]
#[component]
pub fn AlertDialogCancel(
    #[prop(optional, into)] state: Option<DialogState>,
    #[prop(optional, into)] variant: Option<ButtonVariant>,
    #[prop(optional, into)] size: Option<ButtonSize>,
    children: Vec<ViewNode>,
) -> ViewNode {
    let button = answer(
        state,
        "AlertDialogCancel",
        "alert-dialog-cancel",
        variant.unwrap_or(ButtonVariant::Outline),
        size.unwrap_or(ButtonSize::Default),
        children,
    );
    button
        .set_attribute("autofocus", "")
        .expect("set autofocus");
    ViewNode::Element(button)
}

#[cfg(test)]
mod tests {
    use div::prelude::*;

    use super::*;
    use crate::test_support::{child, click, click_at, focused, is_open, page, press};

    fn example(size: AlertDialogSize) -> ViewNode {
        view! {
            <AlertDialog>
                <AlertDialogTrigger variant={ButtonVariant::Outline}>"Show Dialog"</AlertDialogTrigger>
                <AlertDialogContent size={size}>
                    <AlertDialogHeader>
                        <AlertDialogTitle>"Are you absolutely sure?"</AlertDialogTitle>
                        <AlertDialogDescription>"This action cannot be undone."</AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>"Cancel"</AlertDialogCancel>
                        <AlertDialogAction>"Continue"</AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        }
    }

    fn parts(document: &Document) -> (Element, Element) {
        let trigger = child(&document.body(), 0);
        let content = child(&document.body(), 1);
        (trigger, content)
    }

    #[test]
    fn it_opens_on_cancel_and_ignores_a_backdrop_press() {
        let document = page(800, 600, || example(AlertDialogSize::Default));
        let (trigger, content) = parts(&document);
        click(&document, &trigger);
        assert!(is_open(&content));
        assert_eq!(
            content.get_attribute("role").unwrap().as_deref(),
            Some("alertdialog")
        );
        assert_eq!(focused(&document).text_content().unwrap(), "Cancel");
        click_at(&document, 10.0, 10.0);
        assert!(is_open(&content), "a backdrop press does not close it");
        press(&document, "Escape");
        assert!(!is_open(&content));
        assert!(trigger.is_same_node(&focused(&document)).unwrap());
    }

    #[test]
    fn the_action_and_the_cancel_button_close_it() {
        let document = page(800, 600, || example(AlertDialogSize::Default));
        let (trigger, content) = parts(&document);
        let footer = child(&content, 1);
        for index in [0, 1] {
            click(&document, &trigger);
            assert!(is_open(&content));
            click(&document, &child(&footer, index));
            assert!(!is_open(&content), "button {index}");
        }
    }

    #[test]
    fn the_small_size_is_20rem_wide_with_two_equal_buttons() {
        let document = page(800, 600, || example(AlertDialogSize::Sm));
        let (trigger, content) = parts(&document);
        click(&document, &trigger);
        assert_eq!(content.bounding_rect().unwrap().unwrap().width, 320.0);
        let footer = child(&content, 1);
        let cancel = child(&footer, 0).bounding_rect().unwrap().unwrap();
        let action = child(&footer, 1).bounding_rect().unwrap().unwrap();
        assert_eq!(cancel.width, action.width);
        assert_eq!(cancel.y, action.y);
        // The header stays centred in the small size.
        let header = child(&content, 0);
        let align = format!("{:?}", header.computed_style().unwrap().text_align);
        assert!(align.to_lowercase().contains("center"), "{align}");
    }

    #[test]
    fn the_default_size_is_32rem_wide_with_a_left_aligned_header() {
        let document = page(800, 600, || example(AlertDialogSize::Default));
        let (trigger, content) = parts(&document);
        click(&document, &trigger);
        assert_eq!(content.bounding_rect().unwrap().unwrap().width, 512.0);
        let header = child(&content, 0);
        let align = format!("{:?}", header.computed_style().unwrap().text_align);
        assert!(align.to_lowercase().contains("left"), "{align}");
    }
}
