//! A component's children, built when the component asks for them.

use crate::view_node::{IntoView, ViewNode};

/// A component's children, as `view!` passes them: built when the component
/// calls [`Children::build`], not before its body runs.
///
/// A component that provides context to its children (a compound
/// component's root, such as `Tabs` or `Dialog`) takes `children: Children`
/// and builds them after `provide_context`, so its parts find the context:
///
/// ```ignore
/// #[component]
/// fn Tabs(state: TabsState, children: Children) -> ViewNode {
///     provide_context(state);
///     view! { <div>{children.build()}</div> }
/// }
/// ```
///
/// The build closure borrows the caller of `view!`, so locals used in the
/// children stay usable afterwards without a clone. For the same reason a
/// component builds its children before it returns: it cannot keep them to
/// build later. A `children: Vec<ViewNode>` prop takes them already built.
pub struct Children<'a>(Box<dyn FnOnce() -> Vec<ViewNode> + 'a>);

impl<'a> Children<'a> {
    /// Children that `build` makes by calling `build`.
    pub fn new(build: impl FnOnce() -> Vec<ViewNode> + 'a) -> Self {
        Self(Box::new(build))
    }

    /// Build the children, in the current scope.
    pub fn build(self) -> Vec<ViewNode> {
        (self.0)()
    }
}

impl IntoView for Children<'_> {
    /// Builds the children, as one fragment.
    fn into_view(self) -> ViewNode {
        ViewNode::Fragment(self.build())
    }
}

impl Default for Children<'_> {
    /// No children.
    fn default() -> Self {
        Self::new(Vec::new)
    }
}

impl std::fmt::Debug for Children<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Children(..)")
    }
}

/// Children already built, as an explicit `children={..}` gives them.
impl From<Vec<ViewNode>> for Children<'_> {
    fn from(children: Vec<ViewNode>) -> Self {
        Self::new(move || children)
    }
}

/// A `children: Vec<ViewNode>` prop builds its children when it is given,
/// in the caller's scope, as before `Children` existed.
impl From<Children<'_>> for Vec<ViewNode> {
    fn from(children: Children<'_>) -> Self {
        children.build()
    }
}
