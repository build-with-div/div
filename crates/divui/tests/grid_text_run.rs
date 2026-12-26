//! A label and a value beside each other in a view are two text nodes. In a
//! grid container they are one anonymous item (CSS Grid 2, section 6), so
//! they paint as one text node with the same content does.

use div::prelude::*;

const CENTRED: &str = "display: grid; place-items: center; width: 200px; height: 80px";

fn document() -> Document {
    Document::new(200, 80).unwrap()
}

/// The page of `view`.
fn picture<V: IntoView>(view: impl FnOnce() -> V) -> Vec<u8> {
    let document = document();
    let parent = document.body();
    with_document(&document, || mount_view(&parent, view().into_view()));
    document.render_to_png_buffer().unwrap()
}

/// `content` as the only text node of a centring grid.
fn one_text(content: &str) -> Vec<u8> {
    let content = content.to_owned();
    picture(|| view! { <div style=CENTRED>{content}</div> })
}

#[test]
fn a_label_and_a_value_paint_as_one_text() {
    let document = document();
    let parent = document.body();
    let count = create_signal(3);
    with_document(&document, || {
        mount_view(
            &parent,
            view! { <div style=CENTRED>"Count: " {count.get()}</div> }.into_view(),
        );
    });
    let first = document.render_to_png_buffer().unwrap();
    assert_ne!(first, one_text(""), "the text paints");
    assert!(first == one_text("Count: 3"), "the first layout");
    // The item is as wide as the new value makes it.
    count.set(12345);
    let changed = document.render_to_png_buffer().unwrap();
    assert!(
        changed == one_text("Count: 12345"),
        "after the value changed"
    );
}

#[test]
fn a_space_between_two_values_is_kept() {
    let (first, last) = ("Ada".to_owned(), "Lovelace".to_owned());
    let page = picture(|| view! { <div style=CENTRED>{first} " " {last}</div> });
    assert!(page == one_text("Ada Lovelace"));
}

/// An anonymous item is a block box around the text.
#[test]
fn a_line_break_does_not_end_the_item() {
    let bare = picture(|| view! { <div style=CENTRED>"Ada"<br/>"Love"<wbr/>"lace"</div> });
    let wrapped =
        picture(|| view! { <div style=CENTRED><div>"Ada"<br/>"Love"<wbr/>"lace"</div></div> });
    assert!(bare == wrapped);
}

/// The characters of every text of the item have a place on the screen, which
/// is also where the pointer finds text.
#[test]
fn every_text_of_the_item_has_a_place() {
    let document = document();
    let grid = Element::create(&document, "div").unwrap();
    grid.set_style("display", "grid").unwrap();
    document.body().append_child(&grid).unwrap();
    let label = grid.create_text_child("Count: ").unwrap();
    let value = grid.create_text_child("3").unwrap();
    let label = label.range_client_rects(0..7).unwrap();
    let value = value.range_client_rects(0..1).unwrap();
    assert_eq!((label.len(), value.len()), (1, 1));
    assert_eq!(value[0].x, label[0].x + label[0].width);
    assert_eq!(value[0].y, label[0].y);
    assert!(value[0].width > 0.0);
}
