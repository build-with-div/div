"""Record AT-SPI notifications independently of the speech service on the test display."""

import json
from pathlib import Path
import sys
import time

from tools.assistive import runner_only


def describe(obj):
    fields = {"path": getattr(obj, "path", None)}
    for field in ("process_id", "role_name", "name"):
        try:
            fields[field] = getattr(obj, "get_" + field)()
        except Exception:
            # A modal subtree can disappear before the bus delivers its last event.
            fields[field] = None
    return fields


def receive(event, *_):
    row = {"time": time.time(), "type": event.type, "detail": event.detail1,
           "source": describe(event.source)}
    if "active-descendant" in event.type and hasattr(event.any_data, "get_role_name"):
        row["child"] = describe(event.any_data)
    print(json.dumps(row), flush=True)


def main():
    runner_only.require()
    import gi
    gi.require_version("Atspi", "2.0")
    from gi.repository import Atspi
    Atspi.init()
    listener = Atspi.EventListener.new(receive, None)
    for kind in ("window:activate", "window:deactivate", "object:state-changed:focused",
                 "object:state-changed:active", "object:active-descendant-changed",
                 "object:property-change:accessible-name"):
        if not listener.register(kind):
            raise RuntimeError(f"could not register {kind}")
    Path(sys.argv[1]).touch()
    Atspi.event_main()


if __name__ == "__main__":
    main()
