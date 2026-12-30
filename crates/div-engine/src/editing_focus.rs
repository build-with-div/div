//! Where focus puts the caret of an editing host, as recorded in
//! `editing-host-focus-v1/caret-linux.json`.

use super::*;

impl Engine {
    /// Put the caret at the start of an editing host that a script or a key
    /// has focused. A selection that begins in the host stays.
    pub fn focus_editing_host(&mut self, focused: NodeHandle) -> Result<(), EngineError> {
        if self.editing_host_for_typing(focused)? != Some(focused) {
            return Ok(());
        }
        self.update()?;
        let root = self.resolve(focused)?;
        if self
            .page_selection()
            .is_some_and(|selection| self.point_is_in_editing_host(focused, selection.anchor))
        {
            return Ok(());
        }
        match self.first_caret_place(root)? {
            Some(caret) => self.set_page_selection(caret, caret)?,
            None => self.clear_page_selection(),
        };
        Ok(())
    }

    /// The editing host that a selection from a script focuses: the one that
    /// it begins in, unless that has the focus.
    pub fn editing_host_to_focus(&self) -> Option<NodeHandle> {
        let anchor = self.resolve(self.page_selection()?.anchor.node).ok()?;
        let host = self.page_point((self.editing_root_of(anchor)?, 0))?.node;
        (self.focused() != Some(host)).then_some(host)
    }

    /// The first place in a host with something to show, or the host itself
    /// while it has no blocks.
    fn first_caret_place(&self, root: NodeId) -> Result<Option<PagePoint>, EngineError> {
        let mut pending = vec![root];
        let mut blocks = false;
        while let Some(node) = pending.pop() {
            let data = self.document.node(node);
            if data.style.display == Display::None {
                continue;
            }
            if let Some(text) = data.text.as_deref() {
                // White space at the start of a line does not show.
                let shown = match data.style.white_space_collapse {
                    WhiteSpaceCollapse::Collapse => text
                        .trim_start_matches(|character: char| character.is_ascii_whitespace())
                        .len(),
                    _ => text.len(),
                };
                if shown > 0 && !self.is_space_between_blocks(node) {
                    return Ok(self.page_point((node, text.len() - shown)));
                }
                continue;
            }
            if data.tag == ElementTag::Break
                || data.form_control.is_some()
                || data.replaced.is_some()
                || editable_attribute(&self.document, node) == Some(false)
            {
                return match self.page_point((node, 0)) {
                    Some(point) => self.editing_gap_before(point.node).map(Some),
                    None => Ok(None),
                };
            }
            blocks |= node != root && has_own_lines(data.style.display);
            let start = pending.len();
            pending.extend(authored_children(&self.document, node));
            pending[start..].reverse();
        }
        Ok((!blocks).then(|| self.page_point((root, 0))).flatten())
    }
}
