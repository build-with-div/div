"""Recovery after an incomplete cargo build --tests."""

from contextlib import redirect_stdout, redirect_stderr
import io
import json
from pathlib import Path
import subprocess
import unittest
from unittest.mock import call, patch

from tools.ci import cargo_test_report, ready_tests


def artifact(name, kind, test):
    return json.dumps({
        "reason": "compiler-artifact",
        "manifest_path": "/workspace/app/Cargo.toml",
        "target": {"kind": [kind], "src_path": f"/workspace/app/{name}.rs"},
        "profile": {"test": test},
        "executable": f"/target/{name}",
        "fresh": True,
    })


class ReadyTests(unittest.TestCase):
    @patch("tools.ci.ready_tests.subprocess.run")
    def test_runs_each_test_even_after_a_failure(self, launch):
        launch.side_effect = [subprocess.CompletedProcess([], code) for code in (1, 0, 0)]
        log = io.StringIO()
        with redirect_stdout(log):
            status = ready_tests.run([
                artifact("app", "bin", False),
                artifact("unit", "lib", True),
                artifact("unit", "lib", True),
                artifact("probe", "example", False),
                artifact("probe_test", "example", True),
                artifact("standalone", "test", False),
                '{"reason":"build-finished","success":false}',
            ])
        self.assertEqual(status, 1)
        self.assertEqual(launch.call_args_list, [
            call([f"/target/{name}"], cwd=Path("/workspace/app"))
            for name in ("unit", "probe_test", "standalone")
        ])
        self.assertEqual(len(cargo_test_report.read(log.getvalue())), 3)

    @patch("tools.ci.ready_tests.subprocess.run")
    def test_a_missing_program_does_not_hide_the_next_one(self, launch):
        launch.side_effect = [OSError("missing"), subprocess.CompletedProcess([], 0)]
        with redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
            self.assertEqual(ready_tests.run([
                artifact("missing", "test", True),
                artifact("ready", "bin", True),
            ]), 1)
        self.assertEqual(launch.call_count, 2)

    def test_no_compiled_programs_is_not_a_pass(self):
        with redirect_stderr(io.StringIO()):
            self.assertEqual(ready_tests.run([artifact("app", "bin", False)]), 1)
