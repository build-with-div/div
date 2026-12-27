//! A right program: what the others are compared with.
use div::prelude::*;

div::stylesheet!(cards { .card { color: red } });

#[component]
fn Badge(label: String, #[prop(optional)] count: u32) -> ViewNode {
    view! { <span class={cards::classes::card}>{label}{count}</span> }
}

fn main() {
    let _ = view! { <div><Badge label="a" /><Badge label="b" count=2 /></div> };
}
