//! What a screen reader can do with a page's own text, and what an app can
//! tell it: reading by word, line and paragraph, `aria_notify`, the braille
//! attributes and the place of a focus a canvas draws.
//!
//! The tree is read through AccessKit's consumer, which the Windows, macOS
//! and Linux adapters are built on.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use accesskit_consumer::{NodeRef, Tree, TreeChangeHandler};
use div::canvas::Path2D;
use div::prelude::*;
use div::{
    AccessibilityLive as Live, AccessibilityRole as Role, AriaNotifyPriority,
    CanvasRenderingContext2dSettings, HtmlCanvasElement, StylePreset,
};

fn document() -> Document {
    let document = Document::new(400, 300).unwrap();
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    document
}

fn add(document: &Document, parent: &Element, tag: &str, attributes: &[(&str, &str)]) -> Element {
    let element = Element::create(document, tag).unwrap();
    for (name, value) in attributes {
        element.set_attribute(name, value).unwrap();
    }
    parent.append_child(&element).unwrap();
    element
}

fn tree(document: &Document) -> Tree {
    Tree::new(document.accessibility_update().unwrap(), true)
}

fn find<'a>(tree: &'a Tree, matches: impl Fn(&NodeRef) -> bool) -> NodeRef<'a> {
    let mut stack = vec![tree.state().root()];
    while let Some(node) = stack.pop() {
        if matches(&node) {
            return node;
        }
        stack.extend(node.children());
    }
    panic!("no such node");
}

/// The text between each two places a walk stops at.
fn pieces<'a>(
    node: &'a NodeRef<'a>,
    next: impl Fn(&accesskit_consumer::TextPosition<'a>) -> accesskit_consumer::TextPosition<'a>,
) -> Vec<String> {
    let range = node.document_range();
    let (mut at, end) = (range.start(), range.end());
    let mut found = Vec::new();
    while at != end {
        let stop = next(&at);
        let mut piece = at.to_degenerate_range();
        piece.set_end(stop);
        found.push(piece.text());
        at = stop;
    }
    found
}

/// A document of two blocks, the second with a line break, an inline element
/// and more words than fit in one line.
#[test]
fn a_page_is_read_by_word_line_and_paragraph() {
    let document = document();
    let page = add(
        &document,
        &document.body(),
        "div",
        &[("role", "document"), ("style", "width: 120px")],
    );
    add(&document, &page, "h2", &[])
        .append_text_node("News")
        .unwrap();
    let text = add(&document, &page, "p", &[]);
    text.append_text_node("One ").unwrap();
    add(&document, &text, "b", &[])
        .append_text_node("two")
        .unwrap();
    text.append_text_node(" three").unwrap();
    add(&document, &text, "br", &[]);
    text.append_text_node("Words that need more than one line")
        .unwrap();

    let tree = tree(&document);
    let node = find(&tree, |node| node.role() == Role::Document);
    assert!(node.supports_text_ranges());
    let paragraphs = pieces(&node, |at| at.forward_to_paragraph_start());
    assert_eq!(
        paragraphs,
        [
            "News\n",
            "One two three\n",
            "Words that need more than one line\n"
        ]
    );
    let words = pieces(&node, |at| at.forward_to_word_start());
    assert_eq!(words[..4], ["News\n", "One ", "two ", "three\n"]);

    // Each element's part of a line is one of its own.
    let lines = pieces(&node, |at| at.forward_to_line_start());
    assert_eq!(lines[..4], ["News\n", "One ", "two", " three\n"]);
    assert!(lines.len() > 5, "the last paragraph wraps: {lines:?}");
    assert_eq!(lines.concat(), paragraphs.concat());

    // Each line is below the one before it, and no wider than the page.
    let boxes = node.document_range().bounding_boxes();
    assert!(boxes.iter().all(|line| line.width() <= 120.0), "{boxes:?}");
    let (first, last) = (boxes[0], boxes[boxes.len() - 1]);
    assert!(last.y0 >= first.y1, "{boxes:?}");
}

/// A line goes on over what a screen reader passes over: an icon that is
/// hidden from it, inert text, and text that `aria-owns` puts elsewhere. A run
/// names only runs that are in the tree, or an adapter would stop the app.
#[test]
fn a_line_goes_on_over_what_is_hidden() {
    let document = document();
    let page = add(&document, &document.body(), "div", &[("role", "document")]);
    let text = add(&document, &page, "p", &[]);
    let part = |attributes: &[(&str, &str)], words: &str| {
        let part = add(&document, &text, "span", attributes);
        part.append_text_node(words).unwrap();
        part
    };
    text.append_text_node("One ").unwrap();
    part(&[("aria-hidden", "true")], "icon ");
    text.append_text_node("two ").unwrap();
    part(&[("inert", "")], "inert ");
    part(&[("style", "visibility: hidden")], "unseen ");
    let quiet = part(&[], "quiet ");
    quiet.set_accessibility_hidden(true).unwrap();
    let button = add(&document, &text, "button", &[]);
    button.append_text_node("three").unwrap();
    add(&document, &button, "i", &[("aria-hidden", "true")])
        .append_text_node("icon")
        .unwrap();
    part(&[("id", "moved")], "moved");
    text.append_text_node(" four ").unwrap();
    part(&[("aria-hidden", "true")], "icon at the end");
    let owner = add(&document, &page, "p", &[("aria-owns", "moved")]);
    owner.append_text_node("five ").unwrap();

    let update = document.accessibility_update().unwrap();
    let there: std::collections::HashSet<_> = update.nodes.iter().map(|(id, _)| *id).collect();
    for (_, node) in &update.nodes {
        let named = [node.next_on_line(), node.previous_on_line()];
        assert!(named.iter().flatten().all(|id| there.contains(id)));
    }
    let tree = Tree::new(update, true);
    let node = find(&tree, |node| node.role() == Role::Document);
    let paragraphs = pieces(&node, |at| at.forward_to_paragraph_start());
    assert_eq!(
        paragraphs,
        ["One two \n", "three\n", " four \n", "five\n", "moved\n"]
    );
    let lines = pieces(&node, |at| at.forward_to_line_start());
    assert_eq!(lines.concat(), paragraphs.concat());
}

/// A text is read within itself, though its line goes on in the next element:
/// an adapter panics on a place outside the text it was asked for.
#[test]
fn a_line_does_not_lead_out_of_the_text_that_is_read() {
    let document = document();
    let text = add(&document, &document.body(), "p", &[]);
    text.append_text_node("One ").unwrap();
    let part = |parent: &Element, tag: &str, attributes: &[(&str, &str)], words: &str| {
        let part = add(&document, parent, tag, attributes);
        part.append_text_node(words).unwrap();
        part
    };
    part(&text, "b", &[], "two");
    text.append_text_node(" three ").unwrap();
    let button = part(&text, "button", &[], "Press ");
    part(&button, "b", &[], "it");
    let field = [("role", "textbox"), ("contenteditable", "")];
    let field = part(&text, "span", &field, "Edit ");
    part(&field, "b", &[], "this");
    let heading = part(&document.body(), "h2", &[], "All ");
    part(&heading, "i", &[], "news");
    let region = add(&document, &document.body(), "div", &[("role", "document")]);
    // Fields and buttons without text, over which a walk must not turn back.
    part(&region, "p", &[], "Name");
    add(&document, &region, "input", &[]);
    add(&document, &region, "textarea", &[]);
    add(
        &document,
        &region,
        "input",
        &[("type", "submit"), ("value", "")],
    );
    part(&region, "button", &[], " ");
    let button = part(&region, "button", &[], "Now ");
    part(&button, "b", &[], "this");
    button.append_text_node(" one").unwrap();

    let tree = tree(&document);
    let mut texts = Vec::new();
    let mut stack = vec![tree.state().root()];
    while let Some(node) = stack.pop() {
        stack.extend(node.children());
        if !node.supports_text_ranges() {
            continue;
        }
        let range = node.document_range();
        let (mut at, end) = (range.start(), range.end());
        texts.push(range.text());
        while at != end {
            // How the Windows adapter answers `ExpandToEnclosingUnit`.
            let mut line = node.document_range();
            line.set_start(if at.is_line_start() {
                at
            } else {
                at.backward_to_line_start()
            });
            line.set_end(at.forward_to_line_end());
            assert!(range.text().contains(&line.text()));
            let start = at.backward_to_paragraph_start();
            assert!(start <= at && at <= start.forward_to_paragraph_end());
            // The words of an `<input type="submit">` have no places.
            let placed = !line.bounding_boxes().is_empty();
            assert!(placed || node.role() == Role::Document);
            at = at.forward_to_character_start();
        }
    }
    texts.sort();
    for text in ["One ", "two"] {
        assert!(texts.iter().any(|own| own == text), "{texts:?}");
    }
    let region = |own: &String| own.starts_with("Name\n") && own.ends_with("Now this one\n");
    assert!(texts.iter().any(region), "{texts:?}");
}

/// Kept line breaks give no empty line of their own, and a line has places
/// though layout shows less than the text: a soft hyphen, a tab or what an
/// ellipsis stands for.
#[test]
fn lines_have_places_where_layout_shows_something_else() {
    let read = |style: &str, text: &str| {
        let document = document();
        let page = [("role", "document"), ("style", style)];
        let page = add(&document, &document.body(), "div", &page);
        page.append_text_node(text).unwrap();
        let tree = tree(&document);
        let node = find(&tree, |node| node.role() == Role::Document);
        let lines = pieces(&node, |at| at.forward_to_line_start());
        (lines, node.document_range().bounding_boxes())
    };
    let (lines, places) = read("white-space: pre", "one\n\tthree\n\nfive\n");
    assert_eq!(lines, ["one\n", "\tthree\n", "\n", "five\n"]);
    assert!(places[1].width() > places[0].width(), "{places:?}");

    let (lines, places) = read("width: 60px", "extra\u{ad}ordinary");
    assert_eq!(lines, ["extra\u{ad}", "ordinary\n"]);
    assert_eq!(places.len(), 2);
    assert!(places[1].y0 >= places[0].y1, "{places:?}");

    let clipped = "width: 60px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis";
    let (lines, places) = read(clipped, "more than there is room for");
    assert_eq!(lines, ["more than there is room for\n"]);
    assert_eq!(places.len(), 1);
    assert!(places[0].width() > 0.0 && places[0].width() <= 60.0);
}

/// A character's own place, which a magnifier follows: "b" of "ab" starts
/// where "a" ends.
#[test]
fn characters_have_places() {
    let document = document();
    add(&document, &document.body(), "p", &[])
        .append_text_node("ab")
        .unwrap();
    let tree = tree(&document);
    let label = find(&tree, |node| node.role() == Role::Label);
    assert_eq!(
        label.bounding_box(),
        label.document_range().bounding_boxes().first().copied()
    );
    let start = label.document_range().start();
    let middle = start.forward_to_character_start();
    let place = |from: accesskit_consumer::TextPosition<'_>, to| {
        let mut range = from.to_degenerate_range();
        range.set_end(to);
        range.bounding_boxes()[0]
    };
    let first = place(start, middle);
    let second = place(middle, middle.forward_to_character_start());
    assert!(first.width() > 0.0);
    assert_eq!(first.x1, second.x0);
}

/// Hebrew is read from the right: the narrow first letter, vav, is right of
/// the wide shin. What is typed into a field has places as well.
#[test]
fn right_to_left_text_and_fields_have_places() {
    let document = document();
    let text = add(&document, &document.body(), "p", &[("dir", "rtl")]);
    text.append_text_node("\u{5d5}\u{5e9}").unwrap();
    let field = add(&document, &document.body(), "input", &[("value", "ab")]);
    field.set_attribute("aria-label", "name").unwrap();
    let tree = tree(&document);
    let letters = |role| {
        let node = find(&tree, |node| node.role() == role);
        let start = node.document_range().start();
        let middle = start.forward_to_character_start();
        let place = |from: accesskit_consumer::TextPosition<'_>, to| {
            let mut range = from.to_degenerate_range();
            range.set_end(to);
            range.bounding_boxes()[0]
        };
        (
            place(start, middle),
            place(middle, middle.forward_to_character_start()),
        )
    };
    let (first, second) = letters(Role::Label);
    assert!(first.width() > 0.0 && first.width() < second.width());
    assert_eq!(first.x0, second.x1);
    // Layout counts in 64ths of a pixel.
    assert!((first.x1 - 392.0).abs() <= 1.0 / 64.0, "{first:?}");
    let (first, second) = letters(Role::TextInput);
    assert!(first.width() > 0.0);
    assert_eq!(first.x1, second.x0);
}

/// Keeps what an adapter announces.
#[derive(Default)]
struct Said(Vec<(Live, String)>);

impl TreeChangeHandler for Said {
    fn node_added(&mut self, node: &NodeRef) {
        if node.live() != Live::Off {
            self.0.push((node.live(), node.value().unwrap_or_default()));
        }
    }
    fn node_updated(&mut self, _: &NodeRef, _: &NodeRef) {}
    fn focus_moved(&mut self, _: Option<&NodeRef>, _: Option<&NodeRef>) {}
    fn node_removed(&mut self, _: &NodeRef) {}
}

#[test]
fn a_notification_is_said_each_time() {
    let document = document();
    let mut tree = tree(&document);
    let mut follow = || {
        let mut said = Said::default();
        tree.update_and_process_changes(document.accessibility_update().unwrap(), &mut said);
        said.0.sort_by_key(|(live, _)| *live == Live::Polite);
        said.0
    };
    document.aria_notify("Copied").unwrap();
    assert_eq!(follow(), [(Live::Polite, "Copied".to_owned())]);
    assert_eq!(follow(), []);
    // The same words again are said again.
    document.aria_notify("Copied").unwrap();
    document.aria_notify("Saved").unwrap();
    document
        .aria_notify_with("Connection lost", AriaNotifyPriority::High)
        .unwrap();
    document.aria_notify("  ").unwrap();
    assert_eq!(
        follow(),
        [
            (Live::Assertive, "Connection lost".to_owned()),
            (Live::Polite, "Copied\nSaved".to_owned())
        ]
    );
}

/// WAI-ARIA 1.3: `aria-braillelabel` goes with a name, and
/// `aria-brailleroledescription` with an `aria-roledescription`.
#[test]
fn braille_has_its_own_words() {
    let document = document();
    let body = document.body();
    let button = |attributes: &[(&str, &str)]| add(&document, &body, "button", attributes);
    button(&[
        ("id", "rated"),
        ("aria-label", "3 out of 5 stars"),
        ("aria-braillelabel", "***"),
        ("aria-roledescription", "rating"),
        ("aria-brailleroledescription", "rtg"),
    ]);
    button(&[
        ("id", "bare"),
        ("aria-braillelabel", "***"),
        ("aria-brailleroledescription", "rtg"),
    ]);
    let update = document.accessibility_update().unwrap();
    let node = |id: &str| {
        let (_, node) = update
            .nodes
            .iter()
            .find(|(_, node)| node.html_id() == Some(id))
            .unwrap();
        node
    };
    assert_eq!(node("rated").braille_label(), Some("***"));
    assert_eq!(node("rated").braille_role_description(), Some("rtg"));
    assert_eq!(node("bare").braille_label(), None);
    assert_eq!(node("bare").braille_role_description(), None);
}

/// HTML, `drawFocusIfNeeded()`: the user is told that the focus is at the
/// place of the path. The canvas shows its 100 by 50 bitmap at twice the size.
#[test]
fn a_focus_drawn_on_a_canvas_has_the_place_of_its_path() {
    let document = document();
    let canvas = HtmlCanvasElement::create(&document).unwrap();
    canvas.set_width(100).unwrap();
    canvas.set_height(50).unwrap();
    let style = "display: block; width: 200px; height: 100px; padding: 10px; border: 5px solid";
    canvas.element().set_attribute("style", style).unwrap();
    document.body().append_child(canvas.element()).unwrap();
    let bar = add(&document, canvas.element(), "button", &[("id", "bar")]);
    let context = canvas
        .get_context_2d(CanvasRenderingContext2dSettings::default())
        .unwrap()
        .unwrap();
    let mut path = Path2D::new();
    path.path().rect(10.0, 5.0, 30.0, 20.0);
    context.draw_focus_if_needed_path2d(&path, &bar);
    let place = |id: &str| {
        let update = document.accessibility_update().unwrap();
        let (_, node) = update
            .nodes
            .iter()
            .find(|(_, node)| node.html_id() == Some(id))
            .unwrap();
        node.bounds()
    };
    let without_focus = place("bar");
    bar.focus().unwrap();
    context.translate(10.0, 0.0);
    context.draw_focus_if_needed_path2d(&path, &bar);
    let with_focus = place("bar").unwrap();
    assert_ne!(without_focus, Some(with_focus));
    // The body's margin is 8; the path starts at 20 and 5 in the bitmap.
    let (left, top) = (8.0 + 15.0 + 40.0, 8.0 + 15.0 + 10.0);
    assert_eq!(
        (with_focus.x0, with_focus.y0, with_focus.x1, with_focus.y1),
        (left, top, left + 60.0, top + 40.0)
    );
}
