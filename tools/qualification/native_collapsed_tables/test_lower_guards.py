"""Tests for `lower_guards.py`. They need no network, browser or build."""

from __future__ import annotations

import contextlib
import io
import json
import shutil
import sys
import tempfile
import unittest
from unittest import mock
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import lower_guards as lowering  # noqa: E402

DOCUMENT = '<!doctype html><meta charset="utf-8"><style>{}</style>{}'


def lower_source(source: str) -> dict[str, dict]:
    """Lower one complete document and return its nodes by identity."""
    document = lowering.parse_document(source)
    probes = lowering.assign_probes(document.body)
    return {node["id"]: node for node in lowering.lower_nodes(document, probes)}


def lower(styles: str, body: str) -> dict[str, dict]:
    """Lower a document with one style sheet and return its nodes by identity."""
    return lower_source(DOCUMENT.format(styles, body))


class ValueConversion(unittest.TestCase):
    def assert_refused(self, convert, *values: str) -> None:
        for value in values:
            with self.subTest(value=value):
                with self.assertRaises(lowering.LoweringError):
                    convert(value)

    def test_lengths(self):
        self.assertEqual(lowering.parse_length("29px"), 29.0)
        self.assertEqual(lowering.parse_length(".5px"), 0.5)
        self.assertEqual(lowering.parse_length("-11px"), -11.0)
        self.assertEqual(lowering.parse_length("0"), 0.0)
        self.assert_refused(lowering.parse_length, "1", "1em", "px", "1 px", "1.px")

    def test_lengths_are_written_as_floats(self):
        self.assertEqual(json.dumps(lowering.parse_length("29px")), "29.0")
        self.assertEqual(json.dumps(lowering.parse_length("0")), "0.0")

    def test_negative_lengths_are_refused_where_css_forbids_them(self):
        self.assert_refused(lowering.parse_non_negative_length, "-1px")
        self.assert_refused(lowering.parse_line_width, "-1px")

    def test_line_width_keywords(self):
        widths = [lowering.parse_line_width(w) for w in ("thin", "medium", "thick")]
        self.assertEqual(widths, [1.0, 3.0, 5.0])

    def test_hexadecimal_colors(self):
        self.assertEqual(lowering.parse_color("#173"), [17, 119, 51, 1])
        self.assertEqual(lowering.parse_color("#315B93"), [49, 91, 147, 1])
        self.assertEqual(lowering.parse_color("#123"), lowering.parse_color("#112233"))

    def test_named_colors(self):
        self.assertEqual(lowering.parse_color("white"), [255, 255, 255, 1])
        self.assertEqual(lowering.parse_color("Gray"), [128, 128, 128, 1])

    def test_rgb_functions(self):
        self.assertEqual(lowering.parse_color("rgba(31,47,83,.6)"), [31, 47, 83, 0.6])
        self.assertEqual(lowering.parse_color("rgb(1, 2, 3)"), [1, 2, 3, 1])

    def test_out_of_range_colors_are_clamped(self):
        self.assertEqual(lowering.parse_color("rgba(300,-5,0,2)"), [255, 0, 0, 1.0])

    def test_unsupported_colors_are_refused(self):
        self.assert_refused(
            lowering.parse_color,
            "#12",
            "#12345",
            "#ggg",
            "rebeccapurple",
            "rgb(1 2 3)",
            "rgba(1,2)",
            "rgb(1.5,2,3)",
            "rgb(10%,2%,3%)",
            "currentcolor",
        )


class DeclarationParsing(unittest.TestCase):
    def test_box_shorthands_assign_one_to_four_components(self):
        expected = {
            "1px": (1.0, 1.0, 1.0, 1.0),
            "1px 2px": (1.0, 2.0, 1.0, 2.0),
            "1px 2px 3px": (1.0, 2.0, 3.0, 2.0),
            "1px 2px 3px 4px": (1.0, 2.0, 3.0, 4.0),
        }
        for value, sides in expected.items():
            with self.subTest(value=value):
                styles = lowering.parse_declarations(f"margin:{value}")
                self.assertEqual(
                    styles,
                    dict(zip((f"margin-{side}" for side in lowering.SIDES), sides)),
                )

    def test_border_components_can_come_in_any_order(self):
        first = lowering.parse_declarations("border:5px solid rgba(1, 2, 3, .5)")
        second = lowering.parse_declarations("border:rgba(1,2,3,.5) solid 5px")
        self.assertEqual(first, second)
        self.assertEqual(len(first), 12)
        self.assertEqual(first["border-left-width"], 5.0)
        self.assertEqual(first["border-left-style"], "solid")
        self.assertEqual(first["border-left-color"], [1, 2, 3, 0.5])

    def test_omitted_border_components_take_initial_values(self):
        self.assertEqual(
            lowering.parse_declarations("border-top:solid"),
            {
                "border-top-width": 3.0,
                "border-top-style": "solid",
                "border-top-color": "currentColor",
            },
        )
        self.assertEqual(
            lowering.parse_declarations("border:0")["border-top-style"], "none"
        )

    def test_a_later_longhand_overrides_a_shorthand(self):
        styles = lowering.parse_declarations(
            "border:7px ridge currentColor;border-top-color:#b23"
        )
        self.assertEqual(styles["border-top-color"], [187, 34, 51, 1])
        self.assertEqual(styles["border-left-color"], "currentColor")

    def test_a_later_shorthand_resets_an_earlier_longhand(self):
        styles = lowering.parse_declarations("border-top-style:dotted;border:1px #000")
        self.assertEqual(styles["border-top-style"], "none")

    def test_font_shorthand_resets_weight_and_line_height(self):
        self.assertEqual(
            lowering.parse_declarations("line-height:8px;font:36px monospace"),
            {
                "font-family": "monospace",
                "font-size": 36.0,
                "font-weight": 400,
                "line-height": "normal",
            },
        )

    def test_remaining_typed_forms(self):
        styles = lowering.parse_declarations(
            "background:#ddd;border-spacing:0;columns:2;opacity:.5;"
            "transform:translate(.5px, -1px);"
        )
        self.assertEqual(
            styles,
            {
                "background-color": [221, 221, 221, 1],
                "border-spacing": [0.0, 0.0],
                "column-count": 2,
                "opacity": 0.5,
                "transform": [0.5, -1.0],
            },
        )

    def test_unsupported_declarations_are_refused(self):
        for source in (
            "float:left",
            "width",
            "width:",
            ":1px",
            "width:auto",
            "width:1px 2px",
            "width:-1px",
            "margin:1px 2px 3px 4px 5px",
            "border:1px 2px",
            "border:1px solid solid",
            "border:initial",
            "color:inherit!important",
            "background:url(a.png)",
            "font:bold 16px monospace",
            "font:16px serif",
            "columns:0",
            "transform:rotate(1deg)",
            "border-style:wavy",
        ):
            with self.subTest(source=source):
                with self.assertRaises(lowering.LoweringError):
                    lowering.parse_declarations(source)

    def test_stylesheet_with_anything_but_style_rules_is_refused(self):
        for source in ("td{", "td{}}", "@media print{td{width:1px}}", "td", "{}"):
            with self.subTest(source=source):
                with self.assertRaises(lowering.LoweringError):
                    lowering.parse_stylesheet(source)


class SelectorMatching(unittest.TestCase):
    def setUp(self):
        document = lowering.parse_document(
            "<!doctype html><table><tr><td>A</td><td>B</td></tr>"
            "<tr><td>C</td><td>D</td></tr></table>"
        )
        self.elements = list(document.body.descendants())

    def matched(self, source: str) -> list[str]:
        selector = lowering.parse_selector(source)
        return [
            "".join(part for part in element.children if isinstance(part, str))
            or element.tag
            for element in self.elements
            if selector.matches(element)
        ]

    def test_type_and_child_index(self):
        self.assertEqual(self.matched("td"), ["A", "B", "C", "D"])
        self.assertEqual(self.matched("td:first-child"), ["A", "C"])
        self.assertEqual(self.matched("TD:nth-child(2)"), ["B", "D"])
        self.assertEqual(self.matched("td:nth-child(3)"), [])

    def test_descendant_combinator(self):
        self.assertEqual(self.matched("tr:nth-child(2) td"), ["C", "D"])
        self.assertEqual(self.matched("tr:nth-child(2) td:first-child"), ["C"])
        self.assertEqual(self.matched("table td:nth-child(2)"), ["B", "D"])
        self.assertEqual(self.matched("td tr"), [])

    def test_specificity(self):
        for source, expected in {
            "td": (0, 1),
            "tr td": (0, 2),
            "td:first-child": (1, 1),
            "tr:nth-child(2) td:nth-child(2)": (2, 2),
        }.items():
            with self.subTest(source=source):
                selector = lowering.parse_selector(source)
                self.assertEqual(selector.specificity, expected)

    def test_unsupported_selectors_are_refused(self):
        for source in (
            "",
            "*",
            ".a",
            "#a",
            "tr > td",
            "td:hover",
            "td:nth-child(odd)",
            "td:nth-child(2n)",
            "html td",
            "body:first-child",
        ):
            with self.subTest(source=source):
                with self.assertRaises(lowering.LoweringError):
                    lowering.parse_selector(source)


class Lowering(unittest.TestCase):
    ROW = "<table><tr><td>A</td><td>B</td></tr></table>"
    COLLAPSE = "table{border-collapse:collapse}"

    def test_implied_tbody_is_recorded_with_its_own_identity(self):
        nodes = lower(self.COLLAPSE, self.ROW)
        self.assertEqual(
            [
                (n["id"], n["tag"], n["parent"], n["source_origin"])
                for n in nodes.values()
            ],
            [
                ("body", "body", None, "authored"),
                ("node-0001", "table", "body", "authored"),
                ("implicit-0001", "tbody", "node-0001", "html-parser"),
                ("node-0002", "tr", "implicit-0001", "authored"),
                ("node-0003", "td", "node-0002", "authored"),
                ("node-0004", "td", "node-0002", "authored"),
            ],
        )

    def test_an_authored_row_group_ends_an_implied_one(self):
        nodes = lower(
            self.COLLAPSE, "<table><tr></tr><tbody><tr></tr></tbody><tr></tr></table>"
        )
        self.assertEqual(
            [(n["id"], n["parent"]) for n in nodes.values() if n["tag"] == "tbody"],
            [
                ("implicit-0001", "node-0001"),
                ("node-0003", "node-0001"),
                ("implicit-0002", "node-0001"),
            ],
        )

    def test_cascade_order(self):
        styles = (
            self.COLLAPSE + "td:first-child{width:3px;height:3px}"
            "td{width:1px;height:1px}"
            "td{height:2px;padding:5px}"
        )
        body = '<table><tr><td style="height:4px"></td><td></td></tr></table>'
        nodes = lower(styles, body)
        first, second = nodes["node-0003"]["styles"], nodes["node-0004"]["styles"]
        self.assertEqual((first["width"], first["height"]), (3.0, 4.0))
        self.assertEqual((second["width"], second["height"]), (1.0, 2.0))
        self.assertEqual(second["padding-left"], 5.0)

    def test_user_agent_styles(self):
        nodes = lower(self.COLLAPSE, self.ROW)
        self.assertEqual(nodes["body"]["styles"]["margin-left"], 8.0)
        table = nodes["node-0001"]["styles"]
        self.assertEqual(table["border-spacing"], [2.0, 2.0])
        self.assertEqual(table["border-top-color"], [128, 128, 128, 1])
        cell = nodes["node-0003"]["styles"]
        self.assertEqual(cell["display"], "table-cell")
        self.assertEqual(cell["padding-top"], 1.0)
        self.assertEqual(cell["vertical-align"], "middle")

    def test_span_attributes_are_checked(self):
        body = '<table><tr><td rowspan="0" colspan="2">A</td></tr></table>'
        nodes = lower(self.COLLAPSE, body)
        self.assertEqual(
            nodes["node-0003"]["attributes"], {"colspan": "2", "rowspan": "0"}
        )
        for attribute, reason in {
            'colspan="0"': "invalid colspan",
            'colspan="+2"': "invalid colspan",
            'rowspan="65535"': "invalid rowspan",
            'id="a"': "unsupported attribute 'id'",
        }.items():
            with self.subTest(attribute=attribute):
                body = f"<table><tr><td {attribute}></td></tr></table>"
                with self.assertRaisesRegex(lowering.LoweringError, reason):
                    lower(self.COLLAPSE, body)

    def test_values_the_native_example_cannot_apply_are_refused(self):
        for styles, reason in {
            "": "only collapsed tables",
            "td{border-style:solid}": "border style without a colour",
            "td{border:1.5px solid #000}": "fractional top border width",
            "td{width:inherit}": "no typed width to inherit",
        }.items():
            with self.subTest(styles=styles):
                if styles:
                    styles = self.COLLAPSE + styles
                with self.assertRaisesRegex(lowering.LoweringError, reason):
                    lower(styles, self.ROW)

    def test_only_ascii_white_space_is_white_space(self):
        body = "<table><tr><td>&nbsp;</td><td> \n</td></tr></table>"
        nodes = lower(self.COLLAPSE, body)
        self.assertEqual(nodes["node-0003"]["text"], "\u00a0")
        self.assertEqual(nodes["node-0004"]["text"], "")
        with self.assertRaisesRegex(lowering.LoweringError, "directly inside <table>"):
            lower(self.COLLAPSE, "<table>&nbsp;<tr></tr></table>")

    def test_css_with_other_characters_is_refused(self):
        for styles in (
            "tr\u00a0td{width:1px}",
            "td{\u3000width:1px}",
            "td{margin:1px\u00a02px}",
            "td{width:1px;\x1f}",
            "div{display:bloc\u212a}",
            "td{width:1px}\u00a0",
        ):
            with self.subTest(styles=styles):
                with self.assertRaises(lowering.LoweringError):
                    lowering.parse_stylesheet(styles)

    def test_inherited_border_width_is_the_computed_one(self):
        cell = "td{border-top:1px solid #000;border-top-width:inherit}"
        for row, width in {
            "tr{border-top:5px solid #000}": 5.0,
            "tr{border-top:5px none #000}": 0.0,
            "tr{border-top:5px hidden #000}": 0.0,
            "tr{border-top-width:5px}": 0.0,
        }.items():
            with self.subTest(row=row):
                nodes = lower(self.COLLAPSE + row + cell, self.ROW)
                styles = nodes["node-0003"]["styles"]
                self.assertEqual(styles["border-top-width"], width)

    def test_a_table_inside_a_caption_is_refused(self):
        for content in ("<table></table>", "<div><table></table></div>"):
            with self.subTest(content=content):
                with self.assertRaisesRegex(lowering.LoweringError, "a <caption>"):
                    lower("", f"<table><caption>{content}</caption></table>")

    def test_a_column_group_with_a_span_has_no_columns(self):
        body = '<table><colgroup span="2">{}</colgroup></table>'
        nodes = lower(self.COLLAPSE, body.format(""))
        self.assertEqual(nodes["node-0002"]["attributes"], {"span": "2"})
        with self.assertRaisesRegex(lowering.LoweringError, "a <colgroup> with a span"):
            lower(self.COLLAPSE, body.format("<col>"))

    def test_text_after_a_child_element_is_refused(self):
        with self.assertRaisesRegex(lowering.LoweringError, "text after a child"):
            lower("", "<div><section></section>A</div>")

    def test_unsupported_markup_is_refused(self):
        for source, reason in {
            "<table></table>": "missing <!doctype html>",
            "<!doctype html><table>": "<table> is not closed",
            "<!doctype html><table>A</table>": "text directly inside <table>",
            "<!doctype html><table><td></td></table>": "<td> is not supported inside",
            "<!doctype html><table><tr></table>": "</table> does not close",
            "<!doctype html><div/>": "unsupported markup at '<div/>'",
            "<!doctype html><div></section></div>": "</section> does not close",
            "<!doctype html><p></p>": "<p> is not supported inside <body>",
            "<!doctype html><!-- a --><div></div>": "unsupported markup at '<!-- a",
            "<!doctype html><?a?><div></div>": "unsupported markup at '<[?]a",
            "<!doctype html><div><![CDATA[a]]></div>": "unsupported markup at '<!.CD",
            "<!doctype html><!doctype a><div></div>": "unsupported markup at '<!doc",
            "<!doctype html><!doctype html>": "<!doctype html> is out of place",
            "<!doctype html><div hidden></div>": "unsupported markup at '<div hidden",
            "<!doctype html><div></ div>": "unsupported markup at '</ div",
            '<!doctype html><td rowspan="2"\u00a0colspan="2">': "unsupported markup",
            "<!doctype html><div>&eacute;</div>": "unsupported markup at '&eacute",
            "<!doctype html><div>\r</div>": "unsupported markup at",
            '<!doctype html><div id="a" id="b"></div>': "<div> has two 'id' attributes",
            "<!doctype html><div></div><style></style>": "<style> outside the head",
            "<!doctype html><body></body><div></div>": "content after </body>",
            "<!doctype html><body><head></head>": "<head> is out of place",
        }.items():
            with self.subTest(source=source):
                with self.assertRaisesRegex(lowering.LoweringError, reason):
                    lowering.parse_document(source)


class Head(unittest.TestCase):
    """The head decides the encoding and the author styles."""

    META = '<meta charset="utf-8">'
    BODY = "<div></div>"

    def test_the_head_must_declare_utf_8_first(self):
        for head in (
            "",
            '<meta charset="windows-1252">',
            '<meta name="color-scheme" content="dark">',
            '<style charset="utf-8"></style>',
            "<style></style>" + self.META,
        ):
            with self.subTest(head=head):
                with self.assertRaisesRegex(lowering.LoweringError, "must start with"):
                    lower_source(f"<!doctype html>{head}<body>{self.BODY}")

    def test_other_head_content_is_refused(self):
        for head in (
            '<style media="print">div{width:9px}</style>',
            '<meta name="color-scheme" content="dark">',
            self.META,
        ):
            with self.subTest(head=head):
                with self.assertRaisesRegex(lowering.LoweringError, "in the head"):
                    lower_source(f"<!doctype html>{self.META}{head}{self.BODY}")

    def test_text_before_the_body_is_refused(self):
        for head in (f"{self.META}\n", f"\n{self.META}", f"<head>{self.META}</head>\n"):
            with self.subTest(head=head):
                with self.assertRaisesRegex(lowering.LoweringError, "before the body"):
                    lower_source(f"<!doctype html>{head}{self.BODY}")

    def test_each_style_element_is_its_own_sheet(self):
        head = f"<!doctype html>{self.META}<style>div{{width:1px;height:1px}}</style>"
        nodes = lower_source(f"{head}<style>div{{width:2px}}</style>{self.BODY}")
        styles = nodes["node-0001"]["styles"]
        self.assertEqual((styles["width"], styles["height"]), (2.0, 1.0))
        head = f"<!doctype html>{self.META}<style>div </style>"
        with self.assertRaisesRegex(lowering.LoweringError, "malformed style sheet"):
            lower_source(f"{head}<style>div{{width:1px}}</style>{self.BODY}")


class Instrumentation(unittest.TestCase):
    def test_only_wrappers_and_probe_attributes_are_added(self):
        source = (
            "<!doctype html><style>td{width:1px}</style>"
            '<table><tr><td rowspan="2">a &amp; b</td></tr></table>\n'
        )
        document = lowering.parse_document(source)
        probes = lowering.assign_probes(document.body)
        self.assertEqual(
            lowering.instrument(document, probes),
            "<!doctype html><html><head><style>td{width:1px}</style></head><body>"
            '<table data-native-probe="true" id="node-0001">'
            '<tbody data-native-probe="true" id="implicit-0001">'
            '<tr data-native-probe="true" id="node-0002">'
            '<td data-native-probe="true" id="node-0003" rowspan="2">a &amp; b</td>'
            "</tr></tbody></table>\n</body></html>",
        )

    def test_a_copy_that_differs_from_its_source_is_refused(self):
        document = lowering.parse_document("<!doctype html><div>A</div>")
        probes = lowering.assign_probes(document.body)
        serialize = lowering.serialize
        for old, new, reason in (
            (">A<", ">B<", "instrumentation changed the document"),
            ("node-0001", "node-0002", "instrumentation lost a probe identity"),
        ):

            def damaged(element, probes, old=old, new=new):
                return serialize(element, probes).replace(old, new)

            with self.subTest(reason=reason):
                with mock.patch.object(lowering, "serialize", damaged):
                    with self.assertRaisesRegex(lowering.LoweringError, reason):
                        lowering.instrument(document, probes)


class CommandLine(unittest.TestCase):
    """Runs the command line on a copy of this folder's inputs."""

    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.folder = Path(temporary.name)
        shutil.copytree(HERE / "original", self.folder / "original")

    def run_tool(self, *arguments: str) -> tuple[int, str]:
        """Return the exit status and what was printed as an error."""
        errors = io.StringIO()
        with contextlib.redirect_stderr(errors):
            with contextlib.redirect_stdout(io.StringIO()):
                status = lowering.main(list(arguments), self.folder)
        return status, errors.getvalue()

    def snapshot(self) -> dict[str, bytes]:
        """Every file in the folder, by its relative path."""
        return {
            path.relative_to(self.folder).as_posix(): path.read_bytes()
            for path in self.folder.rglob("*")
            if path.is_file()
        }

    def test_write_mode_reproduces_the_recorded_files(self):
        self.assertEqual(self.run_tool(), (0, ""))
        written = self.snapshot()
        recorded = ["fixtures.json"]
        for folder in ("neighbors", "oracle", "original"):
            recorded += [f"{folder}/{path.name}" for path in (HERE / folder).iterdir()]
        self.assertEqual(sorted(written), sorted(recorded))
        for name in recorded:
            with self.subTest(name=name):
                self.assertTrue(written[name] == (HERE / name).read_bytes())

    def test_check_passes_after_write(self):
        self.run_tool()
        self.assertEqual(self.run_tool("--check"), (0, ""))

    def test_check_names_the_first_difference_and_writes_nothing(self):
        self.run_tool()
        path = self.folder / "fixtures.json"
        lines = path.read_bytes().splitlines(keepends=True)
        lines[3] = b'      "hit_points": [ \n'
        path.write_bytes(b"".join(lines))
        before = self.snapshot()
        status, errors = self.run_tool("--check")
        self.assertEqual(status, 1)
        self.assertIn("fixtures.json: line 4, column 22: found", errors)
        self.assertEqual(self.snapshot(), before)

    def test_check_reports_truncated_and_missing_files(self):
        self.run_tool()
        path = self.folder / "oracle" / "style-solid.html"
        complete = path.read_bytes()
        path.write_bytes(complete.splitlines(keepends=True)[0])
        status, errors = self.run_tool("--check")
        self.assertEqual(status, 1)
        self.assertIn("line 2, column 1: found end of file", errors)
        path.unlink()
        status, errors = self.run_tool("--check")
        self.assertEqual(status, 1)
        self.assertIn("oracle/style-solid.html: missing", errors)
        self.assertFalse(path.exists())

    def test_a_changed_original_is_refused_before_anything_is_written(self):
        path = self.folder / "original" / "style-solid.html"
        path.write_bytes(path.read_bytes().replace(b"5px", b"6px"))
        before = self.snapshot()
        for arguments in ((), ("--check",)):
            with self.subTest(arguments=arguments):
                status, errors = self.run_tool(*arguments)
                self.assertEqual(status, 1)
                self.assertIn("style-solid.html differs from its reviewed hash", errors)
                self.assertEqual(self.snapshot(), before)

    def test_a_malformed_plan_is_refused(self):
        for text, reason in {
            "{": "Expecting property name",
            "[]": "malformed guard-plan.json",
            '{"schema_version": 1}': "malformed guard-plan.json: KeyError",
            '{"schema_version": 2, "cases": []}': "unsupported guard-plan.json schema",
        }.items():
            with self.subTest(text=text):
                self.assert_plan_refused(text, reason)

    def test_unusable_plan_entries_are_refused(self):
        path = self.folder / "original" / "guard-plan.json"
        plan = json.loads(path.read_bytes())
        first = plan["cases"][0]
        for cases, reason in (
            ([first | {"name": 1}], "a case field isn't text"),
            ([first | {"purpose": None}], "a case field isn't text"),
            ([first | {"name": "../original/style-solid"}], "unsafe case name"),
            ([first, first], "two cases have the same name"),
        ):
            with self.subTest(reason=reason):
                self.assert_plan_refused(json.dumps(plan | {"cases": cases}), reason)

    def assert_plan_refused(self, text: str, reason: str) -> None:
        (self.folder / "original" / "guard-plan.json").write_text(text)
        before = self.snapshot()
        status, errors = self.run_tool()
        self.assertEqual(status, 1)
        self.assertTrue(errors.startswith("error: "))
        self.assertIn(reason, errors)
        self.assertEqual(self.snapshot(), before)


if __name__ == "__main__":
    unittest.main()
