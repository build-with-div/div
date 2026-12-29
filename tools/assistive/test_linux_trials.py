"""Offline replay of the Linux probes. No display or input service is needed."""

from contextlib import redirect_stdout
from io import StringIO
import json
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, call, patch

from tools.assistive import atspi_events, ibus_probe, orca_comparison


class LinuxTrials(unittest.TestCase):
    def test_banner_filter_does_not_remove_control_speech(self):
        expected = ["panel", "tab", "Download link.", "Alert Infobar in the log",
                    "Download Chrome", "Test " + orca_comparison.BANNER]
        self.assertEqual(orca_comparison.page_speech(
            [*expected, *orca_comparison.BAR_LINES]), expected)

    def test_observer_separates_source_and_child(self):
        source = SimpleNamespace(path="/1", get_role_name=lambda: "application")
        child = SimpleNamespace(path="/2", get_role_name=lambda: "frame", get_name=lambda: "Log viewer")
        event = SimpleNamespace(type="object:active-descendant-changed", detail1=0,
                                source=source, any_data=child)
        with redirect_stdout(StringIO()) as stream:
            atspi_events.receive(event)
        line = json.loads(stream.getvalue())
        self.assertEqual(line["source"]["path"], "/1")
        self.assertEqual(line["child"]["name"], "Log viewer")
        self.assertIsNone(line["source"]["name"])

    def test_both_without_a_window_then_each_in_gtk(self):
        calls = Mock()
        with patch.object(ibus_probe, "attempt", calls.attempt), patch.object(ibus_probe, "gtk_trial", calls.gtk):
            ibus_probe.compare({"ja-JP": "mozc-jp", "zh-CN": "libpinyin"}, "keys")
        self.assertEqual(calls.mock_calls, [
            call.attempt("no client", "mozc-jp"), call.attempt("no client", "libpinyin"),
            call.gtk("ja-JP", "mozc-jp", "keys"), call.gtk("zh-CN", "libpinyin", "keys"),
            call.attempt("before Div", ibus_probe.US)])

    def test_switch_key_requires_confirmation(self):
        keys = Mock()
        with patch.object(ibus_probe, "attempt", return_value="") as attempts, \
                patch.object(ibus_probe, "inspect", side_effect=["mozc-jp", "libpinyin"]), \
                patch("time.sleep") as sleep:
            self.assertEqual(ibus_probe.select("libpinyin", keys, 42, probe=True), "libpinyin")
            self.assertEqual(attempts.call_args_list, [
                call("focused", "libpinyin"), call("focused + 2s", "libpinyin"),
                call("before switch key", ibus_probe.US)])
            sleep.assert_any_call(2)
            self.assertEqual(keys.press.call_args_list, [call("Ctrl+Space")] * 2)
        with patch.object(ibus_probe, "attempt", return_value=""), \
                patch.object(ibus_probe, "inspect", return_value=""), patch("time.sleep"):
            with self.assertRaisesRegex(RuntimeError, "instead of mozc-jp"):
                ibus_probe.select("mozc-jp", keys, 42, probe=True)

    def test_failed_command_keeps_stderr_and_checks_current_engine(self):
        result = SimpleNamespace(returncode=1, stdout="", stderr="selection failed")
        with patch("subprocess.run", return_value=result), redirect_stdout(StringIO()) as stream, \
                patch.object(ibus_probe, "inspect", return_value="mozc-jp"), patch("time.sleep"):
            self.assertEqual(ibus_probe.attempt("focused", "mozc-jp"), "mozc-jp")
        self.assertIn("exit 1", stream.getvalue())
        self.assertIn("selection failed", stream.getvalue())
