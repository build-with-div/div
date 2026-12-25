//! Sheet: shadcn/ui's `Sheet` (new-york-v4), a dialog that slides in from
//! one edge of the viewport. Like shadcn's, which renders Radix's Dialog,
//! it is the dialog: the headless [`crate::primitives::DialogState`] shows
//! a native `<dialog>` as a modal over the `bg-black/50` backdrop, here
//! pinned to the chosen side.
//!
//! The class lists are `sheet.tsx` of shadcn/ui at tag `shadcn@4.23.0`
//! (commit 96da9cc, MIT), vendored in
//! `tests/fidelity/components/reference/shadcn/ui/`. The slide and fade
//! animations are tw-animate-css's, in [`crate::motion`]. Not built: the
//! close button's `data-[state=open]:bg-secondary`, which never applies
//! (Radix's close
//! button has no `data-state`). The close button draws Lucide's `XIcon`.

use div::prelude::*;

use crate::css::{set, styled};
use crate::dialog::{
    at_sm, black_backdrop, corner_close, display_when_open, holding, part_button, part_state_in,
    shadow_lg,
};
use crate::primitives::{DialogOptions, DialogState};
use crate::{current_theme, ButtonSize, ButtonVariant};

/// The edge a sheet is pinned to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SheetSide {
    /// The top edge, full width.
    Top,
    /// The right edge, full height, 75% wide (`sm:` at most 24rem).
    #[default]
    Right,
    /// The bottom edge, full width.
    Bottom,
    /// The left edge, full height, 75% wide (`sm:` at most 24rem).
    Left,
}

impl SheetSide {
    fn name(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Right => "right",
            Self::Bottom => "bottom",
            Self::Left => "left",
        }
    }

    /// The opposite edge, where the sheet's border is drawn.
    fn inner_edge(self) -> &'static str {
        match self {
            Self::Top => "bottom",
            Self::Right => "left",
            Self::Bottom => "top",
            Self::Left => "right",
        }
    }
}

fn state_of(state: Option<DialogState>, part: &str) -> DialogState {
    part_state_in(state, part, "Sheet")
}

/// The sheet root: holds the open state (`state`, or a new uncontrolled
/// one) and provides it to the parts in `children`.
#[allow(non_snake_case)]
#[component]
pub fn Sheet(#[prop(optional, into)] state: Option<DialogState>, children: Children) -> ViewNode {
    provide_context(state.unwrap_or_else(|| DialogState::new(DialogOptions::default())));
    ViewNode::Fragment(children.build())
}

/// The button that opens the sheet; given `variant` (and `size`) it looks
/// like that [`crate::Button`], as shadcn's `asChild` trigger does.
#[allow(non_snake_case)]
#[component]
pub fn SheetTrigger(
    #[prop(optional, into)] state: Option<DialogState>,
    #[prop(optional, into)] variant: Option<ButtonVariant>,
    #[prop(optional, into)] size: Option<ButtonSize>,
    children: Vec<ViewNode>,
) -> ViewNode {
    let trigger = state_of(state, "SheetTrigger").trigger();
    part_button(&trigger, "sheet-trigger", variant, size);
    holding(trigger, children)
}

/// A button that closes the sheet, styled as [`SheetTrigger`] is.
#[allow(non_snake_case)]
#[component]
pub fn SheetClose(
    #[prop(optional, into)] state: Option<DialogState>,
    #[prop(optional, into)] variant: Option<ButtonVariant>,
    #[prop(optional, into)] size: Option<ButtonSize>,
    children: Vec<ViewNode>,
) -> ViewNode {
    let close = state_of(state, "SheetClose").close_button();
    part_button(&close, "sheet-close", variant, size);
    holding(close, children)
}

/// The sheet: `fixed z-50 flex flex-col gap-4 bg-background shadow-lg`,
/// pinned to `side` with a border on its inner edge, ending with a close
/// button unless `show_close_button` is `false`.
#[allow(non_snake_case)]
#[component]
pub fn SheetContent(
    #[prop(optional, into)] state: Option<DialogState>,
    #[prop(optional, into)] side: Option<SheetSide>,
    #[prop(optional, into)] show_close_button: Option<bool>,
    children: Vec<ViewNode>,
) -> ViewNode {
    let state = state_of(state, "SheetContent");
    let side = side.unwrap_or_default();
    let theme = current_theme();
    let content = state.content();
    content
        .set_attribute("data-side", side.name())
        .expect("set data-side");
    styled(
        &content,
        "sheet-content",
        &[
            ("position", "fixed"),
            ("z-index", "50"),
            ("flex-direction", "column"),
            ("gap", "16px"),
            ("background-color", theme.background.css()),
            ("color", theme.foreground.css()),
            // Radix's `div` has none of the UA's modal `dialog` box:
            // padding, border, centring margins, fit-content size and
            // maximum size.
            ("padding", "0"),
            ("max-height", "none"),
            ("max-width", "none"),
            ("overflow", "visible"),
            ("outline-style", "none"),
        ],
    );
    crate::css::set_border(&content, "0");
    let edge = side.inner_edge();
    set(
        &content,
        &[
            (&format!("border-{edge}-width"), "1"),
            (&format!("border-{edge}-color"), theme.border.css()),
        ],
    );
    crate::css::set_box_shadow(&content, shadow_lg());
    match side {
        SheetSide::Right | SheetSide::Left => {
            // `inset-y-0 right-0 h-full w-3/4 sm:max-w-sm` (or `left-0`).
            let (near, far) = if side == SheetSide::Right {
                ("right", "left")
            } else {
                ("left", "right")
            };
            set(
                &content,
                &[
                    ("top", "0"),
                    ("bottom", "0"),
                    (near, "0"),
                    (far, "auto"),
                    ("height", "100%"),
                    ("width", "75%"),
                ],
            );
            at_sm(&content, |content, sm| {
                set(content, &[("max-width", if sm { "24rem" } else { "none" })]);
            });
        }
        SheetSide::Top | SheetSide::Bottom => {
            // `inset-x-0 top-0 h-auto` (or `bottom-0`).
            let (near, far) = if side == SheetSide::Top {
                ("top", "bottom")
            } else {
                ("bottom", "top")
            };
            set(
                &content,
                &[
                    ("left", "0"),
                    ("right", "0"),
                    (near, "0"),
                    (far, "auto"),
                    ("width", "auto"),
                    ("height", "auto"),
                ],
            );
        }
    }
    display_when_open(&content, "div-sheet-content", "flex");
    black_backdrop(&content);
    // `transition ease-in-out data-[state=closed]:animate-out
    // data-[state=closed]:duration-300 data-[state=open]:animate-in
    // data-[state=open]:duration-500` with the side's
    // `slide-in-from-*`/`slide-out-to-*`; the overlay's fades.
    crate::motion::animate(&content, crate::motion::Motion::Sheet);
    crate::motion::animate(&content, crate::motion::Motion::Overlay);
    for child in children {
        mount_view(&content, child);
    }
    if show_close_button.unwrap_or(true) {
        let close = state.close_button();
        corner_close(&close, "sheet-close");
        content
            .append_child(&close)
            .expect("append the close button");
    }
    ViewNode::Element(content)
}

/// The title and description: `flex flex-col gap-1.5 p-4`.
#[allow(non_snake_case)]
#[component]
pub fn SheetHeader(children: Vec<ViewNode>) -> ViewNode {
    holding(
        crate::css::element(
            "div",
            "sheet-header",
            &[
                ("display", "flex"),
                ("flex-direction", "column"),
                ("gap", "6px"),
                ("padding", "16px"),
            ],
        ),
        children,
    )
}

/// The actions at the sheet's end: `mt-auto flex flex-col gap-2 p-4`.
#[allow(non_snake_case)]
#[component]
pub fn SheetFooter(children: Vec<ViewNode>) -> ViewNode {
    holding(
        crate::css::element(
            "div",
            "sheet-footer",
            &[
                ("margin-top", "auto"),
                ("display", "flex"),
                ("flex-direction", "column"),
                ("gap", "8px"),
                ("padding", "16px"),
            ],
        ),
        children,
    )
}

/// The `h2` that labels the sheet: `font-semibold text-foreground`.
#[allow(non_snake_case)]
#[component]
pub fn SheetTitle(
    #[prop(optional, into)] state: Option<DialogState>,
    children: Vec<ViewNode>,
) -> ViewNode {
    let theme = current_theme();
    let title = state_of(state, "SheetTitle").title();
    styled(
        &title,
        "sheet-title",
        &[("font-weight", "600"), ("color", theme.foreground.css())],
    );
    // Preflight's `h1, h2, … { font-size: inherit }`, over the user agent's
    // `h2 { font-size: 1.5em }`; Div's literals take no CSS-wide keyword.
    title
        .set_property(
            div::typed_style::StyleProperty::FontSize,
            div::typed_style::StyleValue::Wide(div::typed_style::CssWideKeyword::Inherit),
        )
        .expect("set font-size: inherit");
    holding(title, children)
}

/// The `p` that describes the sheet: `text-sm text-muted-foreground`.
#[allow(non_snake_case)]
#[component]
pub fn SheetDescription(
    #[prop(optional, into)] state: Option<DialogState>,
    children: Vec<ViewNode>,
) -> ViewNode {
    let theme = current_theme();
    let description = state_of(state, "SheetDescription").description();
    styled(
        &description,
        "sheet-description",
        &[
            ("font-size", "14px"),
            ("line-height", "calc(1.25 / 0.875)"),
            ("color", theme.muted_foreground.css()),
        ],
    );
    holding(description, children)
}

#[cfg(test)]
mod tests {
    use div::prelude::*;

    use super::*;
    use crate::test_support::{
        child, click, click_at, end_motion, is_open, last_child, page, press,
    };

    fn example(side: SheetSide) -> ViewNode {
        view! {
            <Sheet>
                <SheetTrigger variant={ButtonVariant::Outline}>"Open"</SheetTrigger>
                <SheetContent side={side}>
                    <SheetHeader>
                        <SheetTitle>"Edit profile"</SheetTitle>
                        <SheetDescription>"Make changes here."</SheetDescription>
                    </SheetHeader>
                    <SheetFooter>
                        <SheetClose variant={ButtonVariant::Outline}>"Close"</SheetClose>
                    </SheetFooter>
                </SheetContent>
            </Sheet>
        }
    }

    fn open(width: i32, side: SheetSide) -> (Document, Element) {
        let document = page(width, 600, || example(side));
        let trigger = child(&document.body(), 0);
        let content = child(&document.body(), 1);
        click(&document, &trigger);
        end_motion(&document);
        assert!(is_open(&content));
        (document, content)
    }

    /// The title is an `h2` at the sheet's own size (preflight's `font-size:
    /// inherit`), not the user agent's 1.5em.
    #[test]
    fn the_title_takes_the_sheet_font_size() {
        let (_document, content) = open(800, SheetSide::Right);
        let header = child(&content, 0);
        let title = child(&header, 0);
        assert_eq!(title.local_name().unwrap().as_deref(), Some("h2"));
        let style = title.computed_style().unwrap();
        assert_eq!(style.font_size, content.computed_style().unwrap().font_size);
        assert_eq!(style.font_size, 16.0);
    }

    #[test]
    fn a_right_sheet_is_full_height_and_at_most_24rem_wide() {
        let (_document, content) = open(800, SheetSide::Right);
        let rect = content.bounding_rect().unwrap().unwrap();
        assert_eq!(
            (rect.x, rect.y, rect.width, rect.height),
            (416.0, 0.0, 384.0, 600.0)
        );
        let style = content.computed_style().unwrap();
        assert_eq!(style.border_left_width, 1);
        assert_eq!(style.border_right_width, 0);
    }

    /// `absolute top-4 right-4`: a right sheet has no top or right
    /// border, so the close button is 16px from the viewport's corner.
    #[test]
    fn the_close_button_sits_16px_from_the_top_right_padding_edge() {
        let (_document, content) = open(800, SheetSide::Right);
        let close = last_child(&content).bounding_rect().unwrap().unwrap();
        assert_eq!(close.y, 16.0, "top-4");
        assert_eq!(close.x + close.width, 800.0 - 16.0, "right-4");
    }

    #[test]
    fn below_the_sm_breakpoint_a_left_sheet_is_three_quarters_wide() {
        let (_document, content) = open(400, SheetSide::Left);
        let rect = content.bounding_rect().unwrap().unwrap();
        assert_eq!((rect.x, rect.width, rect.height), (0.0, 300.0, 600.0));
    }

    #[test]
    fn a_bottom_sheet_spans_the_width_and_ends_its_footer_at_the_bottom() {
        let (_document, content) = open(800, SheetSide::Bottom);
        let rect = content.bounding_rect().unwrap().unwrap();
        assert_eq!((rect.x, rect.width), (0.0, 800.0));
        assert_eq!(rect.y + rect.height, 600.0);
        assert!(rect.height < 600.0, "as tall as its content");
        assert_eq!(content.computed_style().unwrap().border_top_width, 1);
    }

    #[test]
    fn the_close_buttons_escape_and_the_backdrop_close_it() {
        let (document, content) = open(800, SheetSide::Right);
        let footer = child(&content, 1);
        click(&document, &child(&footer, 0));
        end_motion(&document);
        assert!(!is_open(&content), "the footer's close");

        let trigger = child(&document.body(), 0);
        click(&document, &trigger);
        end_motion(&document);
        press(&document, "Escape");
        end_motion(&document);
        assert!(!is_open(&content), "Escape");

        click(&document, &trigger);

        end_motion(&document);
        click_at(&document, 10.0, 300.0);
        end_motion(&document);
        assert!(!is_open(&content), "a backdrop press");

        click(&document, &trigger);

        end_motion(&document);
        let corner = last_child(&content);
        assert_eq!(
            corner.get_attribute("data-slot").unwrap().as_deref(),
            Some("sheet-close")
        );
        corner.focus().unwrap();
        press(&document, "Enter");
        end_motion(&document);
        assert!(!is_open(&content), "the corner button");
    }
}
