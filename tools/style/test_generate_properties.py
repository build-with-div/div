"""Fault guards for the canonical ownership generator and read-only gate."""

from __future__ import annotations

import csv
import hashlib
import importlib.util
import io
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch


SCRIPT = Path(__file__).with_name("generate_properties.py")
SPEC = importlib.util.spec_from_file_location("generate_style_properties", SCRIPT)
assert SPEC and SPEC.loader
GENERATOR = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(GENERATOR)


class CanonicalOwnershipGeneratorTests(unittest.TestCase):
    def mutated_schema(self, mutate):
        rows = list(csv.DictReader(GENERATOR.CANONICAL_SCHEMA.read_text().splitlines()))
        mutate(rows)
        stream = io.StringIO()
        writer = csv.DictWriter(stream, fieldnames=["property", "canonical_groups", "mutation_fields"])
        writer.writeheader()
        writer.writerows(rows)
        return stream.getvalue()

    def rejected(self, data, message):
        with tempfile.TemporaryDirectory() as directory:
            schema = Path(directory) / "canonical-style-fields.csv"
            schema.write_text(data)
            with patch.object(GENERATOR, "CANONICAL_SCHEMA", schema):
                with self.assertRaisesRegex(SystemExit, message):
                    GENERATOR.outputs()

    def test_missing_or_duplicate_owner_is_a_generator_failure(self):
        self.rejected(self.mutated_schema(lambda rows: rows.pop()), "every property exactly once")
        self.rejected(self.mutated_schema(lambda rows: rows.__setitem__(1, rows[0])), "every property exactly once")

    def test_unknown_group_and_inconsistent_write_set_are_failures(self):
        self.rejected(self.mutated_schema(lambda rows: rows[0].__setitem__("canonical_groups", "MissingOwner")), "invalid canonical groups")
        self.rejected(self.mutated_schema(lambda rows: rows[0].__setitem__("mutation_fields", "unknown_field")), "mutation fields disagree")

    def test_invalid_corner_selector_cannot_escape_the_generator(self):
        schema = GENERATOR.rows()
        groups = GENERATOR.canonical_group_fields(schema)
        groups["BorderTopLeftRadiusX"] = ["border_radius_lengths[4].0"]
        text = self.mutated_schema(lambda rows: [
            row.__setitem__("mutation_fields", ";".join(dict.fromkeys(
                field for name in row["canonical_groups"].split(";") for field in groups[name]
            ))) for row in rows
        ])
        with patch.object(GENERATOR, "canonical_group_fields", return_value=groups):
            self.rejected(text, "invalid canonical component projection")

    def test_summaries_do_not_own_longhands_and_native_flag_overrides_are_explicit(self):
        schema = GENERATOR.rows()
        rows = {row["property"]: row for row in GENERATOR.canonical_rows(schema)}
        self.assertEqual(rows["WhiteSpace"]["canonical_groups"], "WhiteSpaceCollapse;TextWrapMode")
        self.assertEqual(rows["TextWrap"]["canonical_groups"], "TextWrapMode;TextWrapStyle")
        self.assertEqual(rows["WordWrap"]["canonical_groups"], "OverflowWrap")
        self.assertEqual(rows["BorderRadiusPercent"]["canonical_groups"], "BorderRadiusPercent")
        self.assertNotIn("FontSynthesisPosition", rows["FontSynthesis"]["canonical_groups"])
        self.assertNotIn("TextEmphasisPosition", rows["TextEmphasis"]["canonical_groups"])
        self.assertIn("BorderImage", rows["Border"]["canonical_groups"].split(";"))

    def test_explicit_canonical_id_ledger_rejects_missing_or_duplicate_owners(self):
        original = list(csv.DictReader(GENERATOR.CANONICAL_IDS_SCHEMA.read_text().splitlines()))
        for changed in (original[:-1], [original[0], *original[:-1]]):
            with tempfile.TemporaryDirectory() as directory:
                path = Path(directory) / "canonical-style-field-ids.csv"
                stream = io.StringIO()
                writer = csv.DictWriter(stream, fieldnames=["id", "canonical_group"])
                writer.writeheader()
                writer.writerows(changed)
                path.write_text(stream.getvalue())
                with patch.object(GENERATOR, "CANONICAL_IDS_SCHEMA", path):
                    with self.assertRaises(SystemExit):
                        GENERATOR.outputs()

    def test_an_internal_css_name_must_be_a_schema_row(self):
        with patch.object(GENERATOR, "INTERNAL_CSS_NAMES", ("not-a-property",)):
            with self.assertRaisesRegex(SystemExit, "not in the style schema"):
                GENERATOR.outputs()

    def test_internal_css_names_have_no_name_lookup(self):
        generated = GENERATOR.outputs()[GENERATOR.RUST_OUT].decode()
        self.assertEqual(len(GENERATOR.INTERNAL_CSS_NAMES), 32)
        for name in GENERATOR.INTERNAL_CSS_NAMES:
            self.assertNotIn(f'"{name}" => Some', generated)
            self.assertIn(f'    "{name}",', generated)

    def test_real_cli_check_rejects_drift_without_writing_outputs(self):
        generated = GENERATOR.outputs()
        inputs = [GENERATOR.SCHEMA, GENERATOR.INTERNAL_SCHEMA, GENERATOR.CANONICAL_SCHEMA, GENERATOR.CANONICAL_IDS_SCHEMA, GENERATOR.INHERITED_OVERRIDES, GENERATOR.COMPUTED,
                  GENERATOR.ROOT / "crates/div-style/src/property.rs",
                  GENERATOR.ROOT / "crates/div-style/src/enums.rs",
                  GENERATOR.ROOT / "crates/div-style/src/layout_systems.rs"]
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            target_script = root / "tools/style/generate_properties.py"
            for source in [SCRIPT, *inputs]:
                target = root / source.relative_to(GENERATOR.ROOT)
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes(source.read_bytes())
            outputs = []
            for source, data in generated.items():
                target = root / source.relative_to(GENERATOR.ROOT)
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes(data)
                outputs.append(target)
            outputs[0].write_bytes(outputs[0].read_bytes() + b"\n// deliberate copied drift\n")
            before = {path: (hashlib.sha256(path.read_bytes()).hexdigest(), path.stat().st_mtime_ns) for path in outputs}
            actual = subprocess.run([sys.executable, str(target_script), "--check"], capture_output=True, text=True)
            self.assertNotEqual(actual.returncode, 0)
            self.assertIn("generated style schema drift", actual.stderr)
            after = {path: (hashlib.sha256(path.read_bytes()).hexdigest(), path.stat().st_mtime_ns) for path in outputs}
            self.assertEqual(before, after)


    def test_inherited_overrides_apply_and_reject_stale_rows(self):
        caption = next(row for row in GENERATOR.rows() if row["css_name"] == "caption-side")
        self.assertEqual(caption["inherited"], "true")
        header = "# comment\ncss_name,inherited,source\n"
        bad = {
            "unknown property": header + "no-such-property,true,CSS\n",
            "changes nothing": header + "color,true,CSS\n",
            "listed twice": header + "caption-side,false,CSS\ncaption-side,false,CSS\n",
            "true or false": header + "caption-side,yes,CSS\n",
            "needs a source": header + "caption-side,true, \n",
            "exactly the columns": "css_name,inherited,source,initial\ncaption-side,true,CSS,top\n",
        }
        with tempfile.TemporaryDirectory() as directory:
            for expected, text in bad.items():
                path = Path(directory) / "overrides.csv"
                path.write_bytes(text.encode())
                with patch.object(GENERATOR, "INHERITED_OVERRIDES", path):
                    with self.assertRaises(SystemExit) as raised:
                        GENERATOR.rows()
                self.assertIn(expected, str(raised.exception))


if __name__ == "__main__":
    unittest.main()
