"""Offline checks for portal inspection and six-minute Windows inputs."""
from contextlib import redirect_stdout
from io import StringIO
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from tools.assistive import portal_probe, windows_trial as trial


class TrialFour(unittest.TestCase):
    def test_context_introspection(self):
        xml = """<node><interface name="org.freedesktop.IBus.InputContext">
            <method name="SetCapabilities"><arg type="u"/></method>
            <method name="FocusIn"/>
            <property name="ClientCommitPreedit" type="b" access="write"/>
            </interface></node>"""
        self.assertEqual(portal_probe.describe(xml)[portal_probe.CONTEXT], {
            "SetCapabilities": "u -> ", "FocusIn": " -> ", "ClientCommitPreedit": "write b"})

    def test_setup_timeout_cannot_consume_the_fields_budget(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            base = root / "ime/zh-CN"

            def simulate(args, limit, field):
                if args[-1] in ("install", "notes"):
                    raise subprocess.TimeoutExpired(args, limit)
                if args[-1] in trial.CONTROLS:
                    (base / args[-1] / "result.txt").write_text("Full event report", encoding="utf-8")
                return 0

            with patch.object(trial, "bounded", side_effect=simulate) as launch, redirect_stdout(StringIO()):
                self.assertEqual(trial.run("zh-CN", root), 1)
            self.assertEqual(launch.call_count, 7)
            self.assertLess(sum(c.args[1] for c in launch.call_args_list), 360)
            for step in [*trial.PHASES, *trial.CONTROLS]:
                result = (base / step / "result.txt").read_text(encoding="utf-8")
                self.assertIn("Elapsed", result)
                if step in ("install", "notes"):
                    self.assertIn("Timed out", result)
                elif step in trial.CONTROLS:
                    self.assertIn("Full event report", result)
                else:
                    self.assertIn("Exit 0", result)

    def test_silent_child_is_not_a_pass(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(trial, "bounded", return_value=0), redirect_stdout(StringIO()):
            root = Path(tmp)
            self.assertEqual(trial.run("ja-JP", root), 1)
            self.assertIn("no result", (root / "ime/ja-JP/name/result.txt").read_text(encoding="utf-8"))

    def test_a_stuck_picture_is_stopped_before_the_field_deadline(self):
        from unittest.mock import Mock
        process = Mock()
        process.wait.side_effect = subprocess.TimeoutExpired("demo", 0.25)
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            (folder / "steps").mkdir()
            (folder / "stage.txt").write_text("preview", encoding="utf-8")
            with patch("time.monotonic", side_effect=[0, 0, 7]):
                with self.assertRaises(subprocess.TimeoutExpired):
                    trial.wait_for_field(process, folder, trial.FIELD_SECONDS)
            self.assertEqual((folder / "steps/preview.txt").read_text(), "Timed out\n")
