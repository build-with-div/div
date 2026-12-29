"""Show package availability before each install on the hosted Ubuntu image."""

import os
import re
import subprocess
import sys

from tools.assistive import runner_only


def install(packages: list[str]) -> None:
    policy = subprocess.run(["apt-cache", "policy", *packages], env={**os.environ, "LC_ALL": "C"},
                            stdout=subprocess.PIPE, text=True)
    print(policy.stdout, end="", flush=True)
    # Unknown packages can be absent from the report altogether. Let apt-get
    # resolve any virtual packages and keep its failure fatal.
    candidates = {}
    name = None
    for line in policy.stdout.splitlines():
        if line and not line[0].isspace() and line.endswith(":"):
            name = line.split(":")[0]
        elif match := re.fullmatch(r"\s*Candidate:\s*(\S+)", line):
            candidates[name] = match[1]
    missing = [p for p in packages if candidates.get(p, "(none)") == "(none)"]
    if missing:
        print("::warning::No APT candidate for " + ", ".join(missing), flush=True)
    policy.check_returncode()
    subprocess.run(["sudo", "apt-get", "install", "--yes", "--no-install-recommends", *packages],
                   check=True)


if __name__ == "__main__":
    runner_only.require()
    install(sys.argv[1:])
