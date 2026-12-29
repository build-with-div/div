"""A speech service for Linux that writes down what it is given to say.

Orca talks to speech-dispatcher over a socket with the Speech Synthesis
Interface Protocol. This answers that protocol, says every text to be spoken at
once, and keeps each with its time. Nothing is played.
"""

import html
import os
import re
import socketserver
import threading
import time
from pathlib import Path

# The numbers that the protocol gives a setting that was accepted.
ACCEPTED = {
    "LANGUAGE": 201, "PRIORITY": 202, "RATE": 203, "PITCH": 204, "PUNCTUATION": 205,
    "CAP_LET_RECOGN": 206, "SPELLING": 207, "CLIENT_NAME": 208, "VOICE_TYPE": 209,
    "VOICE": 209, "SYNTHESIS_VOICE": 209, "OUTPUT_MODULE": 216, "VOLUME": 218,
    "SSML_MODE": 219, "NOTIFICATION": 220,
}
MARK = re.compile(r"""<mark\s+name=["']([^"']*)["']\s*/>""")


def plain(text: str) -> str:
    """The words of a text with speech markup."""
    if text.lstrip().startswith("<speak"):
        text = html.unescape(re.sub(r"<[^>]*>", "", text))
    return " ".join(text.split())


class SpeechSocket:
    """Listens at `path`; `said` holds (time, text) in the order of arrival."""

    def __init__(self, path: Path):
        self.said: list[tuple[float, str]] = []
        self.talk: list[str] = []
        self._ids = iter(range(1, 1 << 30))
        self._lock = threading.Lock()
        path.parent.mkdir(parents=True, exist_ok=True)
        if path.exists():
            path.unlink()
        service = self

        class Connection(socketserver.StreamRequestHandler):
            def handle(self):
                service._serve(self)

        class Server(socketserver.ThreadingMixIn, socketserver.UnixStreamServer):
            daemon_threads = True

        self._server = Server(str(path), Connection)
        os.chmod(path, 0o600)
        threading.Thread(target=self._server.serve_forever, daemon=True).start()

    def close(self) -> None:
        self._server.shutdown()
        self._server.server_close()

    def _next(self) -> int:
        with self._lock:
            return next(self._ids)

    def _say(self, text: str) -> int:
        now = time.time()
        with self._lock:
            number = next(self._ids)
            if text:
                self.said.append((now, text))
        return number

    def _serve(self, connection) -> None:
        client = self._next()
        settings = {"OUTPUT_MODULE": "written-down", "RATE": "0", "PITCH": "0", "VOLUME": "100",
                    "LANGUAGE": "en", "VOICE_TYPE": "MALE1", "PUNCTUATION": "none"}
        told: set[str] = set()

        def answer(*lines: str) -> None:
            connection.wfile.write("".join(line + "\r\n" for line in lines).encode())
            connection.wfile.flush()

        def queued(text: str, marks: list[str]) -> None:
            number = self._say(text)
            answer(f"225-{number}", "225 OK MESSAGE QUEUED")
            # Each text is over at once, so reading on continues with the next.
            events = [("begin", 701, "BEGIN", None)]
            events += [("index_marks", 700, "INDEX MARK", mark) for mark in marks]
            events.append(("end", 702, "END", None))
            for name, code, title, mark in events:
                if name in told or "all" in told:
                    extra = [f"{code}-{mark}"] if mark is not None else []
                    answer(f"{code}-{number}", f"{code}-{client}", *extra, f"{code} {title}")

        for raw in connection.rfile:
            line = raw.decode("utf-8", "replace").rstrip("\r\n")
            words = line.split(None, 3)
            command = words[0].upper() if words else ""
            self.talk.append(line)
            if command == "SPEAK":
                answer("230 OK RECEIVING DATA")
                text = []
                for raw_text in connection.rfile:
                    part = raw_text.decode("utf-8", "replace").rstrip("\r\n")
                    if part == ".":
                        break
                    text.append(part[1:] if part.startswith("..") else part)
                whole = "\n".join(text)
                queued(plain(whole), MARK.findall(whole))
            elif command in ("CHAR", "KEY", "SOUND_ICON"):
                named = line.split(None, 1)[1] if len(words) > 1 else ""
                queued({"space": "space"}.get(named, named), [])
            elif command == "SET" and len(words) > 2:
                name = words[2].upper()
                value = words[3] if len(words) > 3 else ""
                if name == "NOTIFICATION":
                    which, _, state = value.partition(" ")
                    (told.add if state.lower() == "on" else told.discard)(which.lower())
                else:
                    settings[name] = value
                answer(f"{ACCEPTED.get(name, 200)} OK {name} SET")
            elif line.upper() == "HISTORY GET CLIENT_ID":
                answer(f"245-{client}", "245 OK CLIENT ID SENT")
            elif command == "GET" and len(words) > 1:
                answer(f"251-{settings.get(words[1].upper(), '')}", "251 OK GET RETURNED")
            elif command == "LIST" and len(words) > 1 and words[1].upper() == "OUTPUT_MODULES":
                answer("250-written-down", "250 OK MODULE LIST SENT")
            elif command == "LIST" and len(words) > 1 and words[1].upper() == "SYNTHESIS_VOICES":
                answer("249-Silent\ten\tnone", "249 OK VOICE LIST SENT")
            elif command == "LIST":
                answer("249-MALE1", "249 OK VOICE LIST SENT")
            elif command == "BLOCK":
                answer("260 OK INSIDE BLOCK" if "BEGIN" in line.upper() else "261 OK OUTSIDE BLOCK")
            elif command in ("STOP", "CANCEL", "PAUSE", "RESUME"):
                answer({"STOP": "210 OK STOPPED", "CANCEL": "213 OK CANCELED",
                        "PAUSE": "211 OK PAUSED", "RESUME": "212 OK RESUMED"}[command])
            elif command == "QUIT":
                answer("231 HAPPY HACKING")
                return
            else:
                answer("500 ERR INVALID COMMAND")
