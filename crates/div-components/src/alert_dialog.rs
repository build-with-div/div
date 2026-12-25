//! Alert Dialog: shadcn/ui's `AlertDialog` (new-york-v4) on the headless
//! dialog's [`crate::primitives::DialogState::alert_content`], a modal
//! `<dialog>` with the `alertdialog` role that a backdrop press does not
//! close (the WAI-ARIA APG's "Alert and Message Dialogs" pattern, as
//! Radix's AlertDialog behaves). The user answers with the action, the
//! cancel button or Escape. Opening focuses the cancel button, as Radix
//! does, through its `autofocus` attribute.
//!
//! The class lists are `alert-dialog.tsx` of shadcn/ui at tag
//! `shadcn@4.23.0` (commit 96da9cc, MIT), vendored in
//! `tests/fidelity/components/reference/shadcn/ui/`. [`AlertDialogMedia`]'s header and title rules
//! (`has-data-[slot=alert-dialog-media]:…`) are applied when the media is
//! a child of the header, beside the title, as shadcn's examples place it.
//! The open and close animations are tw-animate-css's, in
//! [`crate::motion`].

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
            // `translate-x-[-50%] translate-y-[-50%]`: Tailwind 4's
            // `translate` property, which the zoom's `transform` leaves.
            ("translate", "-50% -50%"),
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
    crate::motion::animate(&content, crate::motion::Motion::Dialog);
    crate::motion::animate(&content, crate::motion::Motion::Overlay);
    provide_context(ContentSize(size));
    for child in children.build() {
        mount_view(&content, child);
    }
    ViewNode::Element(content)
}

/// The title and description: `grid grid-rows-[auto_1fr]
/// place-items-center gap-1.5 text-center`, left aligned from the `sm`
/// breakpoint in the default size. With an [`AlertDialogMedia`] among its
/// children (`has-data-[slot=alert-dialog-media]:`) the rows are
/// `auto auto 1fr` and the columns 24px apart; from the `sm` breakpoint in
/// the default size the media spans two rows (`row-span-2`), the title
/// starts the second column (`col-start-2`) and the rows are `auto 1fr`.
#[allow(non_snake_case)]
#[component]
pub fn AlertDialogHeader(children: Vec<ViewNode>) -> ViewNode {
    let size = content_size();
    let header = crate::css::element(
        "div",
        "alert-dialog-header",
        &[("display", "grid"), ("gap", "6px")],
    );
    let view = holding(header.clone(), children);
    let media = child_in_slot(&header, "alert-dialog-media").map(|media| media.downgrade());
    let title = child_in_slot(&header, "alert-dialog-title").map(|title| title.downgrade());
    if media.is_some() {
        // `gap-x-6`.
        set(&header, &[("column-gap", "24px")]);
    }
    at_sm(&header, move |header, sm| {
        let start = sm && size == AlertDialogSize::Default;
        let place = if start { "start" } else { "center" };
        let rows = match (media.is_some(), start) {
            (true, false) => "auto auto 1fr",
            _ => "auto 1fr",
        };
        set(
            header,
            &[
                ("grid-template-rows", rows),
                ("align-items", place),
                ("justify-items", place),
                ("text-align", if start { "left" } else { "center" }),
            ],
        );
        if let Some(media) = media.as_ref().and_then(|media| media.upgrade()) {
            set(
                &media,
                &[("grid-row", if start { "span 2 / span 2" } else { "auto" })],
            );
            if let Some(title) = title.as_ref().and_then(|title| title.upgrade()) {
                set(
                    &title,
                    &[("grid-column-start", if start { "2" } else { "auto" })],
                );
            }
        }
    });
    view
}

/// The first child of `parent` whose `data-slot` is `slot`.
fn child_in_slot(parent: &Element, slot: &str) -> Option<Element> {
    let mut child = parent.first_child().ok().flatten();
    while let Some(node) = child {
        if node.get_attribute("data-slot").ok().flatten().as_deref() == Some(slot) {
            return Some(node);
        }
        child = node.next_sibling().ok().flatten();
    }
    None
}

/// An icon or picture beside the title: `mb-2 inline-flex size-16
/// items-center justify-center rounded-md bg-muted`, its `svg` children
/// `size-8` (`*:[svg:not([class*='size-'])]:size-8`, here every direct
/// `svg` child). Put it in the [`AlertDialogHeader`], before the title.
#[allow(non_snake_case)]
#[component]
pub fn AlertDialogMedia(children: Vec<ViewNode>) -> ViewNode {
    let theme = current_theme();
    // `rounded-md`: calc(var(--radius) * 0.8).
    let radius = format!("{}px", theme.radius * 0.8);
    let media = crate::css::element(
        "div",
        "alert-dialog-media",
        &[
            ("margin-bottom", "8px"),
            ("display", "inline-flex"),
            ("width", "64px"),
            ("height", "64px"),
            ("align-items", "center"),
            ("justify-content", "center"),
            ("border-radius", &radius),
            ("background-color", theme.muted.css()),
        ],
    );
    let view = holding(media.clone(), children);
    let mut child = media.first_child().ok().flatten();
    while let Some(node) = child {
        if node.local_name().ok().flatten().as_deref() == Some("svg") {
            set(&node, &[("width", "32px"), ("height", "32px")]);
        }
        child = node.next_sibling().ok().flatten();
    }
    view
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
    use crate::test_support::{child, click, click_at, end_motion, focused, is_open, page, press};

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
        end_motion(&document);
        assert!(is_open(&content));
        assert_eq!(
            content.get_attribute("role").unwrap().as_deref(),
            Some("alertdialog")
        );
        assert_eq!(focused(&document).text_content().unwrap(), "Cancel");
        click_at(&document, 10.0, 10.0);
        assert!(is_open(&content), "a backdrop press does not close it");
        press(&document, "Escape");
        end_motion(&document);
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
            end_motion(&document);
            assert!(is_open(&content));
            click(&document, &child(&footer, index));
            end_motion(&document);
            assert!(!is_open(&content), "button {index}");
        }
    }

    #[test]
    fn the_small_size_is_20rem_wide_with_two_equal_buttons() {
        let document = page(800, 600, || example(AlertDialogSize::Sm));
        let (trigger, content) = parts(&document);
        click(&document, &trigger);
        end_motion(&document);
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
        end_motion(&document);
        assert_eq!(content.bounding_rect().unwrap().unwrap().width, 512.0);
        let header = child(&content, 0);
        let align = format!("{:?}", header.computed_style().unwrap().text_align);
        assert!(align.to_lowercase().contains("left"), "{align}");
    }

    fn with_media() -> ViewNode {
        view! {
            <AlertDialog>
                <AlertDialogTrigger variant={ButtonVariant::Outline}>"Share"</AlertDialogTrigger>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogMedia>"!"</AlertDialogMedia>
                        <AlertDialogTitle>"Share this project?"</AlertDialogTitle>
                        <AlertDialogDescription>"Anyone with the link will be able to view this project, its files and its history, and to leave comments on any of them."</AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>"Cancel"</AlertDialogCancel>
                        <AlertDialogAction>"Share"</AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        }
    }

    fn rects(content: &Element) -> [div::Rect; 3] {
        let header = child(content, 0);
        [0, 1, 2].map(|index| child(&header, index).bounding_rect().unwrap().unwrap())
    }

    /// The description is long enough to fill its column, as in use: with
    /// short text the header's implicit `auto` columns stretch into the
    /// free space (`justify-content: normal`), in Chrome as in Div.
    #[test]
    #[ignore = "engine gap: div-layout's grid auto-placement puts an auto item after a definite-column item at the next row's first column instead of the next free cell in the row (the description lands under the media)"]
    fn media_spans_two_rows_beside_the_title_from_sm() {
        let document = page(800, 600, with_media);
        let (trigger, content) = parts(&document);
        click(&document, &trigger);
        end_motion(&document);
        let [media, title, description] = rects(&content);
        assert_eq!((media.width, media.height), (64.0, 64.0), "size-16");
        assert_eq!(title.x, media.x + 64.0 + 24.0, "col-start-2, gap-x-6");
        assert_eq!(title.y, media.y, "the first row");
        assert_eq!(description.x, title.x, "the second column");
        assert_eq!(
            description.y,
            title.y + title.height + 6.0,
            "gap-1.5 between rows"
        );
    }

    #[test]
    fn media_sits_above_the_title_below_sm() {
        let document = page(500, 600, with_media);
        let (trigger, content) = parts(&document);
        click(&document, &trigger);
        end_motion(&document);
        let [media, title, description] = rects(&content);
        // `mb-2` and `gap-1.5` under the media.
        assert_eq!(title.y, media.y + 64.0 + 8.0 + 6.0);
        assert!(description.y > title.y);
        let middle = |rect: &div::Rect| rect.x + rect.width / 2.0;
        assert!((middle(&media) - middle(&title)).abs() < 1.0, "centred");
    }
}
