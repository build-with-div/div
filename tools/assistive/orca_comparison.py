"""Identify only the pinned browser's own banner and send form keys to its page."""

import time

BANNER = ("Chrome for Testing v147.0.7727.50 is only for automated testing. "
          "For regular browsing, use a standard version of Chrome that updates automatically.")
BAR_LINES = {BANNER, BANNER.replace(" ", "space"), "panel " + BANNER + " Download Chrome",
             "Infobar Container panel.", "alert Infobar.", "Download Chrome link.", "DownloadspaceChrome"}


def page_speech(phrases):
    return [line for line in phrases if line not in BAR_LINES]


def focus_mode(session):
    # Orca+A twice locks focus mode. A single press toggles it based on
    # the currently focused control, which varies by page.
    since = time.time()
    session.keys.press("Insert+a")
    session.keys.press("Insert+a")
    session.presses.append({"time": since, "key": "Insert+a twice", "speech": session.listen(since)})
