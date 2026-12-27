//! Theming: tokens as custom properties, the system's colour scheme, and a
//! switch in the app.

use div::prelude::*;
use div::stylesheet;
#[cfg(test)]
use div::testing::TestApp;
#[cfg(test)]
use div::ColorScheme;

stylesheet!(theme {
    :root { --background: white; --foreground: rgb(24, 24, 27) }
    @media (prefers-color-scheme: dark) {
        :root { --background: rgb(9, 9, 11); --foreground: rgb(250, 250, 250) }
    }
    .page { background-color: var(--background); color: var(--foreground); height: 100px }
});

fn page() -> ViewNode {
    current_document()
        .adopt_stylesheet(&theme::SHEET)
        .expect("the sheet is valid");
    let brand = move |_: &Event| {
        // A theme of your own: set the tokens on the root, all at once.
        current_document()
            .document_element()
            .set_custom_properties([
                ("--background", "rgb(30, 58, 138)"),
                ("--foreground", "white"),
            ])
            .expect("valid custom properties");
    };
    view! {
        <div id="page" class="page">
            <button id="brand" on:click={brand}>"Brand theme"</button>
        </div>
    }
}

#[test]
fn the_tokens_follow_the_scheme_and_the_switch() {
    let mut app = TestApp::new(LogicalSize::new(300.0, 120.0)).mount(page);
    let page = app.by_id("page");
    let light = page.computed_style().unwrap().color;
    app.document().set_color_scheme(ColorScheme::Dark).unwrap();
    app.run_until_idle();
    let dark = page.computed_style().unwrap().color;
    assert_ne!(light, dark);
    app.click(&app.by_id("brand"));
    let brand = page.computed_style().unwrap().color;
    assert_ne!(brand, dark);
    assert_ne!(brand, light);
}
