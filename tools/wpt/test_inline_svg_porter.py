#!/usr/bin/env python3
"""The porter keeps inline SVG as SVG-namespace elements."""

from __future__ import annotations

import re
import sys
import tempfile
import unittest
from pathlib import Path


HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import port_wpt  # noqa: E402


class InlineSvgPorterTests(unittest.TestCase):
    def setUp(self):
        self.old_profile = port_wpt.ACTIVE_PORTER_PROFILE
        self.old_emit = port_wpt.EMIT_TEXT_NODES
        self.old_retain = port_wpt.RETAIN_TEXT
        port_wpt.set_porter_profile(port_wpt.PorterProfile.DETERMINISTIC_AHEM)

    def tearDown(self):
        port_wpt.ACTIVE_PORTER_PROFILE = self.old_profile
        port_wpt.EMIT_TEXT_NODES = self.old_emit
        port_wpt.RETAIN_TEXT = self.old_retain

    def parse(self, body: str, css: str = ""):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        path = Path(temp.name) / "case.html"
        path.write_text(f"<!doctype html><style>{css}</style>{body}", encoding="utf-8")
        return port_wpt.parse_wpt_html(str(path))

    def generate(self, body: str, css: str = "") -> str:
        parser = self.parse(body, css)
        return port_wpt.generate_rust_fn("svg_case", parser.root, parser.html_styles)

    def test_content_becomes_svg_elements_with_svg_names(self):
        rust = self.generate(
            "<svg viewBox='0 0 10 10' width='20'><clipPath id='c'><rect width='5' "
            "height='5'/></clipPath><linearGradient id='g'><stop offset='1' "
            "stop-color='green'/></linearGradient><path d='M0 0h10v10z' "
            "fill='url(#g)' clip-path='url(#c)'/><use xlink:href='#c'/></svg>"
        )
        for name in ("svg", "clipPath", "rect", "linearGradient", "stop", "path", "use"):
            self.assertIn(f'doc.create_svg_element("{name}")', rust)
        self.assertIn('"viewBox", "0 0 10 10"', rust)
        self.assertIn('"stop-color", "green"', rust)
        self.assertRegex(rust, r'doc\.set_attribute_ns\(n\d+, "xlink", "xlink:href", "#c"\)')
        # No lowering into CSS boxes is left.
        self.assertNotIn("TransparentCanvas", rust)
        self.assertNotIn("Position::Absolute", rust)
        self.assertNotIn("BackgroundColor", rust)

    def test_svg_text_is_text_nodes_the_engine_styles(self):
        rust = self.generate("<svg><text x='5' y='20'>Hi<tspan dx='2'>!</tspan></text></svg>")
        self.assertIn('doc.create_svg_element("text")', rust)
        self.assertIn('doc.create_svg_element("tspan")', rust)
        self.assertIn('doc.create_text_node("Hi")', rust)
        self.assertIn('doc.create_text_node("!")', rust)

    def test_cascaded_declarations_reach_the_engine_in_cascade_order(self):
        rust = self.generate(
            "<svg><rect class='a' style='fill: green' width='5' height='5'/></svg>",
            css=".a { stroke: blue; fill: red } rect { stroke-width: 2px }",
        )
        rect = rust[rust.index('create_svg_element("rect")'):]
        declarations = re.findall(r'set_author_declaration\(n\d+, "([^"]+)", "([^"]+)"\)', rect)
        self.assertIn(("fill", "green"), declarations)
        self.assertNotIn(("fill", "red"), declarations)
        names = [name for name, _value in declarations]
        # Lower specificity first: the type rule, then the class rule.
        self.assertLess(names.index("stroke-width"), names.index("stroke"))

    def test_outer_svg_declares_what_its_attributes_would_outrank(self):
        rust = self.generate(
            "<svg width='0' height='100' style='width: 100px; fill: green'></svg>"
        )
        self.assertIn('doc.set_author_declaration(n1, "width", "100px")', rust)
        self.assertIn('doc.set_author_declaration(n1, "fill", "green")', rust)
        # `height` is not declared, so its attribute applies.
        self.assertNotIn('set_author_declaration(n1, "height"', rust)
        self.assertIn('doc.set_attribute(n1, "height", "100")', rust)

    def test_foreign_object_content_is_html_again(self):
        rust = self.generate(
            "<svg><foreignObject width='50' height='50'><div>x</div></foreignObject></svg>"
        )
        self.assertIn('doc.create_svg_element("foreignObject")', rust)
        self.assertIn("doc.create_node(ElementTag::Div)", rust)
        self.assertNotIn('create_svg_element("div")', rust)

    def test_html_start_tag_ends_svg_content(self):
        parser = self.parse("<div><svg><rect/><span>a</span></svg></div>")
        div = next(child for child in parser.root.children if not child.is_text)
        tags = [child.tag for child in div.children if not child.is_text]
        self.assertEqual(tags, ["svg", "span"])
        svg = div.children[tags.index("svg")]
        self.assertEqual([c.tag for c in svg.children if not c.is_text], ["rect"])

    def test_unread_element_and_attribute_are_named_gaps(self):
        rust = self.generate(
            "<svg><filter id='f'><feGaussianBlur stdDeviation='2'/></filter>"
            "<rect width='5' height='5' filter='url(#f)' kernelMatrix='1'/></svg>"
        )
        self.assertIn("// Named gap: SVG element <filter> is not drawn by Div.", rust)
        self.assertIn("// Named gap: SVG element <feGaussianBlur> is not drawn by Div.", rust)
        self.assertIn(
            "// Named gap: SVG attribute kernelMatrix on <rect> is not read by Div.", rust
        )
        # The element stays in the page.
        self.assertIn('doc.create_svg_element("feGaussianBlur")', rust)

    def test_page_without_svg_has_no_svg_elements(self):
        self.assertTrue(port_wpt._has_inline_svg(self.parse("<p><svg></svg></p>").root))
        # An SVG image is not inline SVG.
        parser = self.parse("<img src=\"data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg'/>\">")
        self.assertFalse(port_wpt._has_inline_svg(parser.root))
        rust = self.generate("<div style='width: 10px'><span>x</span></div>")
        self.assertNotIn("create_svg_element", rust)
        self.assertNotIn("set_author_declaration", rust)


if __name__ == "__main__":
    unittest.main()
