//! Hyperlinks (HTML "Links"): an HTML `a` or `area` element with an `href`
//! attribute. A link takes focus from a click, script or Tab (HTML "Focus":
//! the focusable areas include `a` and `area` elements with an `href`), and
//! Enter clicks it, Space does not, as pinned Chromium 147 does
//! (`tests/fidelity/fixtures/click-focus-v1/chromium-windows.json`).

use div_dom::Namespace;

use crate::{Engine, NodeHandle};

impl Engine {
    /// Whether `handle` is a hyperlink: an HTML `a` or `area` with `href`.
    pub fn is_link(&self, handle: NodeHandle) -> bool {
        self.is_anchor(handle) && matches!(self.attribute(handle, "href"), Ok(Some(_)))
    }

    /// Whether `handle` is an HTML `a` or `area`, with or without `href`.
    pub(crate) fn is_anchor(&self, handle: NodeHandle) -> bool {
        self.namespace(handle) == Ok(Some(Namespace::Html))
            && matches!(self.local_name(handle), Ok(Some("a" | "area")))
    }
}
