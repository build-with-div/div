//! Mistakes in the props of a component and in the types of a `view!`.
use div::prelude::*;

#[component]
fn Badge(label: String, #[prop(optional)] count: u32) -> ViewNode {
    let _ = count;
    view! { <span>{label}</span> }
}

struct Person;

fn main() {
    let _ = view! { <Badge count=3 /> }; //~ ERROR the component `<Badge>` needs the prop `label`
    let _ = view! { <Badge label="a" size=2 /> }; //~ ERROR the component `<Badge>` has no prop `size` //~ ERROR no method named `size`
    let _ = view! { <Badge label=5 /> }; //~ ERROR mismatched types
    let _ = view! { <Badge style:color="red" /> }; //~ ERROR `style:color` does not apply to the component `<Badge>`; style the element it renders, or give it a prop
    let _ = view! { <Badge disabled /> }; //~ ERROR the component prop `disabled` on `<Badge>` needs a value, for example `disabled=true`
    let _ = view! { <p>{Person}</p> }; //~ ERROR `Person` in a `view!` `{..}` child is neither text
    let _ = view! { <p class:open={5}>"a"</p> }; //~ ERROR is not a `bool`
    let _ = view! { <p title={Person}>"a"</p> }; //~ ERROR `Person` cannot be the value of an attribute
    let _ = view! { <button on:click={|| ()}>"a"</button> }; //~ ERROR closure is expected to take 1 argument
}
