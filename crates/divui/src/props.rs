//! Support for the props builders that `#[component]` generates and `view!`
//! calls. Not public API.
//!
//! A builder has one type parameter per required prop: [`Unset`] until the
//! prop is given, then [`Set`] with its value. The builder's `__build()`
//! exists only once every required prop is [`Set`], so `view!` with a
//! required prop left out does not compile, and the error names the
//! component and the prop.
//!
//! An optional prop may be left out, and a given one is its plain value
//! (`crates/divui/tests/component_props.rs` runs these):
//!
//! ```no_run
//! use div::prelude::*;
//!
//! #[component]
//! fn Badge(label: String, #[prop(optional)] count: u32, #[prop(default = true)] round: bool) -> ViewNode {
//!     let _ = (count, round);
//!     view! { <span>{label}</span> }
//! }
//!
//! let _ = view! { <Badge label="new" /> };
//! let _ = view! { <Badge label="new" count=3 round=false /> };
//! ```
//!
//! Leaving out a required prop is an error: "the component `<Badge>` needs
//! the prop `label`" (E0277).
//!
//! ```compile_fail,E0277
//! use div::prelude::*;
//!
//! #[component]
//! fn Badge(label: String, #[prop(optional)] count: u32) -> ViewNode {
//!     let _ = count;
//!     view! { <span>{label}</span> }
//! }
//!
//! let _ = view! { <Badge count=3 /> };
//! ```
//!
//! A given optional prop is its plain value, so `Some(..)` is a type error
//! (E0308: expected `u32`, found `Option<{integer}>`).
//!
//! ```compile_fail,E0308
//! use div::prelude::*;
//!
//! #[component]
//! fn Badge(label: String, #[prop(optional)] count: u32) -> ViewNode {
//!     let _ = count;
//!     view! { <span>{label}</span> }
//! }
//!
//! let _ = view! { <Badge label="new" count=Some(3) /> };
//! ```
//!
//! A prop the component does not have is an error: "the component `<Badge>`
//! has no prop `size`" (E0080), and no method named `size` on the builder
//! (E0599), where the compiler adds a prop with a similar name.
//!
//! ```compile_fail,E0599
//! use div::prelude::*;
//!
//! #[component]
//! fn Badge(label: String) -> ViewNode {
//!     view! { <span>{label}</span> }
//! }
//!
//! let _ = view! { <Badge label="new" size=2 /> };
//! ```
//!
//! A prop given twice is an error from `view!` itself: "the prop `label` is
//! given twice on `<Badge>`".
//!
//! ```compile_fail
//! use div::prelude::*;
//!
//! #[component]
//! fn Badge(label: String) -> ViewNode {
//!     view! { <span>{label}</span> }
//! }
//!
//! let _ = view! { <Badge label="new" label="old" /> };
//! ```

/// A required prop that has not been given yet.
pub struct Unset;

/// Whether `name` is one of a component's `props`.
pub const fn has(props: &[&str], name: &str) -> bool {
    let mut index = 0;
    while index < props.len() {
        if same(props[index].as_bytes(), name.as_bytes()) {
            return true;
        }
        index += 1;
    }
    false
}

const fn same(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut index = 0;
    while index < left.len() {
        if left[index] != right[index] {
            return false;
        }
        index += 1;
    }
    true
}

/// A required prop that has been given.
pub struct Set<T>(pub T);
