"""Run test executables from a partial Cargo build, keeping the build red.

Use only after cargo build --tests --keep-going --message-format=json-render-diagnostics.
The artifact stream includes cached programs and excludes stale files left over
from other builds. As with --no-fail-fast, a failure never stops the next test.
"""

import json
from pathlib import Path
import subprocess
import sys


def run(lines):
    seen = set()
    failed = False
    for line in lines:
        if not line.startswith("{"):
            continue
        event = json.loads(line)
        if event["reason"] != "compiler-artifact":
            continue
        program = event["executable"]
        target = event["target"]
        # Standalone integration tests can use harness = false. Ordinary
        # application binaries built for those tests must never be launched.
        if not event["profile"]["test"] and "test" not in target["kind"]:
            continue
        if not program or program in seen:
            continue
        seen.add(program)
        root = Path(event["manifest_path"]).parent
        source = Path(target["src_path"]).relative_to(root)
        print(f"     Running {source} ({program})", flush=True)
        try:
            result = subprocess.run([program], cwd=root)
        except OSError as error:
            print(error, file=sys.stderr)
            failed = True
        else:
            if result.returncode:
                failed = True
    if not seen:
        print("No test programs compiled.", file=sys.stderr)
        return 1
    return int(failed)


if __name__ == "__main__":
    with Path(sys.argv[1]).open(encoding="utf-8") as artifacts:
        sys.exit(run(artifacts))
