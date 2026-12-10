"""Tests for the style-facts-v1 candidate builder and capture helpers. No Chrome needed."""

from __future__ import annotations

import hashlib
import json
import os
import subprocess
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
        f"https://example.test/spec/\thttps://example.test/final/\t2026-12-09\tCC-BY-4.0 (stated on the cover)\t{digest}\tpage.html\n",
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
        source = result["sources"][0]
        self.assertEqual(source["licence"], "CC-BY-4.0")
        self.assertEqual(source["licence_basis"], "stated on the cover")
        self.assertEqual(source["final_url"], "https://example.test/final/")
        self.assertEqual(source["file"], "page.html")
        self.assertEqual(sorted(source), sorted(sc.SOURCE_FIELDS))
        self.assertEqual(result["properties"]["zz-mode"]["specs"], ["https://example.test/spec/"])

    def test_hash_mismatch_is_refused(self) -> None:
        with self.assertRaises(sc.SourceError):
            sc.build(make_pack(self.root, tamper=True))

    def test_licence_field_is_split_into_id_and_basis(self) -> None:
        self.assertEqual(sc.split_licence("W3C-Document-License"), ("W3C-Document-License", "stated on the page"))
        self.assertEqual(sc.split_licence("CC-BY-4.0 (stated at x (y))"), ("CC-BY-4.0", "stated at x (y)"))

    def test_output_is_identical_across_processes_and_hash_seeds(self) -> None:
        pack = make_pack(self.root)
        outputs = []
        for seed in ("0", "1", "12345"):
            out = self.root / f"out-{seed}.json"
            env = dict(os.environ, PYTHONHASHSEED=seed)
            subprocess.run([sys.executable, str(HERE / "spec_candidates.py"), str(pack), str(out)],
                           check=True, capture_output=True, env=env)
            outputs.append(out.read_bytes())
        self.assertEqual(len(set(outputs)), 1)
        self.assertEqual(json.loads(outputs[0]), sc.build(pack))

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

    def test_window_size_is_pinned(self) -> None:
        self.assertIn("--window-size=800,600", capture.CHROME_FLAGS)

    def test_only_unreachable_counts_as_blocked(self) -> None:
        self.assertEqual(capture.UNREACHABLE, ("ENETUNREACH", "EHOSTUNREACH"))
        self.assertNotIn("timeout", capture.UNREACHABLE)

    def test_paths_are_recorded_only_inside_the_repository(self) -> None:
        self.assertEqual(capture.repo_path(HERE / "probe.js"), "tools/oracle/style_facts/probe.js")
        with tempfile.TemporaryDirectory() as outside:
            self.assertIsNone(capture.repo_path(Path(outside)))

    def test_canonical_json(self) -> None:
        self.assertEqual(capture.canonical({"b": 1, "a": "é"}), '{\n "a": "é",\n "b": 1\n}\n'.encode("utf-8"))
        json.loads(capture.canonical({"x": [1, 2]}))


class FixtureTests(unittest.TestCase):
    """The committed capture matches its own report and the committed tool."""

    FIXTURE = HERE.parents[2] / "tests" / "fidelity" / "fixtures" / "style-facts-v1"

    def setUp(self) -> None:
        self.report = json.loads((self.FIXTURE / "report.json").read_text(encoding="utf-8"))
        self.facts = json.loads((self.FIXTURE / "chromium-linux.json").read_text(encoding="utf-8"))
        self.candidates_bytes = (self.FIXTURE / "candidates.json").read_bytes()

    def test_fixture_matches_report(self) -> None:
        report, facts = self.report, self.facts
        self.assertTrue(report["complete"] and report["identical"])
        digest = hashlib.sha256(capture.canonical(facts["facts"])).hexdigest()
        self.assertEqual({run["results_sha256"] for run in report["runs"]}, {digest})
        self.assertEqual(hashlib.sha256(self.candidates_bytes).hexdigest(), report["hashes"]["candidates.json"])
        self.assertEqual(facts["chrome"]["sha256"], report["chrome"]["sha256"])

    def test_report_hashes_match_the_committed_tool(self) -> None:
        hashes = self.report["hashes"]
        for name in ("capture.py", "spec_candidates.py", "probe.js"):
            self.assertEqual(hashes[name], hashlib.sha256((HERE / name).read_bytes()).hexdigest(), name)
        page = hashlib.sha256(capture.page_html().encode("utf-8")).hexdigest()
        self.assertEqual(hashes["page.html"], page)

    def test_facts_inputs_match_the_report(self) -> None:
        self.assertEqual(self.facts["inputs"], {k: self.report["hashes"][k] for k in self.facts["inputs"]})
        self.assertEqual(sorted(self.facts["inputs"]), ["candidates.json", "page.html", "probe.js"])

    def test_sources_and_limits_match(self) -> None:
        candidates = json.loads(self.candidates_bytes)
        self.assertEqual(self.facts["sources"], candidates["sources"])
        self.assertEqual(self.facts["limits"], list(capture.LIMITS))

    def test_chrome_is_the_pinned_build(self) -> None:
        self.assertEqual(self.report["chrome"], {"sha256": capture.CHROME_SHA256, "version": capture.CHROME_VERSION})
        product = self.facts["chrome"]["browser_version"]["product"]
        self.assertEqual(product.split("/")[-1], capture.CHROME_VERSION)
        for run in self.report["runs"]:
            self.assertEqual(run["browser_version"], self.facts["chrome"]["browser_version"])
            self.assertEqual(run["fonts"], self.facts["fonts"])
            self.assertIn(run["namespace"]["outside_connect"], capture.UNREACHABLE)

    def test_shorthands_carry_no_inheritance_label(self) -> None:
        properties = self.facts["facts"]["properties"]
        shorthands = [name for name, entry in properties.items() if entry["kind"] == "shorthand"]
        self.assertIn("text-box", shorthands)
        for name in shorthands:
            self.assertEqual(properties[name]["inherited"], "shorthand", name)
            if name != "all":  # element.style lists `all` as itself
                self.assertGreater(len(properties[name]["sets"]), 1, name)
        for name, entry in properties.items():
            if entry["kind"] != "shorthand":
                self.assertIn(entry["inherited"], (True, False, "undetermined"), name)

    def test_kinds_follow_what_initial_sets(self) -> None:
        properties = self.facts["facts"]["properties"]
        self.assertEqual(properties["all"]["kind"], "shorthand")
        self.assertEqual(properties["all"]["sets"], ["all"])
        for name, entry in properties.items():
            sets, kind = entry["sets"], entry["kind"]
            if name == "all":
                continue
            expected = (
                "unknown" if not sets
                else "shorthand" if len(sets) > 1
                else "longhand" if sets == [name]
                else "sets_one_other"
            )
            self.assertEqual(kind, expected, name)

    def test_no_local_paths_are_recorded(self) -> None:
        origin = self.report["candidates"]
        self.assertTrue(set(origin) <= {"from", "SOURCES_sha256", "repo_path"}, origin)
        for name in ("report.json", "chromium-linux.json", "candidates.json"):
            text = (self.FIXTURE / name).read_text(encoding="utf-8")
            for marker in ("/home/", "/mnt/", "C:\\", "/Users/"):
                self.assertNotIn(marker, text, name)

    def test_licence_bases_are_statements(self) -> None:
        for source in self.facts["sources"]:
            basis = source["licence_basis"]
            self.assertIn("stated ", basis, source["url"])
            self.assertFalse(basis.startswith(("http://", "https://")), source["url"])


if __name__ == "__main__":
    unittest.main()
