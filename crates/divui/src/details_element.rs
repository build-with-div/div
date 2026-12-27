//! The `details` element: its `toggle` event and the groups its `name`
//! makes (HTML Standard, "The details element").
//!
//! `toggle` is queued whenever `open` comes or goes, by a press, a key or
//! code, also for a `details` that is made open. Several changes before the
//! event make one event, with the first old state and the last new one. Of
//! the `details` elements with the same `name` in one tree, one is open at a
//! time: opening another closes it.
//!
//! ```
//! # fn main() -> Result<(), div::Error> {
//! use div::prelude::*;
//!
//! # let mut app = HeadlessApp::new(ViewportMetrics::from_logical_size(200.0, 100.0, 1.0)?)?;
//! # app.mount(|| {
//! view! {
//!     <div>
//!         <details name="help" open=true>
//!             <summary>"Install"</summary>
//!             "Add the crate to your project."
//!         </details>
//!         <details name="help">
//!             <summary>"Update"</summary>
//!             "Opening this one closes the other."
//!         </details>
//!     </div>
//! }
//! # })
//! # }
//! ```

use crate::document::Document;
use crate::style::Error;
use div_dom::ElementTag;
use div_engine::NodeHandle;

const CLOSED: &str = "closed";
const OPEN: &str = "open";

impl Document {
    fn has_open_attribute(&self, target: NodeHandle) -> Result<bool, Error> {
        Ok(self
            .with_engine(|engine| engine.attribute(target, "open").map(|open| open.is_some()))??)
    }

    /// Whether a `details` is open before a change to its attribute `name`.
    /// `None` when the change means nothing for a `details`.
    pub(crate) fn details_open_before(
        &self,
        target: NodeHandle,
        name: &str,
    ) -> Result<Option<bool>, Error> {
        if !name.eq_ignore_ascii_case("open") && !name.eq_ignore_ascii_case("name") {
            return Ok(None);
        }
        if self.with_engine(|engine| engine.element_tag(target))?? != ElementTag::Details {
            return Ok(None);
        }
        self.has_open_attribute(target).map(Some)
    }

    /// Follow a change to `open` or `name` of a `details`.
    pub(crate) fn details_attribute_changed(
        &self,
        target: NodeHandle,
        name: &str,
        was_open: bool,
    ) -> Result<(), Error> {
        let is_open = self.has_open_attribute(target)?;
        if name.eq_ignore_ascii_case("name") {
            self.inner.dialog_events.named_details.set(true);
            return self.close_if_group_is_open(target);
        }
        if was_open == is_open {
            return Ok(());
        }
        let state = |open| if open { OPEN } else { CLOSED };
        self.inner.dialog_events.push_popover_toggle(
            target,
            state(was_open),
            state(is_open),
            None,
        )?;
        if is_open {
            if let Some(other) = self.open_details_in_group(target)? {
                self.remove_element_attribute(other, "open")?;
            }
        }
        Ok(())
    }

    /// Another open `details` with the name of `target`, which is open too,
    /// in the same tree. Only one of such a group is open at a time (HTML
    /// Standard, "details name group"). Looks at the ones that were open
    /// before and not at the whole tree, which can have many groups.
    fn open_details_in_group(&self, target: NodeHandle) -> Result<Option<NodeHandle>, Error> {
        let name = self.with_engine(|engine| {
            engine
                .attribute(target, "name")
                .map(|name| name.unwrap_or_default().to_owned())
        })??;
        if name.is_empty() {
            return Ok(None);
        }
        let mut groups = self.inner.dialog_events.open_details.borrow_mut();
        // Let go of names that no open element has, each time their number
        // has doubled.
        if groups.len() >= 64 && groups.len().is_power_of_two() && !groups.contains_key(&name) {
            self.with_engine(|engine| {
                groups.retain(|name, group| {
                    group.retain(|member| engine.is_open_details_named(*member, name));
                    !group.is_empty()
                });
            })?;
        }
        let group = groups.entry(name).or_default();
        let other = self.with_engine(|engine| {
            let name = engine.attribute(target, "name")?.unwrap_or_default();
            group.retain(|member| engine.is_open_details_named(*member, name));
            engine.in_the_tree_of(target, group)
        })??;
        if !group.contains(&target) {
            group.push(target);
        }
        Ok(other)
    }

    /// A group keeps the `details` that was open when another open one joins
    /// it.
    fn close_if_group_is_open(&self, target: NodeHandle) -> Result<(), Error> {
        if self.has_open_attribute(target)? && self.open_details_in_group(target)?.is_some() {
            self.remove_element_attribute(target, "open")?;
        }
        Ok(())
    }

    /// `inserted` has a new parent, so its `details` elements may have joined
    /// groups with an open one.
    pub(crate) fn settle_details_groups(&self, inserted: NodeHandle) -> Result<(), Error> {
        if !self.inner.dialog_events.named_details.get() {
            return Ok(());
        }
        for details in self.with_engine(|engine| engine.open_named_details(inserted))?? {
            self.close_if_group_is_open(details)?;
        }
        Ok(())
    }

    /// Open a closed `details`, or close an open one.
    pub(crate) fn toggle_details(&self, details: NodeHandle) -> Result<(), Error> {
        if self.has_open_attribute(details)? {
            self.remove_element_attribute(details, "open").map(drop)
        } else {
            self.set_element_attribute(details, "open", "")
        }
    }
}
