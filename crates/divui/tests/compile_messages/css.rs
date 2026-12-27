//! Mistakes in `style!`, `css!` and `stylesheet!`.
use div::prelude::*;

div::stylesheet!(cards {
    .card {
        colr: red; //~ ERROR unknown Div style property `colr`; did you mean `color`?
        padding: 8 16; //~ ERROR a length needs a unit: `8px 16px`
        display: flx; //~ ERROR did you mean `flex`?
        color: red //~ ERROR a `;` is missing before `background`
        background: blue;
    }
    @include button; //~ ERROR `@include` is not supported in a style sheet
});

div::stylesheet!(missing, "theme.css"); //~ ERROR the path starts at the folder of the crate's Cargo.toml
div::stylesheet!("src/theme.css"); //~ ERROR the style sheet needs a name first

fn main() {
    let _ = div::style! {
        color: red;
        justify-content: spaceBetween; //~ ERROR CSS writes it `space-between`
    };
    let _ = div::css! {
        &:hover { widht: 10px } //~ ERROR did you mean `width`?
    };
    // A sheet with a mistake is still there, so its uses are no second error.
    let _ = (&*cards::SHEET, cards::classes::card, &*missing::SHEET);
    let _ = Document::new(1, 1);
}
