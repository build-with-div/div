//! Publish the popup as a child of the window. Its own document has a
//! separate node namespace and never takes the page's DOM focus.

use super::*;
use crate::{
    AccessibilityNode as Node, AccessibilityNodeId as Id, AccessibilityRole as Role,
    AccessibilityTreeUpdate,
};
use div_engine::AccessibilityPlatformAction as PlatformAction;

// Separate from document handles, text runs and live announcements. Include
// the popup generation so a delayed action cannot pick a newly opened item.
fn menu_id(popup: &Popup) -> Id {
    Id((1 << 62) | ((popup.id & 0x3fff_ffff) << 32))
}

impl Document {
    #[cfg(any(feature = "windows", feature = "macos", feature = "linux"))]
    pub(crate) fn field_menu_accessibility_changed(&self) -> bool {
        self.inner.native_popups.field_menu.dirty.get()
    }

    pub(crate) fn with_field_menu_accessibility(
        &self,
        mut update: AccessibilityTreeUpdate,
    ) -> Result<AccessibilityTreeUpdate, Error> {
        let menus = &self.inner.native_popups.field_menu;
        let open = menus.open.borrow().upgrade();
        if open.is_none() && !menus.announced.get() {
            menus.dirty.set(false);
            return Ok(update);
        }
        let root = self.with_engine(|engine| engine.root())?;
        let id = self.with_engine(|engine| engine.accessibility_node_id(root))??;
        // The engine diffs the page alone. Resend its root when the popup
        // joins or leaves, even if no page node changed.
        if !update.nodes.iter().any(|(node, _)| *node == id) {
            if let Some(window) = self.with_engine_mut(|engine| engine.accessibility_node(root))? {
                update.nodes.push((id, window));
            }
        }
        if let (Some(menu), Some(popup)) = (&open, self.top_popup()) {
            let base = menu_id(&popup);
            if let Some((_, window)) = update.nodes.iter_mut().find(|(node, _)| *node == id) {
                window.push_child(base);
            }
            let place = popup.place.get();
            let nodes = popup
                .document
                .with_engine_mut(div_engine::Engine::accessibility_snapshot)?;
            let make = |element: &Element, role| -> Result<Node, Error> {
                let id = popup
                    .document
                    .with_engine(|engine| engine.accessibility_node_id(element.handle))??;
                let mut node = Node::new(role);
                if let Some(mut bounds) = nodes
                    .iter()
                    .find(|(key, _)| *key == id)
                    .and_then(|(_, node)| node.bounds())
                {
                    bounds.x0 += f64::from(place.x);
                    bounds.x1 += f64::from(place.x);
                    bounds.y0 += f64::from(place.y);
                    bounds.y1 += f64::from(place.y);
                    node.set_bounds(bounds);
                }
                Ok(node)
            };
            let mut panel = make(&popup.panel, Role::Menu)?;
            update.focus = base;
            for (i, (item, row)) in menu.items.iter().zip(menu.rows.borrow().iter()).enumerate() {
                let child = Id(base.0 + 1 + i as u64);
                panel.push_child(child);
                let mut node = make(row, Role::MenuItem)?;
                node.set_label(item.label.as_str());
                if item.enabled {
                    node.add_action(PlatformAction::Click);
                    node.add_action(PlatformAction::Focus);
                } else {
                    node.set_disabled();
                }
                if menu.current.get() == Some(i) {
                    update.focus = child;
                }
                update.nodes.push((child, node));
            }
            update.nodes.push((base, panel));
        }
        menus.announced.set(open.is_some());
        menus.dirty.set(false);
        Ok(update)
    }

    #[cfg(any(feature = "windows", feature = "macos", feature = "linux"))]
    pub(crate) fn field_menu_action(
        &self,
        request: &div_engine::AccessibilityActionRequest,
    ) -> Result<bool, Error> {
        let open = self.inner.native_popups.field_menu.open.borrow().upgrade();
        let (Some(menu), Some(popup)) = (open, self.top_popup()) else {
            return Ok(false);
        };
        let Some(index) = request.target_node.0.checked_sub(menu_id(&popup).0 + 1) else {
            return Ok(false);
        };
        let Some(item) = menu.items.get(index as usize) else {
            return Ok(false);
        };
        if item.enabled
            && matches!(
                request.action,
                PlatformAction::Click | PlatformAction::Focus
            )
        {
            menu.mark(&popup, Some(index as usize))?;
            if request.action == PlatformAction::Click {
                self.close_popups(Closing::Chosen)?;
            }
        }
        Ok(true)
    }
}
