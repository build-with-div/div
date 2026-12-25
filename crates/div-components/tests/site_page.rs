//! The Rust samples of the website's components page
//! (`site/src/content/docs/components.mdx`): each is a part of this file, so it
//! compiles, and the views build.

// Components have names like types, and the page shows whole functions.
#![allow(non_snake_case)]

use div::prelude::*;
use div_components::*;

#[path = "../../divui/tests/support/page_samples.rs"]
#[allow(dead_code)]
mod page_samples;

use page_samples::{is_part_of, pages, rust_blocks};

#[rustfmt::skip]
fn root() -> ViewNode {
    let document = current_document();
    document.set_style_preset(PRESET).expect("the preset is valid");
    register_fonts(&document).expect("the bundled fonts are valid");
    view! {
        <main style:font-family="Geist" style:padding="24px">
            <Button variant={ButtonVariant::Default} size={ButtonSize::Default} disabled={false}>
                "Save"
            </Button>
        </main>
    }
}

fn dark() -> ViewNode {
    with_theme(Theme::DARK, badge)
}

fn export() {}

fn button() -> ViewNode {
    view! {
        <Button variant={ButtonVariant::Outline} size={ButtonSize::Sm} disabled={false}
                on:click={move |_| export()}>
            "Export"
        </Button>
    }
}

fn badge() -> ViewNode {
    view! { <Badge variant={BadgeVariant::Secondary}>"Live"</Badge> }
}

fn card() -> ViewNode {
    view! {
        <Card css={&[("width", "320px")]}>
            <CardHeader>
                <CardTitle>"Notifications"</CardTitle>
                <CardDescription>"You have 3 unread messages."</CardDescription>
            </CardHeader>
            <CardContent>"Build finished"</CardContent>
        </Card>
    }
}

fn label_and_separator() -> ViewNode {
    view! {
        <Label>"Div"</Label>
        <Separator orientation={Orientation::Horizontal} />
    }
}

#[test]
fn every_rust_sample_of_the_page_is_in_this_file() {
    let source = [include_str!("site_page.rs").to_owned()];
    let pages = pages();
    let page = pages.iter().find(|(name, _)| name == "components.mdx");
    let samples = rust_blocks(&page.expect("the components page").1);
    assert!(samples.len() >= 5, "only {} samples", samples.len());
    for (line, sample) in samples {
        assert!(
            is_part_of(&sample, &source),
            "components.mdx:{line} is not in site_page.rs:\n{sample}"
        );
    }
}

#[test]
fn the_views_of_the_page_have_a_box() {
    for view in [root, dark, button, badge, card, label_and_separator] {
        let document = Document::new(480, 320).unwrap();
        mount_view(&document.body(), div::with_document(&document, view));
        let first = document.body().first_child().unwrap().unwrap();
        assert!(first.bounding_rect().unwrap().unwrap().height > 0.0);
    }
}
