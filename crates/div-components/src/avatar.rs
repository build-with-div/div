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
//! The fallback shows until the image has loaded, and stays when it cannot
//! be loaded; see [`crate::primitives::avatar`].
//!
//! Not built: `select-none` of the badge; the badge's and the count's
//! `[&>svg]` icon sizes (lucide icons wait for inline SVG drawing).
//! `-space-x-2` is `margin-inline-end`,
//! set as `margin-right` because Div has no logical margins, so it is right
//! only in left-to-right text.

use std::path::{Path, PathBuf};

use div::prelude::*;
use div::{AttributeValue, Image};

use crate::css::{element, set, set_box_shadow, set_color};
use crate::primitives::avatar::{
    delay_fallback, descendants_with_slot, follow_image, show_image_or_fallback, show_part,
    AVATAR_SLOT, FALLBACK_SLOT, IMAGE_SLOT,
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
/// [`AvatarFallback`] and optionally an [`AvatarBadge`]. The fallback shows
/// until the image has loaded.
#[allow(non_snake_case)]
#[component]
pub fn Avatar(
    #[prop(default = AvatarSize::Default)] size: AvatarSize,
    children: Vec<ViewNode>,
) -> ViewNode {
    let pixels = size.pixels();
    let avatar = element(
        "span",
        AVATAR_SLOT,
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

/// Where an [`AvatarImage`] gets its picture.
#[derive(Clone)]
pub enum AvatarSource {
    /// The text of `src`: what the app's resource provider names, or with
    /// divui's `async` feature a `file:` URL, and with `http` a web address.
    Src(String),
    /// A picture in memory, which shows at once.
    Image(Image),
    /// A `src` that changes.
    Signal(Signal<String>),
}

impl From<&str> for AvatarSource {
    fn from(src: &str) -> Self {
        Self::Src(src.to_owned())
    }
}

impl From<String> for AvatarSource {
    fn from(src: String) -> Self {
        Self::Src(src)
    }
}

/// The file at this path, as `<img src={path}>` takes one.
impl From<&Path> for AvatarSource {
    fn from(path: &Path) -> Self {
        Self::Src(path.attribute_value("src").unwrap_or_default())
    }
}

impl From<PathBuf> for AvatarSource {
    fn from(path: PathBuf) -> Self {
        Self::from(path.as_path())
    }
}

impl From<Image> for AvatarSource {
    fn from(image: Image) -> Self {
        Self::Image(image)
    }
}

impl From<&Image> for AvatarSource {
    fn from(image: &Image) -> Self {
        Self::Image(image.clone())
    }
}

impl From<Signal<String>> for AvatarSource {
    fn from(src: Signal<String>) -> Self {
        Self::Signal(src)
    }
}

/// The avatar's picture, an `<img>`. It loads in the background and shows in
/// place of the [`AvatarFallback`] once it is there.
#[allow(non_snake_case)]
#[component]
pub fn AvatarImage(
    #[prop(into)] src: AvatarSource,
    #[prop(default = String::new(), into)] alt: String,
) -> ViewNode {
    let image = element(
        "img",
        IMAGE_SLOT,
        &[
            ("aspect-ratio", "1 / 1"),
            ("width", "100%"),
            ("height", "100%"),
        ],
    );
    image.set_attribute("alt", &alt).expect("set alt");
    follow_image(&image);
    match src {
        AvatarSource::Src(src) => image.set_attribute("src", &src).expect("set src"),
        AvatarSource::Image(picture) => image.set_image(&picture).expect("set src"),
        AvatarSource::Signal(src) => {
            let weak = image.downgrade();
            create_effect(move || {
                let src = src.get();
                if let Some(image) = weak.upgrade() {
                    image.set_attribute("src", &src).expect("set src");
                    show_part(&image);
                }
            });
        }
    }
    ViewNode::Element(image)
}

/// What the avatar shows without an image, usually initials. With `delay_ms`
/// it waits that long first, for an image that may load quickly.
#[allow(non_snake_case)]
#[component]
pub fn AvatarFallback(
    #[prop(default = 0.0)] delay_ms: f64,
    children: Vec<ViewNode>,
) -> ViewNode {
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
    if delay_ms > 0.0 {
        delay_fallback(&fallback, delay_ms);
    }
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
    use crate::primitives::avatar::{loading_status, ImageLoadingStatus};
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

    /// A 40 by 20 picture.
    const PICTURE: &[u8] =
        br#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><path d="M0 0h9v9z"/></svg>"#;

    /// Which of an avatar's image and fallback have a box.
    fn shown(document: &Document) -> (bool, bool) {
        let shows = |name| slot(document, name)[0].bounding_rect().unwrap().is_some();
        (shows(IMAGE_SLOT), shows(FALLBACK_SLOT))
    }

    /// Let the events of this turn out, as the event loop does.
    fn turn(document: &Document) {
        document.dispatch_pending_events().unwrap();
        document.update_all().unwrap();
    }

    #[test]
    fn an_image_in_memory_shows_at_once_and_fills_the_avatar() {
        let picture = Image::from_bytes(PICTURE).unwrap();
        let document = page(Theme::LIGHT, || {
            view! {
                <Avatar>
                    <AvatarImage src={&picture} alt={"shadcn"} />
                    <AvatarFallback>"CN"</AvatarFallback>
                </Avatar>
            }
        });
        assert_eq!(shown(&document), (true, false));
        let image = &slot(&document, IMAGE_SLOT)[0];
        assert_eq!(
            image.get_attribute("alt").unwrap().as_deref(),
            Some("shadcn")
        );
        let (_, _, width, height) = rect(image);
        assert_eq!((width, height), (32.0, 32.0), "size-full");
    }

    #[test]
    fn the_fallback_shows_until_load_after_error_and_for_a_new_source() {
        let document = Document::new(400, 300).unwrap();
        document
            .set_resource_provider(|name| (name == "cn.svg").then(|| PICTURE.to_vec()))
            .unwrap();
        let src = with_document(&document, || {
            let src = create_signal(String::from("cn.svg"));
            let view = view! {
                <Avatar>
                    <AvatarImage src={src} alt={"shadcn"} />
                    <AvatarFallback>"CN"</AvatarFallback>
                </Avatar>
            };
            mount_view(&document.body(), view);
            src
        });
        let image = slot(&document, IMAGE_SLOT)[0].clone();
        assert_eq!(loading_status(&image).unwrap(), ImageLoadingStatus::Loading);
        document.update_all().unwrap();
        turn(&document);
        assert_eq!(loading_status(&image).unwrap(), ImageLoadingStatus::Loaded);
        assert_eq!(shown(&document), (true, false));

        with_document(&document, || src.set(String::from("nobody.png")));
        assert_eq!(loading_status(&image).unwrap(), ImageLoadingStatus::Loading);
        document.update_all().unwrap();
        assert_eq!(shown(&document), (false, true), "it starts over");
        turn(&document);
        assert_eq!(loading_status(&image).unwrap(), ImageLoadingStatus::Error);
        assert_eq!(shown(&document), (false, true), "an error keeps it");

        with_document(&document, || src.set(String::from("cn.svg")));
        document.update_all().unwrap();
        turn(&document);
        assert_eq!(shown(&document), (true, false));
    }

    #[test]
    fn a_delayed_fallback_waits_for_its_time() {
        let document = page(Theme::LIGHT, || {
            view! {
                <Avatar>
                    <AvatarImage src={"nobody.png"} />
                    <AvatarFallback delay_ms={300.0}>"CN"</AvatarFallback>
                </Avatar>
            }
        });
        let start = document.get_time().unwrap();
        turn(&document);
        assert_eq!(shown(&document), (false, false));
        document.begin_frame(start + 299.0).unwrap();
        assert_eq!(shown(&document), (false, false));
        document.begin_frame(start + 301.0).unwrap();
        document.update_all().unwrap();
        assert_eq!(shown(&document), (false, true));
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
