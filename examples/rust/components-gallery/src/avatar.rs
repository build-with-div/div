//! Avatar examples: the three sizes, an image, a badge and a group with a
//! count.

use div::prelude::*;
use div::Image;
use div_components::{
    Avatar, AvatarBadge, AvatarBadgeProps, AvatarFallback, AvatarFallbackProps, AvatarGroup,
    AvatarGroupCount, AvatarGroupCountProps, AvatarGroupProps, AvatarImage, AvatarImageProps,
    AvatarProps, AvatarSize,
};

use crate::row;

/// A 64x64 picture drawn for the gallery, so the image example needs no
/// network and no file: a figure of two squares on an indigo square.
const PICTURE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><rect width="64" height="64" fill="#6366f1"/><rect x="22" y="12" width="20" height="20" fill="#e0e7ff"/><rect x="12" y="38" width="40" height="26" fill="#e0e7ff"/></svg>"##;

fn initials(size: AvatarSize, text: &'static str) -> ViewNode {
    view! {
        <Avatar size={size}>
            <AvatarFallback>{text}</AvatarFallback>
        </Avatar>
    }
}

/// The avatar examples.
pub fn section() -> ViewNode {
    let picture = Image::from_bytes(PICTURE).expect("the avatar picture");
    row(vec![
        initials(AvatarSize::Sm, "CN"),
        initials(AvatarSize::Default, "CN"),
        initials(AvatarSize::Lg, "CN"),
        view! {
            <Avatar size={AvatarSize::Default}>
                <AvatarImage src={picture} alt={"A drawn figure"} />
                <AvatarFallback>"CN"</AvatarFallback>
            </Avatar>
        },
        view! {
            <Avatar size={AvatarSize::Lg}>
                <AvatarFallback>"AB"</AvatarFallback>
                <AvatarBadge />
            </Avatar>
        },
        view! {
            <AvatarGroup>
                {initials(AvatarSize::Default, "CN")}
                {initials(AvatarSize::Default, "AB")}
                {initials(AvatarSize::Default, "ER")}
                <AvatarGroupCount>"+3"</AvatarGroupCount>
            </AvatarGroup>
        },
    ])
}
