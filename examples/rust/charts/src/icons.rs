//! Icons from Lucide (ISC licence, see `NOTICE`): 24 by 24 units, stroked in
//! the color of the text around them.

use div::prelude::*;

/// An icon `size` CSS pixels wide, made of `paths`.
pub fn icon(size: f64, paths: &'static [&'static str]) -> ViewNode {
    view! {
        <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor"
             stroke-width="2" stroke-linecap="round" stroke-linejoin="round"
             style:display="block" style:flex-shrink="0" aria-hidden="true">
            {paths.iter().map(|d| view! { <path d={d}/> }).collect::<Vec<_>>()}
        </svg>
    }
}

pub const ARROW_LEFT: &[&str] = &["m12 19-7-7 7-7", "M19 12H5"];
pub const ARROW_RIGHT: &[&str] = &["M5 12h14", "m12 5 7 7-7 7"];
pub const CHECK: &[&str] = &["M20 6 9 17l-5-5"];
