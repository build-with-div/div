//! Names that are not in scope.
use div::prelude::*;

div::stylesheet!(cards { .card { color: red } });

fn main() {
    let _ = view! { <Crad title="a" /> }; //~ ERROR `CradProps` //~ ERROR `Crad`
    let _ = view! { <p class={cards::classes::crad}>"a"</p> }; //~ ERROR cannot find value `crad` in module `cards::classes`
}
