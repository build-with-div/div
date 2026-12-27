"""Regression tests for bounding the stack of large generated fixture builders."""

import unittest
from unittest.mock import patch

from tools.wpt import engine_fixture_codegen as lower


class FixtureBatches(unittest.TestCase):
    def test_large_builder_keeps_mutations_in_order_and_passes_live_handles(self):
        source = '''fn table() -> Document {
    let (mut doc, html, vp) = root_doc();
    let parent = doc.create_node(ElementTag::Table);
    let child = doc.create_node(ElementTag::TableRow);
    doc.append_child(vp, parent);
    doc.set_attribute(child, "title", "child; { escaped quote: \\");");
    doc.append_child(parent, child);
    doc
}'''
        with patch.object(lower, "_BATCH_THRESHOLD", 3), patch.object(lower, "_BATCH_SIZE", 2):
            generated = lower.engineify_module(source)
            self.assertEqual(generated.count("fixture_batch(||"), 3)
            self.assertIn("#[inline(never)]", generated)
            self.assertIn("let (parent, child) = fixture_batch(||", generated)
            self.assertIn("        (parent, child)\n", generated)
            self.assertEqual(generated, lower.batch_large_builders(generated))
        statements = source.splitlines()[2:-2]
        positions = [generated.index(statement) for statement in statements]
        self.assertEqual(positions, sorted(positions))
        self.assertIn("Ok(doc.into_engine())", generated)

    def test_small_builder_stays_flat(self):
        source = '''fn table() -> Document {
    let (mut doc, vp) = base_doc();
    doc.set_style(vp, RendererStyleValue::Display(Display::Table));
    doc
}'''
        generated = lower.engineify_module(source)
        self.assertNotIn("fixture_batch", generated)
        self.assertIn("    doc.set_style(vp, RendererStyleValue::Display(Display::Table));", generated)


if __name__ == "__main__":
    unittest.main()
