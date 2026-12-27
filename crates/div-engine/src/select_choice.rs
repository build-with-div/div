//! Which option a drop-down select has selected as its options come and go:
//! HTML's selectedness setting algorithm. Recorded from pinned Chromium 147 in
//! `tests/fidelity/fixtures/native-popups-v1/lists-linux.json`.

use div_dom::{ElementTag, NodeId};

use crate::{Engine, EngineError, NodeHandle};

impl Engine {
    /// An option, or a group of them, was placed in `parent`. A drop-down
    /// that has no option selected yet selects its first enabled one, which
    /// stays selected when others are placed before it later.
    pub(crate) fn settle_placed_option(&mut self, parent: NodeHandle) -> Result<(), EngineError> {
        let select = match self.element_tag(parent)? {
            ElementTag::Select => parent,
            ElementTag::OptGroup => match self.parent(parent)? {
                Some(select) if self.element_tag(select)? == ElementTag::Select => select,
                _ => return Ok(()),
            },
            _ => return Ok(()),
        };
        let settled = self
            .controls
            .get(&select.index)
            .and_then(|control| control.settled_option);
        let stands = match settled {
            Some(option) => self.is_option_of(option, select),
            None => false,
        };
        if !stands {
            self.settle(select)?;
        }
        Ok(())
    }

    /// The select whose selected option leaves with `node`, which is that
    /// option or a group that holds it, and whether the option had been
    /// chosen rather than selected for want of another. To ask before `node`
    /// leaves.
    pub(crate) fn select_losing_its_choice(
        &self,
        node: NodeId,
    ) -> Result<Option<(NodeHandle, bool)>, EngineError> {
        let Some(index) = self.node_slots.get(&node) else {
            return Ok(None);
        };
        let handle = self.handle_for_slot(*index);
        let options = match self.element_tag(handle)? {
            ElementTag::Option => vec![handle],
            ElementTag::OptGroup => self.children(handle)?,
            _ => return Ok(None),
        };
        let mut losing = None;
        for option in options {
            if self.element_tag(option)? != ElementTag::Option {
                continue;
            }
            let Some(select) = self.option_select(option)? else {
                return Ok(None);
            };
            let settled = self
                .controls
                .get(&select.index)
                .is_some_and(|control| control.settled_option == Some(option));
            let chosen = self
                .controls
                .get(&option.index)
                .is_some_and(|control| control.selected);
            if chosen {
                return Ok(Some((select, true)));
            }
            if settled {
                losing = Some((select, false));
            }
        }
        Ok(losing)
    }

    /// Select the first enabled option of a select that has lost its selected
    /// one, as [`Self::select_losing_its_choice`] found.
    pub(crate) fn settle_bereft_select(
        &mut self,
        bereft: Option<(NodeHandle, bool)>,
    ) -> Result<(), EngineError> {
        let Some((select, chosen)) = bereft else {
            return Ok(());
        };
        self.settle(select)?;
        // The value goes with the option. One that a program gave the select
        // before it had an option for it still waits for that option.
        let dirty = self
            .controls
            .get(&select.index)
            .is_some_and(|control| control.value_dirty);
        if chosen && dirty && self.attribute(select, "multiple")?.is_none() {
            self.reset_control_value(select)?;
        }
        Ok(())
    }

    /// Run the algorithm for a select with no option selected.
    pub(crate) fn settle(&mut self, select: NodeHandle) -> Result<(), EngineError> {
        let first = if self.is_drop_down(select) {
            self.first_enabled_option(select)?
        } else {
            None
        };
        if let Some(control) = self.controls.get_mut(&select.index) {
            control.settled_option = first;
        }
        Ok(())
    }

    fn is_option_of(&self, option: NodeHandle, select: NodeHandle) -> bool {
        self.option_select(option)
            .is_ok_and(|parent| parent == Some(select))
    }
}
