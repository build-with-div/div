//! Loading status gallery section.
use div::prelude::*;
use div_components::*;

/// Loading indicators with different sizes.
pub fn section() -> ViewNode {
    view! { <div style:display="flex" style:gap="12px"><Spinner /><Spinner size={24.0} /></div> }
}
