//! Identify an editor even across native popup and window transitions.
impl crate::Document {
    pub(super) fn text_input_id(&self) -> Option<u128> {
        let node = match self.focused_editing_host().ok()? {
            Some(host) => host,
            None => {
                let target = self.editing_target().ok()??;
                let password = self
                    .with_engine(|engine| {
                        engine
                            .control_state(target)
                            .ok()
                            .flatten()
                            .map(|state| state.password)
                    })
                    .ok()??;
                if password {
                    return None;
                }
                target
            }
        };
        Some(
            (u128::from(node.document_id()) << 64)
                | (u128::from(node.index()) << 32)
                | u128::from(node.generation()),
        )
    }
}
