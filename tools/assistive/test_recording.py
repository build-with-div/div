"""Offline checks for a first run. No windows, downloads or reader programs."""

import hashlib
import io
import itertools
import os
from pathlib import Path
import tempfile
import threading
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from tools.assistive import input_methods, keys_x11, prepare, recording, transcript
from tools.assistive.readers import Nvda
from tools.assistive.speech_socket import SpeechSocket


class Workflow(unittest.TestCase):
    def test_selection_rejects_a_typo_even_with_a_valid_name(self):
        self.assertEqual([s.program for s in prepare.selected("signup, todo")], ["signup", "todo"])
        with self.assertRaisesRegex(ValueError, "unknown steps"):
            prepare.selected("signup,nosuchdemo")
        self.assertEqual({s.program for s in prepare.selected("")},
                         {"signup", "todo", "markdown", "log-viewer", "components-gallery", "settings"})

    def test_wrong_checksum_stops_the_run(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "sample"
            path.write_bytes(b"abc")
            for digest in (hashlib.sha256, hashlib.md5):
                prepare.check(path, digest(b"abc").hexdigest())
                with self.assertRaisesRegex(ValueError, "checksum"):
                    prepare.check(path, digest(b"abd").hexdigest())

    def test_reuse_identifies_both_commits_and_requires_the_programs(self):
        with tempfile.TemporaryDirectory() as folder, patch.dict(os.environ, DEMOS="signup input-methods",
                                                               CARGO_TARGET_DIR=folder, GITHUB_SHA="first"):
            root = Path(folder)
            with patch.object(prepare, "PROGRAMS", root / "programs"), patch.object(prepare, "RESULTS", root / "results"):
                (root / "release").mkdir()
                for name in prepare.programs():
                    (root / "release" / name).write_bytes(b"sample")
                prepare.pack()
                os.environ["GITHUB_SHA"] = "second"
                prepare.identify()
                self.assertIn("Programs first\nDrivers second", (root / "results/build.txt").read_text())
                os.environ["DEMOS"] += " absent"
                with self.assertRaises(FileNotFoundError):
                    prepare.identify()


class Readers(unittest.TestCase):
    def test_review_distinguishes_first_recording_from_checked_speech(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "differences.txt"
            entries = [transcript.Entry("Form", heading=True), transcript.Entry("Tab", div="edit", chrome="Name edit"),
                       transcript.Entry("Space", div="checked", chrome="checked")]
            recording.review(path, "signup", entries, False)
            recording.review(path, "settings", entries, True)
            summary = path.read_text(encoding="utf-8")
            self.assertIn("signup (first recording, needs review)", summary)
            self.assertIn("settings (compared with expected speech)", summary)
            self.assertEqual(summary.count("Form / Tab"), 2)
            self.assertNotIn("Space", summary)

    def test_silence_and_missed_steps_are_failures(self):
        silent = [("the window opens", "Todo"), ("one", None), ("Tab", "(nothing)")]
        self.assertTrue(recording.failures(silent))
        answered = silent + [("Tab", "Name")]
        self.assertEqual(recording.failures(answered), [])
        for message in ["(never said in 5 presses; last: X)", "(the program ended with 3)"]:
            self.assertTrue(recording.failures(answered + [("Tab", message)]))

    def test_log_ends_in_a_partial_write(self):
        with tempfile.TemporaryDirectory() as folder:
            reader = Nvda(Path(folder) / "nvda.exe", Path(folder))
            reader.log.write_bytes(b"IO - speech (01:23:45.678) - main:\r\nSpeaking ['Na")
            self.assertEqual(reader.said(), [])
            with reader.log.open("ab") as stream:
                stream.write(b"me']\r\n")
            for _ in range(2):
                self.assertEqual([line for _, line in reader.said()], ["Name"])
            self.assertEqual(recording.reader_error("trace\n    some source"), "(no exception message)")

    def test_speech_protocol_without_a_desktop(self):
        service = SpeechSocket.__new__(SpeechSocket)
        service.talk, service.said = [], []
        service._lock = threading.Lock()
        service._ids = itertools.count(1)
        stream = SimpleNamespace(rfile=io.BytesIO(
            b"HISTORY GET CLIENT_ID\r\nLIST SYNTHESIS_VOICES\r\nSET SELF NOTIFICATION all on\r\n"
            b"SPEAK\r\n<speak>Hello &amp; goodbye</speak>\r\n.\r\nQUIT\r\n"), wfile=io.BytesIO())
        service._serve(stream)
        replies = stream.wfile.getvalue()
        self.assertIn(b"245-1\r\n", replies)
        self.assertIn(b"701 BEGIN\r\n", replies)
        self.assertIn(b"702 END\r\n", replies)
        self.assertNotIn(b"500 ERR", replies)
        self.assertEqual([item[1] for item in service.said], ["Hello & goodbye"])

    def test_x11_windows_and_positions(self):
        tree = ('     0x140001 "Sign up": ("signup" "signup")  720x820+1+20  +101+55\n'
                '     0x330002 (has no name): ()  120x40+60+70  +60+70\n')
        with patch.object(keys_x11, "_run", side_effect=[tree, "IsViewable", "IsViewable"]):
            demo, popup = keys_x11.windows()
        self.assertEqual(demo["place"], [101, 55, 720, 820])
        self.assertEqual(popup["place"], [60, 70, 120, 40])


class Composition(unittest.TestCase):
    def test_event_log_keeps_complete_records(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "records"
            path.write_bytes(b'{"control":"name","value":"a"}\r\n{"control":')
            self.assertEqual(input_methods.events(path), [{"control": "name", "value": "a"}])

    def test_composition_requires_cancel_choice_and_enter_without_submit(self):
        def event(name, value):
            return {"event": name, "data": value, "value": value, "control": "notes"}

        preview = [event("compositionstart", ""), event("compositionupdate", "にほん")]
        good = {"preview": preview, "convert": preview, "retype": preview,
                "escape": [event("compositionend", "")], "choose": [event("compositionend", "日本")],
                "enter": [event("compositionend", "にほん")]}
        self.assertEqual(input_methods.assess("notes", good), [])
        for phase in good:
            self.assertTrue(input_methods.assess("notes", {**good, phase: []}), phase)
        self.assertTrue(input_methods.assess("name", good))
        self.assertTrue(input_methods.assess("notes", dict(good, choose=[event("compositionend", "nihonn")])))
        self.assertTrue(input_methods.assess("notes", dict(good, escape=[event("compositionend", "に")])))
        self.assertTrue(input_methods.assess("notes", dict(good, send=[{"event": "submit", "control": "form"}])))


if __name__ == "__main__":
    unittest.main()
