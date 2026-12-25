//! Animations in creation order, with a second index for per-target style work.

use crate::animation::{AnimationId, AnimationInstance};
use crate::NodeHandle;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Deref;

#[derive(Default)]
pub(crate) struct AnimationStore {
    effects: BTreeMap<AnimationId, AnimationInstance>,
    targets: HashMap<NodeHandle, Vec<AnimationId>>,
    progress: BTreeSet<AnimationId>,
}

impl AnimationStore {
    pub(crate) fn insert(
        &mut self,
        id: AnimationId,
        effect: AnimationInstance,
    ) -> Option<AnimationInstance> {
        let target = effect.target;
        let is_progress = !effect.timeline.is_document();
        let previous = self.effects.insert(id, effect);
        match (
            is_progress,
            previous
                .as_ref()
                .is_some_and(|old| !old.timeline.is_document()),
        ) {
            (true, false) => {
                self.progress.insert(id);
            }
            (false, true) => {
                self.progress.remove(&id);
            }
            _ => {}
        }
        if let Some(old) = &previous {
            if old.target == target {
                // A sample replaces the effect in place without moving it.
                return previous;
            }
            self.remove_target(old.target, id);
        }
        let ids = self.targets.entry(target).or_default();
        let position = ids.partition_point(|other| *other < id);
        ids.insert(position, id);
        previous
    }

    pub(crate) fn remove(&mut self, id: &AnimationId) -> Option<AnimationInstance> {
        let effect = self.effects.remove(id)?;
        self.remove_target(effect.target, *id);
        if !effect.timeline.is_document() {
            self.progress.remove(id);
        }
        Some(effect)
    }

    pub(crate) fn has_progress_timelines(&self) -> bool {
        !self.progress.is_empty()
    }

    pub(crate) fn progress_ids(&self) -> impl Iterator<Item = AnimationId> + '_ {
        self.progress.iter().copied()
    }

    fn remove_target(&mut self, target: NodeHandle, id: AnimationId) {
        let ids = self
            .targets
            .get_mut(&target)
            .expect("effect has a target entry");
        ids.remove(ids.binary_search(&id).expect("target contains the effect"));
        if ids.is_empty() {
            self.targets.remove(&target);
        }
    }

    pub(crate) fn has_target(&self, target: NodeHandle) -> bool {
        self.targets.contains_key(&target)
    }

    pub(crate) fn for_target(
        &self,
        target: NodeHandle,
    ) -> impl Iterator<Item = (&AnimationId, &AnimationInstance)> {
        self.targets
            .get(&target)
            .into_iter()
            .flatten()
            .map(|id| (id, &self.effects[id]))
    }

    /// Edit timing and sample state, not the target or timeline source.
    /// Replacing either must go through `insert` to keep both indexes current.
    pub(crate) fn get_mut(&mut self, id: &AnimationId) -> Option<&mut AnimationInstance> {
        self.effects.get_mut(id)
    }

    /// Edit timing and sample state in creation order, not targets.
    pub(crate) fn values_mut(&mut self) -> impl Iterator<Item = &mut AnimationInstance> {
        self.effects.values_mut()
    }
}

impl Deref for AnimationStore {
    type Target = BTreeMap<AnimationId, AnimationInstance>;

    fn deref(&self) -> &Self::Target {
        &self.effects
    }
}
