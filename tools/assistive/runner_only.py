"""Keep these tools off a desktop that somebody uses.

They press keys for whichever window has the focus, start a screen reader and
change input settings. So they run only on a machine that GitHub starts for one
job and throws away.
"""

import os
import sys


def require() -> None:
    if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
        sys.exit("tools/assistive presses keys and starts a screen reader; it runs only on a "
                 "GitHub-hosted runner (RUNNER_ENVIRONMENT=github-hosted)")
