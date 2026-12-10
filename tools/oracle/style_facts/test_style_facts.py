"""Tests for the style-facts-v1 candidate builder and capture helpers. No Chrome needed."""

from __future__ import annotations

import hashlib
import json
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import capture  # noqa: E402
import spec_candidates as sc  # noqa: E402

# A made-up specification page in the same shape as the real ones: optional end
# tags omitted, a production in a pre.prod block, a shorthand whose value points
# to another property, and a nested table that must be ignored.
PAGE = """<!doctype html><html><body>
<table class="def propdef" data-link-for-hint="zz-mode">
 <tbody>
  <tr><th>Name:<td><dfn>zz-mode</dfn>
  <tr class="value"><th><a>Value:</a><td class="prod">auto <a>|</a> <a>&lt;zz-kind></a> <a>|</a> zz-fn( <a>&lt;length></a> )
  <tr><th>Initial:<td>auto
  <tr><th>Inherited:<td>yes
</table>
<pre class="prod"><dfn>&lt;zz-kind></dfn> = alpha | beta-gamma | 'literal' | <a>&lt;zz-more></a>
<dfn>&lt;zz-more></dfn> = delta</pre>
<table class="def propdef">
 <tr><th>Name:<td>zz-short, zz-other
 <tr><th>Value:<td>&lt;'zz-mode'> <a>||</a> none
 <tr><th>Notes:<td><table><tr><th>Name:<td>ignored-name</table>
</table>
<table class="def propdef partial">
 <tr><th>Name:<td>zz-mode
 <tr><th>New values:<td>epsilon
</table>
<table class="def propdef">
 <tr><th>Name:<td>zz-see
 <tr><th>Value:<td>see individual properties
</table>
</body></html>"""


def make_pack(root: Path, body: str = PAGE, *, tamper: bool = False) -> Path:
    data = body.encode("utf-8")
    (root / "page.html").write_bytes(data)
    digest = hashlib.sha256(data).hexdigest()
    if tamper:
        digest = "0" * 64
    (root / "SOURCES").write_text(
        "# header\n"
        f"https://example.test/spec/\thttps://example.test/spec/\t2026-12-09\tCC-BY-4.0\t{digest}\tpage.html\n",
        encoding="utf-8",
    )
    return root


class CandidateTests(unittest.TestCase):
    def setUp(self) -> None:
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)

    def tearDown(self) -> None:
        self.temp.cleanup()

    def test_keywords_follow_types_and_skip_functions_and_literals(self) -> None:
        result = sc.build(make_pack(self.root))
        mode = result["properties"]["zz-mode"]["keywords"]
        self.assertEqual(mode, ["alpha", "auto", "beta-gamma", "delta", "epsilon"])

    def test_property_references_and_shared_names(self) -> None:
        props = sc.build(make_pack(self.root))["properties"]
        expected = ["alpha", "auto", "beta-gamma", "delta", "epsilon", "none"]
        self.assertEqual(props["zz-short"]["keywords"], expected)
        self.assertEqual(props["zz-other"]["keywords"], expected)
        self.assertNotIn("ignored-name", props)

    def test_see_rows_give_no_keywords(self) -> None:
        self.assertEqual(sc.build(make_pack(self.root))["properties"]["zz-see"]["keywords"], [])

    def test_sources_are_attributed(self) -> None:
        result = sc.build(make_pack(self.root))
        self.assertEqual([s["url"] for s in result["sources"]], ["https://example.test/spec/"])
        self.assertEqual(result["sources"][0]["licence"], "CC-BY-4.0")
        self.assertEqual(result["properties"]["zz-mode"]["specs"], ["https://example.test/spec/"])

    def test_hash_mismatch_is_refused(self) -> None:
        with self.assertRaises(sc.SourceError):
            sc.build(make_pack(self.root, tamper=True))

    def test_output_is_deterministic(self) -> None:
        pack = make_pack(self.root)
        self.assertEqual(capture.canonical(sc.build(pack)), capture.canonical(sc.build(pack)))

    def test_controls_and_css_wide_are_fixed(self) -> None:
        result = sc.build(make_pack(self.root))
        self.assertEqual(result["css_wide"], ["initial", "inherit", "unset", "revert", "revert-layer"])
        self.assertTrue(all(word not in result["properties"]["zz-mode"]["keywords"] for word in result["controls"]))

    def test_samples_come_from_referenced_types_only(self) -> None:
        props = sc.build(make_pack(self.root))["properties"]
        self.assertEqual(props["zz-mode"]["samples"], ["7px"])
        self.assertEqual(props["zz-see"]["samples"], [])
        self.assertEqual(sc.samples_for(["length-percentage", "unknown-type"]), ["37%", "7px"])

    def test_own_keywords(self) -> None:
        self.assertEqual(sc.own_keywords("none | [ <length> | thin ]# | calc ( <x> )"), ["none", "thin"])
        self.assertEqual(sc.own_keywords("'/' | Mixed | -webkit-box"), ["-webkit-box"])


class CaptureTests(unittest.TestCase):
    def test_page_embeds_the_probe(self) -> None:
        page = capture.page_html()
        self.assertIn("function styleFactsProbe", page)
        self.assertIn('<div id="root"></div>', page)

    def test_flags_have_no_sandbox_opt_out_or_tcp_port(self) -> None:
        self.assertIn("--remote-debugging-pipe", capture.CHROME_FLAGS)
        self.assertFalse(any("no-sandbox" in f or "remote-debugging-port" in f for f in capture.CHROME_FLAGS))

    def test_canonical_json(self) -> None:
        self.assertEqual(capture.canonical({"b": 1, "a": "é"}), '{\n "a": "é",\n "b": 1\n}\n'.encode("utf-8"))
        json.loads(capture.canonical({"x": [1, 2]}))


class FixtureTests(unittest.TestCase):
    """The committed capture matches its own report."""

    FIXTURE = HERE.parents[2] / "tests" / "fidelity" / "fixtures" / "style-facts-v1"

    def test_fixture_matches_report(self) -> None:
        report = json.loads((self.FIXTURE / "report.json").read_text(encoding="utf-8"))
        facts = json.loads((self.FIXTURE / "chromium-linux.json").read_text(encoding="utf-8"))
        self.assertTrue(report["complete"] and report["identical"])
        digest = hashlib.sha256(capture.canonical(facts["facts"])).hexdigest()
        self.assertEqual({run["results_sha256"] for run in report["runs"]}, {digest})
        candidates = (self.FIXTURE / "candidates.json").read_bytes()
        self.assertEqual(hashlib.sha256(candidates).hexdigest(), report["hashes"]["candidates.json"])
        self.assertEqual(facts["inputs"]["candidates.json"], report["hashes"]["candidates.json"])
        self.assertEqual(facts["chrome"]["sha256"], report["chrome"]["sha256"])


if __name__ == "__main__":
    unittest.main()
