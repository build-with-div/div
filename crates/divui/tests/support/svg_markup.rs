//! The SVG markup of the captures, as elements.

use div::{AttributeNamespace, Document, Element, Namespace};

/// Append the SVG elements of generated markup to `parent`. It is not a parser:
/// attributes are in double quotes, and text is left out.
pub fn append(document: &Document, parent: &Element, markup: &str) {
    let mut open = vec![parent.clone()];
    for chunk in markup.split('<').skip(1) {
        if chunk.starts_with('/') {
            open.pop();
            continue;
        }
        let body = chunk.split('>').next().unwrap();
        let (body, empty) = match body.strip_suffix('/') {
            Some(body) => (body, true),
            None => (body, false),
        };
        let name_end = body.find(|c: char| c.is_whitespace()).unwrap_or(body.len());
        let element = Element::create_ns(document, Namespace::Svg, &body[..name_end]).unwrap();
        let mut rest = body[name_end..].trim_start();
        while !rest.is_empty() {
            let (name, after) = rest.split_once("=\"").unwrap();
            let (value, after) = after.split_once('"').unwrap();
            if name == "xlink:href" {
                element
                    .set_attribute_ns(AttributeNamespace::XLink, name, value)
                    .unwrap();
            } else if name != "xmlns" {
                element.set_attribute(name, value).unwrap();
            }
            rest = after.trim_start();
        }
        open.last().unwrap().append_child(&element).unwrap();
        if !empty {
            open.push(element);
        }
    }
}
