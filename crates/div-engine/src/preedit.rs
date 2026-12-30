//! The IME selection is relative to the current preview. Keep the full
//! replacement range separately for the next update, cancellation and undo.

use super::*;
use crate::interaction::scalar_boundary as offset;
use crate::SelectionDirection;

impl Engine {
    /// Update a control and place the selection inside the replacement using
    /// UTF-8 byte offsets supplied by the input method.
    pub fn update_control_preedit(
        &mut self,
        target: NodeHandle,
        text: &str,
        cursor: Option<(usize, usize)>,
    ) -> Result<(), EngineError> {
        self.update_composition(target, text)?;
        if let Some((anchor, focus)) = cursor {
            let control = self
                .controls
                .get_mut(&target.index)
                .ok_or(EngineError::NotEditable)?;
            let (start, end) = control.composition.ok_or(EngineError::NotEditable)?;
            let at = |byte| {
                let prefix = &text[..offset(text, byte)];
                // Single-line inputs strip CR and LF when inserting the preview.
                let length = if text.len() == end - start {
                    prefix.len()
                } else {
                    prefix
                        .bytes()
                        .filter(|b| !matches!(b, b'\r' | b'\n'))
                        .count()
                };
                start + length
            };
            let direction = if anchor > focus {
                SelectionDirection::Backward
            } else {
                SelectionDirection::Forward
            };
            control.select((at(anchor), at(focus), direction));
            self.sync_selection_attributes(target);
        }
        Ok(())
    }

    /// Update an editing host and move only the visible page selection.
    pub fn update_host_preedit(
        &mut self,
        host: NodeHandle,
        text: &str,
        cursor: Option<(usize, usize)>,
    ) -> Result<bool, EngineError> {
        let changed = self.update_host_composition(host, text)?;
        let preview = self
            .page_selection
            .host_history
            .composition
            .as_ref()
            .filter(|c| c.host == host)
            .and_then(|c| c.preview);
        if let (Some(range), Some((anchor, focus))) = (preview, cursor) {
            if !range.is_collapsed()
                && range.anchor.node == range.focus.node
                && self.is_editing_text(range.anchor.node)
            {
                let value = self.text_data(range.anchor.node)?;
                let inserted = value
                    .get(range.anchor.offset..range.focus.offset)
                    .ok_or(EngineError::InvalidSelection)?;
                let point = |byte| {
                    let byte = offset(text, byte);
                    // A space may have become a non-breaking space.
                    let inner = if byte == text.len() {
                        inserted.len()
                    } else {
                        offset(inserted, byte)
                    };
                    PagePoint {
                        node: range.anchor.node,
                        offset: range.anchor.offset + inner,
                    }
                };
                self.set_page_selection(point(anchor), point(focus))?;
            }
        }
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preedit_offsets_never_split_a_scalar_or_run_past_the_preview() {
        assert_eq!(offset("a日", 3), 1);
        assert_eq!(offset("a日", usize::MAX), 4);
    }

    #[test]
    fn preedit_selection_survives_line_stripping_and_commits_as_one_edit() {
        let mut engine =
            Engine::new(crate::ViewportMetrics::from_logical_size(320.0, 100.0, 1.0).unwrap())
                .unwrap();
        let field = engine.create_element(ElementTag::Input).unwrap();
        engine.append_child(engine.root(), field).unwrap();
        engine.set_control_value(field, "abcd").unwrap();
        engine.set_selection(field, 1, 3).unwrap();
        engine
            .update_control_preedit(field, "あ\r\n日本", Some((8, 3)))
            .unwrap();
        let state = engine.control_state(field).unwrap().unwrap();
        assert_eq!(state.value, "aあ日本d");
        assert_eq!(state.composition, Some((1, 10)));
        assert_eq!((state.selection_anchor, state.selection_focus), (7, 4));
        engine.commit_composition(field, "本").unwrap();
        assert_eq!(engine.control_state(field).unwrap().unwrap().value, "a本d");
        engine.edit_text(field, crate::EditCommand::Undo).unwrap();
        assert_eq!(engine.control_state(field).unwrap().unwrap().value, "abcd");
    }
}
