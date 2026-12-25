"""Controls for the check on `debug_assert!` arguments."""

from __future__ import annotations

import contextlib
import io
from pathlib import Path
import tempfile
import unittest
from unittest import mock

from tools.ci import check_debug_assert_side_effects as guard


DECLARATIONS = """
impl Document {
    pub fn release_detached_node(&mut self, node: NodeId) -> bool { true }
    pub fn visit<F: FnMut()>(&'a mut self, f: F) -> bool { true }
    pub fn adopt(self: &mut Self) -> bool { true }
    pub fn find(&mut self, node: NodeId) -> bool { true }
    pub fn walk(&self, visit: impl Fn(&mut Node), depth: usize) -> bool { true }
    pub fn is_free(&self, node: NodeId) -> bool { true }
}
fn release<F>(node: NodeId, document: &'a mut Document) -> bool where F: Fn() { true }
fn fill<F: Fn(u8) -> bool>(seen: Option<&mut Vec<u8>>, f: F) -> bool { true }
"""


class DebugAssertSideEffects(unittest.TestCase):
    def findings(self, body: str) -> list[str]:
        files = {"lib.rs": f"fn body() {{\n{body}\n}}\n", "document.rs": DECLARATIONS}
        count, errors = guard.check(files)
        self.assertGreater(count, 0)
        return errors

    def test_reports_the_release_call_that_release_builds_skipped(self):
        errors = self.findings(
            "    debug_assert!(self.document.release_detached_node(node));"
        )
        self.assertEqual(
            errors,
            [
                "lib.rs:2: a debug_assert argument calls `release_detached_node`, "
                "which can change what it is called with"
            ],
        )

    def test_accepts_the_same_work_done_before_the_assertion(self):
        self.assertEqual(
            self.findings(
                "let released = self.document.release_detached_node(node);\n"
                'debug_assert!(released, "node {node:?} was not released");'
            ),
            [],
        )

    def test_reports_every_kind_of_change(self):
        for argument in (
            "document.visit(|| ())",
            "document.adopt()",
            "Document::release_detached_node(document, node)",
            "release(node, document)",
            "document::release(node, document)",
            "fill(seen, ready)",
            "seen.insert(node)",
            "slot.replace(node).is_none()",
            "mem::replace(slot, None).is_none()",
            "cursor.next().is_none()",
            "stack[0].next().is_none()",
            "stack.pop().is_some()",
            "slot.take().is_some()",
            "COUNT.fetch_add(1, Ordering::Relaxed) == 0",
            "advance(&mut cursor)",
            "{ count += 1; true }",
            "{ done = true; done }",
            "{ mask <<= 1; true }",
        ):
            with self.subTest(argument):
                self.assertTrue(self.findings(f"debug_assert!({argument});"))
                self.assertTrue(self.findings(f"debug_assert_eq!(\n    {argument},\n    true\n);"))
                self.assertTrue(self.findings(f"debug_assert_ne![false, {argument}];"))
                self.assertTrue(self.findings(f'debug_assert!(ok, "{{:?}}", {argument});'))

    def test_accepts_arguments_that_only_read(self):
        for argument in (
            "document.is_free(node)",
            "a == b && a <= b && a >= c && a != d",
            "matches!(byte, b'a'..=b'z')",
            "document.walk(visit, 3)",
            "text.replace(from, to) == other",
            "items.iter().next().is_some()",
            "items.iter().take(3).all(|item| item.is_some_and(|item| item.ready))",
            "match kind { Kind::A => true, _ => false }",
            "{ let total = a + b; total > 0 }",
            "text != \"x.insert(y) = &mut z\"",
            "text != r#\"a \" = b\"#",
            "quote != '\"' && other != '='",
            "ready /* seen.insert(node) /* nested */ x = 1 */",
            "ready // count += 1\n",
        ):
            with self.subTest(argument):
                self.assertEqual(self.findings(f"debug_assert!({argument});"), [])
        self.assertEqual(
            self.findings('debug_assert!(ok, "{node:?} {why}", why = reason(node));'), []
        )

    def test_a_name_of_the_standard_library_is_not_our_changing_method(self):
        # `Document::find` takes `&mut self`; this one is `Iterator::find`.
        self.assertEqual(
            self.findings("debug_assert!(items.iter().find(|item| item.ready).is_some());"),
            [],
        )
        files = {
            "app.rs": "impl Ids { fn map(&mut self, id: u64) -> i32 { 1 } }",
            "cache.rs": "impl Cache { fn get(&mut self, key: &u8) -> Option<u8> { None } }",
            "lib.rs": "debug_assert_eq!(popped.map(|entry| entry.0), Some(node));\n"
            "debug_assert!(map.get(&key).is_some());",
        }
        self.assertEqual(guard.check(files), (2, []))
        # On `self`, in the file that declares it, the method is ours.
        files["cache.rs"] += "fn check(&mut self) { debug_assert!(self.get(&1).is_some()); }"
        errors = guard.check(files)[1]
        self.assertEqual(len(errors), 1)
        self.assertIn("cache.rs:1: a debug_assert argument calls `get`", errors[0])

    def test_no_name_is_both_reading_and_changing(self):
        self.assertEqual(guard.STANDARD_READERS & guard.STANDARD_MUTATORS, frozenset())

    def test_reports_a_call_to_a_mutable_closure(self):
        for parameters in ("mut go: impl FnMut() -> bool", "go: &mut dyn FnMut() -> bool"):
            files = {"lib.rs": f"fn run({parameters}) {{ debug_assert!(go()); }}"}
            errors = guard.check(files)[1]
            self.assertEqual(len(errors), 1, errors)
            self.assertIn("calls the mutable binding `go`", errors[0])
        files = {"lib.rs": "fn run(go: impl Fn() -> bool) { debug_assert!(go()); }"}
        self.assertEqual(guard.check(files), (1, []))

    def test_ignores_assertions_that_every_build_evaluates(self):
        self.assertEqual(
            self.findings("assert!(seen.insert(node));\ndebug_assert!(true);"), []
        )

    def test_reports_an_unterminated_call(self):
        count, errors = guard.check({"lib.rs": "debug_assert!(ready"})
        self.assertEqual((count, errors), (1, ["lib.rs:1: unterminated argument list"]))

    def run_main(self, text: str, listing: str | None = None) -> tuple[int, str]:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            (root / "target").mkdir()
            (root / "target/generated.rs").write_text("debug_assert!(x.pop());")
            (root / "lib.rs").write_text(text, encoding="utf-8")
            arguments = []
            if listing is not None:
                (root / "files.txt").write_text(listing, encoding="utf-8")
                arguments = ["--files-from", str(root / "files.txt")]
            output = io.StringIO()
            with (
                mock.patch.object(guard, "ROOT", root),
                contextlib.redirect_stdout(output),
                contextlib.redirect_stderr(output),
            ):
                return guard.main(arguments), output.getvalue()

    def test_command_line_result(self):
        self.assertEqual(self.run_main("debug_assert!(ready);")[0], 0)
        status, output = self.run_main("debug_assert!(stack.pop());")
        self.assertEqual(status, 1)
        self.assertIn("lib.rs:1:", output)
        self.assertNotIn("generated.rs", output)
        self.assertEqual(self.run_main("debug_assert!(ready);", "lib.rs\n")[0], 0)
        self.assertEqual(self.run_main("debug_assert!(stack.pop());", "lib.rs\n")[0], 1)
        # A scan that finds nothing is a broken scan.
        self.assertEqual(self.run_main("fn main() {}")[0], 1)


if __name__ == "__main__":
    unittest.main()
