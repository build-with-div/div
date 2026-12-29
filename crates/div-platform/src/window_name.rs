use accesskit::{Node, NodeId, Role, TreeUpdate};

#[derive(Default)]
pub(super) struct WindowName {
    root: Option<NodeId>,
    // A title change alone produces no DOM change. Retain only a frame
    // whose label comes from the native window.
    named: Option<Node>,
}

impl WindowName {
    pub(super) fn apply(&mut self, title: &str, mut update: TreeUpdate) -> TreeUpdate {
        if let Some(tree) = &update.tree {
            self.root = Some(tree.root);
            self.named = None;
        }
        let Some(root) = self.root else { return update };
        if let Some((_, frame)) = update.nodes.iter_mut().find(|(id, _)| *id == root) {
            self.named = None;
            if frame.role() == Role::Window
                && frame.label().is_none()
                && frame.labelled_by().is_empty()
            {
                frame.set_label(title);
                self.named = Some(frame.clone());
            }
        } else if let Some(frame) = &mut self.named {
            if frame.label() != Some(title) {
                frame.set_label(title);
                update.nodes.push((root, frame.clone()));
            }
        }
        update
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use accesskit::{TreeId, TreeInfo};

    #[test]
    fn window_name_survives_replacements_and_title_changes() {
        let root = NodeId(1);
        let mut state = WindowName::default();
        let mut frame = Node::new(Role::Window);
        let mut update = TreeUpdate {
            tree: Some(TreeInfo::new(root)),
            tree_id: TreeId::ROOT,
            nodes: vec![(root, frame.clone())],
            focus: root,
        };
        let first = state.apply("Log viewer", update.clone());
        assert_eq!(first.nodes[0].1.label(), Some("Log viewer"));
        update.tree = None;
        frame.set_children([NodeId(2)]);
        update.nodes = vec![
            (root, frame.clone()),
            (NodeId(2), Node::new(Role::TextInput)),
        ];
        update.focus = NodeId(2);
        let changed = state.apply("Log viewer", update.clone());
        assert_eq!(changed.nodes[0].1.label(), Some("Log viewer"));
        assert_eq!(changed.nodes[1].1.label(), None);
        update.nodes.clear();
        assert!(state.apply("Log viewer", update.clone()).nodes.is_empty());
        let renamed = state.apply("Other", update.clone());
        assert_eq!(renamed.nodes[0].1.label(), Some("Other"));
        assert_eq!(renamed.nodes[0].1.children(), &[NodeId(2)]);
        assert_eq!(renamed.focus, NodeId(2));
        frame.set_label("Explicit");
        update.nodes.push((root, frame));
        assert_eq!(
            state.apply("Other", update).nodes[0].1.label(),
            Some("Explicit")
        );
    }
}
