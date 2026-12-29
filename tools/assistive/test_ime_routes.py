"""Offline checks for the extra desktop address-discovery trial."""

from contextlib import redirect_stdout
from io import StringIO
import os
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from tools.assistive import ime_routes, input_methods


class Routes(unittest.TestCase):
    def test_all_seven_linux_children_lose_the_address(self):
        def trials(windows):
            return [case for language in input_methods.ENGINES
                    for case in ime_routes.cases(language, input_methods.CONTROLS, windows)]

        normal = trials(True)
        self.assertEqual(len(normal), 6)
        linux = trials(False)
        self.assertEqual(len(linux), 7)
        linux.remove(("name", "name-desktop"))
        self.assertEqual(linux, normal)
        with patch.dict(os.environ, {"IBUS_ADDRESS": "test", "DISPLAY": ":99"}, clear=True):
            child = ime_routes.environment()
            self.assertEqual(child, {"DISPLAY": ":99", "DIV_TRACE_IME": "1"})
            self.assertEqual(os.environ["IBUS_ADDRESS"], "test")

    def test_desktop_requires_a_reported_discovery_route(self):
        with TemporaryDirectory() as tmp, redirect_stdout(StringIO()):
            path = Path(tmp) / "name-desktop"
            path.mkdir()
            self.assertTrue(ime_routes.record(path))
            for route in ["winit", "environment", "display-file", "portal", "unknown"]:
                (path / "errors.txt").write_text("Div input context: " + route, encoding="utf-8")
                self.assertEqual(not ime_routes.record(path), route == "portal")
            self.assertEqual((path / "route.txt").read_text(encoding="utf-8"), "unobserved\n")
            for control in input_methods.CONTROLS:
                path = Path(tmp) / control
                path.mkdir()
                (path / "errors.txt").write_text("Div input context: portal\nDiv input context: winit\n", encoding="utf-8")
                self.assertTrue(ime_routes.record(path))
