//! Finding text in the page, as `window.find()` does: the match becomes the
//! page's selection. Inert content isn't found (form-extras-v1, `inert`);
//! neither is the text of form fields.

use crate::page_text::{ItemKind, PageText};
use crate::{Engine, EngineError};

impl Engine {
    /// Find `query` after the selection (before it with `backwards`), from
    /// the start (the end) again with `wrap`, and select it. Returns whether
    /// it was found.
    pub fn find_text(
        &mut self,
        query: &str,
        case_sensitive: bool,
        backwards: bool,
        wrap: bool,
    ) -> Result<bool, EngineError> {
        if query.is_empty() {
            return Ok(false);
        }
        self.update()?;
        let Some(page) = PageText::build(self) else {
            return Ok(false);
        };
        let fold = |c: char| {
            if case_sensitive {
                c
            } else {
                c.to_lowercase().next().unwrap_or(c)
            }
        };
        // Each character with the item it comes from; `None` stands between
        // blocks and for what can't be found.
        let mut text: Vec<(Option<char>, usize)> = Vec::new();
        for (index, item) in page.items.iter().enumerate() {
            let findable = matches!(item.kind, ItemKind::Char | ItemKind::Space)
                && !self.node_has_inert_attribute(item.node)
                && self
                    .node_slots
                    .get(&self.document.node(item.node).parent)
                    .map(|slot| self.handle_for_slot(*slot))
                    .is_none_or(|parent| !self.is_inert(parent));
            if findable {
                text.extend(page.shown(index).chars().map(|c| (Some(fold(c)), index)));
            } else {
                text.push((None, index));
            }
        }
        let wanted: Vec<char> = query.chars().map(fold).collect();
        let matches_at = |start: usize| {
            start + wanted.len() <= text.len()
                && wanted
                    .iter()
                    .zip(&text[start..])
                    .all(|(want, (have, _))| *have == Some(*want))
        };
        let selected = self.selected_gaps(&page);
        // The search starts past the selection's start, so that a repeat
        // finds the next match.
        let first_item = |gap: usize| text.iter().position(|(_, item)| *item >= gap);
        let starts: Vec<usize> = (0..text.len()).filter(|start| matches_at(*start)).collect();
        let found = if backwards {
            let limit = selected
                .and_then(|(from, _)| first_item(from))
                .unwrap_or(text.len());
            starts
                .iter()
                .rev()
                .find(|start| **start < limit)
                .or_else(|| wrap.then(|| starts.last()).flatten())
        } else {
            let after = selected
                .and_then(|(from, _)| first_item(from))
                .map_or(0, |start| start + 1);
            starts
                .iter()
                .find(|start| **start >= after)
                .or_else(|| wrap.then(|| starts.first()).flatten())
        };
        let Some(&start) = found else {
            return Ok(false);
        };
        let (first, last) = (text[start].1, text[start + wanted.len() - 1].1);
        let anchor = page
            .start_place(first)
            .and_then(|place| self.page_point(place));
        let focus = page
            .end_place(last + 1)
            .and_then(|place| self.page_point(place));
        let (Some(anchor), Some(focus)) = (anchor, focus) else {
            return Ok(false);
        };
        self.set_page_selection(anchor, focus)?;
        Ok(true)
    }
}
