//! How a `select` takes pointer input and focus, as pinned Windows Chromium
//! 147 does (`tests/fidelity/fixtures/click-focus-v1/chromium-windows.json`).

use div_dom::ElementTag;

use crate::{Engine, EngineError, NodeHandle};

impl Engine {
    /// Whether `handle` matches `:focus-visible` even when a pointer focused
    /// it: a `select`, as a drop-down, with `size` or with `multiple`, or an
    /// editing host (`tests/fidelity/fixtures/editing-host-focus-v1`).
    pub(crate) fn focus_visible_after_pointer(&self, handle: NodeHandle) -> bool {
        self.resolve(handle).is_ok_and(|node| {
            self.document.node(node).tag == ElementTag::Select || self.is_editing_host(node)
        })
    }

    /// What a hit on `handle` hits: a closed drop-down `select` shows its
    /// options only once it opens, so a hit on one, or on anything inside
    /// one, is a hit on the select.
    pub(crate) fn closed_select_hit(&self, handle: NodeHandle) -> NodeHandle {
        let mut node = self.parent(handle).ok().flatten();
        while let Some(ancestor) = node {
            if self.element_tag(ancestor) == Ok(ElementTag::Select) {
                return if self.is_drop_down_select(ancestor).unwrap_or(false) {
                    ancestor
                } else {
                    handle
                };
            }
            node = self.parent(ancestor).ok().flatten();
        }
        handle
    }

    /// The element a press on `handle` focuses in its place: an option, or
    /// anything inside one, is not focused itself; its select is.
    pub fn press_focus_owner(&self, handle: NodeHandle) -> NodeHandle {
        let mut node = Some(handle);
        while let Some(current) = node {
            match self.element_tag(current) {
                Ok(ElementTag::Select) if current != handle => return current,
                Ok(ElementTag::Option | ElementTag::OptGroup) => {}
                _ if current == handle => {}
                _ => return handle,
            }
            node = self.parent(current).ok().flatten();
        }
        handle
    }

    /// A select without `multiple` whose display size is 1.
    fn is_drop_down_select(&self, select: NodeHandle) -> Result<bool, EngineError> {
        if self.attribute(select, "multiple")?.is_some() {
            return Ok(false);
        }
        let size = self
            .attribute(select, "size")?
            .and_then(|size| size.trim().parse::<u32>().ok())
            .filter(|size| *size > 0)
            .unwrap_or(1);
        Ok(size == 1)
    }
}
