#!/usr/bin/env python3
"""Capture how pinned Chromium 147 names elements and attributes: namespaces,
letter case, rejected names, selectors, clones, and which elements have a box.

The DOM Standard gives an element a namespace, a namespace prefix and a local
name, and an attribute the same. `createElement` lowercases ASCII letters in
an HTML document; `createElementNS` keeps the name. `setAttribute` lowercases
only on an element in the HTML namespace. Selectors 4 leaves the case rules of
type and attribute selectors to the document language. This oracle records
what Chrome-for-Testing 147.0.7727.50 does, so that Div's rules come from the
standards and observed behavior.

Run it in a network namespace whose only interface is loopback, which CDP
needs, as the outer user: `unshare --user --map-root-user --net`, bring `lo`
up, then a nested `unshare --user --map-user=<uid> --map-group=<gid>`; an
outside connect must fail. Each capture runs twice and must match. The tests
`crates/divui/tests/element_names_oracle.rs` and
`crates/divui/tests/element_boxes_oracle.rs` read the JSON.

Namespaces are written `html`, `svg`, `mathml`, `xlink`, `xml` and null.

- `create`: `createElement(name)` as `{"name", "result"}`, where the result is
  `[namespace, prefix, localName, tagName, nodeName]` or the exception's name.
- `create_ns`: the same for `createElementNS(namespace, name)`.
- `attributes`: per scenario, the element and its steps. Steps are
  `["set", name, value]`, `["set_ns", namespace, name, value]`,
  `["remove", name]` and `["remove_ns", namespace, local name]`. A record is
  the step's exception name or null, then the attribute list as
  `[namespace, prefix, localName, name, value]`.
- `reads`: values `getAttribute` and `getAttributeNS` give after a scenario.
- `tree`: the elements `selectors` and `clone` work on, as
  `[namespace, name, steps, children]`. A null namespace means `createElement`.
- `selectors`: the ids `querySelectorAll` finds, in tree order. The capture
  fails unless a style rule with the selector applies to the same elements.
- `clone`: `[namespace, prefix, localName, tagName, attributes]` for each
  element of `cloneNode(true)`, in tree order.
- `styles`: computed values of elements placed in a container.
- `boxes`: the container's height and the top of its last child, relative to
  the container, for containers that hold SVG elements with and without an
  outer `svg`.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import tempfile

# `python -I` leaves the script's directory off the path; the CDP browser
# comes from the offset-metrics capture.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tests/fidelity/fixtures/element-names-v1/chromium-linux.json"

NAMES = [
    "div", "DIV", "path", "clipPath", "CLIPPATH", "svg", "SVG", "foreignObject", "linearGradient",
    "x-Widget", "Ünit", "É", "éX", "\u212aelvin", "İx", "x!", "x\"y", "x'y", "x<y", "x=y", "x&y",
    "a\x0bb", "a\u2003b", "a\U0001f600", "\U0001f600", "_", "_X", "_x!", "_x-.:_9é", "_x y", ":", ":a", ":A9",
    ":!", "a:b", "A:B", "a:", "a::b", "a:b:c", "svg:rect", "svg:clipPath", "xml:a", "xmlns", "xmlns:a",
    "a:1", "1:a", "a:-b", "a:!", "a!:b", "", " ", " a", "a b", "a\tb", "a\nb", "a\x0cb", "a\rb", "a\0",
    "a/b", "a>", "1x", "-x", ".x", "<", "=", "\u00b7x", "\x7f", "a\x7f",
]

ATTRIBUTE_NAMES = [
    "viewBox", "é", "É", "1", "-a", "@click", "\"", "a\"b", "<a", "a'b", "a&b", "a\x0bb", "a\u2003b", "", "a b",
    "a\tb", "a\0", "a/b", "a>", "a=", "=", "=a", ":", ":a", "a:", "a:b", "a:b:c", "xml:a", "xmlns", "xmlns:a",
    "a:=", "1:a", "a:1", "/:a", "a/:b",
]

SCENARIOS = {
    "html_lowercases": ["html", "div", [
        ["set", "viewBox", "0 0 1 1"], ["set", "VIEWBOX", "2"], ["remove", "ViewBox"], ["set", "xlink:HREF", "#a"],
        ["set", "ÉA", "3"]]],
    "html_ns_keeps_case": ["html", "div", [
        ["set_ns", None, "viewBox", "1"], ["set", "viewBox", "2"], ["remove", "viewBox"], ["remove", "viewBox"],
        ["remove_ns", None, "viewBox"]]],
    "html_unknown_case": ["html", "DIV", [["set", "viewBox", "1"]]],
    "svg_keeps_case": ["svg", "svg", [
        ["set", "viewBox", "0 0 1 1"], ["set", "viewbox", "2"], ["set", "viewBox", "3"], ["remove", "VIEWBOX"],
        ["remove", "viewBox"], ["set", "ID", "x"], ["set", "id", "y"], ["set", "STYLE", "color: red"]]],
    "svg_xlink": ["svg", "use", [
        ["set_ns", "xlink", "xlink:href", "#a"], ["set_ns", "xlink", "href", "#b"],
        ["set_ns", "xlink", "xlink:HREF", "#c"], ["set", "xlink:href", "#d"], ["set", "href", "#e"],
        ["remove", "xlink:href"], ["set", "xlink:href", "#f"], ["remove_ns", "xlink", "HREF"],
        ["remove_ns", "xlink", "href"], ["set_ns", None, "href", "#g"], ["remove_ns", None, "href"]]],
    "svg_xlink_twice": ["svg", "use", [
        ["set", "xlink:href", "#plain"], ["set_ns", "xlink", "xlink:href", "#ns"], ["set", "xlink:href", "#first"],
        ["remove", "xlink:href"], ["remove", "xlink:href"]]],
    "svg_other_prefix": ["svg", "use", [
        ["set_ns", "xlink", "x:href", "#a"], ["set_ns", "xlink", "xlink:href", "#b"], ["set_ns", "xml", "xml:lang", "fr"],
        ["set_ns", "xml", "space", "preserve"], ["set_ns", "xml", "y:base", "/"], ["set_ns", "xlink", "xml:title", "t"]]],
    "mathml_keeps_case": ["mathml", "math", [
        ["set", "definitionURL", "a"], ["set", "definitionurl", "b"], ["remove", "DefinitionURL"]]],
}
for index, attribute in enumerate(ATTRIBUTE_NAMES):
    for kind, step in (("set", ["set", attribute, "v"]), ("set_ns_null", ["set_ns", None, attribute, "v"]),
                       ("set_ns_xlink", ["set_ns", "xlink", attribute, "v"])):
        SCENARIOS[f"name_{index}_{kind}"] = ["svg", "g", [step]]

READS = ["viewBox", "viewbox", "VIEWBOX", "xlink:href", "XLINK:HREF", "href", "id", "ID", "xml:lang", "lang"]
READS_NS = [[None, "viewBox"], [None, "viewbox"], [None, "href"], ["xlink", "href"], ["xlink", "HREF"],
            ["xlink", "xlink:href"], [None, "xlink:href"], ["xml", "lang"], [None, "xml:lang"]]
READ_SCENARIOS = {
    "html": ["html", "div", [["set", "viewBox", "a"], ["set_ns", None, "viewBox", "b"], ["set", "xlink:href", "c"],
                             ["set_ns", "xlink", "xlink:href", "d"], ["set", "ID", "e"]]],
    "svg": ["svg", "use", [["set", "viewBox", "a"], ["set", "viewbox", "b"], ["set_ns", "xlink", "xlink:href", "c"],
                           ["set_ns", "xml", "xml:lang", "d"], ["set", "id", "e"]]],
    "svg_unprefixed": ["svg", "use", [["set_ns", "xlink", "href", "a"], ["set", "href", "b"], ["set", "ID", "c"],
                                      ["set", "xml:lang", "d"]]],
}


def with_id(identifier: str, *steps: list) -> list:
    return [["set", "id", identifier], *steps]


TREE = [None, "div", with_id("root"), [
    ["svg", "svg", with_id("svg", ["set", "viewBox", "0 0 1 1"], ["set", "class", "A b"], ["set", "type", "Text"]), [
        ["svg", "clipPath", with_id("clip", ["set", "clipPathUnits", "userSpaceOnUse"]), []],
        ["svg", "linearGradient", with_id("gradient"), []],
        ["svg", "path", with_id("path", ["set", "data-X", "One"], ["set", "d", "M0 0"]), []],
        ["svg", "clippath", with_id("lowerclip"), []],
        ["svg", "use", with_id("use-ns", ["set_ns", "xlink", "xlink:href", "#path"]), []],
        ["svg", "use", with_id("use-plain", ["set", "xlink:href", "#path"]), []],
        ["svg", "use", with_id("use-href", ["set", "href", "#path"]), []],
        ["svg", "svg:g", with_id("prefixed", ["set_ns", "xml", "xml:lang", "fr"]), []],
        ["svg", "g", with_id("case", ["set", "CLASS", "upper"], ["set", "ID", "upper-id"],
                             ["set_ns", "xlink", "xlink:class", "ghost"]), []],
        ["svg", "g", [["set_ns", "xlink", "id", "ghost-id"], ["set_ns", "xlink", "class", "ghost"]], []],
        ["svg", "foreignObject", with_id("foreign"), [
            [None, "div", with_id("foreign-div"), []],
        ]],
        [None, "clipPath", with_id("html-clip-in-svg"), []],
    ]],
    ["svg", "svg", with_id("svg-lower", ["set", "viewbox", "0 0 1 1"]), []],
    ["svg", "svg", with_id("svg-both", ["set", "viewBox", "first"], ["set", "viewbox", "second"]), []],
    ["svg", "svg", with_id("svg-both-reversed", ["set", "viewbox", "third"], ["set", "viewBox", "fourth"],
                           ["set", "VIEWBOX", "fifth"]), []],
    ["svg", "É", with_id("svg-non-ascii", ["set", "É", ""]), []],
    [None, "É", with_id("html-non-ascii", ["set", "É", ""]), []],
    [None, "path", with_id("html-path", ["set", "viewBox", "0 0 1 1"], ["set", "data-X", "One"]), []],
    [None, "clipPath", with_id("html-clip"), []],
    ["html", "clipPath", with_id("html-ns-clip"), []],
    ["html", "DIV", with_id("html-upper"), []],
    [None, "div", with_id("html-ns-attribute", ["set_ns", None, "viewBox", "1"], ["set", "type", "Text"]), []],
    ["mathml", "math", with_id("math", ["set", "definitionURL", "a"], ["set", "type", "Text"]), [
        ["mathml", "mi", with_id("mi"), []],
        ["mathml", "MI", with_id("mi-upper"), []],
    ]],
    ["svg", "button", with_id("svg-button", ["set", "disabled", ""]), []],
    ["svg", "input", with_id("svg-input", ["set", "type", "checkbox"], ["set", "checked", ""],
                            ["set", "required", ""]), []],
    ["svg", "option", with_id("svg-option", ["set", "selected", ""]), []],
    ["svg", "details", with_id("svg-details", ["set", "open", ""]), []],
    ["svg", "dialog", with_id("svg-dialog", ["set", "open", ""]), []],
    ["mathml", "dialog", with_id("math-dialog", ["set", "open", ""]), []],
    ["mathml", "details", with_id("math-details", ["set", "open", ""]), []],
]]

SELECTORS = [
    "*", "path", "PATH", "Path", "clipPath", "clippath", "CLIPPATH", "ClipPath", "linearGradient", "lineargradient",
    "svg", "SVG", "g", "G", "svg\\:g", "foreignObject", "foreignobject", "div", "DIV", "math", "MATH", "mi", "MI",
    "svg path", "SVG PATH", "svg > clipPath", "svg clippath", "foreignObject div", "foreignobject > DIV",
    "clipPath + linearGradient", "clippath ~ use", ":not(clipPath)", ":not(clippath)", ":is(clippath, PATH)",
    ":is(clipPath, mi)", "svg:has(clipPath)", "svg:has(> CLIPPATH)", ":nth-child(1 of clipPath)",
    "[viewBox]", "[viewbox]", "[VIEWBOX]", "[ViewBox]", "svg[viewBox]", "svg[viewbox]", "[viewBox='0 0 1 1']",
    "[viewbox^='0']", "[viewBox=first]", "[viewbox=first]", "[viewBox=second]", "[viewbox=second]", "[viewBox=third]", "[viewBox=fourth]",
    "[viewbox=fourth]", "[viewBox=fifth]", "É", "é", "[É]",
    "[é]", "[clipPathUnits]", "[clippathunits]", "[definitionURL]", "[definitionurl]", "[data-X]",
    "[data-x]", "[DATA-X]", "[data-x=one]", "[data-X=one i]", "[data-X=One]",
    "[href]", "[HREF]", "[xlink\\:href]", "[xlink\\:HREF]", "[xml\\:lang]", "[lang]",
    "[type=text]", "[type=TEXT]", "[TYPE=Text]", "[type=text s]", "[type=text i]", "[type]",
    "[class='A b']", "[class='a B']", ".A", ".a", ".b", ".upper", ".ghost", "#ghost-id", "#upper-id", "[id=ghost-id]",
    "[class]", "[CLASS]", "[id]", "#svg", "#SVG", "#path",
    ":disabled", ":enabled", ":checked", ":required", ":read-only", ":read-write", ":open", ":indeterminate",
    "dialog", "dialog:open", "details:open",
]

STYLE_ELEMENTS = [
    ["svg", "g"], ["svg", "path"], ["svg", "clipPath"], ["svg", "linearGradient"], ["svg", "defs"], ["svg", "use"],
    ["svg", "symbol"], ["svg", "svg"], ["svg", "foreignObject"], ["svg", "title"], ["svg", "style"], ["svg", "script"],
    ["svg", "a"], ["svg", "text"], ["svg", "tspan"], ["svg", "unknown"],
    ["svg", "p"], ["svg", "h1"], ["svg", "b"], ["svg", "button"], ["svg", "table"], ["svg", "li"], ["svg", "dialog"],
    ["svg", "DIV"], ["html", "DIV"], ["html", "P"], ["html", "p"], ["html", "clipPath"], ["html", "path"],
    ["mathml", "mi"], ["mathml", "p"], ["mathml", "b"], ["mathml", "li"],
]
STYLE_PROPERTIES = ["display", "font-weight", "font-size", "margin-top", "margin-left", "text-align", "list-style-type",
                    "white-space-collapse", "position"]
STYLE_ATTRIBUTES = [[], [["set", "hidden", ""]], [["set", "HIDDEN", ""]], [["set", "style", "display: block"]],
                    [["set", "STYLE", "display: block"]]]
LOCALE_CASES = [[namespace, steps] for namespace in ("html", "svg", "mathml") for steps in (
    [["set", "lang", "fr"]], [["set", "LANG", "fr"]], [["set", "xml:lang", "fr"]],
    [["set_ns", "xml", "xml:lang", "fr"]], [["set", "lang", "de"], ["set_ns", "xml", "xml:lang", "fr"]],
    [["set_ns", "xlink", "lang", "fr"]], [["set_ns", "xml", "xml:lang", "fr"], ["set", "lang", "de"]],
    [["set", "lang", "de"], ["set_ns", "xml", "xml:lang", "fr"], ["remove", "xml:lang"]],
    [["set", "lang", "de"], ["set_ns", "xml", "xml:lang", "fr"], ["remove", "lang"]],
    [["set", "lang", "de"], ["set_ns", "xml", "xml:lang", ""]], [["set", "lang", ""]])]


def styled(namespace: str | None, name: str, style: str, *children: list) -> list:
    return [namespace, name, [["set", "style", style]], list(children)]


OUTER = "display: block; width: 10px; height: 10px"
BOX_CONTENTS = {
    "shape_outside_svg": [styled("svg", "path", "display: block; height: 20px")],
    "text_in_shape_outside_svg": [["svg", "g", [], ["some text"]]],
    "html_in_shape_outside_svg": [["svg", "g", [], [styled(None, "div", "height: 20px")]]],
    "foreign_outside_svg": [["svg", "foreignObject", [], [styled(None, "div", "height: 20px")]]],
    "unknown_outside_svg": [styled("svg", "div", "display: block; height: 20px")],
    "shapes_in_svg": [styled("svg", "svg", OUTER, styled("svg", "g", "display: block; height: 30px",
                                                         styled("svg", "path", "display: block; height: 40px")))],
    "text_in_svg": [styled("svg", "svg", OUTER, "some text")],
    "html_in_svg": [styled("svg", "svg", OUTER, styled(None, "div", "height: 50px"))],
    "svg_in_svg": [styled("svg", "svg", OUTER, styled("svg", "svg", "display: block; height: 60px"))],
    "absolute_in_svg": [styled("svg", "svg", OUTER, styled("svg", "g", "position: absolute; top: 0; height: 60px"))],
    "absolute_outside_svg": [styled("svg", "g", "position: absolute; top: 0; height: 60px; width: 5px")],
    "float_outside_svg": [styled("svg", "g", "float: left; height: 60px; width: 5px")],
    "svg_in_html_in_svg": [styled("svg", "svg", OUTER, [None, "div", [], [styled("svg", "svg", "display: block; height: 60px")]])],
}
BOX_CONTAINERS = ["block", "flex; flex-direction: column", "grid", "flow-root", "inline-block", "table-cell"]
AFTER = styled(None, "div", "width: 5px; height: 5px")

SCRIPT = """
((input) => {
  const uris = {html: "http://www.w3.org/1999/xhtml", svg: "http://www.w3.org/2000/svg",
                mathml: "http://www.w3.org/1998/Math/MathML", xlink: "http://www.w3.org/1999/xlink",
                xml: "http://www.w3.org/XML/1998/namespace"};
  const short = uri => {
    if (uri === null) return null;
    for (const [name, value] of Object.entries(uris)) if (value === uri) return name;
    throw new Error("unexpected namespace " + uri);
  };
  const uri = name => name === null ? null : uris[name];
  const attempt = action => { try { return action(); } catch (error) { return error.name; } };
  const identity = e => [short(e.namespaceURI), e.prefix, e.localName, e.tagName, e.nodeName];
  const attributes = e => Array.from(e.attributes,
    a => [short(a.namespaceURI), a.prefix, a.localName, a.name, a.value]);
  const step = (e, [kind, ...rest]) => {
    if (kind === "set") e.setAttribute(...rest);
    else if (kind === "set_ns") e.setAttributeNS(uri(rest[0]), rest[1], rest[2]);
    else if (kind === "remove") e.removeAttribute(...rest);
    else if (kind === "remove_ns") e.removeAttributeNS(uri(rest[0]), rest[1]);
    else throw new Error("unknown step " + kind);
    return null;
  };
  const build = node => {
    if (typeof node === "string") return document.createTextNode(node);
    const [namespace, name, steps, children] = node;
    const e = namespace === null ? document.createElement(name)
                                 : document.createElementNS(uri(namespace), name);
    for (const s of steps) step(e, s);
    for (const child of children) e.appendChild(build(child));
    return e;
  };
  const styles = e => {
    const style = getComputedStyle(e);
    return Object.fromEntries(input.style_properties.map(p => [p, style.getPropertyValue(p)]));
  };
  const out = {};
  out.create = input.names.map(name => ({name,
    result: attempt(() => identity(document.createElement(name)))}));
  out.create_ns = ["html", "svg", "mathml"].flatMap(namespace => input.names.map(name => ({namespace, name,
    result: attempt(() => identity(document.createElementNS(uri(namespace), name)))})));
  out.attributes = {};
  for (const [key, [namespace, name, steps]] of Object.entries(input.scenarios)) {
    const e = document.createElementNS(uri(namespace), name);
    out.attributes[key] = {element: [namespace, name], steps,
      records: steps.map(s => [attempt(() => step(e, s)), attributes(e)])};
  }
  out.reads = {};
  for (const [key, [namespace, name, steps]] of Object.entries(input.read_scenarios)) {
    const e = build([namespace, name, steps, []]);
    out.reads[key] = {element: [namespace, name], steps,
      plain: input.reads.map(n => [n, e.getAttribute(n), e.hasAttribute(n)]),
      ns: input.reads_ns.map(([ns, n]) => [ns, n, e.getAttributeNS(uri(ns), n)])};
  }
  const tree = build(input.tree);
  document.body.appendChild(tree);
  out.tree = input.tree;
  out.selectors = input.selectors.map(selector => ({selector, ids: attempt(() =>
    Array.from(document.body.querySelectorAll(selector),
      e => e.getAttributeNS(null, "id") ?? "(" + e.getAttribute("id") + ")"))}));
  const sheet = document.createElement("style");
  document.head.appendChild(sheet);
  for (const {selector, ids} of out.selectors) {
    if (typeof ids === "string") continue;
    sheet.textContent = `${selector} { z-index: 7 }`;
    const styled = Array.from(document.body.querySelectorAll("*"))
      .filter(e => getComputedStyle(e).zIndex === "7")
      .map(e => e.getAttributeNS(null, "id") ?? "(" + e.getAttribute("id") + ")");
    if (JSON.stringify(styled) !== JSON.stringify(ids)) throw new Error("the sheet differs for " + selector);
  }
  sheet.remove();
  const clone = tree.cloneNode(true);
  out.clone = [clone, ...clone.querySelectorAll("*")].map(
    e => [...identity(e).slice(0, 4), attributes(e)]);
  tree.remove();
  const container = document.createElement("div");
  document.body.appendChild(container);
  out.styles = input.style_elements.flatMap(([namespace, name]) => input.style_attributes.map(steps => {
    const e = build([namespace, name, steps, []]);
    container.appendChild(e);
    const record = {element: [namespace, name], steps, computed: styles(e)};
    e.remove();
    return record;
  }));
  out.locales = input.locale_cases.map(([namespace, steps]) => {
    const e = build([namespace, namespace === "html" ? "div" : "g", steps, []]);
    container.appendChild(e);
    const record = {namespace, steps, locale: getComputedStyle(e).getPropertyValue("-webkit-locale")};
    e.remove();
    return record;
  });
  out.boxes = [];
  for (const [key, contents] of Object.entries(input.box_contents)) for (const display of input.box_containers) {
    container.style.cssText = `position: relative; width: 100px; font: 20px monospace; display: ${display}`;
    container.replaceChildren(...contents.map(build), build(input.after));
    const outer = container.getBoundingClientRect();
    const after = container.lastChild.getBoundingClientRect();
    out.boxes.push({contents: key, container: display, tree: contents, height: outer.height,
      after_top: after.top - outer.top, after_left: after.left - outer.left});
  }
  return out;
})(INPUT)
"""


def capture(chrome: Path, directory: Path) -> dict:
    page = directory / "names.html"
    page.write_text("<!DOCTYPE html><html><head></head><body></body></html>", encoding="utf-8")
    inputs = {
        "names": NAMES, "scenarios": SCENARIOS, "read_scenarios": READ_SCENARIOS, "reads": READS,
        "reads_ns": READS_NS, "tree": TREE, "selectors": SELECTORS, "style_elements": STYLE_ELEMENTS,
        "style_attributes": STYLE_ATTRIBUTES, "style_properties": STYLE_PROPERTIES, "locale_cases": LOCALE_CASES,
        "box_contents": BOX_CONTENTS, "box_containers": BOX_CONTAINERS, "after": AFTER,
    }
    with offsets.LinuxChrome(chrome) as browser:
        browser.load(page)
        return browser.evaluate(SCRIPT.replace("INPUT", json.dumps(inputs)))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURE)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="div-element-names-") as directory:
        first = capture(args.chrome, Path(directory))
        second = capture(args.chrome, Path(directory))
    if first != second:
        raise RuntimeError("the two captures differ")
    document = {
        "chromium": offsets.CHROMIUM_VERSION,
        "platform": "linux",
        "method": "headless CDP, no input, no network",
        **first,
    }
    lines = []
    for key, value in document.items():
        if isinstance(value, list) and value and key != "tree":
            rows = ",\n".join("  " + json.dumps(row, ensure_ascii=False) for row in value)
            lines.append(f" {json.dumps(key)}: [\n{rows}\n ]")
        elif isinstance(value, dict):
            rows = ",\n".join(f"  {json.dumps(name)}: {json.dumps(row, ensure_ascii=False)}"
                              for name, row in value.items())
            lines.append(f" {json.dumps(key)}: {{\n{rows}\n }}")
        else:
            lines.append(f" {json.dumps(key)}: {json.dumps(value, ensure_ascii=False)}")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text("{\n" + ",\n".join(lines) + "\n}\n", encoding="utf-8", newline="\n")
    print(f"wrote {args.output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
