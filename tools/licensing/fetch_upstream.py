#!/usr/bin/env python3
"""Fetch single upstream files at a pinned revision, keeping only allowlisted ones.

This is the only sanctioned way to get upstream source into a Div checkout's
`out/` (LICENSING.md). For each path it downloads the file into memory from
chromium.googlesource.com (gitiles, base64 `?format=TEXT`) or, for the
pinned GitHub revisions, raw.githubusercontent.com (plain bytes), classifies
its licence header there and checks the whole file for copyleft licence
text. Then:

- an allowlisted file is saved read-only under
  `<out-dir>/<revision>/<path>` and a line is appended to
  `<out-dir>/SOURCES-fetch-upstream.txt`;
- any other file is dropped from memory. Nothing is written for it but a
  `SOURCES` line with its path and class.

The tool prints one line per path: the path and the outcome
(`saved <SPDX>`, `refused: <class>`, ...). It never prints, logs or stores
the content of a refused file, and never prints the content of any file.

    python tools/licensing/fetch_upstream.py third_party/blink/renderer/core/layout/block_node.h
    python tools/licensing/fetch_upstream.py --classify-only <path>...
    python tools/licensing/fetch_upstream.py --notice-to licensing/notices/x.txt <path>
    python tools/licensing/fetch_upstream.py --revision 09d377d9 \\
        third_party/blink/web_tests/external/wpt/LICENSE.md

`--classify-only` saves nothing and only records the class. `--notice-to`
saves only the leading licence comment of an allowlisted file (for the
ledger's notices), never its code.

Revisions: Chromium `147.0.7727.50` (default) and WPT inside Chromium at
`09d377d9438dc95267369f74a073acd81bdde38f`, for paths under
`third_party/blink/web_tests/external/wpt/` only; and, on GitHub at a
pinned commit, `fluentui-blazor-v5.2.0` (microsoft/fluentui-blazor, MIT)
and `fluentui-system-icons-acc9fdaa` (microsoft/fluentui-system-icons,
MIT), whose tree `LICENSE` covers files without a header. Files above
1 MB are refused unread.
"""

from __future__ import annotations

import argparse
import base64
import binascii
import datetime as dt
import hashlib
import os
import re
import stat
import sys
import time
import urllib.error
import urllib.request
from dataclasses import dataclass
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools.licensing.common import (  # noqa: E402
    ROOT, Classification, classify_file, is_plain_text_name, leading_comment,
)

MAX_BYTES = 1_000_000
WPT_PREFIX = "third_party/blink/web_tests/external/wpt/"
WPT_COMMIT = "09d377d9438dc95267369f74a073acd81bdde38f"
CHROMIUM_TAG = "147.0.7727.50"
USER_AGENT = "div-licence-guard/1"
SOURCES_NAME = "SOURCES-fetch-upstream.txt"


@dataclass(frozen=True)
class Revision:
    name: str          # the directory under the output root
    url: str           # URL prefix, ending in "/"
    prefix: str        # paths must start with this
    default: str | None  # SPDX of a tree licence file that covers files without a header
    kind: str = "gitiles"  # "gitiles" (base64 ?format=TEXT) or "github" (raw bytes)


FLUENT_BLAZOR_SHA = "9863c1dddaafd64ace25bf29c007dcdeac2dc28c"  # v5.2.0
FLUENT_ICONS_SHA = "acc9fdaa5aa29883ff9acf9b5c944c18d2eb7331"  # main, 25 Dec 2026

REVISIONS = {
    CHROMIUM_TAG: Revision(CHROMIUM_TAG,
                           f"https://chromium.googlesource.com/chromium/src/+/refs/tags/{CHROMIUM_TAG}/", "", None),
    # WPT's LICENSE.md (BSD-3-Clause) covers its files that carry no header.
    WPT_COMMIT: Revision("wpt-09d377d9", f"https://chromium.googlesource.com/chromium/src/+/{WPT_COMMIT}/",
                         WPT_PREFIX, "BSD-3-Clause"),
    # Both Fluent trees carry an MIT LICENSE covering files without a header.
    "fluentui-blazor-v5.2.0": Revision("fluentui-blazor-v5.2.0",
        f"https://raw.githubusercontent.com/microsoft/fluentui-blazor/{FLUENT_BLAZOR_SHA}/", "", "MIT", "github"),
    "fluentui-system-icons-acc9fdaa": Revision("fluentui-system-icons-acc9fdaa",
        f"https://raw.githubusercontent.com/microsoft/fluentui-system-icons/{FLUENT_ICONS_SHA}/", "", "MIT", "github"),
}
ALIASES = {"147": CHROMIUM_TAG, "09d377d9": WPT_COMMIT,
           "fluentui-blazor": "fluentui-blazor-v5.2.0",
           "fluentui-system-icons": "fluentui-system-icons-acc9fdaa"}
_PATH = re.compile(r"^[A-Za-z0-9_.+\-]+(?:/[A-Za-z0-9_.+\-]+)*$")


class Refused(Exception):
    """A file that is not saved; the message is a class, never content."""


def resolve_revision(name: str) -> Revision:
    full = ALIASES.get(name, name)
    if full not in REVISIONS:
        raise SystemExit(f"unpinned revision {name!r}; pinned: {', '.join(REVISIONS)}")
    return REVISIONS[full]


def check_path(path: str, revision: Revision) -> str:
    if not _PATH.match(path) or ".." in path.split("/") or path.startswith("."):
        raise Refused("invalid path")
    if not path.startswith(revision.prefix):
        raise Refused(f"outside {revision.prefix or 'the tree'}")
    return path


def http_fetch(url: str) -> bytes:
    """GET `url`, reading at most the base64 size of MAX_BYTES."""
    limit = (MAX_BYTES * 4) // 3 + 8
    delay = 2.0
    for attempt in range(6):
        request = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
        try:
            with urllib.request.urlopen(request, timeout=60) as response:
                if response.status != 200 or response.geturl() != url:
                    raise Refused("unexpected HTTP status or redirect")
                raw = response.read(limit + 1)
                if len(raw) > limit:
                    raise Refused("larger than 1 MB")
                return raw
        except urllib.error.HTTPError as error:
            if error.code == 404:
                raise Refused("not found at this revision") from None
            if error.code not in (429, 500, 502, 503, 504) or attempt == 5:
                raise Refused(f"HTTP {error.code}") from None
        except (urllib.error.URLError, TimeoutError, ConnectionError):
            if attempt == 5:
                raise Refused("network error") from None
        time.sleep(delay)
        delay = min(delay * 2, 30)
    raise Refused("network error")


def decode(raw: bytes) -> bytes:
    try:
        data = base64.b64decode(raw, validate=False)
    except (binascii.Error, ValueError):
        raise Refused("undecodable response") from None
    if len(data) > MAX_BYTES:
        raise Refused("larger than 1 MB")
    return data


# Chromium's own test baselines sit inside the WPT tree but are not WPT
# files, so the WPT tree licence does not cover them.
CHROMIUM_BASELINE = re.compile(r"-expected\.(?:txt|png|wav|pdf)$")


def classify_bytes(data: bytes, revision: Revision, plain: bool = False, path: str = "") -> Classification:
    default = None if CHROMIUM_BASELINE.search(path) else revision.default
    if b"\0" in data[:8192]:
        # Binary files carry no header; only a tree licence can cover them.
        if default:
            return Classification("permissive", default, "tree")
        return Classification("unknown", "binary file without a header")
    text = data.decode("utf-8", errors="replace")
    return classify_file(text, default, plain)


def notice_text(data: bytes, plain: bool = False) -> str:
    """The leading comment with comment markers removed."""
    header = leading_comment(data.decode("utf-8", errors="replace"), max_lines=400, plain=plain)
    lines = []
    for line in header.splitlines():
        line = re.sub(r"^\s*(?:/\*+|\*+/|\*(?!/)|//+|#+|<!--|-->)\s?", "", line)
        line = re.sub(r"\s*(?:\*+/|-->)\s*$", "", line)
        lines.append(line.rstrip())
    while lines and not lines[0]:
        lines.pop(0)
    while lines and not lines[-1]:
        lines.pop()
    if not lines:
        raise Refused("no notice in the header")
    return "\n".join(lines) + "\n"


def log_line(out_dir: Path, revision: Revision, path: str, outcome: str, url: str,
             digest: str = "-", size: int | None = None) -> None:
    out_dir.mkdir(parents=True, exist_ok=True)
    now = dt.datetime.now(dt.timezone.utc).replace(microsecond=0).isoformat()
    size_text = f"({size} bytes)" if size is not None else "-"
    with (out_dir / SOURCES_NAME).open("a", encoding="utf-8", newline="\n") as log:
        log.write(f"{now}  {revision.name}/{path}  {digest}  {outcome}  {size_text}  {url}\n")


def save_read_only(target: Path, data: bytes) -> str:
    if target.exists():
        existing = target.read_bytes()
        if existing == data:
            return "already present"
        raise Refused("a different file is already saved at this path")
    target.parent.mkdir(parents=True, exist_ok=True)
    pending = target.with_name(target.name + ".pending")
    pending.write_bytes(data)
    os.chmod(pending, stat.S_IRUSR | stat.S_IRGRP | stat.S_IROTH)
    pending.replace(target)
    return "saved"


def process(path: str, revision: Revision, out_dir: Path, mode: str, notice_to: Path | None,
            fetch=http_fetch) -> str:
    """Fetch, classify and keep or drop one file. Returns the printed outcome."""
    url = revision.url + path
    try:
        check_path(path, revision)
        if revision.kind == "github":
            data = fetch(url)
            if len(data) > MAX_BYTES:
                raise Refused("larger than 1 MB")
        else:
            data = decode(fetch(url + "?format=TEXT"))
    except Refused as refusal:
        log_line(out_dir, revision, path, f"refused: {refusal}", url)
        return f"{revision.name}/{path}: refused: {refusal}"
    digest = hashlib.sha256(data).hexdigest()
    try:
        plain = is_plain_text_name(path.rsplit("/", 1)[-1])
        result = classify_bytes(data, revision, plain, path)
        if result.kind != "permissive":
            raise Refused(str(result))
        if mode == "classify":
            outcome = f"classified {result.describe()}"
        elif mode == "notice":
            text = notice_text(data, plain)
            assert notice_to is not None
            notice_to.parent.mkdir(parents=True, exist_ok=True)
            notice_to.write_text(text, encoding="utf-8", newline="\n")
            outcome = f"notice saved {result.describe()}"
        else:
            outcome = f"{save_read_only(out_dir / revision.name / path, data)} {result.describe()}"
    except Exception as error:  # noqa: BLE001 - report a class, never content
        del data
        refusal = error if isinstance(error, Refused) else Refused(f"internal error ({type(error).__name__})")
        log_line(out_dir, revision, path, f"refused: {refusal}", url, digest)
        return f"{revision.name}/{path}: refused: {refusal}"
    log_line(out_dir, revision, path, outcome, url, digest, len(data))
    return f"{revision.name}/{path}: {outcome}"


def default_out_dir(revision: Revision | None = None) -> Path:
    shared = os.environ.get("DIV_SHARED_OUT")
    root = Path(shared) if shared else ROOT / "out"
    return root / ("fluent-ref" if revision and revision.kind == "github" else "chromium-ref")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("paths", nargs="+", help="upstream paths relative to the repository root")
    parser.add_argument("--revision", default=CHROMIUM_TAG, help="pinned revision (default %(default)s)")
    parser.add_argument("--out-dir", type=Path, default=None,
                        help="output root (default: $DIV_SHARED_OUT/fluent-ref for GitHub revisions, "
                             "else chromium-ref, under out/)")
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--classify-only", action="store_true", help="record the class; save nothing")
    group.add_argument("--notice-to", type=Path, help="save only the licence notice of one file here")
    args = parser.parse_args(argv)
    revision = resolve_revision(args.revision)
    if args.notice_to and len(args.paths) != 1:
        parser.error("--notice-to takes exactly one path")
    mode = "classify" if args.classify_only else "notice" if args.notice_to else "save"
    out_dir = args.out_dir or default_out_dir(revision)
    failures = 0
    for index, path in enumerate(args.paths):
        if index:
            time.sleep(1.0)  # one request per second
        line = process(path, revision, out_dir, mode, args.notice_to)
        failures += ": refused: " in line
        print(line, flush=True)
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
