"""Tests of the tools that drive screen readers and input methods."""

import html.parser
import os
import re
import socket
import sys
import tempfile
import time
import unittest
from pathlib import Path

from tools.assistive import transcript
from tools.assistive.readers import READERS, Nvda, log_entries, texts
from tools.assistive.steps import load, parse

HERE = Path(__file__).resolve().parent
EXPECTED = HERE.parents[1] / "tests" / "assistive" / "spoken"


class Steps(unittest.TestCase):
    def test_every_kind_of_step(self):
        scenario = parse("one", """
program signup
arguments {work}/a "b c"
window Sign up
## First
Tab x2
type Ada Lovelace
seek Shift+Tab "\\bSend" 4
only orca: review next line
in div: wait 300
""")
        self.assertEqual((scenario.program, scenario.window), ("signup", "Sign up"))
        self.assertEqual(scenario.arguments, ["{work}/a", "b c"])
        self.assertEqual([(s.kind, s.what, s.times, s.reader, s.side) for s in scenario.steps], [
            ("heading", "First", 1, "", ""), ("key", "Tab", 1, "", ""), ("key", "Tab", 1, "", ""),
            ("type", "Ada Lovelace", 1, "", ""), ("seek", "Shift+Tab", 4, "", ""),
            ("review", "next line", 1, "orca", ""), ("wait", "wait", 300, "", "div")])
        self.assertEqual(scenario.steps[4].title(), "Shift+Tab to “Send”")
        with self.assertRaisesRegex(ValueError, "one, line 1"):
            parse("one", "Tab Tab")

    def test_the_step_files(self):
        """Each names a demo, a page that is there and keys that exist."""
        files = sorted((HERE / "steps").glob("*.txt"))
        self.assertGreaterEqual(len(files), 8)
        reviews = set.union(*(set(reader.review) for reader in READERS.values()))
        for path in files:
            with self.subTest(path.name):
                scenario = load(path)
                self.assertTrue((HERE.parents[1] / "examples/rust" / scenario.program / "Cargo.toml").exists())
                self.assertTrue((HERE / "pages" / scenario.page).exists())
                self.assertTrue(scenario.window)
                for name in scenario.files:
                    self.assertTrue((HERE / "files" / name).exists())
                for step in scenario.steps:
                    if step.kind == "review":
                        self.assertIn(step.what, reviews)
                    if step.kind == "seek":
                        re.compile(step.until)
                    if step.kind in ("key", "seek", "quiet") and sys.platform == "win32":
                        from tools.assistive import keys_windows
                        self.assertTrue(keys_windows.codes(step.what))

    @unittest.skipUnless(sys.platform == "win32", "needs Windows' keyboard")
    def test_every_command_of_the_windows_readers_has_keys(self):
        from tools.assistive import keys_windows
        for name in ("nvda", "narrator"):
            for chord in READERS[name].review.values():
                self.assertTrue(keys_windows.codes(chord))


class Pages(unittest.TestCase):
    def test_every_reference_in_a_page_leads_somewhere(self):
        for path in (HERE / "pages").glob("*.html"):
            ids, used = [], []

            class Reader(html.parser.HTMLParser):
                def handle_starttag(self, tag, attributes):
                    for name, value in attributes:
                        if name == "id":
                            ids.append(value)
                        if name in ("for", "aria-controls", "aria-labelledby", "aria-describedby",
                                    "aria-activedescendant", "data-empty"):
                            used.extend(value.split())

            Reader().feed(path.read_text(encoding="utf-8"))
            with self.subTest(path.name):
                self.assertEqual(sorted(set(used) - set(ids)), [])
                self.assertEqual(len(ids), len(set(ids)))


class NvdaLog(unittest.TestCase):
    LOG = """INFO - __main__ (10:00:00.000) - MainThread (1):
Starting NVDA version 2026.3.3 x64
IO - inputCore.InputManager.executeGesture (10:00:01.000) - winInputHook (2):
Input: kb(laptop):tab
IO - speech.speech.speak (10:00:01.250) - MainThread (1):
Speaking [LangChangeCommand ('en_US'), 'Name', 'edit', "it's  a \\"test\\"", ' ']
ERROR - somewhere (10:00:01.300) - MainThread (1):
one
Traceback (most recent call last):
  a line of its program
ValueError: broken
IO - speech.speech.speak (10:00:02.000) - MainThread (1):
Speaking [CancellableSpeech (still valid), CharacterModeCommand(True), 'a', EndUtteranceCommand()]
IO - speech.speech.speak (10:00:03.000) - MainThread (1):
Speaking [LangChangeCommand ('en_US')]
"""

    def test_the_texts_of_a_sequence(self):
        self.assertEqual(texts("""Speaking [A ('x', [1]), 'one [', "two's", <B 'no'>, 'three\\n']"""),
                         ["one [", "two's", "three"])

    def test_the_log(self):
        with tempfile.TemporaryDirectory() as folder:
            reader = Nvda(Path(folder) / "nvda.exe", Path(folder))
            self.assertEqual(reader.said(), [])
            reader.log.write_text(self.LOG, encoding="utf-8")
            said = reader.said()
            self.assertEqual([text for _, text in said], ["Name, edit, it's a \"test\"", "a"])
            self.assertAlmostEqual(said[1][0] - said[0][0], 0.75, places=3)
            # The place and the last line only: nothing of its program.
            self.assertEqual(reader.problems(), ["ERROR somewhere: ValueError: broken"])
            self.assertEqual(reader.version(), "NVDA 2026.3.3")
        self.assertEqual(len(log_entries(self.LOG)), 6)


@unittest.skipUnless(hasattr(socket, "AF_UNIX") and sys.platform != "win32", "needs a Unix socket")
class Speech(unittest.TestCase):
    def test_a_client_is_answered_and_its_text_kept(self):
        from tools.assistive.speech_socket import SpeechSocket

        with tempfile.TemporaryDirectory() as folder:
            service = SpeechSocket(Path(folder) / "a" / "speechd.sock")
            client = socket.socket(socket.AF_UNIX)
            client.connect(str(Path(folder) / "a" / "speechd.sock"))
            stream = client.makefile("rwb")

            def ask(line: str) -> list[str]:
                stream.write((line + "\r\n").encode())
                stream.flush()
                answer = []
                while not answer or answer[-1][3:4] == "-":
                    answer.append(stream.readline().decode().rstrip("\r\n"))
                return answer

            self.assertEqual(ask('SET SELF CLIENT_NAME "me:test:main"'), ["208 OK CLIENT_NAME SET"])
            self.assertEqual(ask("LIST OUTPUT_MODULES")[-1], "250 OK MODULE LIST SENT")
            ask("SET SELF NOTIFICATION END on")
            ask("SET SELF NOTIFICATION INDEX_MARKS on")
            self.assertEqual(ask("SPEAK"), ["230 OK RECEIVING DATA"])
            answer = ask('<speak>Save &amp; <mark name="0:4"/> close</speak>\r\n..\r\n.')
            self.assertEqual(answer[-1], "225 OK MESSAGE QUEUED")
            events = [stream.readline().decode().rstrip("\r\n") for _ in range(7)]
            self.assertEqual(events[2:4] + events[6:], ["700-0:4", "700 INDEX MARK", "702 END"])
            self.assertEqual(ask("CHAR space")[-1], "225 OK MESSAGE QUEUED")
            self.assertEqual([stream.readline()[:3] for _ in range(3)], [b"702"] * 3)
            self.assertEqual(ask("STOP SELF"), ["210 OK STOPPED"])
            self.assertEqual(ask("QUIT"), ["231 HAPPY HACKING"])
            self.assertEqual([text for _, text in service.said], ["Save & close .", "space"])
            self.assertLess(time.time() - service.said[0][0], 10)
            client.close()
            service.close()


class Transcripts(unittest.TestCase):
    DIV = [("the window opens", "Sign up"), ("First", None), ("Tab", "Name edit"), ("Tab", "Mail"), ("Space", "x")]
    CHROME = [("the window opens", "Sign up"), ("First", None), ("Tab", "Name edit"), ("Tab", "Email")]

    def test_two_runs_beside_each_other_survive_a_file(self):
        entries = transcript.join(self.DIV, self.CHROME)
        self.assertEqual([(e.title, e.div, e.chrome) for e in entries], [
            ("the window opens", "Sign up", "Sign up"), ("First", None, None), ("Tab", "Name edit", "Name edit"),
            ("Tab", "Mail", "Email"), ("Space", "x", None)])
        entries[3].notes.append("a reason")
        read = transcript.read(transcript.write("Sign up", ["Read by X."], entries))
        self.assertEqual([e.title for e in read], [e.title for e in entries])
        self.assertEqual([e.title for e in transcript.differences(entries)], ["Tab"])
        self.assertEqual(read[-2].notes, ["a reason"])

    def test_a_change_is_found_and_notes_are_kept(self):
        before = transcript.join(self.DIV, self.CHROME)
        before[3].notes.append("a reason")
        after = transcript.join(self.DIV[:-1] + [("Space", "y")], self.CHROME)
        self.assertEqual(transcript.compare(before, after),
                         ["First / Space: Div said 'y', expected 'x'"])
        transcript.keep_notes(before, after)
        self.assertEqual(after[3].notes, ["a reason"])
        self.assertEqual(len(transcript.compare(before[:-1], after)), 1)

    def test_the_expected_files_can_be_read(self):
        for path in EXPECTED.glob("*/*.txt"):
            with self.subTest(path.name):
                text = path.read_text(encoding="utf-8")
                entries = transcript.read(text)
                self.assertTrue(entries)
                title, about = text.splitlines()[0][2:], text.splitlines()[2:4]
                self.assertEqual(transcript.write(title, about, entries), text)


class Guard(unittest.TestCase):
    def test_nothing_runs_on_a_desktop_that_somebody_uses(self):
        from tools.assistive import runner_only

        before = os.environ.pop("RUNNER_ENVIRONMENT", None)
        try:
            with self.assertRaises(SystemExit):
                runner_only.require()
        finally:
            if before is not None:
                os.environ["RUNNER_ENVIRONMENT"] = before


if __name__ == "__main__":
    unittest.main()
