//! Making cleaned HTML ready to go into a paragraph: the white space that
//! only lays out the source goes, and formatting that encloses blocks moves
//! inside them, so that the outermost nodes are plain lines or blocks.
//! Elements that mean nothing here go and leave what they hold.

use crate::html_clean::{split_declarations, HtmlNode};
use crate::html_tokens::is_space;
use crate::html_tree::Copies;

/// What goes in an editing host.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PasteContent {
    /// The nodes, one after the other.
    pub nodes: Vec<HtmlNode>,
    /// The end of the last line was copied with it, so the caret goes to the
    /// line after it.
    pub ends_line: bool,
}

/// Get cleaned nodes ready for an editing host.
pub fn arrange_for_paste(mut nodes: Vec<HtmlNode>) -> PasteContent {
    // The mark of a copied line end, with the source's layout after it.
    let last = nodes
        .iter()
        .rposition(|node| !matches!(node, HtmlNode::Text(text) if text.chars().all(is_space)));
    let ends_line = last.is_some_and(|last| nodes.len() > 1 && is_copied_line_end(&nodes[last]));
    if let Some(last) = last.filter(|_| ends_line) {
        nodes.truncate(last);
    }
    let mut copies = Copies::new();
    let lifted = lift_all(tidy(nodes, "", false), &mut copies);
    PasteContent {
        nodes: split_at_breaks(lifted, &mut copies),
        ends_line,
    }
}

fn is_copied_line_end(node: &HtmlNode) -> bool {
    node.name() == Some("br")
        && node
            .attribute("class")
            .is_some_and(|class| class.contains("interchange-newline"))
}

/// What an element is called in the paste. `None` for one without a meaning:
/// a custom element, or a `span` that says nothing. Bold text that its own
/// style makes normal again, as a word processor in a browser wraps a copy,
/// is no bold text.
fn as_plain(name: String, attributes: &[(String, String)]) -> Option<String> {
    if name.contains('-') || name == "span" && attributes.is_empty() {
        return None;
    }
    let weight = attributes
        .iter()
        .filter(|(attribute, _)| attribute == "style")
        .flat_map(|(_, style)| split_declarations(style))
        .filter_map(|declaration| declaration.split_once(':'))
        .filter(|(property, _)| property.trim().eq_ignore_ascii_case("font-weight"))
        .map(|(_, value)| value.trim().to_ascii_lowercase())
        .next_back();
    let normal = weight.is_some_and(|weight| weight == "normal" || weight == "400");
    Some(if normal && matches!(name.as_str(), "b" | "strong") {
        "span".to_owned()
    } else {
        name
    })
}

/// Nodes in a copy of an inline element, or as they are when there were too
/// many copies: the text counts more than its format.
fn wrapped(
    name: &str,
    attributes: &[(String, String)],
    children: Vec<HtmlNode>,
    copies: &mut Copies,
) -> Vec<HtmlNode> {
    if !copies.take(name, attributes) {
        return children;
    }
    vec![HtmlNode::Element {
        name: name.to_owned(),
        attributes: attributes.to_vec(),
        children,
    }]
}

/// Bring a `br` inside inline elements to the top, by splitting them.
fn split_at_breaks(nodes: Vec<HtmlNode>, copies: &mut Copies) -> Vec<HtmlNode> {
    let mut split = Vec::new();
    for node in nodes {
        if is_block(&node) || node.children().is_empty() || !holds_break(&node) {
            split.push(node);
            continue;
        }
        let HtmlNode::Element {
            name,
            attributes,
            children,
        } = node
        else {
            continue;
        };
        let mut line = Vec::new();
        let children = split_at_breaks(children, copies);
        let mut finish = |line: &mut Vec<HtmlNode>, split: &mut Vec<HtmlNode>| {
            if !line.is_empty() {
                split.extend(wrapped(&name, &attributes, std::mem::take(line), copies));
            }
        };
        for child in children {
            if child.name() == Some("br") {
                finish(&mut line, &mut split);
                split.push(child);
            } else {
                line.push(child);
            }
        }
        finish(&mut line, &mut split);
    }
    split
}

fn holds_break(node: &HtmlNode) -> bool {
    node.children()
        .iter()
        .any(|child| child.name() == Some("br") || !is_block(child) && holds_break(child))
}

/// Whether HTML's own style sheet makes the element a block.
pub(crate) fn is_block_name(name: &str) -> bool {
    matches!(
        name,
        "address"
            | "article"
            | "aside"
            | "blockquote"
            | "center"
            | "dd"
            | "details"
            | "dialog"
            | "dir"
            | "div"
            | "dl"
            | "dt"
            | "fieldset"
            | "figcaption"
            | "figure"
            | "footer"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "header"
            | "hgroup"
            | "hr"
            | "legend"
            | "li"
            | "listing"
            | "main"
            | "menu"
            | "nav"
            | "ol"
            | "optgroup"
            | "option"
            | "p"
            | "plaintext"
            | "pre"
            | "search"
            | "section"
            | "summary"
            | "table"
            | "ul"
            | "xmp"
    )
}

fn is_block(node: &HtmlNode) -> bool {
    node.name().is_some_and(is_block_name)
}

/// Elements where text between the children is never shown.
fn holds_no_text(name: &str) -> bool {
    matches!(
        name,
        "table" | "tbody" | "thead" | "tfoot" | "tr" | "colgroup" | "ul" | "ol" | "menu" | "dl"
    )
}

fn is_table_part(name: &str) -> bool {
    matches!(
        name,
        "caption" | "col" | "colgroup" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr"
    )
}

/// Whether white space counts inside the element.
fn keeps_space(node: &HtmlNode, inherited: bool) -> bool {
    let mut keeps = match node.name() {
        Some("pre" | "listing" | "textarea" | "xmp" | "plaintext") => true,
        _ => inherited,
    };
    for declaration in split_declarations(node.attribute("style").unwrap_or_default()) {
        let Some((name, value)) = declaration.split_once(':') else {
            continue;
        };
        let name = name.trim();
        if name.eq_ignore_ascii_case("white-space")
            || name.eq_ignore_ascii_case("white-space-collapse")
        {
            let value = value.to_ascii_lowercase();
            keeps = ["pre", "break-spaces"]
                .iter()
                .any(|kept| value.contains(kept));
        }
    }
    keeps
}

fn tidy(nodes: Vec<HtmlNode>, parent: &str, keeps: bool) -> Vec<HtmlNode> {
    let blocks: Vec<bool> = nodes.iter().map(is_block).collect();
    let count = nodes.len();
    // The edges of a block, and any place beside a block, start a line.
    let edge = is_block_name(parent) || matches!(parent, "td" | "th" | "caption");
    let beside_block = |index: usize| {
        let before = index.checked_sub(1).map_or(edge, |at| blocks[at]);
        let after = blocks.get(index + 1).copied().unwrap_or(edge);
        before || after
    };
    let mut kept = Vec::with_capacity(count);
    let push = |kept: &mut Vec<HtmlNode>, node| match (kept.last_mut(), node) {
        (Some(HtmlNode::Text(last)), HtmlNode::Text(text)) => last.push_str(&text),
        (_, node) => kept.push(node),
    };
    for (index, node) in nodes.into_iter().enumerate() {
        match node {
            HtmlNode::Text(text) if keeps => push(&mut kept, HtmlNode::Text(text)),
            HtmlNode::Text(text) => {
                let blank = text.chars().all(is_space);
                let at_end = index == 0 || index + 1 == count;
                // A line break in the source at either end only separates
                // the fragment from its marks; a space there was copied.
                let only_layout = holds_no_text(parent)
                    || beside_block(index)
                    || parent.is_empty() && at_end && text.contains('\n');
                if !(blank && only_layout) {
                    push(&mut kept, HtmlNode::Text(collapse(&text)));
                }
            }
            // The end of a line inside the content is no line of its own.
            element if is_copied_line_end(&element) => {}
            element => {
                let keeps = keeps_space(&element, keeps);
                if let HtmlNode::Element {
                    name,
                    attributes,
                    children,
                } = element
                {
                    let children = tidy(children, &name, keeps);
                    match as_plain(name, &attributes) {
                        Some(name) => kept.push(HtmlNode::Element {
                            name,
                            attributes,
                            children,
                        }),
                        None => children
                            .into_iter()
                            .for_each(|child| push(&mut kept, child)),
                    }
                }
            }
        }
    }
    kept
}

/// Runs of white space as one space, as `white-space: normal` shows them.
fn collapse(text: &str) -> String {
    let mut collapsed = String::with_capacity(text.len());
    let mut last_space = false;
    for character in text.chars() {
        let space = is_space(character);
        if !space {
            collapsed.push(character);
        } else if !last_space {
            collapsed.push(' ');
        }
        last_space = space;
    }
    collapsed
}

fn lift_all(nodes: Vec<HtmlNode>, copies: &mut Copies) -> Vec<HtmlNode> {
    let mut lifted = Vec::new();
    for node in nodes {
        lift_blocks(node, copies, &mut lifted);
    }
    lifted
}

fn holds_block(node: &HtmlNode) -> bool {
    node.children()
        .iter()
        .any(|child| is_block(child) || holds_block(child))
}

/// Move an inline element that encloses blocks into them: `<b><p>a</p></b>`
/// becomes `<p><b>a</b></p>`.
fn lift_blocks(node: HtmlNode, copies: &mut Copies, out: &mut Vec<HtmlNode>) {
    if !holds_block(&node) {
        out.push(node);
        return;
    }
    // Table parts are no blocks by name, and stay around what they hold.
    let stays = is_block(&node) || node.name().is_some_and(is_table_part);
    let HtmlNode::Element {
        name,
        attributes,
        children,
    } = node
    else {
        return;
    };
    let lifted = lift_all(children, copies);
    if stays {
        out.push(HtmlNode::Element {
            name,
            attributes,
            children: lifted,
        });
        return;
    }
    let mut wrap = |children| wrapped(&name, &attributes, children, copies);
    let mut line = Vec::new();
    for child in lifted {
        if is_block(&child) {
            if !line.is_empty() {
                out.extend(wrap(std::mem::take(&mut line)));
            }
            out.push(wrap_inside(child, &mut wrap));
        } else {
            line.push(child);
        }
    }
    if !line.is_empty() {
        out.extend(wrap(line));
    }
}

/// Put a wrapper around the lines inside a block.
fn wrap_inside(
    block: HtmlNode,
    wrap: &mut dyn FnMut(Vec<HtmlNode>) -> Vec<HtmlNode>,
) -> HtmlNode {
    let HtmlNode::Element {
        name,
        attributes,
        children,
    } = block
    else {
        return block;
    };
    let mut inside = Vec::new();
    let mut line = Vec::new();
    let structure = holds_no_text(&name);
    for child in children {
        if structure || is_block(&child) {
            if !line.is_empty() {
                inside.extend(wrap(std::mem::take(&mut line)));
            }
            inside.push(wrap_inside(child, wrap));
        } else {
            line.push(child);
        }
    }
    if !line.is_empty() {
        inside.extend(wrap(line));
    }
    HtmlNode::Element {
        name,
        attributes,
        children: inside,
    }
}

#[cfg(test)]
mod tests {
    use super::arrange_for_paste;
    use crate::html_clean::{html_of, parse_clean_html};

    fn arranged(html: &str) -> String {
        html_of(&arrange_for_paste(parse_clean_html(html)).nodes)
    }

    #[test]
    fn layout_space_of_the_source_goes_and_copied_spaces_stay() {
        assert_eq!(
            arranged("\n<ul>\n  <li>a\n   b</li>\n  <li> c </li>\n</ul>\n"),
            "<ul><li>a b</li><li> c </li></ul>"
        );
        assert_eq!(arranged("<i> a </i>"), "<i> a </i>");
        assert_eq!(
            arranged("a<span>\u{a0}</span><span>b</span>"),
            "a\u{a0}b".replace('\u{a0}', "&nbsp;")
        );
        assert_eq!(arranged(" a  b "), " a b ");
        assert_eq!(arranged("<b>a</b> <i>b</i>"), "<b>a</b> <i>b</i>");
        assert_eq!(arranged("<pre>a\n  b</pre>"), "<pre>a\n  b</pre>");
        assert_eq!(
            arranged("<p style=\"white-space: pre-wrap\">a\n  b</p>"),
            "<p style=\"white-space: pre-wrap;\">a\n  b</p>"
        );
        assert_eq!(
            arranged("<table> <tr> <td> <p>x</p> </td> </tr> </table>"),
            "<table><tbody><tr><td><p>x</p></td></tr></tbody></table>"
        );
    }

    #[test]
    fn formatting_around_blocks_moves_inside_them() {
        assert_eq!(
            arranged("<b id=x><p>a <i>b</i></p>c<p>d</p></b>"),
            "<p><b id=\"x\">a <i>b</i></b></p><b id=\"x\">c</b><p><b id=\"x\">d</b></p>"
        );
        assert_eq!(
            arranged("<i><ul><li>a</li></ul></i>"),
            "<ul><li><i>a</i></li></ul>"
        );
    }

    #[test]
    fn a_copied_line_end_is_no_line_of_its_own() {
        let mark = "<br class=\"Apple-interchange-newline\">";
        let content = arrange_for_paste(parse_clean_html(&format!("<p>a</p>{mark}\n")));
        assert_eq!(html_of(&content.nodes), "<p>a</p>");
        assert!(content.ends_line);
        let content = arrange_for_paste(parse_clean_html(&format!("<p>a</p>{mark}<p>b</p>")));
        assert_eq!(html_of(&content.nodes), "<p>a</p><p>b</p>");
        assert!(!content.ends_line);
    }

    #[test]
    fn breaks_come_to_the_top_and_empty_wrappers_go() {
        assert_eq!(
            arranged("<b>a<i>b<br>c</i></b><br>d"),
            "<b>a<i>b</i></b><br><b><i>c</i></b><br>d"
        );
        assert_eq!(arranged("<p><b>a<br>b</b></p>"), "<p><b>a<br>b</b></p>");
        assert_eq!(arranged("<my-tag><b>a</b></my-tag>"), "<b>a</b>");
        assert_eq!(
            arranged("<b style=\"font-weight:normal\"><p>a</p></b>"),
            "<p><span style=\"font-weight:normal;\">a</span></p>"
        );
    }
}
