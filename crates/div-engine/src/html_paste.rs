//! Making cleaned HTML ready to go into a paragraph: the white space that
//! only lays out the source goes, and formatting that encloses blocks moves
//! inside them, so that the outermost nodes are plain lines or blocks.

use crate::html_clean::{split_declarations, HtmlNode};
use crate::html_tokens::is_space;

/// Get cleaned nodes ready for an editing host.
pub fn arrange_for_paste(nodes: Vec<HtmlNode>) -> Vec<HtmlNode> {
    lift_all(tidy(nodes, "", false))
}

/// Whether HTML's own style sheet makes the element a block.
fn is_block_name(name: &str) -> bool {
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
            keeps = ["pre", "break-spaces"].iter().any(|kept| value.contains(kept));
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
    for (index, node) in nodes.into_iter().enumerate() {
        match node {
            HtmlNode::Text(text) if keeps => kept.push(HtmlNode::Text(text)),
            HtmlNode::Text(text) => {
                let blank = text.chars().all(is_space);
                let at_end = index == 0 || index + 1 == count;
                // A line break in the source at either end only separates
                // the fragment from its marks; a space there was copied.
                let only_layout = holds_no_text(parent)
                    || beside_block(index)
                    || parent.is_empty() && at_end && text.contains('\n');
                if !(blank && only_layout) {
                    kept.push(HtmlNode::Text(collapse(&text)));
                }
            }
            HtmlNode::Element { ref name, .. }
                if name == "br"
                    && node
                        .attribute("class")
                        .is_some_and(|class| class.contains("interchange-newline")) =>
            {
                // The mark of a copied line end, not a line of its own.
            }
            element => {
                let keeps = keeps_space(&element, keeps);
                if let HtmlNode::Element {
                    name,
                    attributes,
                    children,
                } = element
                {
                    let children = tidy(children, &name, keeps);
                    kept.push(HtmlNode::Element {
                        name,
                        attributes,
                        children,
                    });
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

fn lift_all(nodes: Vec<HtmlNode>) -> Vec<HtmlNode> {
    let mut lifted = Vec::new();
    for node in nodes {
        lift_blocks(node, &mut lifted);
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
fn lift_blocks(node: HtmlNode, out: &mut Vec<HtmlNode>) {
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
    let lifted = lift_all(children);
    if stays {
        out.push(HtmlNode::Element {
            name,
            attributes,
            children: lifted,
        });
        return;
    }
    let wrap = |children: Vec<HtmlNode>| HtmlNode::Element {
        name: name.clone(),
        attributes: attributes.clone(),
        children,
    };
    let mut line = Vec::new();
    for child in lifted {
        if is_block(&child) {
            if !line.is_empty() {
                out.push(wrap(std::mem::take(&mut line)));
            }
            out.push(wrap_inside(child, &wrap));
        } else {
            line.push(child);
        }
    }
    if !line.is_empty() {
        out.push(wrap(line));
    }
}

/// Put a wrapper around the lines inside a block.
fn wrap_inside(block: HtmlNode, wrap: &dyn Fn(Vec<HtmlNode>) -> HtmlNode) -> HtmlNode {
    let HtmlNode::Element {
        name,
        attributes,
        children,
    } = block
    else {
        return block;
    };
    let mut wrapped = Vec::new();
    let mut line = Vec::new();
    let structure = holds_no_text(&name);
    for child in children {
        if structure || is_block(&child) {
            if !line.is_empty() {
                wrapped.push(wrap(std::mem::take(&mut line)));
            }
            wrapped.push(wrap_inside(child, wrap));
        } else {
            line.push(child);
        }
    }
    if !line.is_empty() {
        wrapped.push(wrap(line));
    }
    HtmlNode::Element {
        name,
        attributes,
        children: wrapped,
    }
}

#[cfg(test)]
mod tests {
    use super::arrange_for_paste;
    use crate::html_clean::{html_of, parse_clean_html};

    fn arranged(html: &str) -> String {
        html_of(&arrange_for_paste(parse_clean_html(html)))
    }

    #[test]
    fn layout_space_of_the_source_goes_and_copied_spaces_stay() {
        assert_eq!(
            arranged("\n<ul>\n  <li>a\n   b</li>\n  <li> c </li>\n</ul>\n"),
            "<ul><li>a b</li><li> c </li></ul>"
        );
        assert_eq!(arranged("<span> a </span>"), "<span> a </span>");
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
            arranged("<span><ul><li>a</li></ul></span>"),
            "<ul><li><span>a</span></li></ul>"
        );
    }

    #[test]
    fn the_mark_of_a_copied_line_end_goes() {
        assert_eq!(
            arranged("<p>a</p><br class=\"Apple-interchange-newline\">"),
            "<p>a</p>"
        );
    }
}
