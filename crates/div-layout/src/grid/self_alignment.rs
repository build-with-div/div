//! The alignment of an item in its area, resolved to the start and end of the
//! grid's axes (CSS Align 3, section 6.1).

use div_geometry::WritingDirectionMode;
use div_style::{ComputedStyle, ContentAlignment, ContentPosition, ItemPosition};

use super::alignment::resolved_self_alignment;
use super::subgrid::runs_forward;

/// `justify-self` or `align-self` of an item of a grid with `direction`, where
/// `self-start`, `self-end`, `left` and `right` became `start` or `end`.
pub(crate) fn item_alignment(
    item: &ComputedStyle,
    container: &ComputedStyle,
    direction: WritingDirectionMode,
    columns: bool,
    normal_uses_start: bool,
) -> ItemPosition {
    let position = if columns {
        resolved_self_alignment(item.justify_self, container.justify_items, normal_uses_start)
    } else {
        resolved_self_alignment(item.align_self, container.align_items, normal_uses_start)
    };
    let horizontal = columns == direction.is_horizontal();
    let forward = runs_forward(direction, columns);
    let same_side = match position {
        ItemPosition::SelfStart | ItemPosition::SelfEnd => {
            let own = item.direction.writing_direction(item.writing_mode);
            let own_forward = runs_forward(own, own.is_horizontal() == horizontal);
            (own_forward == forward) == (position == ItemPosition::SelfStart)
        }
        // Only a horizontal axis has a left and a right side.
        ItemPosition::Left => forward || !horizontal,
        ItemPosition::Right => !forward || !horizontal,
        ItemPosition::FlexStart => true,
        ItemPosition::FlexEnd => false,
        _ => return position,
    };
    if same_side {
        ItemPosition::Start
    } else {
        ItemPosition::End
    }
}

/// `justify-content` or `align-content` of a grid with `direction`, where
/// `left` and `right` became `start` or `end`.
pub(super) fn content_position(
    alignment: ContentAlignment,
    direction: WritingDirectionMode,
    columns: bool,
) -> ContentAlignment {
    let horizontal = columns == direction.is_horizontal();
    let forward = runs_forward(direction, columns);
    let same_side = match alignment.position {
        ContentPosition::Left => forward || !horizontal,
        ContentPosition::Right => !forward || !horizontal,
        _ => return alignment,
    };
    ContentAlignment {
        position: if same_side {
            ContentPosition::Start
        } else {
            ContentPosition::End
        },
        ..alignment
    }
}
