//! Blockification (CSS 2.1 §9.7, CSS Display 3 §2.7). An absolutely or fixed
//! positioned box, a float, the root element and a flex or grid item compute
//! a block-level `display`: an inline-level one becomes its block-level
//! counterpart, and a layout-internal one (a table part) becomes `block`.
//! Pinned Chromium 147 agrees for every display it records in
//! `tests/fidelity/fixtures/blockify-v1`.
//!
//! `display: contents` on an element that isn't drawn as a box around its
//! children computes to `none` in the same pass.

use div_dom::{ElementTag, Namespace, NodeId, PseudoElementKind};
use div_style::{ComputedStyle, Display, Float};

use crate::Engine;

/// The block-level `display` of a blockified box.
pub(crate) fn blockified(display: Display) -> Display {
    match display {
        Display::Inline
        | Display::InlineBlock
        | Display::TableRowGroup
        | Display::TableHeaderGroup
        | Display::TableFooterGroup
        | Display::TableRow
        | Display::TableCell
        | Display::TableColumnGroup
        | Display::TableColumn
        | Display::TableCaption => Display::Block,
        Display::InlineFlex => Display::Flex,
        Display::InlineGrid => Display::Grid,
        Display::InlineTable => Display::Table,
        Display::WebkitInlineBox => Display::WebkitBox,
        Display::None
        | Display::Block
        | Display::Flex
        | Display::Grid
        | Display::FlowRoot
        | Display::WebkitBox
        | Display::Table
        | Display::ListItem
        | Display::Contents => display,
    }
}

impl Engine {
    /// Blockify `style`, `node`'s new computed style, where its position,
    /// float, place as the root or parent box asks for it, and keep the
    /// display it had in `original_display` when that changes it. `parent_display` reads the
    /// computed display of an ancestor, this pass's if it has one.
    pub(crate) fn blockify(
        &self,
        node: NodeId,
        style: &mut ComputedStyle,
        parent_display: impl Fn(NodeId) -> Display,
    ) {
        let data = self.document.node(node);
        let original = style.display_before_blockification();
        let element = data.tag != ElementTag::Text
            && matches!(
                data.pseudo_kind,
                None | Some(PseudoElementKind::Before | PseudoElementKind::After)
            );
        let blockify = element
            && (style.position.is_absolutely_positioned()
                || style.float != Float::None
                || Some(node) == self.document.document_element()
                || self.is_flex_or_grid_item(node, &parent_display));
        let display = if original == Display::Contents && element && self.is_unusual(node) {
            Display::None
        } else if blockify {
            if *style.webkit_box_display() && original == Display::InlineBlock {
                Display::FlowRoot
            } else {
                blockified(original)
            }
        } else {
            original
        };
        let recorded = (display != original).then_some(original);
        if (display, recorded) != (style.display, style.original_display) {
            style.update_derived(|fields| {
                fields.display = display;
                fields.original_display = recorded;
            });
        }
    }

    /// Whether an element is one of the "unusual elements" that
    /// `display: contents` hides (CSS Display 3, appendix B): replaced
    /// elements and controls, line breaks, an `svg` outside other SVG content
    /// and what is not a container in it, and MathML. Pinned Chromium agrees
    /// for the elements in `tests/fidelity/fixtures/display-contents-v1`.
    fn is_unusual(&self, node: NodeId) -> bool {
        let data = self.document.node(node);
        let name = data.local_name().unwrap_or("");
        match data.namespace {
            Namespace::Html => matches!(
                name,
                "audio"
                    | "br"
                    | "canvas"
                    | "embed"
                    | "iframe"
                    | "img"
                    | "input"
                    | "meter"
                    | "object"
                    | "progress"
                    | "select"
                    | "textarea"
                    | "video"
                    | "wbr"
            ),
            Namespace::Svg if name == "svg" => {
                data.parent.is_none() || {
                    let parent = self.document.node(data.parent);
                    parent.namespace != Namespace::Svg
                        || parent.local_name() == Some("foreignObject")
                }
            }
            Namespace::Svg => !matches!(name, "g" | "use" | "tspan"),
            Namespace::MathMl => true,
        }
    }

    /// Whether `node`'s parent box, past any `display: contents` ancestors,
    /// is a flex or grid container.
    fn is_flex_or_grid_item(
        &self,
        node: NodeId,
        parent_display: &impl Fn(NodeId) -> Display,
    ) -> bool {
        let mut parent = self.document.node(node).parent;
        while !parent.is_none() {
            match parent_display(parent) {
                Display::Contents => parent = self.document.node(parent).parent,
                display => {
                    return matches!(
                        display,
                        Display::Flex | Display::InlineFlex | Display::Grid | Display::InlineGrid
                    )
                }
            }
        }
        false
    }
}
