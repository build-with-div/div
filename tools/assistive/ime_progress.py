"""The supervisor can still identify a blocked native call if the child hangs."""
from pathlib import Path
import time


class Progress:
    def __init__(self, folder: Path):
        self.folder = folder
        self.steps = folder / "steps"
        self.steps.mkdir(exist_ok=True)
        self.begin("focus")

    def begin(self, name):
        self.started = time.monotonic()
        self.path = self.steps / (name + ".txt")
        self.path.write_text("Started\n", encoding="utf-8")
        (self.folder / "stage.txt").write_text(name, encoding="utf-8")

    def finish(self, result):
        self.path.write_text(f"{result}\nElapsed {time.monotonic() - self.started:.2f} seconds\n",
                             encoding="utf-8")
