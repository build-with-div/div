"""Use the Windows accessibility shortcut in the interactive hosted session."""

import csv
import subprocess
import time


def running():
    found = subprocess.check_output(["tasklist", "/fi", "imagename eq Narrator.exe", "/fo", "csv", "/nh"],
                                    text=True, errors="replace", timeout=5)
    return {int(row[1]) for row in csv.reader(found.splitlines())
            if len(row) >= 2 and row[0].lower() == "narrator.exe"}


class Session:
    def __init__(self, keys):
        self.keys = keys
        before = running()
        if before:
            raise RuntimeError("Narrator was already active on the hosted desktop")
        keys.press("Ctrl+Win+Enter")
        for _ in range(30):
            time.sleep(0.5)
            self.pids = running()
            if self.pids:
                return
        raise RuntimeError("Ctrl+Windows+Enter did not start Narrator")

    def poll(self):
        return None if self.pids.intersection(running()) else 1

    def stop(self):
        if self.poll() is None:
            self.keys.press("Ctrl+Win+Enter")
            for _ in range(10):
                time.sleep(0.5)
                if self.poll() is not None:
                    return
            raise RuntimeError("the Narrator session did not stop")
