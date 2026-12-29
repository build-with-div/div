"""Check the Ubuntu runner setup without installing packages or starting IBus."""

from contextlib import redirect_stdout
from io import StringIO
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch

from tools.assistive import input_methods, ubuntu


class Ubuntu(unittest.TestCase):
    def test_japanese_and_chinese_engines_on_x11(self):
        for language, engine in (("ja-JP", "mozc-jp"), ("zh-CN", "libpinyin")):
            with patch.object(input_methods, "WINDOWS", False), patch("time.sleep"), \
                    patch("subprocess.run") as run, patch("subprocess.check_output", return_value=engine + "\n"):
                self.assertEqual(input_methods.select_engine(language, None, None), engine)
                run.assert_called_once_with(["ibus", "engine", engine], check=True, timeout=10)

    def test_mozc_is_active_before_ibus_starts(self):
        here = Path(__file__).parent
        script = (here / "linux.sh").read_text(encoding="utf-8")
        self.assertLess(script.index("ibus_config.textproto"), script.index("ibus-daemon"))
        self.assertIn("ibus list-engine", script)
        self.assertIn("'mozc-jp', 'libpinyin'", script)
        config = (here / "ibus_config.textproto").read_text(encoding="utf-8")
        self.assertIn('name: "mozc-jp"', config)
        self.assertIn("active_on_launch: True", config)

    def test_candidates_with_architecture_and_epoch(self):
        policy = "ibus:amd64:\n  Installed: (none)\n  Candidate: 1:2.0\n"
        output = StringIO()
        with patch("subprocess.run", return_value=subprocess.CompletedProcess([], 0, stdout=policy)) as run, \
                redirect_stdout(output):
            ubuntu.install(["ibus"])
        self.assertEqual(run.call_count, 2)
        self.assertEqual(output.getvalue(), policy)

    def test_missing_packages_are_named_before_install_fails(self):
        packages = ["ibus-mozc", "missing", "unavailable"]
        policy = "ibus-mozc:\n  Candidate: 2.28\nunavailable:\n  Candidate: (none)\n"
        output = StringIO()
        with patch("subprocess.run", side_effect=[
            subprocess.CompletedProcess([], 0, stdout=policy),
            subprocess.CalledProcessError(100, "apt-get"),
        ]) as run, redirect_stdout(output), self.assertRaises(subprocess.CalledProcessError):
            ubuntu.install(packages)
        self.assertEqual(run.call_args_list[0].args[0], ["apt-cache", "policy", *packages])
        self.assertEqual(run.call_args_list[1].args[0], [
            "sudo", "apt-get", "install", "--yes", "--no-install-recommends", *packages])
        self.assertIn(policy, output.getvalue())
        self.assertIn("No APT candidate for missing, unavailable", output.getvalue())
