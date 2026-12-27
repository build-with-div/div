//! Hover Card: shadcn/ui's `HoverCard` (new-york-v4), styled on the
//! headless [`crate::primitives::HoverCardState`], a native
//! `popover="hint"` element that opens 700 ms after the pointer enters or
//! focus reaches the trigger and closes 300 ms after both leave.
//!
//! The class list is `hover-card.tsx` of shadcn/ui at tag `shadcn@4.23.0`
//! (commit 96da9cc, MIT), vendored in
//! `tests/fidelity/components/reference/shadcn/ui/`: the content `z-50 w-64
//! origin-(--radix-hover-card-content-transform-origin) rounded-md border
//! bg-popover p-4 text-popover-foreground shadow-md outline-hidden`, centred
//! 4px from the trigger, with tw-animate-css's popup animations
//! ([`crate::motion`]). Radix's trigger is an `a`: a single element child
//! (shadcn's `asChild`, such as a link `Button`) becomes the trigger,
//! other children are put in an `a`.

use div::prelude::*;

use crate::dialog::holding;
use crate::popover::style_card;
use crate::primitives::tooltip::Side;
use crate::primitives::Align;
use crate::primitives::{HoverCardOptions, HoverCardState};

/// The given state, else the nearest [`HoverCard`]'s.
///
/// # Panics
///
/// If neither exists, naming the part.
fn part_state(state: Option<HoverCardState>, part: &str) -> HoverCardState {
    state.unwrap_or_else(|| {
        use_context::<HoverCardState>()
            .unwrap_or_else(|| panic!("{part} must be inside a HoverCard, or be given state"))
    })
}

/// The hover card root: holds the open state (`state`, or a new one with
/// Radix's 700 ms and 300 ms delays) and provides it to the parts in
/// `children`. It renders no element.
#[allow(non_snake_case)]
#[component]
pub fn HoverCard(
    #[prop(optional, into)] state: Option<HoverCardState>,
    children: Children,
) -> ViewNode {
    provide_context(state.unwrap_or_else(|| HoverCardState::new(HoverCardOptions::default())));
    ViewNode::Fragment(children.build())
}

/// The trigger: a single element child becomes it (shadcn's `asChild`);
/// other children are put in an `a`.
#[allow(non_snake_case)]
#[component]
pub fn HoverCardTrigger(
    #[prop(optional, into)] state: Option<HoverCardState>,
    children: Vec<ViewNode>,
) -> ViewNode {
    let state = part_state(state, "HoverCardTrigger");
    let trigger = match children.as_slice() {
        [ViewNode::Element(element)] => element.clone(),
        _ => {
            let link = Element::create(&current_document(), "a").expect("create a link");
            for child in children {
                mount_view(&link, child);
            }
            link
        }
    };
    trigger
        .set_attribute("data-slot", "hover-card-trigger")
        .expect("set data-slot");
    state.attach_trigger(&trigger);
    ViewNode::Element(trigger)
}

/// The content, `side_offset` pixels from the trigger on `side` (below by
/// default), aligned by `align` (centred by default).
#[allow(non_snake_case)]
#[component]
pub fn HoverCardContent(
    #[prop(optional, into)] state: Option<HoverCardState>,
    #[prop(optional, into)] side: Option<Side>,
    #[prop(optional, into)] align: Option<Align>,
    #[prop(optional, into)] side_offset: Option<f32>,
    children: Vec<ViewNode>,
) -> ViewNode {
    let state = part_state(state, "HoverCardContent");
    state.set_placement(
        side.unwrap_or(Side::Bottom),
        align.unwrap_or(Align::Center),
        side_offset.unwrap_or(4.0),
        0.0,
    );
    let content = state.content();
    style_card(&content, "hover-card-content", "256px");
    holding(content, children)
}

#[cfg(test)]
mod tests {
    use div::prelude::*;

    use super::*;
    use crate::primitives::popover::tests::Driver;
    use crate::test_support::slot;
    use crate::{with_theme, Theme};

    #[test]
    fn hovering_opens_the_w_64_card_after_700ms_and_leaving_closes_it_after_300ms() {
        let document = Document::new(800, 600).unwrap();
        with_document(&document, || {
            let view = with_theme(Theme::LIGHT, || {
                view! {
                    <div style="padding: 100px 300px">
                        <HoverCard>
                            <HoverCardTrigger>"@nextjs"</HoverCardTrigger>
                            <HoverCardContent>
                                <p>"The React Framework"</p>
                            </HoverCardContent>
                        </HoverCard>
                    </div>
                }
            });
            mount_view(&document.body(), view);
        });
        document.update_all().unwrap();
        let mut driver = Driver::new(document);
        driver.frames(32.0);
        let body = driver.document.body();
        let trigger = slot(&body, "hover-card-trigger").expect("a trigger");
        assert_eq!(trigger.tag_name().unwrap().unwrap().to_lowercase(), "a");
        let content = slot(&body, "hover-card-content").expect("a content");
        driver.hover(&trigger);
        driver.frames(600.0);
        assert!(!content.is_popover_open().unwrap(), "openDelay 700");
        driver.frames(600.0);
        assert!(content.is_popover_open().unwrap());
        let (anchor, own) = (
            trigger.bounding_rect().unwrap().unwrap(),
            content.bounding_rect().unwrap().unwrap(),
        );
        assert_eq!(own.width, 256.0, "w-64");
        assert!(
            (own.y - (anchor.y + anchor.height + 4.0)).abs() < 0.5,
            "sideOffset 4: {own:?} under {anchor:?}"
        );
        assert!(
            ((own.x + own.width / 2.0) - (anchor.x + anchor.width / 2.0)).abs() < 0.5,
            "align center"
        );
        driver.mouse(&[div::MouseEventType::Move], 5.0, 5.0);
        driver.frames(200.0);
        assert!(content.is_popover_open().unwrap(), "closeDelay 300");
        driver.frames(500.0);
        assert!(!content.is_popover_open().unwrap(), "closed after its exit");
    }
}
