//! Release view-side state when text replaces a subtree in the engine.

use crate::{Document, Error};
use div_engine::NodeHandle;

impl Document {
    pub(crate) fn replace_element_text(&self, handle: NodeHandle, text: &str) -> Result<(), Error> {
        self.validate_text_replacement(handle)?;
        if self
            .with_engine(|engine| engine.children(handle))??
            .is_empty()
        {
            return self.with_engine_mut(|engine| engine.set_text_content(handle, text));
        }
        let descendants = self.with_engine(|engine| engine.owned_subtree_handles(handle))??;
        let mut listeners = self
            .inner
            .listeners
            .try_borrow_mut()
            .map_err(|_| Error::ReentrantMutation)?;
        let mut retired = Vec::new();
        if listeners.has_any(&descendants) {
            retired
                .try_reserve(descendants.len())
                .map_err(|_| crate::document::listener_allocation_error())?;
        }
        let result = self.with_engine_mut(|engine| engine.set_text_content(handle, text));
        // Even if creating the new text node failed, some children may have
        // been removed. Skip any handles that are still valid.
        let mut removed = descendants;
        self.with_engine(|engine| {
            removed.retain(|node| node.downgrade().upgrade(engine).is_err())
        })?;
        listeners.remove_nodes(&removed, &mut retired);
        drop(listeners);
        self.forget_removed_image_elements(&removed);
        self.forget_outputs(&removed);
        self.forget_reset_callbacks(&removed);
        drop(retired);
        result
    }
}
