//! Avatar: shadcn/ui `avatar.tsx`, six parts.
//!
//! `Avatar` (`data-size=default|sm|lg`): `group/avatar relative flex size-8
//! shrink-0 overflow-hidden rounded-full select-none data-[size=lg]:size-10
//! data-[size=sm]:size-6`. `AvatarImage`: `aspect-square size-full`.
//! `AvatarFallback`: `flex size-full items-center justify-center
//! rounded-full bg-muted text-sm text-muted-foreground
//! group-data-[size=sm]/avatar:text-xs`. `AvatarBadge`: `absolute right-0
//! bottom-0 z-10 inline-flex items-center justify-center rounded-full
//! bg-primary text-primary-foreground ring-2 ring-background select-none`,
//! `size-2` / `size-2.5` / `size-3` in a small / default / large avatar.
//! `AvatarGroup`: `group/avatar-group flex -space-x-2
//! *:data-[slot=avatar]:ring-2 *:data-[slot=avatar]:ring-background`.
//! `AvatarGroupCount`: `relative flex size-8 shrink-0 items-center
//! justify-center rounded-full bg-muted text-sm text-muted-foreground ring-2
//! ring-background`, `size-10` / `size-6` when the group holds a large /
//! small avatar.
//!
//! The `group-*` classes depend only on props, so the parent sets the
//! values on its parts after mounting them instead of matching selectors.
//! The image shows only once it is available; see
//! [`crate::primitives::avatar`].
//!
//! Not built: the badge's and the
//! count's `[&>svg]` icon sizes (lucide icons wait for inline SVG drawing);
//! Radix's `delayMs` on the fallback. `-space-x-2` is `margin-inline-end`,
//! set as `margin-right` because Div has no logical margins, so it is right
//! only in left-to-right text.

use div::prelude::*;
use div::typed_style::{AspectRatio, ImageResourceId};

use crate::css::{element, set, set_box_shadow, set_color};
use crate::primitives::avatar::{
    attach_image, descendants_with_slot, show_image_or_fallback, ImageLoadingStatus, FALLBACK_SLOT,
    IMAGE_SLOT,
};
use crate::states::ring;
use crate::{current_theme, Theme};

/// `size` of shadcn's `Avatar`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AvatarSize {
    /// `size-8`: 32px.
    #[default]
    Default,
    /// `size-6`: 24px, with `text-xs` fallback text.
    Sm,
    /// `size-10`: 40px.
    Lg,
}

impl AvatarSize {
    /// The size's name in shadcn's `data-size` attribute.
    pub fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Sm => "sm",
            Self::Lg => "lg",
        }
    }

    /// The avatar's width and height.
    fn pixels(self) -> &'static str {
        match self {
            Self::Default => "32px",
            Self::Sm => "24px",
            Self::Lg => "40px",
        }
    }

    /// The badge's width and height: `size-2`, `size-2.5`, `size-3`.
    fn badge_pixels(self) -> &'static str {
        match self {
            Self::Default => "10px",
            Self::Sm => "8px",
            Self::Lg => "12px",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        match name {
            "default" => Some(Self::Default),
            "sm" => Some(Self::Sm),
            "lg" => Some(Self::Lg),
            _ => None,
        }
    }
}

fn mount(parent: &Element, children: Vec<ViewNode>) {
    for child in children {
        mount_view(parent, child);
    }
}

/// `text-sm`: 0.875rem with line-height calc(1.25 / 0.875).
const TEXT_SM: &[(&str, &str)] = &[("font-size", "14px"), ("line-height", "calc(1.25 / 0.875)")];
/// `text-xs`: 0.75rem with line-height calc(1 / 0.75).
const TEXT_XS: &[(&str, &str)] = &[("font-size", "12px"), ("line-height", "calc(1 / 0.75)")];

/// `ring-2 ring-background`: `0 0 0 2px` in the page's background color.
fn background_ring(element: &Element, theme: Theme) {
    let mut layer = ring(theme.background.color());
    layer.spread_radius = 2.0;
    set_box_shadow(element, vec![layer]);
}

/// A round avatar of `size` holding an [`AvatarImage`], an
/// [`AvatarFallback`] and optionally an [`AvatarBadge`]. Once the image is
/// available the fallback is removed.
#[allow(non_snake_case)]
#[component]
pub fn Avatar(
    #[prop(default = AvatarSize::Default)] size: AvatarSize,
    children: Vec<ViewNode>,
) -> ViewNode {
    let pixels = size.pixels();
    let avatar = element(
        "span",
        "avatar",
        &[
            ("position", "relative"),
            ("display", "flex"),
            ("width", pixels),
            ("height", pixels),
            ("flex-shrink", "0"),
            ("user-select", "none"),
            ("overflow", "hidden"),
            // `rounded-full` is calc(infinity * 1px); any radius of at least
            // half the size draws the same circle.
            ("border-radius", "9999px"),
        ],
    );
    avatar
        .set_attribute("data-size", size.name())
        .expect("set data-size");
    mount(&avatar, children);
    show_image_or_fallback(&avatar);
    // `group-data-[size=sm]/avatar:text-xs` on the fallback and the
    // badge's size per avatar size.
    if size == AvatarSize::Sm {
        for fallback in descendants_with_slot(&avatar, FALLBACK_SLOT) {
            set(&fallback, TEXT_XS);
        }
    }
    let badge_pixels = size.badge_pixels();
    for badge in descendants_with_slot(&avatar, "avatar-badge") {
        set(&badge, &[("width", badge_pixels), ("height", badge_pixels)]);
    }
    ViewNode::Element(avatar)
}

/// The avatar's picture: an `<img>` showing `source`, a resource registered
/// with the document (`Document::register_image_resource`). It renders
/// nothing when the document does not hold `source`, so the fallback shows.
#[allow(non_snake_case)]
#[component]
pub fn AvatarImage(source: ImageResourceId, #[prop(into)] alt: String) -> ViewNode {
    let image = element("img", IMAGE_SLOT, &[("width", "100%"), ("height", "100%")]);
    // `aspect-square`. Div's `aspect-ratio` literal takes no `1 / 1`, so the
    // typed value is set.
    image
        .set_aspect_ratio(Some(AspectRatio {
            ratio: (1.0, 1.0),
            auto_flag: false,
        }))
        .expect("set aspect-ratio");
    image.set_attribute("alt", &alt).expect("set alt");
    match attach_image(&image, source) {
        ImageLoadingStatus::Loaded => ViewNode::Element(image),
        ImageLoadingStatus::Error => ViewNode::Empty,
    }
}

/// What the avatar shows without an image, usually initials.
#[allow(non_snake_case)]
#[component]
pub fn AvatarFallback(children: Vec<ViewNode>) -> ViewNode {
    let theme = current_theme();
    let fallback = element(
        "span",
        FALLBACK_SLOT,
        &[
            ("display", "flex"),
            ("width", "100%"),
            ("height", "100%"),
            ("align-items", "center"),
            ("justify-content", "center"),
            ("border-radius", "9999px"),
        ],
    );
    set(&fallback, TEXT_SM);
    set_color(&fallback, "background-color", theme.muted);
    set_color(&fallback, "color", theme.muted_foreground);
    mount(&fallback, children);
    ViewNode::Element(fallback)
}

/// A dot on the avatar's bottom-right edge, for a status. Its size follows
/// the [`Avatar`] it is in.
#[allow(non_snake_case)]
#[component]
pub fn AvatarBadge(#[prop(default = Vec::new())] children: Vec<ViewNode>) -> ViewNode {
    let theme = current_theme();
    let badge = element(
        "span",
        "avatar-badge",
        &[
            ("position", "absolute"),
            ("right", "0px"),
            ("bottom", "0px"),
            ("z-index", "10"),
            ("display", "inline-flex"),
            ("align-items", "center"),
            ("justify-content", "center"),
            ("border-radius", "9999px"),
            // The default avatar's `size-2.5`; an `Avatar` sets its own.
            ("width", AvatarSize::Default.badge_pixels()),
            ("height", AvatarSize::Default.badge_pixels()),
            ("user-select", "none"),
        ],
    );
    set_color(&badge, "background-color", theme.primary);
    set_color(&badge, "color", theme.primary_foreground);
    background_ring(&badge, theme);
    mount(&badge, children);
    ViewNode::Element(badge)
}

/// A row of overlapping avatars, each ringed in the background color,
/// optionally ending with an [`AvatarGroupCount`].
#[allow(non_snake_case)]
#[component]
pub fn AvatarGroup(children: Vec<ViewNode>) -> ViewNode {
    let theme = current_theme();
    let group = element("div", "avatar-group", &[("display", "flex")]);
    mount(&group, children);

    let mut items = Vec::new();
    let mut child = group.first_child().expect("first child");
    while let Some(node) = child {
        if node.local_name().expect("local name").is_some() {
            items.push(node.clone());
        }
        child = node.next_sibling().expect("next sibling");
    }
    // `-space-x-2`: `margin-inline-end: -0.5rem` on every child but the
    // last; `*:data-[slot=avatar]:ring-2 ring-background` on the avatars.
    let last = items.len().saturating_sub(1);
    for (index, item) in items.iter().enumerate() {
        if index < last {
            set(item, &[("margin-right", "-8px")]);
        }
        if item
            .get_attribute("data-slot")
            .expect("data-slot")
            .as_deref()
            == Some("avatar")
        {
            background_ring(item, theme);
        }
    }

    // `group-has-data-[size=lg]/avatar-group:size-10` and
    // `group-has-data-[size=sm]/avatar-group:size-6`, in that order, so a
    // group holding both sizes gets the small count.
    let sizes: Vec<AvatarSize> = descendants_with_slot(&group, "avatar")
        .iter()
        .filter_map(|avatar| {
            let name = avatar.get_attribute("data-size").expect("data-size")?;
            AvatarSize::from_name(&name)
        })
        .collect();
    let count_size = if sizes.contains(&AvatarSize::Sm) {
        AvatarSize::Sm
    } else if sizes.contains(&AvatarSize::Lg) {
        AvatarSize::Lg
    } else {
        AvatarSize::Default
    };
    let pixels = count_size.pixels();
    for count in descendants_with_slot(&group, "avatar-group-count") {
        set(&count, &[("width", pixels), ("height", pixels)]);
    }
    ViewNode::Element(group)
}

/// The circle ending an [`AvatarGroup`] with how many avatars are not shown,
/// such as `+3`.
#[allow(non_snake_case)]
#[component]
pub fn AvatarGroupCount(children: Vec<ViewNode>) -> ViewNode {
    let theme = current_theme();
    let count = element(
        "div",
        "avatar-group-count",
        &[
            ("position", "relative"),
            ("display", "flex"),
            ("width", "32px"),
            ("height", "32px"),
            ("flex-shrink", "0"),
            ("align-items", "center"),
            ("justify-content", "center"),
            ("border-radius", "9999px"),
        ],
    );
    set(&count, TEXT_SM);
    set_color(&count, "background-color", theme.muted);
    set_color(&count, "color", theme.muted_foreground);
    background_ring(&count, theme);
    mount(&count, children);
    ViewNode::Element(count)
}

#[cfg(test)]
mod tests {
    use div::{with_document, Document};

    use super::*;
    use crate::with_theme;

    fn page(theme: Theme, build: impl FnOnce() -> ViewNode) -> Document {
        let document = Document::new(400, 300).unwrap();
        with_document(&document, || {
            let view = with_theme(theme, build);
            mount_view(&document.body(), view);
        });
        document.update_all().unwrap();
        document
    }

    fn slot(document: &Document, name: &str) -> Vec<Element> {
        descendants_with_slot(&document.body(), name)
    }

    fn rect(element: &Element) -> (f32, f32, f32, f32) {
        let rect = element.bounding_rect().unwrap().expect("a box");
        (rect.x, rect.y, rect.width, rect.height)
    }

    fn avatar(size: AvatarSize, initials: &'static str) -> ViewNode {
        view! {
            <Avatar size={size}>
                <AvatarFallback>{initials}</AvatarFallback>
            </Avatar>
        }
    }

    #[test]
    fn the_three_sizes_are_24_32_and_40_pixels() {
        for (size, pixels) in [
            (AvatarSize::Sm, 24.0),
            (AvatarSize::Default, 32.0),
            (AvatarSize::Lg, 40.0),
        ] {
            let document = page(Theme::LIGHT, || avatar(size, "CN"));
            let root = &slot(&document, "avatar")[0];
            assert_eq!(
                root.get_attribute("data-size").unwrap().as_deref(),
                Some(size.name())
            );
            let (_, _, width, height) = rect(root);
            assert_eq!((width, height), (pixels, pixels), "{size:?}");
            // `size-full`: the fallback fills the circle.
            let (_, _, width, height) = rect(&slot(&document, FALLBACK_SLOT)[0]);
            assert_eq!((width, height), (pixels, pixels), "{size:?} fallback");
        }
    }

    #[test]
    fn the_fallback_shows_initials_in_muted_colors() {
        let document = page(Theme::DARK, || avatar(AvatarSize::Default, "CN"));
        let fallback = &slot(&document, FALLBACK_SLOT)[0];
        assert_eq!(fallback.text_content().unwrap(), "CN");
        let style = fallback.computed_style().unwrap();
        assert_eq!(style.background_color, Theme::DARK.muted.color());
        assert_eq!(style.color, Theme::DARK.muted_foreground.color());
        assert_eq!(style.font_size, 14.0, "text-sm");

        // `group-data-[size=sm]/avatar:text-xs`.
        let document = page(Theme::LIGHT, || avatar(AvatarSize::Sm, "AB"));
        let fallback = &slot(&document, FALLBACK_SLOT)[0];
        assert_eq!(fallback.computed_style().unwrap().font_size, 12.0);
    }

    #[test]
    fn an_available_image_replaces_the_fallback_and_a_missing_one_does_not() {
        let document = Document::new(400, 300).unwrap();
        // A 1x1 opaque pixel in Div's raw RGBA8 transport.
        let mut bytes = b"OUIR\x01\0\0\0".to_vec();
        bytes.extend(1_u32.to_le_bytes());
        bytes.extend(1_u32.to_le_bytes());
        bytes.extend([200, 100, 50, 255]);
        let source = document
            .register_image_resource("avatar.rgba", "image/x-openui-rgba8", "test-pixel", bytes)
            .unwrap();
        let missing = ImageResourceId::new(source.0 + 1);
        with_document(&document, || {
            let view = view! {
                <div>
                    <Avatar size={AvatarSize::Default}>
                        <AvatarImage source={source} alt={"shadcn"} />
                        <AvatarFallback>"CN"</AvatarFallback>
                    </Avatar>
                    <Avatar size={AvatarSize::Default}>
                        <AvatarImage source={missing} alt={"nobody"} />
                        <AvatarFallback>"AB"</AvatarFallback>
                    </Avatar>
                </div>
            };
            mount_view(&document.body(), view);
        });
        document.update_all().unwrap();
        let avatars = slot(&document, "avatar");
        let images = descendants_with_slot(&avatars[0], IMAGE_SLOT);
        assert_eq!(images.len(), 1);
        assert_eq!(
            images[0].get_attribute("alt").unwrap().as_deref(),
            Some("shadcn")
        );
        assert!(descendants_with_slot(&avatars[0], FALLBACK_SLOT).is_empty());
        let (_, _, width, height) = rect(&images[0]);
        assert_eq!((width, height), (32.0, 32.0), "size-full");

        assert!(descendants_with_slot(&avatars[1], IMAGE_SLOT).is_empty());
        assert_eq!(avatars[1].text_content().unwrap(), "AB");
    }

    #[test]
    fn a_group_overlaps_its_avatars_by_8_pixels_with_a_2px_background_ring() {
        for theme in [Theme::LIGHT, Theme::DARK] {
            let document = page(theme, || {
                view! {
                    <AvatarGroup>
                        {avatar(AvatarSize::Lg, "CN")}
                        {avatar(AvatarSize::Lg, "AB")}
                        {avatar(AvatarSize::Lg, "ER")}
                        <AvatarGroupCount>"+3"</AvatarGroupCount>
                    </AvatarGroup>
                }
            });
            let avatars = slot(&document, "avatar");
            let count = &slot(&document, "avatar-group-count")[0];
            let x: Vec<f32> = avatars.iter().map(|avatar| rect(avatar).0).collect();
            assert_eq!(x[1] - x[0], 32.0, "40px wide, -8px margin");
            assert_eq!(x[2] - x[1], 32.0);
            // The count follows the large avatars: `size-10`.
            let (count_x, _, width, height) = rect(count);
            assert_eq!(count_x - x[2], 32.0);
            assert_eq!((width, height), (40.0, 40.0));
            assert_eq!(count.text_content().unwrap(), "+3");

            for ringed in avatars.iter().chain([count]) {
                let shadows = ringed.computed_style().unwrap().box_shadow.clone();
                assert_eq!(shadows.len(), 1);
                let shadow = &shadows[0];
                assert_eq!(
                    (
                        shadow.offset_x,
                        shadow.offset_y,
                        shadow.blur_radius,
                        shadow.spread_radius,
                        shadow.inset
                    ),
                    (0.0, 0.0, 0.0, 2.0, false)
                );
                assert_eq!(shadow.color, theme.background.color());
            }
        }
    }

    #[test]
    fn an_avatar_alone_has_no_ring_and_a_default_group_count_is_32_pixels() {
        let document = page(Theme::LIGHT, || {
            view! {
                <div>
                    {avatar(AvatarSize::Default, "CN")}
                    <AvatarGroup>
                        {avatar(AvatarSize::Default, "AB")}
                        <AvatarGroupCount>"+1"</AvatarGroupCount>
                    </AvatarGroup>
                </div>
            }
        });
        let alone = &slot(&document, "avatar")[0];
        assert!(alone.computed_style().unwrap().box_shadow.is_empty());
        let count = &slot(&document, "avatar-group-count")[0];
        assert_eq!(rect(count).2, 32.0);
        // The last child keeps its margin.
        let grouped = &slot(&document, "avatar")[1];
        assert_eq!(rect(count).0 - rect(grouped).0, 24.0);
    }

    #[test]
    fn the_badge_sits_on_the_bottom_right_and_follows_the_avatar_size() {
        for (size, pixels) in [
            (AvatarSize::Sm, 8.0),
            (AvatarSize::Default, 10.0),
            (AvatarSize::Lg, 12.0),
        ] {
            let document = page(Theme::LIGHT, || {
                view! {
                    <Avatar size={size}>
                        <AvatarFallback>"CN"</AvatarFallback>
                        <AvatarBadge />
                    </Avatar>
                }
            });
            let (x, y, width, height) = rect(&slot(&document, "avatar")[0]);
            let badge = &slot(&document, "avatar-badge")[0];
            let (badge_x, badge_y, badge_width, badge_height) = rect(badge);
            assert_eq!((badge_width, badge_height), (pixels, pixels), "{size:?}");
            assert_eq!(badge_x + badge_width, x + width);
            assert_eq!(badge_y + badge_height, y + height);
            let style = badge.computed_style().unwrap();
            assert_eq!(style.background_color, Theme::LIGHT.primary.color());
            assert_eq!(style.box_shadow[0].spread_radius, 2.0);
        }
    }
}
