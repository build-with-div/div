//! Mistakes in the syntax and the names of a `view!`.
use div::prelude::*;

fn main() {
    let name = "Ada";
    let open = true;
    let _ = view! { <div><p>"a"</p> }; //~ ERROR `<div>` is never closed; add `</div>` after its content
    let _ = view! { <div><br></div> }; //~ ERROR `<br>` has no content, so close it in the tag itself: `<br />`
    let _ = view! { <p>Hello world</p> }; //~ ERROR text goes in quotes: `"Hello world"`
    let _ = view! { <p>name</p> }; //~ ERROR a value goes in braces: `{name}`
    let _ = view! { <p>{}</p> }; //~ ERROR this `{}` is empty
    let _ = view! { <p>{open && <b>"a"</b>}</p> }; //~ ERROR an element inside `{..}` needs a `view!` of its own
    let _ = view! { <button disabled=1 > 2>"a"</button> }; //~ ERROR the value of `disabled` ended at the `>` before this
    let _ = view! { <button onclick={|| ()}>"a"</button> }; //~ ERROR write `on:click={move |event| ..}`
    let _ = view! { <div className="a" /> }; //~ ERROR write the attribute as `class`
    let _ = view! { <buton>"a"</buton> }; //~ ERROR HTML has no element `<buton>`; did you mean `<button>`?
    let _ = view! { <div style:colr="red" /> }; //~ ERROR unknown Div style property `colr`; did you mean `color`?
    let _ = view! { <div style:width="100" /> }; //~ ERROR a length needs a unit: `100px`
    let _ = view! {
        <ul> //~ ERROR this `<ul>` is the element that is still open
            <li>"a"</li>
        </ol> //~ ERROR mismatched closing tag: expected `</ul>`, found `</ol>`
    };
    let _ = name;
}
