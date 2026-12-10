"""Capture style-facts-v1 from a pinned Linux Chrome.

``capture.py run`` builds the candidates from a specification pack (or takes
a committed ``candidates.json``), checks the Chrome binary's sha256, writes the
page, and runs Chrome twice. Each run is a separate process in a new user and
network namespace, as the current user (Chrome refuses to run as root with its
sandbox on), with loopback left down:

    unshare --user --map-current-user --net -- python3 capture.py inner ...

Inside, the runner logs ``ip -o link``, which must list only ``lo``, down, and
the result of a connect to an outside address, which must fail with
``ENETUNREACH`` or ``EHOSTUNREACH``. It records the font configuration that
Chrome will see, starts Chrome headless with ``--remote-debugging-pipe`` and a
fresh profile, checks the version that ``Browser.getVersion`` reports,
evaluates the probe, and writes the result. The two results must be byte-identical. The report holds
the hashes of Chrome, the page, the scripts, the candidates and both results.

Linux only. Chrome's own stdout and stderr go to files in the run directory and
are never printed.
"""

from __future__ import annotations

import argparse
import datetime
import errno
try:
    import fcntl
except ImportError:  # not Linux; run() refuses before using it
    fcntl = None
import hashlib
import json
import os
import select
import shutil
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import spec_candidates  # noqa: E402

SCHEMA = "div-style-facts-v1"
REPORT_SCHEMA = "div-style-facts-v1-report"
CHROME_VERSION = "147.0.7727.50"
# sha256 of chrome-linux64/chrome from Chrome for Testing 147.0.7727.50.
CHROME_SHA256 = "0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848"
UNREACHABLE = ("ENETUNREACH", "EHOSTUNREACH")
OUTSIDE_ADDRESS = ("192.0.2.1", 80)  # TEST-NET-1, never routed
NAMESPACE = ("unshare", "--user", "--map-current-user", "--net", "--")
CHROME_FLAGS = (
    "--headless",
    "--remote-debugging-pipe",
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-background-networking",
    "--disable-component-update",
    "--disable-sync",
    "--window-size=800,600",
)
GENERIC_FAMILIES = ("serif", "sans-serif", "monospace")
LIMITS = (
    "Linux Chrome only, at device scale 1.",
    "Computed and specified values only: no layout or paint.",
    "Where values match, computed styles can't tell inherit from unset or revert.",
    "Values that depend on the platform are this machine's Linux values: initial values such as fonts and system colours, "
    "and keyword facts such as font: caption, which computes from the system font. The font configuration is recorded.",
    "The specification pack is a hand-chosen set of pages. Properties that Chrome enumerates but no pack page defines get no "
    "keyword candidates or samples, only the CSS-wide keywords and controls, so most of them stay undetermined.",
    "Keyword candidates come only from the pack's grammars, so keywords that the pack defines in prose are missing.",
    "Accepted can mean matched as <custom-ident>: the control qqnotakeyword is accepted wherever a <custom-ident> is.",
    "Inheritance is undetermined when no accepted keyword or type sample separates the parent from an initial sibling. "
    "Shorthands are labelled shorthand: their longhands carry the labels.",
    "Byte-identity is shown for two runs on one machine.",
)
PAGE_TEMPLATE = """<!DOCTYPE html>
<html>
<head>
<meta charset="utf-8">
<title>style-facts-v1</title>
<style>
html, body { margin: 0; }
.facts-parent { display: block; width: 400px; height: 300px; font-size: 16px; }
</style>
<script>
{probe}
</script>
</head>
<body><div id="root"></div></body>
</html>
"""


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def canonical(value) -> bytes:
    return (json.dumps(value, indent=1, sort_keys=True, ensure_ascii=False) + "\n").encode("utf-8")


def page_html() -> str:
    return PAGE_TEMPLATE.replace("{probe}", (HERE / "probe.js").read_text(encoding="utf-8"))


# The debugging pipe ---------------------------------------------------------


class Pipe:
    """Chrome DevTools protocol over --remote-debugging-pipe (fd 3 in, fd 4 out)."""

    def __init__(self, write_fd: int, read_fd: int, deadline: float) -> None:
        self.write_fd = write_fd
        self.read_fd = read_fd
        self.deadline = deadline
        self.buffer = b""
        self.next_id = 0
        self.message_types: dict[str, int] = {}

    def _read_message(self) -> dict:
        while b"\0" not in self.buffer:
            remaining = self.deadline - time.monotonic()
            if remaining <= 0:
                raise TimeoutError("pipe")
            ready, _, _ = select.select([self.read_fd], [], [], remaining)
            if not ready:
                raise TimeoutError("pipe")
            chunk = os.read(self.read_fd, 1 << 20)
            if not chunk:
                raise EOFError("pipe closed")
            self.buffer += chunk
        raw, self.buffer = self.buffer.split(b"\0", 1)
        return json.loads(raw)

    def call(self, method: str, params: dict | None = None, session: str | None = None) -> dict:
        self.next_id += 1
        message = {"id": self.next_id, "method": method, "params": params or {}}
        if session:
            message["sessionId"] = session
        data = json.dumps(message).encode("utf-8") + b"\0"
        while data:
            data = data[os.write(self.write_fd, data) :]
        while True:
            reply = self._read_message()
            kind = "response" if "id" in reply else f"event:{reply.get('method', '?')}"
            self.message_types[kind] = self.message_types.get(kind, 0) + 1
            if reply.get("id") == self.next_id:
                if "error" in reply:
                    raise RuntimeError(f"{method}: {reply['error'].get('message', 'error')}")
                return reply.get("result", {})


def high_fd(fd: int) -> int:
    moved = fcntl.fcntl(fd, fcntl.F_DUPFD, 10)
    os.close(fd)
    return moved


def namespace_check() -> dict:
    links = subprocess.run(["ip", "-o", "link"], capture_output=True, text=True, check=False).stdout
    devices = sorted({line.split(":")[1].strip().split("@")[0] for line in links.splitlines() if ":" in line})
    up = sorted(
        line.split(":")[1].strip().split("@")[0]
        for line in links.splitlines()
        if ":" in line and "UP" in line.split("<", 1)[-1].split(">", 1)[0].split(",")
    )
    try:
        with socket.create_connection(OUTSIDE_ADDRESS, timeout=3):
            outside = "connected"
    except OSError as error:
        outside = errno.errorcode.get(error.errno, "timeout" if isinstance(error, TimeoutError) else str(error.errno))
    unix = sum(1 for _ in Path("/proc/net/unix").read_text().splitlines()[1:]) if Path("/proc/net/unix").exists() else -1
    # Host Unix sockets stay reachable: a network namespace doesn't isolate the filesystem.
    return {"devices": devices, "devices_up": up, "outside_connect": outside, "unix_sockets": unix}


def font_config(env: dict) -> dict:
    """The fonts fontconfig gives a process with Chrome's environment: a hash of the list, and the generic families."""
    try:
        listed = subprocess.run(
            ["fc-list", "--format", "%{family}|%{style}|%{fontformat}|%{file}\n"],
            capture_output=True, text=True, check=True, env=env,
        ).stdout
        matches = {
            family: subprocess.run(
                ["fc-match", "--format", "%{family}|%{style}|%{file}", family],
                capture_output=True, text=True, check=True, env=env,
            ).stdout
            for family in GENERIC_FAMILIES
        }
        version = subprocess.run(["fc-list", "--version"], capture_output=True, text=True, check=False)
    except (OSError, subprocess.CalledProcessError):
        return {"available": False}
    lines = sorted(line for line in listed.splitlines() if line)
    return {
        "available": True,
        "fontconfig": (version.stdout + version.stderr).strip(),
        "fonts": len(lines),
        "fc_list_sha256": sha256_bytes(("\n".join(lines) + "\n").encode("utf-8")),
        "generic": {family: _font_name(match) for family, match in matches.items()},
    }


def _font_name(match: str) -> dict:
    family, style, path = (match.split("|", 2) + ["", ""])[:3]
    return {"family": family, "style": style, "file": Path(path).name}


def inner(args: argparse.Namespace) -> int:
    run_dir = Path(args.run_dir)
    run_dir.mkdir(parents=True, exist_ok=True)
    record = {"started": datetime.datetime.now().astimezone().isoformat(timespec="seconds"), "problems": []}
    record["namespace"] = namespace_check()
    if record["namespace"]["devices"] != ["lo"]:
        record["problems"].append("devices_other_than_lo")
    if record["namespace"]["devices_up"]:
        record["problems"].append("device_up")
    if record["namespace"]["outside_connect"] not in UNREACHABLE:
        record["problems"].append("outside_connect_not_unreachable")
    if record["problems"]:
        (run_dir / "run.json").write_bytes(canonical(record))
        return 3

    profile = Path(tempfile.mkdtemp(prefix="style-facts-profile-"))
    env = {
        "HOME": str(profile / "home"),
        "PATH": "/usr/bin:/bin",
        "LANG": "C.UTF-8",
        "TZ": "UTC",
        "XDG_CONFIG_HOME": str(profile / "home" / ".config"),
        "XDG_CACHE_HOME": str(profile / "home" / ".cache"),
    }
    Path(env["HOME"]).mkdir(parents=True)
    record["fonts"] = font_config(env)
    if not record["fonts"]["available"]:
        record["problems"].append("fontconfig_unavailable")
        shutil.rmtree(profile, ignore_errors=True)
        (run_dir / "run.json").write_bytes(canonical(record))
        return 3
    to_chrome_r, to_chrome_w = os.pipe()
    from_chrome_r, from_chrome_w = os.pipe()
    # Move Chrome's ends above 9, so the redirection below never closes fd 3 or 4 (bash, since dash refuses fds above 9).
    to_chrome_r, from_chrome_w = (high_fd(to_chrome_r), high_fd(from_chrome_w))

    command = [args.chrome, *CHROME_FLAGS, f"--user-data-dir={profile / 'data'}", Path(args.page).as_uri()]
    record["chrome_args"] = [*CHROME_FLAGS, "--user-data-dir=<fresh temporary profile>", "<page.html as a file URL>"]
    # Chrome reads the protocol on fd 3 and writes it on fd 4.
    redirect = f'exec "$@" 3<&{to_chrome_r} 4>&{from_chrome_w} {to_chrome_r}<&- {from_chrome_w}>&-'
    with open(run_dir / "chrome.stdout", "wb") as out, open(run_dir / "chrome.stderr", "wb") as err:
        chrome = subprocess.Popen(
            ["/bin/bash", "-c", redirect, "bash", *command], stdin=subprocess.DEVNULL, stdout=out, stderr=err,
            env=env, pass_fds=(to_chrome_r, from_chrome_w), start_new_session=True,
        )
    os.close(to_chrome_r)
    os.close(from_chrome_w)
    pipe = Pipe(to_chrome_w, from_chrome_r, time.monotonic() + args.timeout)
    status = 0
    try:
        version = pipe.call("Browser.getVersion")
        record["browser_version"] = {k: version.get(k) for k in ("product", "protocolVersion", "revision", "jsVersion")}
        if str(version.get("product", "")).split("/")[-1] != CHROME_VERSION:
            raise RuntimeError("chrome_version_mismatch")
        page_url = Path(args.page).as_uri()
        target = None
        while target is None:
            targets = pipe.call("Target.getTargets")["targetInfos"]
            pages = [t for t in targets if t.get("type") == "page"]
            record["page_targets"] = len(pages)
            target = next((t for t in pages if t.get("url") == page_url), None)
            if target is None:
                time.sleep(0.2)
        session = pipe.call("Target.attachToTarget", {"targetId": target["targetId"], "flatten": True})["sessionId"]
        while True:
            state = pipe.call("Runtime.evaluate", {"expression": "document.readyState", "returnByValue": True}, session)
            if state["result"].get("value") == "complete":
                break
            time.sleep(0.2)
        candidates = Path(args.candidates).read_text(encoding="utf-8")
        reply = pipe.call(
            "Runtime.evaluate",
            {"expression": f"JSON.stringify(styleFactsProbe({candidates}))", "returnByValue": True},
            session,
        )
        if "exceptionDetails" in reply:
            record["problems"].append("probe_exception")
            status = 4
        else:
            facts = json.loads(reply["result"]["value"])
            (run_dir / "results.json").write_bytes(canonical(facts))
        try:
            pipe.call("Browser.close")
        except (EOFError, TimeoutError, RuntimeError):
            pass
    except (EOFError, TimeoutError, RuntimeError) as error:
        if str(error) == "chrome_version_mismatch":
            record["problems"].append("chrome_version_mismatch")
            status = 6
        else:
            record["problems"].append(f"pipe_{type(error).__name__}")
            status = 5
    finally:
        try:
            chrome.wait(timeout=20)
        except subprocess.TimeoutExpired:
            os.killpg(chrome.pid, 9)
            chrome.wait()
            record["problems"].append("chrome_killed")
        os.close(to_chrome_w)
        os.close(from_chrome_r)
        shutil.rmtree(profile, ignore_errors=True)
    record["chrome_exit"] = chrome.returncode
    record["message_types"] = dict(sorted(pipe.message_types.items()))
    record["ended"] = datetime.datetime.now().astimezone().isoformat(timespec="seconds")
    (run_dir / "run.json").write_bytes(canonical(record))
    return status


REPO = HERE.parents[2]


def repo_path(path: Path) -> str | None:
    """The path relative to the repository, or None for a path outside it, which isn't recorded."""
    try:
        return path.resolve().relative_to(REPO.resolve()).as_posix()
    except ValueError:
        return None


def load_candidates(args: argparse.Namespace) -> tuple[bytes, dict]:
    """Candidates bytes and their origin: built from a spec pack, or a committed candidates.json taken as is."""
    if args.candidates:
        path = Path(args.candidates)
        data = path.read_bytes()
        if json.loads(data).get("schema") != spec_candidates.SCHEMA:
            raise ValueError("not a style-facts candidates file")
        origin = {"from": "candidates.json"}
    else:
        pack = Path(args.spec_pack)
        path = pack
        data = canonical(spec_candidates.build(pack))
        origin = {"from": "spec_pack", "SOURCES_sha256": sha256_file(pack / "SOURCES")}
    relative = repo_path(path)
    if relative is not None:
        origin["repo_path"] = relative
    return data, origin


def run(args: argparse.Namespace) -> int:
    out = Path(args.out)
    if out.exists() and any(out.iterdir()):
        print("refused: output directory is not empty", file=sys.stderr)
        return 2
    chrome = Path(args.chrome)
    chrome_sha256 = sha256_file(chrome)
    if chrome_sha256 != CHROME_SHA256:
        print(f"refused: Chrome binary sha256 {chrome_sha256} is not the pinned {CHROME_SHA256}", file=sys.stderr)
        return 2
    try:
        candidates_bytes, candidates_origin = load_candidates(args)
    except (OSError, ValueError, spec_candidates.SourceError) as error:
        print(f"refused: candidates: {error}", file=sys.stderr)
        return 2
    candidates = json.loads(candidates_bytes)
    out.mkdir(parents=True, exist_ok=True)
    (out / "candidates.json").write_bytes(candidates_bytes)
    (out / "page.html").write_bytes(page_html().encode("utf-8"))
    report = {
        "schema": REPORT_SCHEMA,
        "chrome": {"sha256": chrome_sha256, "version": CHROME_VERSION},
        "candidates": candidates_origin,
        "hashes": {
            name: sha256_file(path)
            for name, path in {
                "capture.py": HERE / "capture.py",
                "spec_candidates.py": HERE / "spec_candidates.py",
                "probe.js": HERE / "probe.js",
                "page.html": out / "page.html",
                "candidates.json": out / "candidates.json",
            }.items()
        },
        "chrome_flags": list(CHROME_FLAGS),
        "namespace": " ".join(NAMESPACE),
        "runs": [],
    }
    for index in (1, 2):
        run_dir = out / f"run{index}"
        command = [
            *NAMESPACE,
            sys.executable, str(HERE / "capture.py"), "inner",
            "--chrome", str(chrome), "--page", str(out / "page.html"),
            "--candidates", str(out / "candidates.json"), "--run-dir", str(run_dir),
            "--timeout", str(args.timeout),
        ]
        exit_code = subprocess.run(command, check=False).returncode
        entry = {"run": index, "exit": exit_code}
        if (run_dir / "run.json").exists():
            entry.update(json.loads((run_dir / "run.json").read_text(encoding="utf-8")))
        results = run_dir / "results.json"
        entry["results_sha256"] = sha256_file(results) if results.exists() else None
        report["runs"].append(entry)
        print(f"run{index} exit {exit_code} problems {entry.get('problems')} namespace {entry.get('namespace')}")
    hashes = [r["results_sha256"] for r in report["runs"]]
    report["identical"] = hashes[0] is not None and hashes[0] == hashes[1]
    same_setup = all(
        report["runs"][0].get(key) == report["runs"][1].get(key) for key in ("fonts", "browser_version")
    )
    report["complete"] = (
        report["identical"]
        and same_setup
        and all(r["exit"] == 0 and not r.get("problems") for r in report["runs"])
    )
    if report["complete"]:
        facts = json.loads((out / "run1" / "results.json").read_text(encoding="utf-8"))
        first = report["runs"][0]
        (out / "style-facts-v1.json").write_bytes(
            canonical(
                {
                    "schema": SCHEMA,
                    "chrome": report["chrome"] | {"platform": "linux", "browser_version": first["browser_version"]},
                    "fonts": first["fonts"],
                    "limits": list(LIMITS),
                    "sources": candidates["sources"],
                    "inputs": {k: report["hashes"][k] for k in ("candidates.json", "page.html", "probe.js")},
                    "facts": facts,
                }
            )
        )
    (out / "report.json").write_bytes(canonical(report))
    print("COMPLETE" if report["complete"] else "INCOMPLETE", sha256_file(out / "report.json"))
    return 0 if report["complete"] else 1


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    run_parser = sub.add_parser("run")
    run_parser.add_argument("--chrome", required=True)
    source = run_parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--spec-pack", help="folder of specification pages with a SOURCES file")
    source.add_argument("--candidates", help="a committed candidates.json, used as is")
    run_parser.add_argument("--out", required=True)
    run_parser.add_argument("--timeout", type=float, default=600)
    inner_parser = sub.add_parser("inner")
    for name in ("--chrome", "--page", "--candidates", "--run-dir"):
        inner_parser.add_argument(name, required=True)
    inner_parser.add_argument("--timeout", type=float, default=600)
    args = parser.parse_args(argv)
    if sys.platform != "linux":
        print("refused: Linux only", file=sys.stderr)
        return 2
    return run(args) if args.command == "run" else inner(args)


if __name__ == "__main__":
    sys.exit(main())
